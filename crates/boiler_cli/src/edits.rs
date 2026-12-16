//! Text edits with a match count: the `edits` and `edit_blocks` of MCP `boiler_run`, and
//! `boiler edit`.

use anyhow::{anyhow, bail, Context, Result as AnyResult};
use serde_json::{json, Value};
use std::io::{IsTerminal, Read};

const FORMAT: &str = "path/to/file
<<<<<<< SEARCH
old text
=======
new text
>>>>>>> REPLACE";

/// The length of a line of only `c`, at least 7 long.
fn marker(line: &str, c: char) -> Option<usize> {
    let line = line.trim_end();
    (line.len() >= 7 && line.chars().all(|x| x == c)).then_some(line.len())
}

/// `<<<<<<< SEARCH [options]`: the marker length and the options.
fn open_marker(line: &str) -> Option<(usize, &str)> {
    let rest = line.trim_start_matches('<');
    let len = line.len() - rest.len();
    let opts = rest.trim().strip_prefix("SEARCH")?;
    (len >= 7).then_some((len, opts))
}

/// Read search and replace blocks (`FORMAT`) into the shape of `edits`. A block without a path
/// line belongs to the file of the block before it. Longer markers, the same length for all
/// three, allow text that has a marker line itself.
pub fn parse_blocks(text: &str) -> Result<Vec<Value>, String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut edits = Vec::new();
    let mut path: Option<(usize, &str)> = None;
    let mut used = true;
    let mut i = 0;
    while i < lines.len() {
        let at = i + 1;
        let line = lines[i].trim();
        let Some((len, opts)) = open_marker(lines[i]) else {
            i += 1;
            // Models like to wrap the blocks in a Markdown fence.
            if line.is_empty() || line.starts_with("```") {
                continue;
            }
            if marker(line, '=').is_some() || line.starts_with(">>>>>>>") {
                return Err(format!(
                    "line {at}: `{line}` stands outside of a block. No file was changed."
                ));
            }
            if !used {
                break;
            }
            path = Some((at, line));
            used = false;
            continue;
        };
        let Some((_, file)) = path else {
            return Err(format!(
                "line {at}: no file path before this block. No file was changed."
            ));
        };
        used = true;
        let (mut regex, mut count) = (false, 1u64);
        for opt in opts.split_whitespace() {
            match opt.strip_prefix("count=").map(str::parse) {
                Some(Ok(n)) => count = n,
                None if opt == "regex" => regex = true,
                _ => {
                    return Err(format!(
                        "line {at}: unknown option `{opt}`; expected `regex` or `count=<n>`. No file was changed."
                    ))
                }
            }
        }
        let (mid, end) = ("=".repeat(len), format!("{} REPLACE", ">".repeat(len)));
        let find =
            |from: usize, want: &str| (from..lines.len()).find(|&k| lines[k].trim_end() == want);
        let close = find(i + 1, &end);
        let split = find(i + 1, &mid).filter(|s| close.is_some_and(|c| *s < c));
        let (Some(split), Some(close)) = (split, close) else {
            return Err(format!(
                "line {at}: this block has no `{mid}` line followed by a `{end}` line. No file was changed."
            ));
        };
        if let Some(second) = find(split + 1, &mid).filter(|s| *s < close) {
            return Err(format!(
                "line {}: a second `{mid}` in one block. If the text has such a line, use longer markers for this block (the same length for all three). No file was changed.",
                second + 1
            ));
        }
        edits.push(json!({
            "path": file,
            "old": lines[i + 1..split].join("\n"),
            "new": lines[split + 1..close].join("\n"),
            "regex": regex,
            "count": count,
            // Nothing between the markers: take the lines out, with their line breaks.
            "delete_lines": split + 1 == close,
        }));
        i = close + 1;
    }
    match path {
        Some((at, file)) if !used => Err(format!(
            "line {at}: `{file}` has no block after it. No file was changed. Expected:\n{FORMAT}"
        )),
        _ if edits.is_empty() => Err(format!("no edit blocks found. Expected:\n{FORMAT}")),
        _ => Ok(edits),
    }
}

/// For a block with an empty replacement: the pattern that also takes the line breaks, when every
/// match is made of whole lines.
fn whole_lines(edit: &Value, old: &str, text: &str, found: usize) -> Option<regex::Regex> {
    if edit.get("delete_lines") != Some(&Value::Bool(true)) {
        return None;
    }
    let re = regex::Regex::new(&format!(r"(?m)^{}(?:\r?\n|\z)", regex::escape(old))).ok()?;
    (re.find_iter(text).count() == found).then_some(re)
}

/// `boiler edit [file | -] [--dry-run]`.
pub fn cmd_edit(args: &[String]) -> AnyResult<()> {
    let mut dry_run = false;
    let mut source: Option<&str> = None;
    for a in args {
        match a.as_str() {
            "--dry-run" => dry_run = true,
            other if other.starts_with("--") => bail!("Unknown flag for `boiler edit`: {other}"),
            other if source.is_none() => source = Some(other),
            other => bail!("Unexpected argument for `boiler edit`: {other}"),
        }
    }
    let text = match source.filter(|s| *s != "-") {
        Some(file) => {
            std::fs::read_to_string(file).with_context(|| format!("failed to read {file}"))?
        }
        None => {
            let mut stdin = std::io::stdin();
            if stdin.is_terminal() {
                bail!("Usage: boiler edit [blocks.txt | -] [--dry-run], with blocks such as:\n{FORMAT}");
            }
            let mut buf = String::new();
            stdin
                .read_to_string(&mut buf)
                .context("failed to read the edit blocks from stdin")?;
            buf
        }
    };
    let note = parse_blocks(&text)
        .and_then(|edits| apply_file_edits(&edits, dry_run))
        .map_err(|e| anyhow!(e))?;
    println!("{note}");
    Ok(())
}

/// The regex crate replaces an unknown group such as `$this` or `$1px` with nothing, which would
/// silently delete code. Reject it.
fn check_group_refs(re: &regex::Regex, new: &str) -> Result<(), String> {
    let refs = regex::Regex::new(r"\$(?:\$|\{([^}]*)\}|([0-9A-Za-z_]+))").unwrap();
    for c in refs.captures_iter(new) {
        let Some(name) = c.get(1).or(c.get(2)).map(|m| m.as_str()) else {
            continue;
        };
        let known = match name.parse::<usize>() {
            Ok(i) => i < re.captures_len(),
            Err(_) => re.capture_names().flatten().any(|g| g == name),
        };
        if !known {
            return Err(format!(
                "`{}` in `new` is not a group of the regex. Write `$$` for a plain `$`, and `${{1}}` before a letter or digit. No file was changed.",
                &c[0]
            ));
        }
    }
    Ok(())
}

/// Apply the edits: all of them, or none. Returns a line that names the files.
pub fn apply_file_edits(edits: &[Value], dry_run: bool) -> Result<String, String> {
    let mut files: Vec<(&str, String, usize)> = Vec::new();
    for (i, e) in edits.iter().enumerate() {
        let n = i + 1;
        let field = |k: &str| {
            e.get(k)
                .and_then(|v| v.as_str())
                .ok_or_else(|| format!("edit {n}: missing string `{k}`"))
        };
        let (path, old, new) = (field("path")?, field("old")?, field("new")?);
        if old.is_empty() {
            return Err(format!("edit {n}: `old` is empty"));
        }
        let at = match files.iter().position(|f| f.0 == path) {
            Some(at) => at,
            None => {
                let text = std::fs::read_to_string(path)
                    .map_err(|err| format!("edit {n}: cannot read {path}: {err}"))?;
                files.push((path, text, 0));
                files.len() - 1
            }
        };
        let want = match e.get("count") {
            None | Some(Value::Null) => 1,
            Some(v) => v
                .as_u64()
                .filter(|c| *c > 0)
                .ok_or_else(|| format!("edit {n}: `count` must be a whole number above 0"))?,
        };
        let re = if e.get("regex").and_then(|v| v.as_bool()) == Some(true) {
            let re = regex::Regex::new(old).map_err(|e| format!("edit {n}: invalid regex: {e}"))?;
            check_group_refs(&re, new).map_err(|e| format!("edit {n}: {e}"))?;
            Some(re)
        } else {
            None
        };
        let text = &mut files[at].1;
        let found = match &re {
            Some(re) => re.find_iter(text).count(),
            None => text.matches(old).count(),
        };
        if found as u64 != want {
            let start: String = old.chars().take(80).collect();
            return Err(format!(
                "edit {n}: found {found} matches in {path}, expected exactly {want}, for {start:?}. No file was changed."
            ));
        }
        *text = match &re {
            Some(re) => re.replace_all(text, new).into_owned(),
            None => match whole_lines(e, old, text, found) {
                Some(lines) => lines.replace_all(text, "").into_owned(),
                None => text.replace(old, new),
            },
        };
        files[at].2 += 1;
    }
    let mut done = Vec::new();
    for (path, text, count) in &files {
        if !dry_run {
            std::fs::write(path, text).map_err(|e| {
                format!(
                    "cannot write {path}: {e}. Written before: {}",
                    done.join(", ")
                )
            })?;
        }
        done.push(format!("{path} ({count})"));
    }
    let verb = if dry_run { "would edit" } else { "edited" };
    Ok(format!("[{verb} {}]", done.join(", ")))
}
