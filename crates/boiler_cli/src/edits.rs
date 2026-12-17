//! Text edits with a match count: the `edits` and `edit_blocks` of MCP `boiler_run`, and
//! `boiler edit`.

use anyhow::{anyhow, bail, Context, Result as AnyResult};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::{IsTerminal, Read, Write};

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
        .and_then(|edits| apply_file_edits(&edits, dry_run).map_err(|e| e.text))
        .map_err(|e| match source.filter(|s| *s != "-") {
            None if !text.trim().is_empty() => anyhow!("{e}{}", keep_stdin(&text)),
            _ => anyhow!(e),
        })?;
    println!("{note}");
    Ok(())
}

/// Keep the blocks of a failed `boiler edit` that came from stdin, so that only the wrong line
/// must be corrected. Returns the text that names the file, or nothing when it cannot be written.
fn keep_stdin(text: &str) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let file = std::env::temp_dir().join(format!("boiler-edit-{}-{now}.txt", std::process::id()));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
    let saved = opts
        .open(&file)
        .and_then(|mut f| f.write_all(text.as_bytes()));
    if saved.is_err() {
        return String::new();
    }
    let shown = file.display().to_string();
    let shown = if shown.contains(' ') {
        format!("'{shown}'")
    } else {
        shown
    };
    format!("\nThe blocks are kept in a file. Correct them there, then run `boiler edit {shown}`.")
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
                "`{}` in `new` is not a group of the regex. Write `$$` for a plain `$`, and `${{1}}` before a letter or digit.",
                &c[0]
            ));
        }
    }
    Ok(())
}

/// The part of `line` from a bit before the byte `from`, at most 160 characters.
fn excerpt(line: &str, from: usize) -> String {
    let skip = line[..from].chars().count().saturating_sub(60);
    let mut out: String = line.chars().skip(skip).take(160).collect();
    if skip > 0 {
        out.insert_str(0, "...");
    }
    if line.chars().count() > skip + 160 {
        out.push_str("...");
    }
    out
}

/// Where a text that was not found probably belongs: the line of the file and the line of `old`
/// that differ. `{:?}` in the message makes tabs and Windows line ends visible.
fn similar_line(text: &str, old: &str) -> Option<String> {
    let have: Vec<&str> = text.split('\n').collect();
    let want: Vec<&str> = old.split('\n').collect();
    let total: usize = want.iter().map(|w| w.trim().len()).sum();
    // The place where most of the text is the same, apart from spaces around the lines.
    let same = |i: usize| -> usize {
        want.iter()
            .zip(&have[i..])
            .filter(|(w, h)| w.trim() == h.trim())
            .map(|(w, _)| w.trim().len())
            .sum()
    };
    let mut best = (0, 0);
    for i in 0..have.len() {
        let score = same(i);
        if score > best.0 {
            best = (score, i);
        }
    }
    let (i, k) = if best.0 * 4 >= total && best.0 > 0 {
        let k = (0..want.len()).find(|&k| {
            let Some(h) = have.get(best.1 + k) else {
                return true;
            };
            // `old` can start and end inside of a line.
            match (k == 0, k + 1 == want.len()) {
                (true, true) => !h.contains(want[k]),
                (true, false) => !h.ends_with(want[k]),
                (false, true) => !h.starts_with(want[k]),
                (false, false) => *h != want[k],
            }
        })?;
        (best.1 + k, k)
    } else {
        // No line is the same: the line that shares the most letter pairs with the longest one.
        let pairs = |s: &str| -> HashSet<(char, char)> {
            s.trim().chars().zip(s.trim().chars().skip(1)).collect()
        };
        let k = (0..want.len()).max_by_key(|&k| want[k].trim().len())?;
        let wanted = pairs(want[k]);
        let mut best = (0.0, 0);
        for (i, h) in have.iter().enumerate() {
            let found = pairs(h);
            // A very long line has every pair, so its length counts against it.
            let size = wanted.len().max(found.len() / 4).max(1);
            let score = wanted.intersection(&found).count() as f64 / size as f64;
            if score > best.0 {
                best = (score, i);
            }
        }
        (best.0 >= 0.6).then_some((best.1, k))?
    };
    let (h, w) = (have.get(i).copied().unwrap_or(""), want[k]);
    let from = |a: &str, b: &str| -> usize {
        a.chars()
            .zip(b.chars())
            .take_while(|(x, y)| x == y)
            .map(|(x, _)| x.len_utf8())
            .sum()
    };
    let at = from(h, w);
    Some(format!(
        " The most similar place is line {}: the file has {:?}, the edit has {:?}.",
        i + 1,
        excerpt(h, at),
        excerpt(w, at)
    ))
}

/// Apply edit number `n` to the texts in `files` (path, text, number of edits).
fn apply_edit<'a>(
    e: &'a Value,
    n: usize,
    files: &mut Vec<(&'a str, String, usize)>,
) -> Result<(), String> {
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
    let starts: Vec<usize> = match &re {
        Some(re) => re.find_iter(text).map(|m| m.start()).collect(),
        None => text.match_indices(old).map(|m| m.0).collect(),
    };
    let found = starts.len();
    if found as u64 != want {
        let start: String = old.chars().take(80).collect();
        let hint = if found > 0 {
            let mut lines: Vec<String> = starts
                .iter()
                .take(20)
                .map(|&at| (text[..at].matches('\n').count() + 1).to_string())
                .collect();
            lines.dedup();
            let more = if found > 20 { " and more" } else { "" };
            format!(" They start in lines {}{more}.", lines.join(", "))
        } else if re.is_none() {
            similar_line(text, old).unwrap_or_default()
        } else {
            String::new()
        };
        return Err(format!(
            "edit {n}: found {found} matches in {path}, expected exactly {want}, for {start:?}.{hint}"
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
    Ok(())
}

/// Why the edits were not written.
#[derive(Debug)]
pub struct EditError {
    pub text: String,
    /// The positions of the edits that do not apply, from 0. Empty for a failed write.
    pub failed: Vec<usize>,
}

/// Apply the edits: all of them, or none. Returns a line that names the files; an error names
/// every edit that does not apply.
pub fn apply_file_edits(edits: &[Value], dry_run: bool) -> Result<String, EditError> {
    let mut files: Vec<(&str, String, usize)> = Vec::new();
    let (positions, mut failed): (Vec<usize>, Vec<String>) = edits
        .iter()
        .enumerate()
        .filter_map(|(i, e)| Some((i, apply_edit(e, i + 1, &mut files).err()?)))
        .unzip();
    if !failed.is_empty() {
        let more = failed.len().saturating_sub(10);
        if more > 0 {
            failed.truncate(10);
            failed.push(format!("{more} more edits failed."));
        }
        return Err(EditError {
            text: format!("{}\nNo file was changed.", failed.join("\n")),
            failed: positions,
        });
    }
    let mut done = Vec::new();
    for (path, text, count) in &files {
        if !dry_run {
            std::fs::write(path, text).map_err(|e| EditError {
                text: format!(
                    "cannot write {path}: {e}. Written before: {}",
                    done.join(", ")
                ),
                failed: Vec::new(),
            })?;
        }
        done.push(format!("{path} ({count})"));
    }
    let verb = if dry_run { "would edit" } else { "edited" };
    Ok(format!("[{verb} {}]", done.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, edits: Value) -> Result<String, String> {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let file = std::env::temp_dir().join(format!("boiler_edits_{}_{n}", std::process::id()));
        std::fs::write(&file, text).unwrap();
        let mut edits = edits.as_array().unwrap().clone();
        for e in &mut edits {
            e["path"] = json!(file.to_str().unwrap());
        }
        let res = apply_file_edits(&edits, false).map_err(|e| e.text);
        let after = std::fs::read_to_string(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        if res.is_err() {
            assert_eq!(after, text, "a failed batch must not write");
        }
        res
    }

    #[test]
    fn test_all_failed_edits_are_reported() {
        let err = run(
            "a\nb b\nb\nc\n",
            json!([
                {"old": "b", "new": "x"},
                {"old": "a", "new": "z"},
                {"old": "(", "new": "", "regex": true},
                {"old": "zzz", "new": ""},
            ]),
        )
        .unwrap_err();
        assert!(err.contains("edit 1: found 3 matches"), "{err}");
        assert!(err.contains("start in lines 2, 3"), "{err}");
        assert!(!err.contains("edit 2"), "{err}");
        assert!(err.contains("edit 3: invalid regex"), "{err}");
        assert!(err.contains("edit 4: found 0 matches"), "{err}");
        assert_eq!(err.matches("No file was changed").count(), 1, "{err}");
    }

    #[test]
    fn test_a_miss_shows_the_most_similar_line() {
        let text = "fn one() {\n    let total = a + b;\n}\nfn two() {\n\treturn total_sum;\n}\n";
        let miss = |old: &str| run(text, json!([{"old": old, "new": ""}])).unwrap_err();
        // One line, not quite the same.
        let err = miss("let total = a - b;");
        assert!(
            err.contains("line 2") && err.contains("let total = a + b;"),
            "{err}"
        );
        // Several lines: the first one that differs, here only in its indentation.
        let err = miss("fn two() {\n    return total_sum;\n}");
        assert!(
            err.contains("line 5") && err.contains("\\treturn total_sum;"),
            "{err}"
        );
        // Nothing similar: no guess.
        let err = miss("SELECT 1 FROM x");
        assert!(!err.contains("similar"), "{err}");
        // Windows line ends are visible.
        let err = run("a1\r\nb1\r\n", json!([{"old": "a1\nb1", "new": ""}])).unwrap_err();
        assert!(err.contains("a1\\r"), "{err}");
    }
}
