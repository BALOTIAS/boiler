use crate::runner::FixSpan;
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;

/// Collect deterministic, safe, non-overlapping heuristic fixes from rustc JSON diagnostics.
pub fn collect_heuristic_fixes(
    json_stderr: &str,
    current_code: &str,
    target_file: &str,
    header_lines: usize,
) -> Vec<FixSpan> {
    let mut fixes = Vec::new();
    let mut seen_imports: HashSet<&'static str> = HashSet::new();
    let mut imports_to_add: Vec<&'static str> = Vec::new();
    let body_start = body_start_offset(current_code, header_lines);
    let mut toml_as_json = false;

    for line in json_stderr.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if val.get("level").and_then(|v| v.as_str()) != Some("error") {
            continue;
        }
        let Some(code) = val
            .get("code")
            .and_then(|c| c.get("code"))
            .and_then(|v| v.as_str())
        else {
            continue;
        };
        let message = val.get("message").and_then(|v| v.as_str()).unwrap_or("");
        // A `toml::Value` used like JSON: a JSON-only method, or compared with / passed as `json!`.
        if !toml_as_json && (code == "E0599" || code == "E0308") {
            let text = diag_text(&val);
            toml_as_json = (code == "E0599" && message.contains("toml::Value`"))
                || text.contains("`boiler_prelude::toml::Value` have similar names");
        }
        let primary_spans = collect_primary_spans(&val, target_file, current_code);
        // E0308 may point inside a macro (`Err(format!(..))`); it maps spans back itself.
        if primary_spans.is_empty() && code != "E0308" {
            continue;
        }

        match code {
            "E0433" | "E0412" | "E0425" => {
                if let Some(import_path) =
                    resolve_missing_std_import(message, &primary_spans, current_code)
                {
                    let stmt = format!("use {import_path};");
                    if !current_code.contains(&stmt) && seen_imports.insert(import_path) {
                        imports_to_add.push(import_path);
                    }
                }
            }
            "E0277" if is_string_into_prelude_error(message) => {
                // `Err(format!(..).into())` / `Err("..".into())`: rustc points at either the
                // receiver or the `into` method name.
                for &(start, end, _) in &primary_spans {
                    let (recv_start, recv_end) = if current_code[end..].starts_with(".into()") {
                        (start, end)
                    } else if &current_code[start..end] == "into"
                        && current_code[..start].ends_with('.')
                        && current_code[end..].starts_with("()")
                    {
                        match receiver_start(current_code, start - 1) {
                            Some(s) => (s, start - 1),
                            None => continue,
                        }
                    } else {
                        continue;
                    };
                    fixes.push(FixSpan {
                        byte_start: recv_start,
                        byte_end: recv_end + ".into()".len(),
                        replacement: format!(
                            "anyhow!(\"{{}}\", {})",
                            &current_code[recv_start..recv_end]
                        ),
                    });
                }
            }
            "E0277" if message.contains("`?` operator can only be applied to values") => {
                // `walk_repo(..)?`: the helper cannot fail, so there is nothing to unwrap.
                if tried_plain_data(&val) {
                    for &(_, end, _) in &primary_spans {
                        if current_code[..end].ends_with('?') {
                            fixes.push(FixSpan {
                                byte_start: end - 1,
                                byte_end: end,
                                replacement: String::new(),
                            });
                        }
                    }
                }
            }
            "E0277" => {
                if message_mentions_anyhow_dyn_error(&val, message)
                    || ["std::string::String", "&str"].iter().any(|ty| {
                        ["boiler_prelude::Error", "anyhow::Error"]
                            .iter()
                            .any(|err| {
                                any_child_mentions(
                                    &val,
                                    &format!("`{err}` to implement `From<{ty}>`"),
                                )
                            })
                    })
                {
                    for &(start, end, _) in &primary_spans {
                        if let Some(slice) = current_code.get(start..end) {
                            if slice == "?" {
                                fixes.push(FixSpan {
                                    byte_start: start,
                                    byte_end: end,
                                    replacement: ".map_err(|e| anyhow!(\"{e}\"))?".to_string(),
                                });
                            } else if slice.ends_with('?') && end > start {
                                fixes.push(FixSpan {
                                    byte_start: end - 1,
                                    byte_end: end,
                                    replacement: ".map_err(|e| anyhow!(\"{e}\"))?".to_string(),
                                });
                            }
                        }
                    }
                }
            }
            // `xlsx_write` with numbers or JSON values: `xlsx_write_values` takes every cell type.
            "E0308"
                if diag_text(&val).contains("Vec<String>")
                    || diag_text(&val).contains("found `Value`") =>
            {
                let spans = val["spans"].as_array().into_iter().flatten();
                for (start, _) in spans
                    .filter(|sp| sp["is_primary"] == true)
                    .filter_map(|sp| span_in_snippet(sp, target_file, current_code))
                {
                    let before = &current_code[..start];
                    let call = before.rfind("xlsx_write(");
                    if let Some(at) = call.filter(|at| !before[*at..].contains(';')) {
                        let end = at + "xlsx_write".len();
                        fixes.push(FixSpan {
                            byte_start: end,
                            byte_end: end,
                            replacement: "_values".to_string(),
                        });
                    }
                }
            }
            "E0308" => {
                // `Err(format!(..))` / `Err("..")` where the snippet error type is expected.
                for (start, end) in string_as_error_spans(&val, target_file, current_code) {
                    fixes.push(FixSpan {
                        byte_start: start,
                        byte_end: end,
                        replacement: format!("anyhow!(\"{{}}\", {})", &current_code[start..end]),
                    });
                }
                let spans = val["spans"].as_array().into_iter().flatten();
                for sp in spans.filter(|sp| sp["is_primary"] == true) {
                    if let Some((start, end)) = span_in_snippet(sp, target_file, current_code) {
                        if let Some(slice) = current_code.get(start..end) {
                            if diag_or_span_contains(&val, sp, "expected `&str`, found `String`") {
                                if !slice.starts_with('&') {
                                    fixes.push(FixSpan {
                                        byte_start: start,
                                        byte_end: end,
                                        replacement: format!("&({slice})"),
                                    });
                                }
                            } else if diag_or_span_contains(
                                &val,
                                sp,
                                "expected `String`, found `&str`",
                            ) {
                                fixes.push(FixSpan {
                                    byte_start: start,
                                    byte_end: end,
                                    replacement: format!("({slice}).to_string()"),
                                });
                            }
                        }
                    }
                }
            }
            "E0596" => {
                if let Some(ident) = extract_e0596_ident(message) {
                    if let Some(fix) = find_unique_let_mut_fix(current_code, body_start, ident) {
                        fixes.push(fix);
                    }
                }
            }
            "E0382" => {
                collect_e0382_clone_fixes(&val, target_file, current_code, &mut fixes);
            }
            // `v.str_at("k").as_str()`: the value is a `&str` already.
            "E0658" if message.contains("`str_as_str`") => {
                for &(start, end, _) in &primary_spans {
                    if &current_code[start..end] == "as_str"
                        && current_code[..start].ends_with('.')
                        && current_code[end..].starts_with("()")
                    {
                        fixes.push(FixSpan {
                            byte_start: start - 1,
                            byte_end: end + "()".len(),
                            replacement: String::new(),
                        });
                    }
                }
            }
            // `v.str_at("k").unwrap_or_default()` / `v.i64_at("k").unwrap_or(0)`: the `*_at`
            // helpers already return a plain value with that default, so drop the unwrap.
            "E0599"
                if [
                    "reference `&str`",
                    "type `i64`",
                    "type `f64`",
                    "type `bool`",
                ]
                .iter()
                .any(|t| message.contains(&format!("found for {t} "))) =>
            {
                for &(start, end, _) in &primary_spans {
                    let (Some(name), Some(rest)) =
                        (current_code.get(start..end), current_code.get(end..))
                    else {
                        continue;
                    };
                    let call = match name {
                        "unwrap_or_default" => "()",
                        "unwrap_or" => ["(0)", "(0.0)", "(\"\")", "(false)"]
                            .into_iter()
                            .find(|a| rest.starts_with(a))
                            .unwrap_or(""),
                        _ => "",
                    };
                    if !call.is_empty() && current_code[..start].ends_with('.') {
                        fixes.push(FixSpan {
                            byte_start: start - 1,
                            byte_end: end + call.len(),
                            replacement: String::new(),
                        });
                    }
                }
            }
            _ => {}
        }
    }

    if toml_as_json {
        fixes.extend(toml_as_json_fixes(current_code, body_start));
    }

    if !imports_to_add.is_empty() {
        let mut replacement = String::new();
        for path in imports_to_add {
            replacement.push_str(&format!("use {path};\n"));
        }
        fixes.push(FixSpan {
            byte_start: body_start,
            byte_end: body_start,
            replacement,
        });
    }

    dedup_and_filter_fixes(current_code, fixes)
}

/// Missing `?` on a fallible prelude helper (`let s = read(p);` then `s.lines()`, `&s`,
/// `println!("{s}")`, `s["k"]`, or `for p in &files` yielding the whole `Vec<PathBuf>`):
/// insert `?` right after the helper call that rustc's error traces back to. Only touches
/// `let x = helper(..);`, `for x in helper(..) {` and direct `helper(..)` subjects, where
/// `helper` is documented in `DOC_ENTRIES` as returning `Result`.
/// ponytail: textual binding lookup (nearest preceding `let x =` / `for x in`), no scopes;
/// a wrong guess fails the healed compile and rustc's error is shown as usual.
pub fn collect_missing_try_fixes(
    json_stderr: &str,
    code: &str,
    target_file: &str,
    header_lines: usize,
) -> Vec<FixSpan> {
    let helpers = fallible_helpers();
    let body_start = body_start_offset(code, header_lines);
    let mut fixes = Vec::new();
    for line in json_stderr.lines() {
        let Ok(val) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        if val.get("level").and_then(|v| v.as_str()) != Some("error") {
            continue;
        }
        let text = strip_paths(&diag_text(&val));
        for (start, end, _) in collect_primary_spans(&val, target_file, code) {
            if let Some((s, e)) = try_subject(code, start, end) {
                if let Some(at) = missing_try_at(code, body_start, s, e, &helpers, &text, false) {
                    fixes.push(FixSpan {
                        byte_start: at,
                        byte_end: at,
                        replacement: "?".to_string(),
                    });
                }
            }
        }
    }
    dedup_and_filter_fixes(code, fixes)
}

/// `toml_file(p)?` / `toml_str(s)?` read like JSON (`.as_i64()`, `.pointer(..)`, `!= json!(..)`):
/// each call becomes `serde_json::to_value(toml_file(p)?)?`, so the JSON accessors apply.
/// ponytail: rewrites every call, not only the misused one; a snippet that also uses TOML-only
/// methods (`as_integer`) fails the healed compile and rustc's error is shown as usual.
fn toml_as_json_fixes(code: &str, body_start: usize) -> Vec<FixSpan> {
    let helpers = [("toml_file", String::new()), ("toml_str", String::new())];
    let mut fixes = Vec::new();
    for (name, _) in &helpers {
        for (p, _) in code[body_start..].match_indices(name) {
            let at = body_start + p;
            let prev = at.checked_sub(1).map_or(b' ', |i| code.as_bytes()[i]);
            if is_ident_byte(prev) || prev == b':' || prev == b'.' {
                continue;
            }
            if let Some((_, end)) = helper_call(code, at, &helpers) {
                if code[end..].starts_with('?') {
                    fixes.push(FixSpan {
                        byte_start: at,
                        byte_end: end + 1,
                        replacement: format!("serde_json::to_value({}?)?", &code[at..end]),
                    });
                }
            }
        }
    }
    fixes
}

/// `(name, Ok type)` for every helper whose `DOC_ENTRIES` signature returns `Result<..>`.
fn fallible_helpers() -> Vec<(&'static str, String)> {
    crate::docs::DOC_ENTRIES
        .iter()
        .filter_map(|d| {
            let ok = d.signature.split_once("-> Result<")?.1.strip_suffix('>')?;
            let name = d
                .signature
                .trim_start_matches("async fn ")
                .split('(')
                .next()?;
            (name == d.name).then(|| (d.name, strip_paths(ok)))
        })
        .collect()
}

/// Message, span labels and child notes of a diagnostic, joined.
fn diag_text(val: &Value) -> String {
    let mut out = val
        .get("message")
        .and_then(|m| m.as_str())
        .unwrap_or("")
        .to_string();
    for sp in val
        .get("spans")
        .and_then(|s| s.as_array())
        .into_iter()
        .flatten()
    {
        out.push('\n');
        out.push_str(sp.get("label").and_then(|l| l.as_str()).unwrap_or(""));
    }
    for child in val
        .get("children")
        .and_then(|c| c.as_array())
        .into_iter()
        .flatten()
    {
        out.push('\n');
        out.push_str(&diag_text(child));
    }
    out
}

/// Drop lowercase path qualifiers so `std::result::Result<std::string::String, boiler_prelude::Error>`
/// reads `Result<String, Error>` and `Vec<serde_json::Value>` reads `Vec<Value>`.
fn strip_paths(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if c.is_ascii_lowercase() || c == '_' {
            let n = rest
                .find(|ch: char| !is_ident_byte(ch as u8) || !ch.is_ascii())
                .unwrap_or(rest.len());
            if !rest[n..].starts_with("::") {
                out.push_str(&rest[..n]);
            }
            rest = rest[n..].strip_prefix("::").unwrap_or(&rest[n..]);
        } else if is_ident_byte(c as u8) && c.is_ascii() {
            let n = rest
                .find(|ch: char| !is_ident_byte(ch as u8) || !ch.is_ascii())
                .unwrap_or(rest.len());
            out.push_str(&rest[..n]);
            rest = &rest[n..];
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// The expression an error is about: the receiver of a method (`s` in `s.lines()`) or index
/// (`w` in `w["k"]`), an inline format arg (`{s}`), or the span itself minus a leading `&`.
fn try_subject(code: &str, start: usize, end: usize) -> Option<(usize, usize)> {
    let slice = code.get(start..end)?;
    if start > 0 && code.as_bytes()[start - 1] == b'.' && is_ascii_ident(slice) {
        return Some((receiver_start(code, start - 1)?, start - 1));
    }
    if slice.starts_with('[') {
        return Some((receiver_start(code, start)?, start));
    }
    if let Some(inner) = slice.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        let ident = inner.split(':').next().unwrap_or("");
        return is_ascii_ident(ident).then_some((start + 1, start + 1 + ident.len()));
    }
    let s = start
        + (slice.len()
            - slice
                .trim_start_matches("&mut ")
                .trim_start_matches('&')
                .len());
    (s < end).then_some((s, end))
}

/// End of `helper(..)` when the text at `at` is a direct call of a fallible prelude helper.
fn helper_call<'h>(
    code: &str,
    at: usize,
    helpers: &'h [(&str, String)],
) -> Option<(&'h str, usize)> {
    let rest = code.get(at..)?;
    let name_len = rest
        .find(|c: char| !c.is_ascii() || !is_ident_byte(c as u8))
        .unwrap_or(rest.len());
    let ok = &helpers.iter().find(|(n, _)| *n == &rest[..name_len])?.1;
    if !rest[name_len..].starts_with('(') {
        return None;
    }
    let mut depth = 0usize;
    let mut pos = at + name_len;
    for (is_code, seg) in crate::runner::code_segments(&rest[name_len..]) {
        if is_code {
            for (i, b) in seg.bytes().enumerate() {
                match b {
                    b'(' | b'[' | b'{' => depth += 1,
                    b')' | b']' | b'}' => {
                        depth = depth.checked_sub(1)?;
                        if depth == 0 {
                            return Some((ok, pos + i + 1));
                        }
                    }
                    _ => {}
                }
            }
        }
        pos += seg.len();
    }
    None
}

/// Where to insert `?` for subject `code[s..e]`, following `let x = helper(..);` and
/// `for x in &y` (once) back to the helper call.
fn missing_try_at(
    code: &str,
    body_start: usize,
    s: usize,
    e: usize,
    helpers: &[(&str, String)],
    text: &str,
    via_for: bool,
) -> Option<usize> {
    // Through a `for` loop the error shows the Ok value (`&Vec<PathBuf>`), not the Result.
    let mentions = |ok: &str| {
        if via_for {
            text.contains(ok)
        } else {
            text.contains("Result<")
        }
    };
    let subj = code.get(s..e)?;
    if let Some((ok, call_end)) = helper_call(code, s, helpers) {
        return (call_end == e && mentions(ok)).then_some(e);
    }
    if !is_ascii_ident(subj) || s < body_start {
        return None;
    }
    // Nearest preceding `let [mut] subj` or `for subj` binding.
    let mut binding = None;
    for (p, _) in code[body_start..s].match_indices(subj) {
        let pos = body_start + p;
        let before_ok = pos > 0 && !is_ident_byte(code.as_bytes()[pos - 1]);
        let after_ok = !is_ident_byte(code.as_bytes()[pos + subj.len()]);
        if !before_ok || !after_ok {
            continue;
        }
        let before = code[body_start..pos].trim_end();
        let before = before
            .strip_suffix("mut")
            .map(str::trim_end)
            .filter(|b| ends_with_word(b, "let"))
            .unwrap_or(before);
        if ends_with_word(before, "let") {
            binding = Some((true, pos + subj.len()));
        } else if ends_with_word(before, "for") {
            binding = Some((false, pos + subj.len()));
        }
    }
    let (is_let, after) = binding?;
    let rest = &code[after..];
    if is_let {
        let rhs = rest
            .trim_start()
            .strip_prefix('=')
            .filter(|r| !r.starts_with(['=', '>']))?;
        let rhs_at = code.len() - rhs.trim_start().len();
        let (ok, call_end) = helper_call(code, rhs_at, helpers)?;
        (code[call_end..].trim_start().starts_with(';') && mentions(ok)).then_some(call_end)
    } else if via_for {
        None
    } else {
        let expr = rest.trim_start().strip_prefix("in")?;
        let brace = expr.find('{')?;
        let expr = expr[..brace].trim_end();
        let expr = expr
            .strip_suffix(".into_iter()")
            .or(expr.strip_suffix(".iter()"))
            .unwrap_or(expr);
        let ex_end = after + (rest.len() - rest.trim_start().len()) + 2 + expr.len();
        let ex = expr
            .trim_start()
            .trim_start_matches("&mut ")
            .trim_start_matches('&');
        missing_try_at(
            code,
            body_start,
            ex_end - ex.len(),
            ex_end,
            helpers,
            text,
            true,
        )
    }
}

fn ends_with_word(s: &str, word: &str) -> bool {
    s.strip_suffix(word)
        .is_some_and(|p| !p.ends_with(|c: char| c.is_ascii() && is_ident_byte(c as u8)))
}

fn span_matches_target(sp: &Value, target_file: &str) -> bool {
    let file_name = sp.get("file_name").and_then(|v| v.as_str()).unwrap_or("");
    file_name == target_file || Path::new(file_name) == Path::new(target_file)
}

fn span_valid_range(sp: &Value, code: &str) -> Option<(usize, usize)> {
    let start = sp.get("byte_start").and_then(|v| v.as_u64())? as usize;
    let end = sp.get("byte_end").and_then(|v| v.as_u64())? as usize;
    if start <= end
        && end <= code.len()
        && code.is_char_boundary(start)
        && code.is_char_boundary(end)
    {
        Some((start, end))
    } else {
        None
    }
}

fn collect_primary_spans<'a>(
    val: &'a Value,
    target_file: &str,
    code: &str,
) -> Vec<(usize, usize, &'a Value)> {
    let mut out = Vec::new();
    if let Some(spans) = val.get("spans").and_then(|s| s.as_array()) {
        for sp in spans {
            if sp.get("is_primary").and_then(|v| v.as_bool()) == Some(true)
                && span_matches_target(sp, target_file)
            {
                if let Some((start, end)) = span_valid_range(sp, code) {
                    out.push((start, end, sp));
                }
            }
        }
    }
    out
}

fn body_start_offset(code: &str, header_lines: usize) -> usize {
    if header_lines == 0 {
        return 0;
    }
    let mut count = 0usize;
    for (idx, b) in code.bytes().enumerate() {
        if b == b'\n' {
            count += 1;
            if count == header_lines {
                return idx + 1;
            }
        }
    }
    0
}

fn lookup_std_import(ident: &str) -> Option<&'static str> {
    match ident {
        "File" => Some("std::fs::File"),
        "BinaryHeap" => Some("std::collections::BinaryHeap"),
        "LinkedList" => Some("std::collections::LinkedList"),
        "RefCell" => Some("std::cell::RefCell"),
        "Cell" => Some("std::cell::Cell"),
        "Rc" => Some("std::rc::Rc"),
        "AtomicUsize" => Some("std::sync::atomic::AtomicUsize"),
        "AtomicBool" => Some("std::sync::atomic::AtomicBool"),
        "AtomicI64" => Some("std::sync::atomic::AtomicI64"),
        "Ordering" => Some("std::sync::atomic::Ordering"),
        "IpAddr" => Some("std::net::IpAddr"),
        "Ipv4Addr" => Some("std::net::Ipv4Addr"),
        "Ipv6Addr" => Some("std::net::Ipv6Addr"),
        "SocketAddr" => Some("std::net::SocketAddr"),
        "SystemTime" => Some("std::time::SystemTime"),
        "UNIX_EPOCH" => Some("std::time::UNIX_EPOCH"),
        "Stdio" => Some("std::process::Stdio"),
        "Child" => Some("std::process::Child"),
        "ExitCode" => Some("std::process::ExitCode"),
        "thread" => Some("std::thread"),
        "fmt" => Some("std::fmt"),
        "cmp" => Some("std::cmp"),
        "ops" => Some("std::ops"),
        "mem" => Some("std::mem"),
        "slice" => Some("std::slice"),
        _ => None,
    }
}

fn resolve_missing_std_import(
    message: &str,
    primary_spans: &[(usize, usize, &Value)],
    code: &str,
) -> Option<&'static str> {
    let mut rest = message;
    while let Some(open) = rest.find('`') {
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('`') else {
            break;
        };
        let token = &after_open[..close];
        if let Some(path) = lookup_std_import(token) {
            return Some(path);
        }
        rest = &after_open[close + 1..];
    }

    for &(start, end, _) in primary_spans {
        if let Some(slice) = code.get(start..end) {
            let trimmed = slice.trim();
            if let Some(path) = lookup_std_import(trimmed) {
                return Some(path);
            }
        }
    }
    None
}

fn any_child_mentions(val: &Value, needle: &str) -> bool {
    if let Some(children) = val.get("children").and_then(|c| c.as_array()) {
        for child in children {
            if child
                .get("message")
                .and_then(|m| m.as_str())
                .is_some_and(|m| m.contains(needle))
            {
                return true;
            }
            if any_child_mentions(child, needle) {
                return true;
            }
        }
    }
    false
}

/// Whether a wrong `?` follows plain data. A future or a thread handle needs `.await` or
/// `.join()` there: without the `?` it would compile and not wait.
fn tried_plain_data(val: &Value) -> bool {
    const PLAIN: [&str; 12] = [
        "Vec<",
        "HashMap<",
        "BTreeMap<",
        "HashSet<",
        "BTreeSet<",
        "String",
        "&str",
        "PathBuf",
        "bool",
        "usize",
        "f64",
        "()",
    ];
    let children = val.get("children").and_then(|c| c.as_array());
    children.into_iter().flatten().any(|child| {
        let text = child.get("message").and_then(|m| m.as_str()).unwrap_or("");
        text.split_once("`Try` is not implemented for `")
            .map(|(_, ty)| strip_paths(ty))
            .is_some_and(|ty| {
                PLAIN.iter().any(|p| ty.starts_with(p))
                    && !ty.contains("Future")
                    && !ty.contains("Handle")
            })
    })
}

fn message_mentions_anyhow_dyn_error(val: &Value, message: &str) -> bool {
    let has_anyhow = message.contains("anyhow::Error")
        || message.contains("boiler_prelude::Error")
        || any_child_mentions(val, "anyhow::Error")
        || any_child_mentions(val, "boiler_prelude::Error");
    // rustc may print `dyn StdError` (via the `serde::de::StdError` re-export).
    let has_dyn_err = message.contains("dyn std::error::Error")
        || message.contains("dyn Error")
        || message.contains("dyn StdError")
        || any_child_mentions(val, "dyn std::error::Error")
        || any_child_mentions(val, "dyn Error")
        || any_child_mentions(val, "dyn StdError");
    has_anyhow && has_dyn_err
}

/// Start of the method-call receiver ending just before byte `dot` (`"lit"`, `a.b()`,
/// `x[0].clone()`, `format!(..)`). Returns `None` when there is no receiver text.
/// ponytail: skips `"..."` literals and balanced brackets only; char/raw-string literals that
/// contain brackets defeat it, in which case the healed compile fails and rustc's error is shown.
fn receiver_start(code: &str, dot: usize) -> Option<usize> {
    let b = code.as_bytes();
    let mut i = dot;
    let mut depth = 0usize;
    while i > 0 {
        let c = b[i - 1];
        if c == b'"' {
            i -= 1;
            loop {
                i = i.checked_sub(1)?;
                if b[i] == b'"' && (i == 0 || b[i - 1] != b'\\') {
                    break;
                }
            }
            continue;
        }
        match c {
            b')' | b']' => depth += 1,
            b'(' | b'[' if depth > 0 => depth -= 1,
            _ if depth > 0 => {}
            c if c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b':' | b'!') => {}
            _ => break,
        }
        i -= 1;
    }
    (i < dot && depth == 0).then_some(i)
}

fn is_string_into_prelude_error(message: &str) -> bool {
    ["String: Into<", "&str: Into<"]
        .iter()
        .any(|m| message.contains(m))
        && (message.contains("Into<boiler_prelude::Error>")
            || message.contains("Into<anyhow::Error>"))
}

/// Primary spans labelled "expected `Error`, found `String`/`&str`", mapped out of macro
/// expansions (`format!`) back to the call site in the snippet.
fn string_as_error_spans(val: &Value, target_file: &str, code: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for sp in val
        .get("spans")
        .and_then(|s| s.as_array())
        .into_iter()
        .flatten()
    {
        let label = sp.get("label").and_then(|l| l.as_str()).unwrap_or("");
        let is_primary = sp.get("is_primary").and_then(|v| v.as_bool()) == Some(true);
        if !is_primary
            || !["String`", "&str`", "&'static str`"]
                .iter()
                .any(|ty| label == format!("expected `Error`, found `{ty}"))
        {
            continue;
        }
        out.extend(span_in_snippet(sp, target_file, code));
    }
    out
}

/// The span in the script: for a span inside a macro, the call of that macro.
pub fn span_in_script<'a>(sp: &'a Value, target_file: &str) -> Option<&'a Value> {
    let mut cur = sp;
    while !span_matches_target(cur, target_file) {
        cur = cur.get("expansion")?.get("span")?;
    }
    Some(cur)
}

fn span_in_snippet(sp: &Value, target_file: &str, code: &str) -> Option<(usize, usize)> {
    span_valid_range(span_in_script(sp, target_file)?, code).filter(|(s, e)| s < e)
}

fn diag_or_span_contains(val: &Value, sp: &Value, needle: &str) -> bool {
    if val
        .get("message")
        .and_then(|m| m.as_str())
        .is_some_and(|m| m.contains(needle))
    {
        return true;
    }
    if sp
        .get("label")
        .and_then(|l| l.as_str())
        .is_some_and(|l| l.contains(needle))
    {
        return true;
    }
    any_child_mentions(val, needle)
}

fn is_ascii_ident(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    if !(bytes[0].is_ascii_alphabetic() || bytes[0] == b'_') {
        return false;
    }
    bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn extract_e0596_ident(message: &str) -> Option<&str> {
    let prefix = "cannot borrow `";
    let start = message.find(prefix)? + prefix.len();
    let rest = &message[start..];
    let end = rest.find('`')?;
    let raw = &rest[..end];
    let after = &rest[end + 1..];
    if !after.contains("as mutable") {
        return None;
    }
    let no_deref = raw.trim_start_matches('*').trim();
    let root = no_deref.split('.').next()?.trim();
    if is_ascii_ident(root) {
        Some(root)
    } else {
        None
    }
}

fn find_unique_let_mut_fix(code: &str, body_start: usize, ident: &str) -> Option<FixSpan> {
    let body = code.get(body_start..)?;
    let bytes = body.as_bytes();
    let mut matches: Vec<(usize, usize)> = Vec::new();

    let mut i = 0usize;
    while i + 3 <= bytes.len() {
        if &bytes[i..i + 3] == b"let" {
            let prev_ok = i == 0 || !is_ident_byte(bytes[i - 1]);
            if prev_ok {
                let mut j = i + 3;
                let mut ws_len = 0usize;
                while j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                    j += 1;
                    ws_len += 1;
                }
                if ws_len > 0 && body[j..].starts_with(ident) {
                    let ident_end = j + ident.len();
                    let next_ok = ident_end >= bytes.len() || !is_ident_byte(bytes[ident_end]);
                    if next_ok {
                        let mut k = ident_end;
                        while k < bytes.len() && (bytes[k] == b' ' || bytes[k] == b'\t') {
                            k += 1;
                        }
                        if k < bytes.len() && (bytes[k] == b'=' || bytes[k] == b':') {
                            matches.push((body_start + i, body_start + ident_end));
                        }
                    }
                }
            }
        }
        i += 1;
    }

    if matches.len() == 1 {
        let (byte_start, byte_end) = matches[0];
        Some(FixSpan {
            byte_start,
            byte_end,
            replacement: format!("let mut {ident}"),
        })
    } else {
        None
    }
}

fn scan_e0382_spans(spans: &[Value], target_file: &str, code: &str, out: &mut Vec<FixSpan>) {
    for sp in spans {
        if !span_matches_target(sp, target_file) {
            continue;
        }
        let label = sp.get("label").and_then(|v| v.as_str()).unwrap_or("");
        if !label.contains("value moved here") && !label.contains("moved due to this") {
            continue;
        }
        let Some((start, end)) = span_valid_range(sp, code) else {
            continue;
        };
        if start >= end {
            continue;
        }
        let Some(ident) = code.get(start..end) else {
            continue;
        };
        if !is_ascii_ident(ident) {
            continue;
        }
        if ident.ends_with(".clone()") || code[end..].starts_with(".clone()") {
            continue;
        }
        out.push(FixSpan {
            byte_start: start,
            byte_end: end,
            replacement: format!("{ident}.clone()"),
        });
    }
}

fn collect_e0382_clone_fixes(val: &Value, target_file: &str, code: &str, out: &mut Vec<FixSpan>) {
    if let Some(children) = val.get("children").and_then(|c| c.as_array()) {
        for child in children {
            if let Some(spans) = child.get("spans").and_then(|s| s.as_array()) {
                scan_e0382_spans(spans, target_file, code, out);
            }
            collect_e0382_clone_fixes(child, target_file, code, out);
        }
    }
    if let Some(spans) = val.get("spans").and_then(|s| s.as_array()) {
        scan_e0382_spans(spans, target_file, code, out);
    }
}

fn dedup_and_filter_fixes(current_code: &str, mut fixes: Vec<FixSpan>) -> Vec<FixSpan> {
    fixes.sort_by(|a, b| {
        a.byte_start
            .cmp(&b.byte_start)
            .then_with(|| a.byte_end.cmp(&b.byte_end))
    });

    let mut out: Vec<FixSpan> = Vec::new();
    let mut last_end = 0usize;
    let mut last_empty_at: Option<usize> = None;

    for f in fixes {
        if f.byte_start > f.byte_end
            || f.byte_end > current_code.len()
            || !current_code.is_char_boundary(f.byte_start)
            || !current_code.is_char_boundary(f.byte_end)
        {
            continue;
        }
        if f.byte_start == f.byte_end {
            if last_empty_at == Some(f.byte_start) || f.byte_start < last_end {
                continue;
            }
            last_empty_at = Some(f.byte_start);
            last_end = f.byte_end;
            out.push(f);
        } else if f.byte_start >= last_end {
            last_end = f.byte_end;
            out.push(f);
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::apply_fixes;

    #[test]
    fn rule1_missing_std_imports_dedup_and_skip_existing() {
        let code = "#![allow(unused)]\nuse boiler_prelude::*;\nuse std::rc::Rc;\nfn main() {\nlet _f: File;\nlet _h: BinaryHeap<i32>;\nlet _f2: File;\nlet _r: Rc<i32>;\nthread::yield_now();\n}\n";
        let f_pos = code.find("File;").unwrap();
        let h_pos = code.find("BinaryHeap").unwrap();
        let f2_pos = code.rfind("File;").unwrap();
        let r_pos = code.rfind("Rc<").unwrap();
        let t_pos = code.find("thread").unwrap();

        let stderr = format!(
            "{}\n{}\n{}\n{}\n{}\n",
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0412"},
                "message": "cannot find type `File` in this scope",
                "spans": [{"file_name": "main.rs", "byte_start": f_pos, "byte_end": f_pos + 4, "is_primary": true}]
            }),
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0412"},
                "message": "cannot find type `BinaryHeap` in this scope",
                "spans": [{"file_name": "main.rs", "byte_start": h_pos, "byte_end": h_pos + 10, "is_primary": true}]
            }),
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0425"},
                "message": "cannot find type `File` in this scope",
                "spans": [{"file_name": "main.rs", "byte_start": f2_pos, "byte_end": f2_pos + 4, "is_primary": true}]
            }),
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0412"},
                "message": "cannot find type `Rc` in this scope",
                "spans": [{"file_name": "main.rs", "byte_start": r_pos, "byte_end": r_pos + 2, "is_primary": true}]
            }),
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0433"},
                "message": "failed to resolve: use of undeclared crate or module `thread`",
                "spans": [{"file_name": "main.rs", "byte_start": t_pos, "byte_end": t_pos + 6, "is_primary": true}]
            }),
        );

        let fixes = collect_heuristic_fixes(&stderr, code, "main.rs", 4);
        assert_eq!(fixes.len(), 1);
        assert_eq!(
            fixes[0].replacement,
            "use std::fs::File;\nuse std::collections::BinaryHeap;\nuse std::thread;\n"
        );
        let healed = apply_fixes(code, fixes).unwrap();
        assert!(healed.contains("fn main() {\nuse std::fs::File;\nuse std::collections::BinaryHeap;\nuse std::thread;\nlet _f: File;"));
    }

    #[test]
    fn rule2_box_dyn_error_question_mark() {
        let code = "fn f() -> anyhow::Result<()> {\n    do_thing()?;\n    other_thing()?;\n    Ok(())\n}\n";
        let q1 = code.find("?").unwrap();
        let expr_start = code.find("other_thing()?").unwrap();
        let expr_end = expr_start + "other_thing()?".len();

        let stderr = format!(
            "{}\n{}\n",
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0277"},
                "message": "`?` couldn't convert the error to `anyhow::Error`: `From<Box<dyn std::error::Error>>` is not implemented",
                "spans": [{"file_name": "src/main.rs", "byte_start": q1, "byte_end": q1 + 1, "is_primary": true}]
            }),
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0277"},
                "message": "the trait bound `anyhow::Error: From<Box<dyn Error>>` is not satisfied",
                "spans": [{"file_name": "src/./main.rs", "byte_start": expr_start, "byte_end": expr_end, "is_primary": true}]
            }),
        );

        let fixes = collect_heuristic_fixes(&stderr, code, "src/main.rs", 0);
        assert_eq!(fixes.len(), 2);
        let healed = apply_fixes(code, fixes).unwrap();
        assert!(healed.contains("do_thing().map_err(|e| anyhow!(\"{e}\"))?;"));
        assert!(healed.contains("other_thing().map_err(|e| anyhow!(\"{e}\"))?;"));
    }

    /// Diagnostic shapes captured from rustc 1.96 for `String`/`&str` used as the snippet error.
    #[test]
    fn rule6_string_into_prelude_error() {
        let code = "fn main() -> Result<()> {\nif a { return Err(format!(\"bad {l}\").into()); }\nif b { return Err(\"b(a)d\".into()); }\nif e { return Err(v[0].trim().into()); }\nlet n = parse(l)?;\nif c { return Err(\"lit\"); }\nif d { return Err(format!(\"x {l}\")); }\nOk(())\n}\n";
        let fmt = code.find("format!(\"bad").unwrap();
        let fmt_end = code.find(".into()").unwrap();
        // rustc points at the `into` method name for `&str` and plain `String` receivers
        let lit = code.find("b(a)d\".into").unwrap() + 7;
        let vin = code.find("trim().into").unwrap() + 7;
        let q = code.find(")?;").unwrap() + 1;
        let lit2 = code.find("\"lit\"").unwrap();
        let fmt2 = code.find("format!(\"x").unwrap();
        let fmt2_end = fmt2 + "format!(\"x {l}\")".len();
        let into_diag = |start: usize, end: usize, ty: &str| {
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0277"},
                "message": format!("the trait bound `{ty}: Into<boiler_prelude::Error>` is not satisfied"),
                "spans": [{"file_name": "main.rs", "byte_start": start, "byte_end": end, "is_primary": true,
                           "label": format!("the trait `StdError` is not implemented for `{ty}`")}],
                "children": [{"level": "note", "message": format!("required for `boiler_prelude::Error` to implement `From<{ty}>`"), "spans": []}]
            })
        };
        let stderr = [
            into_diag(fmt, fmt_end, "std::string::String"),
            into_diag(lit, lit + 4, "&str"),
            into_diag(vin, vin + 4, "&str"),
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0277"},
                "message": "`?` couldn't convert the error: `std::string::String: StdError` is not satisfied",
                "spans": [{"file_name": "main.rs", "byte_start": q, "byte_end": q + 1, "is_primary": true}],
                "children": [{"level": "note", "message": "required for `boiler_prelude::Error` to implement `From<std::string::String>`", "spans": []}]
            }),
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0308"},
                "message": "mismatched types",
                "spans": [{"file_name": "main.rs", "byte_start": lit2, "byte_end": lit2 + 5, "is_primary": true,
                           "label": "expected `Error`, found `&str`"}]
            }),
            // `format!` in `Err(..)`: the primary span sits in the macro definition; map it back.
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0308"},
                "message": "mismatched types",
                "spans": [{"file_name": "/rustc/library/alloc/src/macros.rs", "byte_start": 10, "byte_end": 20, "is_primary": true,
                           "label": "expected `Error`, found `String`",
                           "expansion": {"macro_decl_name": "format!", "span": {"file_name": "main.rs", "byte_start": fmt2, "byte_end": fmt2_end}}}]
            }),
        ]
        .iter()
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join("\n");

        let fixes = collect_heuristic_fixes(&stderr, code, "main.rs", 1);
        let healed = apply_fixes(code, fixes).unwrap();
        assert!(
            healed.contains("return Err(anyhow!(\"{}\", format!(\"bad {l}\")));"),
            "{healed}"
        );
        assert!(
            healed.contains("return Err(anyhow!(\"{}\", \"b(a)d\"));"),
            "{healed}"
        );
        assert!(
            healed.contains("return Err(anyhow!(\"{}\", v[0].trim()));"),
            "{healed}"
        );
        assert!(
            healed.contains("let n = parse(l).map_err(|e| anyhow!(\"{e}\"))?;"),
            "{healed}"
        );
        assert!(
            healed.contains("return Err(anyhow!(\"{}\", \"lit\"));"),
            "{healed}"
        );
        assert!(
            healed.contains("return Err(anyhow!(\"{}\", format!(\"x {l}\")));"),
            "{healed}"
        );
    }

    /// Diagnostic shapes captured from rustc 1.96 for a fallible helper called without `?`.
    #[test]
    fn rule7_missing_try_on_fallible_helper() {
        let code = "fn main() -> Result<()> {\nlet mut tsx = glob_files(\"src/**/*.tsx\"); tsx.sort();\nfor p in &tsx { let s = read(p.to_str().unwrap()); n += s.lines().count(); }\nlet t = read(\"c\");\nif re.is_match(&t) {}\nlet h = html_select(&read(\"d.html\"), \"a\");\nlet u = read(\"b\");\nprintln!(\"{}\", u);\nprintln!(\"{u}\");\nlet w = json_file(\"x.json\");\nlet z = w[\"k\"].as_str();\nfor g in glob_files(\"y/*\") { println!(\"{}\", g.display()); }\nOk(())\n}\n";
        let at = |needle: &str, off: usize| code.find(needle).unwrap() + off;
        let diag = |code_id: &str, msg: &str, start: usize, len: usize, label: &str, note: &str| {
            serde_json::json!({
                "level": "error", "code": {"code": code_id}, "message": msg,
                "spans": [{"file_name": "main.rs", "byte_start": start, "byte_end": start + len, "is_primary": true, "label": label}],
                "children": [{"level": "note", "message": note, "spans": []}]
            })
            .to_string()
        };
        let res = "std::result::Result<std::string::String, boiler_prelude::Error>";
        let stderr = [
            diag("E0599", "no method named `sort` found for enum `std::result::Result<T, E>` in the current scope", at("sort", 0), 4, "", "the method `sort` exists on the type `Vec<PathBuf>`"),
            diag("E0599", "no method named `to_str` found for reference `&Vec<PathBuf>` in the current scope", at("to_str", 0), 6, "method not found in `&Vec<PathBuf>`", ""),
            diag("E0599", &format!("the method `lines` exists for enum `{res}`, but its trait bounds were not satisfied"), at("lines", 0), 5, "", ""),
            diag("E0308", "mismatched types", at("&t)", 0), 2, "expected `&str`, found `&Result<String, Error>`", &format!("expected reference `&str`\n   found reference `&{res}`")),
            diag("E0308", "mismatched types", at("&read(", 0), "&read(\"d.html\")".len(), "expected `&str`, found `&Result<String, Error>`", ""),
            diag("E0277", &format!("`{res}` doesn't implement `std::fmt::Display`"), at("\", u)", 3), 1, "", ""),
            diag("E0277", &format!("`{res}` doesn't implement `std::fmt::Display`"), at("{u}", 0), 3, "", ""),
            diag("E0608", "cannot index into a value of type `std::result::Result<boiler_prelude::Value, boiler_prelude::Error>`", at("[\"k\"]", 0), 5, "", ""),
            diag("E0599", "no method named `display` found for struct `Vec<PathBuf>` in the current scope", at("display", 0), 7, "method not found in `Vec<PathBuf>`", ""),
        ]
        .join("\n");
        let healed =
            apply_fixes(code, collect_missing_try_fixes(&stderr, code, "main.rs", 1)).unwrap();
        for want in [
            "let mut tsx = glob_files(\"src/**/*.tsx\")?; tsx.sort();",
            "let s = read(p.to_str().unwrap())?;",
            "let t = read(\"c\")?;",
            "html_select(&read(\"d.html\")?, \"a\")",
            "let u = read(\"b\")?;",
            "let w = json_file(\"x.json\")?;",
            "for g in glob_files(\"y/*\")? {",
        ] {
            assert!(healed.contains(want), "missing {want:?} in:\n{healed}");
        }
        assert!(!healed.contains("??"), "{healed}");
    }

    #[test]
    fn rule7_leaves_deliberate_result_handling_alone() {
        let code = "fn main() -> Result<()> {\nif let Ok(x) = read(p) { println!(\"{x}\"); }\nlet r = read(p).ok();\nprintln!(\"{}\", r);\nlet m = match read(p) { Ok(s) => s, Err(_) => String::new() };\nlet y = custom(p);\nprintln!(\"{}\", y);\nlet q = read(p)?;\nprintln!(\"{}\", q);\nOk(())\n}\n";
        let display = |needle: &str, ty: &str| {
            let start = code.find(needle).unwrap() + 3;
            serde_json::json!({
                "level": "error", "code": {"code": "E0277"},
                "message": format!("`{ty}` doesn't implement `std::fmt::Display`"),
                "spans": [{"file_name": "main.rs", "byte_start": start, "byte_end": start + 1, "is_primary": true}]
            })
            .to_string()
        };
        let res = "std::result::Result<std::string::String, boiler_prelude::Error>";
        let stderr = [
            display("\", r)", "std::option::Option<std::string::String>"),
            display("\", y)", res),
            display("\", q)", res),
        ]
        .join("\n");
        assert!(collect_missing_try_fixes(&stderr, code, "main.rs", 1).is_empty());
    }

    #[test]
    fn fallible_helpers_come_from_doc_signatures() {
        let helpers = fallible_helpers();
        let ok = |n: &str| {
            helpers
                .iter()
                .find(|(h, _)| *h == n)
                .map(|(_, t)| t.as_str())
        };
        assert_eq!(ok("glob_files"), Some("Vec<PathBuf>"));
        assert_eq!(ok("json_file"), Some("Value"));
        assert_eq!(ok("http_get"), Some("String"));
        assert_eq!(ok("walk_files"), None);
    }

    #[test]
    fn ignores_warnings_other_files_and_overlaps() {
        let code = "fn main() {\n    let s = String::new();\n    take_str(s);\n}\n";
        let s_pos = code.find("take_str(s)").unwrap() + "take_str(".len();
        let stderr = format!(
            "{}\n{}\n{}\n{}\n",
            serde_json::json!({
                "level": "warning",
                "code": {"code": "E0412"},
                "message": "cannot find type `File` in this scope",
                "spans": [{"file_name": "main.rs", "byte_start": 0, "byte_end": 2, "is_primary": true}]
            }),
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0412"},
                "message": "cannot find type `File` in this scope",
                "spans": [{"file_name": "other.rs", "byte_start": 0, "byte_end": 2, "is_primary": true}]
            }),
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0308"},
                "message": "expected `&str`, found `String`",
                "spans": [{"file_name": "main.rs", "byte_start": s_pos, "byte_end": s_pos + 1, "is_primary": true}]
            }),
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0308"},
                "message": "expected `String`, found `&str`",
                "spans": [{"file_name": "main.rs", "byte_start": s_pos, "byte_end": s_pos + 1, "is_primary": true}]
            }),
        );
        let fixes = collect_heuristic_fixes(&stderr, code, "main.rs", 1);
        assert_eq!(fixes.len(), 1);
        assert_eq!(fixes[0].replacement, "&(s)");
    }

    #[test]
    fn rule3_str_vs_string_conversions() {
        let code = "fn take_str(_s: &str) {}\nfn take_string(_s: String) {}\nfn main() {\n    let s = String::new();\n    take_str(s);\n    take_string(\"hello\");\n}\n";
        let s_start = code.find("take_str(s)").unwrap() + "take_str(".len();
        let lit_start = code.find("\"hello\"").unwrap();
        let lit_end = lit_start + "\"hello\"".len();

        let stderr = format!(
            "{}\n{}\n",
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0308"},
                "message": "mismatched types: expected `&str`, found `String`",
                "spans": [{"file_name": "main.rs", "byte_start": s_start, "byte_end": s_start + 1, "is_primary": true}]
            }),
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0308"},
                "message": "mismatched types",
                "spans": [{
                    "file_name": "main.rs",
                    "byte_start": lit_start,
                    "byte_end": lit_end,
                    "is_primary": true,
                    "label": "expected `String`, found `&str`"
                }]
            }),
        );

        let fixes = collect_heuristic_fixes(&stderr, code, "main.rs", 0);
        assert_eq!(fixes.len(), 2);
        let healed = apply_fixes(code, fixes).unwrap();
        assert!(healed.contains("take_str(&(s));"));
        assert!(healed.contains("take_string((\"hello\").to_string());"));
    }

    #[test]
    fn rule4_missing_mut_unique_binding_in_user_body() {
        let code = "fn header_ignored() {\n    let items = vec![1];\n}\nfn user() {\n    let items = vec![1, 2];\n    items.push(3);\n    let dup = 1;\n    let dup = 2;\n}\n";
        let push_pos = code.find("items.push").unwrap();
        let dup_pos = code.rfind("dup").unwrap();

        let stderr = format!(
            "{}\n{}\n",
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0596"},
                "message": "cannot borrow `items` as mutable, as it is not declared as mutable",
                "spans": [{"file_name": "main.rs", "byte_start": push_pos, "byte_end": push_pos + 5, "is_primary": true}]
            }),
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0596"},
                "message": "cannot borrow `*dup.inner` as mutable, as it is not declared as mutable",
                "spans": [{"file_name": "main.rs", "byte_start": dup_pos, "byte_end": dup_pos + 3, "is_primary": true}]
            }),
        );

        let fixes = collect_heuristic_fixes(&stderr, code, "main.rs", 3);
        assert_eq!(fixes.len(), 1);
        let healed = apply_fixes(code, fixes).unwrap();
        assert!(healed.contains("fn header_ignored() {\n    let items = vec![1];\n}"));
        assert!(healed.contains("fn user() {\n    let mut items = vec![1, 2];"));
    }

    #[test]
    fn rule5_moved_value_clone_from_children_and_spans() {
        let code = "fn take(_s: String) {}\nfn main() {\n    let s = String::from(\"hi\");\n    take(s);\n    let _x = s;\n    let t = String::from(\"yo\");\n    take(t.clone());\n    let _y = t;\n}\n";
        let s_move = code.find("take(s)").unwrap() + "take(".len();
        let s_use = code.find("let _x = s").unwrap() + "let _x = ".len();
        let t_move = code.find("take(t.clone())").unwrap() + "take(".len();
        let t_use = code.find("let _y = t").unwrap() + "let _y = ".len();

        let stderr = format!(
            "{}\n{}\n",
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0382"},
                "message": "use of moved value: `s`",
                "spans": [
                    {"file_name": "main.rs", "byte_start": s_use, "byte_end": s_use + 1, "is_primary": true, "label": "value used here after move"}
                ],
                "children": [
                    {
                        "level": "note",
                        "message": "moved here",
                        "spans": [
                            {"file_name": "main.rs", "byte_start": s_move, "byte_end": s_move + 1, "is_primary": false, "label": "value moved here"}
                        ]
                    }
                ]
            }),
            serde_json::json!({
                "level": "error",
                "code": {"code": "E0382"},
                "message": "use of moved value: `t`",
                "spans": [
                    {"file_name": "main.rs", "byte_start": t_move, "byte_end": t_move + 1, "is_primary": false, "label": "moved due to this"},
                    {"file_name": "main.rs", "byte_start": t_use, "byte_end": t_use + 1, "is_primary": true, "label": "value used here after move"}
                ],
                "children": []
            }),
        );

        let fixes = collect_heuristic_fixes(&stderr, code, "main.rs", 0);
        assert_eq!(fixes.len(), 1);
        let healed = apply_fixes(code, fixes).unwrap();
        assert!(healed.contains("take(s.clone());"));
        assert!(healed.contains("take(t.clone());"));
    }
}
