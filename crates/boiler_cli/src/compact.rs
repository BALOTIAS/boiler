use crate::runner::{truncate_head_tail, truncation_log_path};
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static LOG_SEQ: AtomicU64 = AtomicU64::new(0);
const MAX_ARCHIVED_LOGS: usize = 20;

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct CompactOutcome {
    pub text: String,
    pub raw_bytes: usize,
    pub compact_bytes: usize,
    pub saved_log: Option<PathBuf>,
    pub changed: bool,
}

/// Strip ANSI escape sequences (CSI/OSC/ESC) and resolve `\r` spinner overwrites per line.
pub fn strip_ansi_and_cr(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut no_ansi = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0x1b {
            i += 1;
            if i >= bytes.len() {
                break;
            }
            match bytes[i] {
                b'[' => {
                    // CSI: parameter bytes 0x30..=0x3f, intermediate 0x20..=0x2f, final 0x40..=0x7e
                    i += 1;
                    while i < bytes.len() {
                        let b = bytes[i];
                        i += 1;
                        if (0x40..=0x7e).contains(&b) {
                            break;
                        }
                    }
                }
                b']' => {
                    // OSC: terminated by BEL (0x07) or ST (\x1b\\)
                    i += 1;
                    while i < bytes.len() {
                        if bytes[i] == 0x07 {
                            i += 1;
                            break;
                        }
                        if bytes[i] == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                            i += 2;
                            break;
                        }
                        i += 1;
                    }
                }
                0x20..=0x2f => {
                    i += 1;
                    while i < bytes.len() && !(0x40..=0x7e).contains(&bytes[i]) {
                        i += 1;
                    }
                    if i < bytes.len() {
                        i += 1;
                    }
                }
                _ => {
                    i += 1;
                }
            }
        } else {
            no_ansi.push(bytes[i]);
            i += 1;
        }
    }

    let cleaned = String::from_utf8_lossy(&no_ansi);
    if !cleaned.contains('\r') {
        return cleaned.into_owned();
    }

    let had_trailing_nl = cleaned.ends_with('\n');
    let mut out = String::with_capacity(cleaned.len());
    let lines: Vec<&str> = cleaned.split('\n').collect();
    let last_idx = lines.len().saturating_sub(1);
    for (idx, line) in lines.iter().enumerate() {
        if idx == last_idx && had_trailing_nl && line.is_empty() {
            continue;
        }
        let resolved = if !line.contains('\r') {
            *line
        } else {
            let trimmed_cr = line.trim_end_matches('\r');
            if let Some((_, tail)) = trimmed_cr.rsplit_once('\r') {
                tail
            } else {
                trimmed_cr
            }
        };
        out.push_str(resolved);
        if idx < last_idx || had_trailing_nl {
            out.push('\n');
        }
    }
    out
}

fn has_bare_cr(raw: &str) -> bool {
    let b = raw.as_bytes();
    for (idx, &ch) in b.iter().enumerate() {
        if ch == b'\r' && b.get(idx + 1).copied() != Some(b'\n') {
            return true;
        }
    }
    false
}

fn needs_generic_compaction(raw: &str, max_bytes: usize) -> bool {
    if max_bytes > 0 && raw.len() > max_bytes {
        return true;
    }
    if raw.contains('\x1b') || has_bare_cr(raw) {
        return true;
    }
    let mut prev_norm: Option<&str> = None;
    let mut same_run = 0usize;
    let mut blank_run = 0usize;
    for line in raw.lines() {
        let trimmed_cr = line.strip_suffix('\r').unwrap_or(line);
        if trimmed_cr.trim().is_empty() {
            blank_run += 1;
            if blank_run >= 3 {
                return true;
            }
            prev_norm = None;
            same_run = 0;
        } else {
            blank_run = 0;
            if prev_norm == Some(trimmed_cr) {
                same_run += 1;
                if same_run >= 3 {
                    return true;
                }
            } else {
                prev_norm = Some(trimmed_cr);
                same_run = 1;
            }
        }
    }
    false
}

fn collapse_repeats_and_blanks(text: &str) -> String {
    let had_trailing_nl = text.ends_with('\n');
    let mut out_lines: Vec<String> = Vec::new();
    let mut blank_run = 0usize;
    let mut prev_line: Option<String> = None;
    let mut repeat_count = 0usize;

    let flush_repeats = |out_lines: &mut Vec<String>, prev: &Option<String>, count: usize| {
        if count >= 3 {
            out_lines.push(format!("  [... repeated {} more times]", count - 1));
        } else if count == 2 {
            if let Some(p) = prev {
                out_lines.push(p.clone());
            }
        }
    };

    for raw_line in text.lines() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if line.trim().is_empty() {
            flush_repeats(&mut out_lines, &prev_line, repeat_count);
            prev_line = None;
            repeat_count = 0;
            blank_run += 1;
            if blank_run == 1 {
                out_lines.push(String::new());
            }
            continue;
        }
        blank_run = 0;
        if prev_line.as_deref() == Some(line) {
            repeat_count += 1;
        } else {
            flush_repeats(&mut out_lines, &prev_line, repeat_count);
            out_lines.push(line.to_string());
            prev_line = Some(line.to_string());
            repeat_count = 1;
        }
    }
    flush_repeats(&mut out_lines, &prev_line, repeat_count);

    let mut joined = out_lines.join("\n");
    if had_trailing_nl && !joined.is_empty() {
        joined.push('\n');
    }
    joined
}

pub(crate) fn save_overflow_log(cache_root: &Path, raw: &[u8]) -> Option<PathBuf> {
    let dir = cache_root.join("outputs");
    fs::create_dir_all(&dir).ok()?;
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let seq = LOG_SEQ.fetch_add(1, Ordering::Relaxed);
    let path = dir.join(format!("out_{now_ms}_{seq}.log"));
    fs::write(&path, raw).ok()?;

    // Prune oldest archived logs past MAX_ARCHIVED_LOGS
    if let Ok(entries) = fs::read_dir(&dir) {
        let mut logs: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("log"))
            .collect();
        if logs.len() > MAX_ARCHIVED_LOGS {
            logs.sort();
            let remove_count = logs.len() - MAX_ARCHIVED_LOGS;
            for old in logs.into_iter().take(remove_count) {
                let _ = fs::remove_file(old);
            }
        }
    }
    // The reader can be in another folder.
    Some(std::path::absolute(&path).unwrap_or(path))
}

fn finalize_outcome(
    raw: &str,
    mut compact: String,
    max_bytes: usize,
    cache_root: Option<&Path>,
    label: &str,
    record: bool,
    prior_log: Option<&str>,
) -> CompactOutcome {
    let raw_bytes = raw.len();
    let truncated = max_bytes > 0 && compact.len() > max_bytes;
    // `prior_log` holds the complete bytes of a capture the runner already cut; naming it
    // instead of saving `raw` keeps the named log the full output, not the cut capture.
    let saved_log = cache_root
        .filter(|_| truncated || raw_bytes.saturating_sub(compact.len()) >= 512)
        .and_then(|root| {
            prior_log
                .map(PathBuf::from)
                .or_else(|| save_overflow_log(root, raw.as_bytes()))
        });
    if truncated {
        compact = shorten_long_lines(compact, max_bytes);
        let trunc_bytes = truncate_head_tail(compact.as_bytes(), max_bytes, saved_log.as_deref());
        compact = String::from_utf8_lossy(&trunc_bytes).into_owned();
    }

    let saved_bytes = raw_bytes.saturating_sub(compact.len());
    if let Some(path) = &saved_log {
        let pct = if raw_bytes > 0 {
            (saved_bytes as f64 / raw_bytes as f64) * 100.0
        } else {
            0.0
        };
        if !compact.is_empty() && !compact.ends_with('\n') {
            compact.push('\n');
        }
        compact.push_str(&format!(
            "[compacted: {}B -> {}B (-{:.0}%), full log: {}]",
            raw_bytes,
            compact.len(),
            pct,
            path.display()
        ));
    }
    if let Some(root) = cache_root {
        if record {
            record_gain(root, label, raw_bytes, compact.len());
        }
    }

    let compact_bytes = compact.len();
    let changed = compact != raw;
    CompactOutcome {
        text: compact,
        raw_bytes,
        compact_bytes,
        saved_log,
        changed,
    }
}

/// Shorten the longest lines of a text that is over `max_bytes`, only as far as the limit needs,
/// so one minified file does not push out the other lines. Keeps the start and the end of a line,
/// and never makes a line shorter than `MIN_LINE`.
fn shorten_long_lines(text: String, max_bytes: usize) -> String {
    const MIN_LINE: usize = 1000;
    let mut sizes: Vec<usize> = text.split_inclusive('\n').map(str::len).collect();
    if sizes.len() < 2 {
        return text;
    }
    sizes.sort_unstable();
    // All shorter lines keep their size; the longer ones share what is left.
    let mut left = max_bytes;
    let mut cap = MIN_LINE;
    for (at, size) in sizes.iter().enumerate() {
        let share = left / (sizes.len() - at);
        if *size > share {
            cap = share.max(MIN_LINE);
            break;
        }
        left -= size;
    }
    let mut out = String::with_capacity(max_bytes);
    for line in text.split_inclusive('\n') {
        if line.len() <= cap {
            out.push_str(line);
            continue;
        }
        // 40 bytes are for the notice.
        let keep = cap - 40;
        let mut head = keep * 7 / 10;
        while !line.is_char_boundary(head) {
            head -= 1;
        }
        let mut tail = line.len() - (keep - keep * 7 / 10);
        while !line.is_char_boundary(tail) {
            tail += 1;
        }
        let dropped = line[head..tail].chars().count();
        out.push_str(&line[..head]);
        out.push_str(&format!("...[{dropped} chars cut]..."));
        out.push_str(&line[tail..]);
    }
    out
}

/// Compact generic command/script output while leaving clean short text byte-identical.
/// Records no gain event: the caller records one `run`/`plate` event with the sizes before and after.
pub fn compact_generic_output(
    raw: &str,
    max_bytes: usize,
    cache_root: Option<&Path>,
    label: &str,
) -> CompactOutcome {
    if !needs_generic_compaction(raw, max_bytes) {
        return CompactOutcome {
            text: raw.to_string(),
            raw_bytes: raw.len(),
            compact_bytes: raw.len(),
            saved_log: None,
            changed: false,
        };
    }
    let stripped = strip_ansi_and_cr(raw);
    let collapsed = collapse_repeats_and_blanks(&stripped);
    // Script output may be a capture the runner cut in this run and saved in full;
    // `truncation_log_path` checks the log against the text, so a quoted notice is not reused.
    let prior_log = truncation_log_path(raw);
    finalize_outcome(
        raw, collapsed, max_bytes, cache_root, label, false, prior_log,
    )
}

fn compact_cargo_output(text: &str, is_test: bool) -> String {
    let mut out = Vec::new();
    let mut build_noise = 0usize;
    let mut ok_tests = 0usize;
    let mut note_inserted = false;

    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with("Compiling ")
            || t.starts_with("Downloading ")
            || t.starts_with("Downloaded ")
            || t.starts_with("Updating ")
            || t.starts_with("Fresh ")
            || t.starts_with("Checking ")
            || t.starts_with("Blocking waiting for file lock")
        {
            build_noise += 1;
            continue;
        }
        if is_test && t.starts_with("test ") && (t.ends_with(" ... ok") || t.contains(" ... ok ("))
        {
            ok_tests += 1;
            continue;
        }
        if is_test
            && !note_inserted
            && ok_tests > 0
            && (t.starts_with("test result:") || t == "failures:")
        {
            out.push(format!("[cargo: {ok_tests} passed test lines omitted]"));
            ok_tests = 0;
            note_inserted = true;
        }
        out.push(line.to_string());
    }

    if build_noise > 0 || ok_tests > 0 {
        let mut notes = Vec::new();
        if build_noise > 0 {
            notes.push(format!("{build_noise} build progress lines"));
        }
        if ok_tests > 0 {
            notes.push(format!("{ok_tests} passed test lines"));
        }
        out.insert(0, format!("[cargo: {} omitted]", notes.join(", ")));
    }
    let mut joined = out.join("\n");
    if text.ends_with('\n') && !joined.is_empty() {
        joined.push('\n');
    }
    joined
}

fn compact_git_status(text: &str) -> String {
    let mut out = Vec::new();
    let mut skipped_hints = 0usize;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("(use \"git ")
            || t == "no changes added to commit (use \"git add\" and/or \"git commit -a\")"
        {
            skipped_hints += 1;
            continue;
        }
        out.push(line.to_string());
    }
    if out.len() > 40 {
        let omitted = out.len() - 40;
        out.truncate(40);
        out.push(format!("[... +{omitted} more lines]"));
    }
    let _ = skipped_hints;
    let mut joined = out.join("\n");
    if text.ends_with('\n') && !joined.is_empty() {
        joined.push('\n');
    }
    joined
}

/// Keep every file header, hunk header and changed line; trim unchanged context to one line on each
/// side of a change (interior runs of more than 3 lines get a `... (+N unchanged lines)` marker), drop
/// `index` lines and fold a file's rename, copy or mode lines into one summary line.
fn compact_git_diff(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut ctx: Vec<&str> = Vec::new();
    // Header lines of the current file that are folded into one line when the file header ends.
    let mut meta: Vec<String> = Vec::new();
    let mut in_hunk = false;
    // Whether the context run in `ctx` follows a change in the same hunk.
    let mut after_change = false;

    let flush_ctx = |out: &mut Vec<String>, ctx: &mut Vec<&str>, after: bool, before: bool| {
        let n = ctx.len();
        match (after, before) {
            (true, true) if n > 3 => {
                out.push(ctx[0].to_string());
                out.push(format!("  ... (+{} unchanged lines)", n - 2));
                out.push(ctx[n - 1].to_string());
            }
            (true, true) => out.extend(ctx.iter().map(|c| (*c).to_string())),
            (true, false) => out.extend(ctx.first().map(|c| (*c).to_string())),
            (false, true) => out.extend(ctx.last().map(|c| (*c).to_string())),
            (false, false) => {}
        }
        ctx.clear();
    };
    let flush_meta = |out: &mut Vec<String>, meta: &mut Vec<String>| {
        if !meta.is_empty() {
            out.push(meta.join(" "));
            meta.clear();
        }
    };

    for line in text.lines() {
        if in_hunk && line.starts_with(' ') {
            ctx.push(line);
            continue;
        }
        let is_change = in_hunk && (line.starts_with('+') || line.starts_with('-'));
        let is_no_newline = in_hunk && line.starts_with('\\');
        flush_ctx(&mut out, &mut ctx, after_change, is_change || is_no_newline);
        if is_change || is_no_newline {
            after_change = true;
            out.push(line.to_string());
            continue;
        }
        after_change = false;
        // `@@@` (combined diff of a merge) has two prefix columns: it is kept verbatim.
        if line.starts_with("@@ ") {
            flush_meta(&mut out, &mut meta);
            in_hunk = true;
            out.push(line.to_string());
            continue;
        }
        in_hunk = false;
        if line.starts_with("diff --git ") {
            flush_meta(&mut out, &mut meta);
            out.push(line.to_string());
        } else if line.starts_with("index ") {
            // Blob ids: dropped.
        } else if let Some(v) = line.strip_prefix("similarity index ") {
            meta.push(format!("similarity {v}"));
        } else if let Some(p) = line
            .strip_prefix("rename from ")
            .or_else(|| line.strip_prefix("copy from "))
        {
            let verb = if line.starts_with("rename") {
                "renamed"
            } else {
                "copied"
            };
            meta.push(format!("{verb} {p}"));
        } else if let Some(p) = line
            .strip_prefix("rename to ")
            .or_else(|| line.strip_prefix("copy to "))
        {
            meta.push(format!("-> {p}"));
        } else if let Some(m) = line.strip_prefix("old mode ") {
            meta.push(format!("mode {m}"));
        } else if let Some(m) = line.strip_prefix("new mode ") {
            meta.push(format!("-> {m}"));
        } else {
            flush_meta(&mut out, &mut meta);
            out.push(line.to_string());
        }
    }
    flush_ctx(&mut out, &mut ctx, after_change, false);
    flush_meta(&mut out, &mut meta);
    let mut joined = out.join("\n");
    if text.ends_with('\n') && !joined.is_empty() {
        joined.push('\n');
    }
    joined
}

fn compact_git_log(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    if !lines.first().is_some_and(|l| l.starts_with("commit ")) {
        return text.to_string();
    }
    let mut commits = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if let Some(rest) = line.strip_prefix("commit ") {
            let hash = rest.split_whitespace().next().unwrap_or("");
            let short: String = hash.chars().take(8).collect();
            let mut author = String::new();
            let mut date = String::new();
            let mut subject = String::new();
            i += 1;
            while i < lines.len() && !lines[i].starts_with("commit ") {
                let l = lines[i];
                if let Some(a) = l.strip_prefix("Author:") {
                    let a_trim = a.trim();
                    author = a_trim
                        .split('<')
                        .next()
                        .unwrap_or(a_trim)
                        .trim()
                        .to_string();
                } else if let Some(d) = l.strip_prefix("Date:") {
                    date = d.split_whitespace().take(4).collect::<Vec<_>>().join(" ");
                } else if subject.is_empty() && !l.trim().is_empty() && !l.starts_with("Merge:") {
                    subject = l.trim().to_string();
                }
                i += 1;
            }
            if !short.is_empty() {
                commits.push(format!("{short} {date} {author}: {subject}"));
            }
        } else {
            i += 1;
        }
    }
    if commits.is_empty() {
        return text.to_string();
    }
    let total = commits.len();
    if total > 50 {
        commits.truncate(50);
        commits.push(format!("[... +{} more commits]", total - 50));
    }
    let mut joined = commits.join("\n");
    if text.ends_with('\n') && !joined.is_empty() {
        joined.push('\n');
    }
    joined
}

fn normalize_failure_cause(line: &str) -> String {
    let re_num = regex::Regex::new(r"\b\d+\b").unwrap();
    let re_hex = regex::Regex::new(r"\b0x[0-9a-fA-F]+\b").unwrap();
    let s = re_hex.replace_all(line.trim(), "<HEX>");
    let s = re_num.replace_all(&s, "<N>");
    s.chars().take(120).collect()
}

fn is_dot_progress_line(t: &str) -> bool {
    t.len() >= 5 && t.chars().all(|c| matches!(c, '.' | 'S' | 'I' | 's'))
}

fn compact_test_runner(text: &str) -> String {
    let mut pass_count = 0usize;
    let is_pass_line = |l: &str| {
        let t = l.trim();
        t.contains(" PASSED")
            || t.starts_with("✓ ")
            || t.starts_with("✔ ")
            || t.starts_with("PASS ")
            || t.starts_with("--- PASS:")
            || t.starts_with("ok  \t")
            || t.starts_with("Passed!")
            || is_dot_progress_line(t)
    };
    for line in text.lines() {
        if is_pass_line(line) {
            pass_count += 1;
        }
    }

    // Group repeated failure/error causes (occur >= 3 times) and trim redundant stack frames.
    let is_error_cause = |t: &str| {
        t.contains("Exception:")
            || t.contains("Error:")
            || t.contains("AssertionError")
            || t.contains("Integrity constraint violation")
            || t.starts_with("FAILED ")
            || t.starts_with("FAIL:")
            || t.starts_with("⨯ ")
            || t.starts_with("E   ")
    };
    let is_stack_frame = |raw: &str, t: &str| {
        (raw.starts_with("    at ") || raw.starts_with("\tat "))
            || (t.starts_with('#') && t.chars().nth(1).is_some_and(|c| c.is_ascii_digit()))
    };
    let mut cause_counts: BTreeMap<String, usize> = BTreeMap::new();
    for line in text.lines() {
        let t = line.trim();
        if is_error_cause(t) {
            *cause_counts.entry(normalize_failure_cause(t)).or_insert(0) += 1;
        }
    }
    let repeated: Vec<(String, usize)> =
        cause_counts.into_iter().filter(|(_, n)| *n >= 3).collect();

    if pass_count <= 5 && repeated.is_empty() {
        return text.to_string();
    }
    let mut out = Vec::new();
    if !repeated.is_empty() {
        out.push("[grouped failures]".to_string());
        let mut sorted = repeated.clone();
        sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for (cause, n) in sorted.iter().take(10) {
            out.push(format!("  {n}x: {cause}"));
        }
    }
    let mut note_added = false;
    let mut seen_stack_blocks = 0usize;
    let mut in_stack = false;
    let mut skipped_frames = 0usize;
    for line in text.lines() {
        let t = line.trim();
        if pass_count > 5 && is_pass_line(line) {
            if !note_added {
                out.push(format!("[tests: {pass_count} passed lines omitted]"));
                note_added = true;
            }
            in_stack = false;
            continue;
        }
        if !repeated.is_empty() && is_stack_frame(line, t) {
            if !in_stack {
                in_stack = true;
                seen_stack_blocks += 1;
            }
            if seen_stack_blocks > 2 {
                skipped_frames += 1;
                continue;
            }
        } else if in_stack {
            if skipped_frames > 0 {
                out.push(format!(
                    "[... {skipped_frames} duplicate stack frames omitted]"
                ));
                skipped_frames = 0;
            }
            in_stack = false;
        }
        out.push(line.to_string());
    }
    if skipped_frames > 0 {
        out.push(format!(
            "[... {skipped_frames} duplicate stack frames omitted]"
        ));
    }
    let mut joined = out.join("\n");
    if text.ends_with('\n') && !joined.is_empty() {
        joined.push('\n');
    }
    joined
}

fn compact_diagnostics(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() <= 35 {
        return text.to_string();
    }
    let re_code = regex::Regex::new(
        r"\b(TS\d{3,5}|CS\d{4}|[A-Z]{1,4}\d{3,4})\b|\[([A-Za-z0-9][A-Za-z0-9_.-]{1,32}(?:/[A-Za-z0-9_.-]+)?)\]",
    )
    .unwrap();
    let re_file = regex::Regex::new(r"([A-Za-z0-9_./-]+\.[A-Za-z0-9]{1,6})(?::\d+|\(\d+)").unwrap();

    let mut by_code: BTreeMap<String, (usize, BTreeSet<String>)> = BTreeMap::new();
    let mut code_emitted: BTreeMap<String, usize> = BTreeMap::new();
    let mut code_suppressed: BTreeMap<String, usize> = BTreeMap::new();
    let mut body = Vec::new();
    let mut total_diags = 0usize;

    for line in &lines {
        let t = line.trim();
        let code_opt = re_code.captures(t).and_then(|c| {
            c.get(1)
                .or_else(|| c.get(2))
                .map(|m| m.as_str().to_string())
        });
        if let Some(code) = code_opt {
            // Skip plain summary lines like "Found 12 errors."
            if t.starts_with("Found ") || t.starts_with("ERROR ") {
                body.push((*line).to_string());
                continue;
            }
            total_diags += 1;
            let file = re_file
                .captures(t)
                .map(|c| c[1].to_string())
                .unwrap_or_default();
            let entry = by_code.entry(code.clone()).or_insert((0, BTreeSet::new()));
            entry.0 += 1;
            if !file.is_empty() {
                entry.1.insert(file);
            }
            let emitted = code_emitted.entry(code.clone()).or_insert(0);
            if *emitted < 5 {
                *emitted += 1;
                body.push((*line).to_string());
            } else {
                *code_suppressed.entry(code).or_insert(0) += 1;
            }
        } else {
            body.push((*line).to_string());
        }
    }

    if total_diags == 0 {
        return text.to_string();
    }
    let mut ranked: Vec<(String, usize, usize)> = by_code
        .into_iter()
        .map(|(c, (cnt, files))| (c, cnt, files.len()))
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let summary_parts: Vec<String> = ranked
        .iter()
        .take(8)
        .map(|(c, cnt, fcnt)| {
            if *fcnt > 0 {
                format!("{c} ({cnt} in {fcnt} files)")
            } else {
                format!("{c} ({cnt})")
            }
        })
        .collect();
    let mut out = vec![format!(
        "[diagnostics: {total_diags} total — {}]",
        summary_parts.join(", ")
    )];
    out.extend(body);
    for (c, sup) in code_suppressed {
        out.push(format!("[+{sup} more of {c}]"));
    }
    let mut joined = out.join("\n");
    if text.ends_with('\n') && !joined.is_empty() {
        joined.push('\n');
    }
    joined
}

fn compact_build_output(text: &str) -> String {
    let mut out = Vec::new();
    let mut skipped = 0usize;
    for line in text.lines() {
        let t = line.trim();
        let is_noise = t.starts_with("transforming (")
            || t.starts_with("rendering chunks (")
            || t.starts_with("computing gzip size")
            || t.contains("Refreshing state...")
            || (t.starts_with('#')
                && t.contains("sha256:")
                && (t.contains("MB /") || t.contains("kB /")))
            || (t.contains("Pulling fs layer")
                || t.contains("Waiting")
                || t.contains("Downloading")
                || t.contains("Extracting"));
        if is_noise {
            skipped += 1;
            continue;
        }
        out.push(line.to_string());
    }
    if skipped > 0 {
        out.insert(0, format!("[build: {skipped} progress lines omitted]"));
    }
    let mut joined = out.join("\n");
    if text.ends_with('\n') && !joined.is_empty() {
        joined.push('\n');
    }
    joined
}

fn compact_ls(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() <= 60 {
        return text.to_string();
    }
    let mut out: Vec<String> = lines[..40].iter().map(|s| (*s).to_string()).collect();
    out.push(format!("[... +{} more entries]", lines.len() - 50));
    out.extend(lines[lines.len() - 10..].iter().map(|s| (*s).to_string()));
    let mut joined = out.join("\n");
    if text.ends_with('\n') && !joined.is_empty() {
        joined.push('\n');
    }
    joined
}

/// Programs with a dedicated filter in `compact_command_output`.
const FILTERED_PROGRAMS: &[&str] = &[
    "cargo",
    "git",
    "pytest",
    "vitest",
    "jest",
    "npm",
    "pnpm",
    "ls",
    "tsc",
    "eslint",
    "biome",
    "ruff",
    "mypy",
    "pyright",
    "phpstan",
    "psalm",
    "larastan",
    "golangci-lint",
    "go",
    "php",
    "phpunit",
    "pest",
    "bun",
    "playwright",
    "rspec",
    "dotnet",
    "mvn",
    "gradle",
    "gradlew",
    "vite",
    "next",
    "docker",
    "terraform",
];

pub fn basename(prog: &str) -> &str {
    Path::new(prog)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(prog)
}

/// Look through launchers that only start another program (`uv run`, `uvx`, `python -m`, `poetry run`,
/// `pipenv run`, `npx`, `pnpm exec`, `yarn`, `bun x`, `bunx`, `composer exec`, `bundle exec`,
/// `npm run`, `pnpm run`, `bun run`, `env VAR=value`) to the program whose output this is, and
/// return the argv from that program on.
pub fn filter_argv(argv: &[String]) -> &[String] {
    let mut rest = argv;
    while let Some(first) = rest.first() {
        let next = rest.get(1).map(String::as_str);
        let b = basename(first);
        // Words naming the launcher, and its options that take a separate value.
        let (words, value_opts): (usize, &[&str]) = match b {
            "uv" if next == Some("run") => (
                2,
                &[
                    "--with",
                    "--with-editable",
                    "--with-requirements",
                    "--python",
                    "-p",
                    "--package",
                    "--extra",
                    "--group",
                    "--directory",
                    "--project",
                    "--env-file",
                    "--index",
                    "--index-url",
                    "--extra-index-url",
                ],
            ),
            "uvx" => (
                1,
                &[
                    "--with",
                    "--from",
                    "--python",
                    "-p",
                    "--index",
                    "--index-url",
                ],
            ),
            "poetry" | "pipenv" if next == Some("run") => (2, &[]),
            "composer" | "bundle" if next == Some("exec") => (2, &[]),
            "npx" => (1, &["--package", "-p"]),
            "bunx" => (1, &[]),
            "bun" if matches!(next, Some("x" | "run")) => (2, &[]),
            "npm" if next == Some("run") => (2, &[]),
            "pnpm" if matches!(next, Some("exec" | "run")) => (2, &[]),
            "yarn" if matches!(next, Some("run" | "exec")) => (2, &[]),
            "yarn" => (1, &[]),
            "env" => (1, &["-u", "--unset", "-C", "--chdir"]),
            _ if b.starts_with("python") && next == Some("-m") => (2, &[]),
            _ => break,
        };
        let mut i = words;
        while let Some(a) = rest.get(i) {
            if value_opts.contains(&a.as_str()) {
                i += 2;
            } else if a.starts_with('-') || (b == "env" && a.contains('=')) {
                i += 1;
            } else {
                break;
            }
        }
        if i >= rest.len() {
            return argv;
        }
        rest = &rest[i..];
    }
    match rest.first() {
        Some(p) if FILTERED_PROGRAMS.contains(&basename(p)) => rest,
        _ => argv,
    }
}

/// First argument naming a subcommand: skips flags, `cargo +toolchain` and git's global options
/// (`-C <dir>`, `-c k=v`, `--git-dir <dir>`, ...).
pub fn subcommand<'a>(base: &str, args: &'a [String]) -> &'a str {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if base == "git"
            && matches!(
                a.as_str(),
                "-C" | "-c" | "--git-dir" | "--work-tree" | "--namespace" | "--config-env"
            )
        {
            it.next();
        } else if !(a.starts_with('-') || (base == "cargo" && a.starts_with('+'))) {
            return a;
        }
    }
    ""
}

/// Apply pure-Rust command-aware compaction over stdout/stderr for `boiler exec` and hooks.
pub fn compact_command_output(
    prog: &str,
    args: &[String],
    raw: &str,
    _exit_code: i32,
    max_bytes: usize,
    cache_root: Option<&Path>,
) -> CompactOutcome {
    let argv: Vec<String> = std::iter::once(prog.to_string())
        .chain(args.iter().cloned())
        .collect();
    let inner = filter_argv(&argv);
    let (base, args) = (basename(&inner[0]), &inner[1..]);
    let sub = subcommand(base, args);
    let label = if sub.is_empty() || matches!(base, "sh" | "bash" | "zsh") {
        base.to_string()
    } else {
        format!("{base} {sub}")
    };

    let stripped = strip_ansi_and_cr(raw);
    let specialized = match base {
        "cargo" => match sub {
            "test" => compact_cargo_output(&stripped, true),
            "build" | "check" | "clippy" => compact_cargo_output(&stripped, false),
            _ => stripped,
        },
        "git" => match sub {
            "status" => compact_git_status(&stripped),
            "diff" => {
                // Word diffs have no +/- column, so their changed lines cannot be told from context.
                if args.iter().any(|a| {
                    a == "--stat"
                        || a == "--name-only"
                        || a.starts_with("--word-diff")
                        || a.starts_with("--color-words")
                }) {
                    stripped
                } else {
                    compact_git_diff(&stripped)
                }
            }
            "log" => {
                if args.iter().any(|a| {
                    a == "--oneline"
                        || a.starts_with("--format")
                        || a.starts_with("--pretty")
                        || a == "--stat"
                }) {
                    stripped
                } else {
                    compact_git_log(&stripped)
                }
            }
            _ => stripped,
        },
        "pytest" | "vitest" | "jest" | "npm" | "pnpm" | "phpunit" | "pest" | "playwright"
        | "rspec" | "mvn" | "gradle" | "gradlew" => compact_test_runner(&stripped),
        "go" if sub == "test" => compact_test_runner(&stripped),
        "bun" if sub == "test" => compact_test_runner(&stripped),
        "php" if sub == "artisan" || args.iter().any(|a| a.contains("artisan")) => {
            compact_test_runner(&stripped)
        }
        "tsc" | "eslint" | "biome" | "ruff" | "mypy" | "pyright" | "phpstan" | "psalm"
        | "larastan" | "golangci-lint" => compact_diagnostics(&stripped),
        "dotnet" => match sub {
            "test" => compact_test_runner(&stripped),
            "build" => compact_diagnostics(&stripped),
            _ => stripped,
        },
        "vite" | "next" | "docker" | "terraform" => compact_build_output(&stripped),
        "ls" => compact_ls(&stripped),
        _ => stripped,
    };
    let collapsed = collapse_repeats_and_blanks(&specialized);
    finalize_outcome(raw, collapsed, max_bytes, cache_root, &label, true, None)
}

/// Append a best-effort JSONL telemetry record for one `boiler exec` compaction.
pub fn record_gain(cache_root: &Path, label: &str, raw_bytes: usize, compact_bytes: usize) {
    record_gain_event(
        cache_root,
        "exec",
        label,
        0,
        Some((raw_bytes, compact_bytes)),
        0.0,
        false,
    );
}

thread_local! {
    /// See `set_gain_folder`.
    static GAIN_FOLDER: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Say in which folder the next events of this thread did their work. An MCP server writes all
/// events into the folder where it started, also for a script that works in a git worktree. Only
/// the workspace root of `target` is kept, and only when it is another one.
pub fn set_gain_folder(target: Option<&Path>) {
    let root = target
        .map(crate::worker::resolve_workspace_root)
        .filter(|root| *root != crate::worker::resolve_workspace_root(Path::new(".")))
        .map(|root| root.to_string_lossy().into_owned());
    GAIN_FOLDER.with(|f| *f.borrow_mut() = root);
}

/// The events that the other worktrees of this git repository recorded for `cache_root`'s folder.
fn gain_lines_from_worktrees(cache_root: &Path) -> Vec<String> {
    let here = cache_root.parent().filter(|p| !p.as_os_str().is_empty());
    let root = crate::worker::resolve_workspace_root(here.unwrap_or(Path::new(".")));
    let list = std::process::Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["worktree", "list", "--porcelain"])
        .stderr(std::process::Stdio::null())
        .output();
    let list = list.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let own = root.to_string_lossy();
    let mut found = Vec::new();
    for dir in list
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.strip_prefix("worktree "))
    {
        if crate::worker::resolve_workspace_root(Path::new(dir)) == root {
            continue;
        }
        let file = Path::new(dir).join(".boiler_cache/gain.jsonl");
        let text = fs::read_to_string(file).unwrap_or_default();
        found.extend(text.lines().filter_map(|line| {
            let event: Value = serde_json::from_str(line).ok()?;
            (event["folder"].as_str()? == own).then(|| line.to_string())
        }));
    }
    found
}

/// Append a telemetry event (`kind`: `exec` | `run` | `mem` | `plate`) to `<cache_root>/gain.jsonl`.
/// `output` is `(raw_bytes, compact_bytes)`: the output before compaction and the output returned,
/// so their difference is a real saving. `None` means the output went straight to the terminal and
/// was not measured: it is written as `null` and left out of the output totals. `input_bytes` is
/// what the call read from files: reported as local processing, never as saved. No-op when
/// `BOILER_NO_GAIN=1`.
pub fn record_gain_event(
    cache_root: &Path,
    kind: &str,
    label: &str,
    input_bytes: usize,
    output: Option<(usize, usize)>,
    duration_ms: f64,
    cache_hit: bool,
) {
    if std::env::var("BOILER_NO_GAIN").as_deref() == Ok("1") {
        return;
    }
    let _ = fs::create_dir_all(cache_root);
    let gain_path = cache_root.join("gain.jsonl");
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut rec = json!({
        "ts": ts,
        "kind": kind,
        "cmd": label,
        "input_bytes": input_bytes,
        "raw_bytes": output.map(|o| o.0),
        "compact_bytes": output.map(|o| o.1),
        "duration_ms": (duration_ms * 100.0).round() / 100.0,
        "cache_hit": cache_hit,
    });
    if let Some(folder) = GAIN_FOLDER.with(|f| f.borrow().clone()) {
        rec["folder"] = json!(folder);
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(gain_path) {
        // One write for the whole line, because other calls write here at the same time.
        let _ = f.write_all(format!("{rec}\n").as_bytes());
    }
}

/// Parse a relative duration spec such as `30m`, `24h`, `7d`, `60s`.
pub fn parse_since_duration_secs(spec: &str) -> Result<u64> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        anyhow::bail!("empty duration after --since (expected e.g. 24h, 7d, 30m)");
    }
    let (num_str, mult) = if let Some(n) = trimmed.strip_suffix('s') {
        (n, 1u64)
    } else if let Some(n) = trimmed.strip_suffix('m') {
        (n, 60u64)
    } else if let Some(n) = trimmed.strip_suffix('h') {
        (n, 3600u64)
    } else if let Some(n) = trimmed.strip_suffix('d') {
        (n, 86400u64)
    } else {
        (trimmed, 1u64)
    };
    let val: u64 = num_str
        .trim()
        .parse()
        .with_context(|| format!("invalid duration `{spec}` (expected e.g. 24h, 7d, 30m)"))?;
    Ok(val.saturating_mul(mult))
}

/// Summarize recorded token/byte savings from `<cache_root>/gain.jsonl`.
#[allow(dead_code)]
pub fn read_gain_summary(cache_root: &Path) -> Result<Value> {
    read_gain_summary_since(cache_root, None)
}

/// Summarize recorded telemetry from `<cache_root>/gain.jsonl`, optionally filtered to events within `since_secs`.
///
/// Two separate measures: output compaction (`raw_bytes` before compaction vs `compact_bytes`
/// returned; only their difference counts as saved) and local processing (`input_bytes` read from
/// files by run/mem/plate calls, never counted as saved). Records written before `input_bytes`
/// existed stored that disk input in `raw_bytes` for `run`/`mem`/`tool`: read it back as input.
/// Kind `tool` and labels `tool:<name>` are reported as `plate`. Events whose output was not
/// measured (`null` sizes) count as calls and input but are left out of the output totals and
/// counted in `output_unmeasured_calls`. Calls that an MCP server in another worktree of the
/// repository made for this folder count too; `by_folder` lists the calls made for other folders.
pub fn read_gain_summary_since(cache_root: &Path, since_secs: Option<u64>) -> Result<Value> {
    let gain_path = cache_root.join("gain.jsonl");
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let cutoff = since_secs.map(|s| now_secs.saturating_sub(s));

    // (calls, input, raw, compact, output not measured)
    type Acc = (u64, u64, u64, u64, u64);
    let mut total: Acc = Default::default();
    let mut local_calls = 0u64;
    let mut local_returned = 0u64;
    let mut cache_hits = 0u64;
    let mut total_duration_ms = 0.0f64;
    let mut by_cmd: BTreeMap<String, Acc> = BTreeMap::new();
    let mut by_kind: BTreeMap<String, Acc> = BTreeMap::new();
    let mut by_folder: BTreeMap<String, u64> = BTreeMap::new();

    let mut content = String::new();
    if gain_path.is_file() {
        content = fs::read_to_string(&gain_path)
            .with_context(|| format!("failed to read {}", gain_path.display()))?;
    }
    let elsewhere = gain_lines_from_worktrees(cache_root);
    {
        let own = content.lines().map(|l| (l, true));
        for (line, is_own) in own.chain(elsewhere.iter().map(|l| (l.as_str(), false))) {
            let Ok(v) = serde_json::from_str::<Value>(line.trim()) else {
                continue;
            };
            if let Some(min_ts) = cutoff {
                if v.get("ts").and_then(|n| n.as_u64()).unwrap_or(0) < min_ts {
                    continue;
                }
            }
            if let Some(folder) = v["folder"].as_str().filter(|_| is_own) {
                *by_folder.entry(folder.to_string()).or_default() += 1;
            }
            let kind = match v.get("kind").and_then(|c| c.as_str()).unwrap_or("exec") {
                "tool" => "plate",
                k => k,
            }
            .to_string();
            let cmd = v.get("cmd").and_then(|c| c.as_str()).unwrap_or("unknown");
            let cmd = match cmd.strip_prefix("tool:") {
                Some(name) => format!("plate:{name}"),
                // Label of MCP runs up to 0.2.0.
                None if cmd == "<mcp>" => "boiler_run".to_string(),
                None => cmd.to_string(),
            };
            let num = |k: &str| v.get(k).and_then(|n| n.as_u64()).unwrap_or(0);
            let (input_b, raw_b, cmp_b) = match v.get("input_bytes") {
                Some(n) => (
                    n.as_u64().unwrap_or(0),
                    num("raw_bytes"),
                    num("compact_bytes"),
                ),
                None if kind != "exec" => {
                    (num("raw_bytes"), num("compact_bytes"), num("compact_bytes"))
                }
                None => (0, num("raw_bytes"), num("compact_bytes")),
            };
            let unmeasured = v.get("compact_bytes").is_some_and(Value::is_null) as u64;

            total_duration_ms += v.get("duration_ms").and_then(|n| n.as_f64()).unwrap_or(0.0);
            if kind != "exec" {
                local_calls += 1;
                local_returned += cmp_b;
                if v.get("cache_hit").and_then(|b| b.as_bool()) == Some(true) {
                    cache_hits += 1;
                }
            }
            for acc in [
                &mut total,
                by_cmd.entry(cmd).or_default(),
                by_kind.entry(kind).or_default(),
            ] {
                acc.0 += 1;
                acc.1 += input_b;
                acc.2 += raw_b;
                acc.3 += cmp_b;
                acc.4 += unmeasured;
            }
        }
    }

    let pct = |part: u64, whole: u64| {
        if whole > 0 {
            (part as f64 / whole as f64 * 1000.0).round() / 10.0
        } else {
            0.0
        }
    };
    let row = |key: &str, name: String, (c, ib, rb, cb, un): Acc| {
        let sb = rb.saturating_sub(cb);
        json!({
            key: name,
            "calls": c,
            "input_bytes": ib,
            "raw_bytes": rb,
            "compact_bytes": cb,
            "saved_bytes": sb,
            "est_tokens_saved": sb / 4,
            "saved_pct": pct(sb, rb),
            "output_unmeasured_calls": un,
        })
    };
    let mut top: Vec<Value> = by_cmd
        .into_iter()
        .map(|(cmd, t)| row("cmd", cmd, t))
        .collect();
    top.sort_by_key(|r| std::cmp::Reverse(r["saved_bytes"].as_u64().unwrap_or(0)));
    let mut kinds: Vec<Value> = by_kind
        .into_iter()
        .map(|(kind, t)| row("kind", kind, t))
        .collect();
    kinds.sort_by_key(|r| std::cmp::Reverse(r["calls"].as_u64().unwrap_or(0)));

    let (calls, input_total, raw_total, compact_total, unmeasured_total) = total;
    let saved_bytes = raw_total.saturating_sub(compact_total);
    Ok(json!({
        "calls": calls,
        "output_unmeasured_calls": unmeasured_total,
        "raw_bytes": raw_total,
        "compact_bytes": compact_total,
        "saved_bytes": saved_bytes,
        "est_raw_tokens": raw_total / 4,
        "est_compact_tokens": compact_total / 4,
        "est_tokens_saved": saved_bytes / 4,
        "saved_pct": pct(saved_bytes, raw_total),
        "local_calls": local_calls,
        "input_bytes": input_total,
        "local_returned_bytes": local_returned,
        "cache_hits": cache_hits,
        "cache_hit_pct": pct(cache_hits, local_calls),
        "total_duration_ms": (total_duration_ms * 100.0).round() / 100.0,
        "by_folder": by_folder
            .into_iter()
            .map(|(folder, calls)| json!({"folder": folder, "calls": calls}))
            .collect::<Vec<_>>(),
        "by_kind": kinds,
        "by_command": top,
    }))
}

pub fn reset_gain(cache_root: &Path) -> Result<()> {
    let gain_path = cache_root.join("gain.jsonl");
    if gain_path.is_file() {
        fs::remove_file(&gain_path)
            .with_context(|| format!("failed to remove {}", gain_path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_of_calls_at_the_same_time_are_whole_lines() {
        let dir = std::env::temp_dir().join(format!("boiler_gain_lines_{}", std::process::id()));
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    for _ in 0..50 {
                        record_gain_event(&dir, "run", "<eval>", 1, Some((2, 2)), 1.0, true);
                    }
                });
            }
        });
        let text = fs::read_to_string(dir.join("gain.jsonl")).unwrap();
        let _ = fs::remove_dir_all(&dir);
        let whole = |l: &&str| serde_json::from_str::<Value>(l).is_ok();
        assert_eq!(text.lines().filter(whole).count(), 400);
    }

    #[test]
    fn clean_output_invariant_keeps_verbatim_json_and_text() {
        let clean = "{\"a\":1,\"b\":\"ok\"}\nline2\n";
        let out = compact_generic_output(clean, 65_536, None, "boiler_run");
        assert!(!out.changed);
        assert_eq!(out.text, clean);
        assert!(out.saved_log.is_none());
    }

    #[test]
    fn strips_ansi_and_spinner_cr_overwrites() {
        let noisy = "\x1b[32mStep 1\x1b[0m\nframe 1\rframe 2\rfinal frame\n";
        let cleaned = strip_ansi_and_cr(noisy);
        assert_eq!(cleaned, "Step 1\nfinal frame\n");
    }

    #[test]
    fn collapses_repeated_lines_and_archives_when_saving_over_512_bytes() {
        let dir = PathBuf::from(format!("/tmp/boiler_compact_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut raw = String::new();
        for _ in 0..40 {
            raw.push_str("WARN retrying connection to upstream replica 01\n");
        }
        let out = compact_generic_output(&raw, 65_536, Some(&dir), "boiler_run");
        assert!(out.changed);
        assert!(out.text.contains("[... repeated 39 more times]"));
        assert!(out.saved_log.as_ref().is_some_and(|p| p.is_file()));
        assert!(out.raw_bytes - out.compact_bytes > 512);
        // The caller records one run/plate event with these sizes, so nothing is recorded here.
        assert!(!dir.join("gain.jsonl").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reuses_the_full_log_of_a_capture_the_runner_cut() {
        let dir = PathBuf::from(format!("/tmp/boiler_compact_prior_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let full = dir.join("full_capture.log");
        let data: String = (0..500).map(|i| format!("row {i}\n")).collect();
        fs::write(&full, &data).unwrap();
        let cut = crate::runner::truncate_head_tail(data.as_bytes(), 2000, Some(&full));
        let cut = String::from_utf8(cut).unwrap();
        let out = compact_generic_output(&cut, 500, Some(&dir), "t");
        assert_eq!(out.saved_log.as_deref(), Some(full.as_path()));
        let shown = full.display().to_string();
        assert!(out.text.contains(&format!("full output: {shown}] ...")));
        assert!(out.text.contains(&format!("full log: {shown}]")));
        assert!(!dir.join("outputs").exists());

        // Output that only quotes that notice gets its own raw output saved and named.
        let quoted = format!("transcript of an earlier run:\n{cut}");
        let out = compact_generic_output(&quoted, 500, Some(&dir), "t");
        let own = out.saved_log.expect("own log saved");
        assert_ne!(own, full);
        assert_eq!(fs::read_to_string(&own).unwrap(), quoted);
        assert!(out.text.contains(&format!("full log: {}]", own.display())));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn compacts_cargo_test_git_and_pytest_preserving_failures() {
        let cargo_raw = "\
   Compiling foo v0.1.0
   Compiling bar v0.1.0
running 3 tests
test alpha ... ok
test beta ... ok
test gamma ... FAILED

failures:

---- gamma stdout ----
assertion failed: left == right

test result: FAILED. 2 passed; 1 failed; 0 ignored
";
        let c_out = compact_command_output("cargo", &["test".into()], cargo_raw, 101, 65_536, None);
        assert!(!c_out.text.contains("Compiling foo"));
        assert!(!c_out.text.contains("test alpha ... ok"));
        assert!(c_out.text.contains("test gamma ... FAILED"));
        assert!(c_out.text.contains("assertion failed: left == right"));
        assert!(c_out.text.contains("2 passed; 1 failed"));

        let diff_raw = "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1,9 +1,9 @@\n ctx1\n ctx2\n ctx3\n ctx4\n ctx5\n-old\n+new\n";
        let d_out = compact_command_output("git", &["diff".into()], diff_raw, 0, 65_536, None);
        assert!(!d_out.text.contains("ctx4") && d_out.text.contains(" ctx5\n-old"));
        assert!(d_out.text.contains("-old") && d_out.text.contains("+new"));

        let log_raw = "\
commit abcdef1234567890
Author: Alice <a@example.com>
Date:   Mon Dec 7 09:00:00 2026 +0100

    Fix widget alignment

commit 1122334455667788
Author: Bob <b@example.com>
Date:   Sun Dec 6 12:00:00 2026 +0100

    Initial import
";
        let l_out = compact_command_output("git", &["log".into()], log_raw, 0, 65_536, None);
        assert!(l_out
            .text
            .contains("abcdef12 Mon Dec 7 09:00:00 Alice: Fix widget alignment"));
        assert!(l_out
            .text
            .contains("11223344 Sun Dec 6 12:00:00 Bob: Initial import"));

        let status_raw = "On branch main\n(use \"git add <file>...\" to update what will be committed)\n\tmodified: a.rs\n";
        let s_out = compact_command_output("git", &["status".into()], status_raw, 0, 65_536, None);
        assert!(!s_out.text.contains("use \"git add"));
        assert!(s_out.text.contains("modified: a.rs"));

        let mut pytest_raw = String::new();
        for i in 0..12 {
            pytest_raw.push_str(&format!("tests/test_app.py::test_{i} PASSED\n"));
        }
        pytest_raw.push_str("tests/test_app.py::test_fail FAILED\nAssertionError: boom\n");
        let p_out = compact_command_output("pytest", &[], &pytest_raw, 1, 65_536, None);
        assert!(p_out.text.contains("[tests: 12 passed lines omitted]"));
        assert!(p_out.text.contains("test_fail FAILED"));
        assert!(p_out.text.contains("AssertionError: boom"));
    }

    fn argv(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn launchers_resolve_to_the_program_that_picks_the_filter() {
        let inner = |s: &str| filter_argv(&argv(s)).join(" ");
        assert_eq!(inner("uv run --with pytest pytest -v"), "pytest -v");
        assert_eq!(
            inner("uv run --offline --no-project --with=pytest -p 3.12 pytest"),
            "pytest"
        );
        assert_eq!(inner("python3 -m pytest -q"), "pytest -q");
        assert_eq!(inner("uv run python -m pytest -x"), "pytest -x");
        assert_eq!(inner("poetry run pytest"), "pytest");
        assert_eq!(inner("pipenv run pytest"), "pytest");
        assert_eq!(inner("uvx pytest"), "pytest");
        assert_eq!(inner("npx --yes jest --ci"), "jest --ci");
        assert_eq!(inner("pnpm exec vitest run"), "vitest run");
        assert_eq!(inner("yarn jest"), "jest");
        assert_eq!(inner("bun x vitest"), "vitest");
        assert_eq!(inner("bunx jest"), "jest");
        assert_eq!(inner("env RUST_LOG=debug -u FOO cargo test"), "cargo test");
        // Unknown launchers, launchers of unfiltered programs and bare launchers stay as they are.
        assert_eq!(inner("time pytest"), "time pytest");
        assert_eq!(inner("uv run python script.py"), "uv run python script.py");
        assert_eq!(inner("yarn test"), "yarn test");
        assert_eq!(inner("uv run"), "uv run");
        assert_eq!(inner("env"), "env");

        assert_eq!(
            subcommand("git", &argv("-C ../repo -c a=b --no-pager log -n 5")),
            "log"
        );
        assert_eq!(subcommand("git", &argv("--git-dir=.git diff")), "diff");
        assert_eq!(subcommand("cargo", &argv("+nightly test -p x")), "test");
        assert_eq!(subcommand("ls", &argv("-la src")), "src");
    }

    #[test]
    fn wrapped_commands_get_the_filter_and_label_of_the_real_program() {
        let dir = PathBuf::from(format!("/tmp/boiler_wrapped_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut pytest_raw = String::new();
        for i in 0..40 {
            pytest_raw.push_str(&format!(
                "tests/test_app.py::test_{i} PASSED      [ {i}%]\n"
            ));
        }
        pytest_raw.push_str("tests/test_app.py::test_fail FAILED\nE   AssertionError: boom\n");
        for cmd in [
            "uv run --with pytest pytest -v",
            "python -m pytest -v",
            "poetry run pytest -v",
        ] {
            let a = argv(cmd);
            let out = compact_command_output(&a[0], &a[1..], &pytest_raw, 1, 65_536, Some(&dir));
            assert!(
                out.text.contains("[tests: 40 passed lines omitted]"),
                "{cmd}"
            );
            assert!(out.text.contains("test_fail FAILED") && out.text.contains("boom"));
        }

        let log_raw = "commit abcdef1234567890\nAuthor: Alice <a@example.com>\nDate:   Mon Dec 7 09:00:00 2026 +0100\n\n    Fix widget\n";
        let a = argv("git -C /some/repo --no-pager log -n 1");
        let out = compact_command_output(&a[0], &a[1..], log_raw, 0, 65_536, Some(&dir));
        assert_eq!(out.text, "abcdef12 Mon Dec 7 09:00:00 Alice: Fix widget\n");

        let s = read_gain_summary(&dir).unwrap();
        let cmds: Vec<&str> = s["by_command"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["cmd"].as_str().unwrap())
            .collect();
        assert!(
            cmds.contains(&"pytest") && cmds.contains(&"git log"),
            "{cmds:?}"
        );
        assert!(!cmds
            .iter()
            .any(|c| c.starts_with("uv") || c.starts_with("python")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn git_diff_keeps_every_change_and_header_and_drops_context_and_index() {
        let raw = "\
diff --git a/src/a.rs b/src/a.rs
index 1111111..2222222 100644
--- a/src/a.rs
+++ b/src/a.rs
@@ -10,12 +10,12 @@ fn main() {
 c1
 c2
 c3
-old one
+new one
 m1
 m2
 m3
 m4
 m5
 m6
-old two
+new two
 t1
 t2
 t3
\\ No newline at end of file
diff --git a/old.rs b/new.rs
similarity index 100%
rename from old.rs
rename to new.rs
diff --git a/run.sh b/run.sh
old mode 100644
new mode 100755
diff --git a/logo.png b/logo.png
index 3333333..4444444 100644
Binary files a/logo.png and b/logo.png differ
diff --git a/added.txt b/added.txt
new file mode 100644
index 0000000..5555555
--- /dev/null
+++ b/added.txt
@@ -0,0 +1 @@
+ hello
";
        let out = compact_git_diff(raw);
        assert_eq!(
            out,
            "\
diff --git a/src/a.rs b/src/a.rs
--- a/src/a.rs
+++ b/src/a.rs
@@ -10,12 +10,12 @@ fn main() {
 c3
-old one
+new one
 m1
  ... (+4 unchanged lines)
 m6
-old two
+new two
 t1
 t2
 t3
\\ No newline at end of file
diff --git a/old.rs b/new.rs
similarity 100% renamed old.rs -> new.rs
diff --git a/run.sh b/run.sh
mode 100644 -> 100755
diff --git a/logo.png b/logo.png
Binary files a/logo.png and b/logo.png differ
diff --git a/added.txt b/added.txt
new file mode 100644
--- /dev/null
+++ b/added.txt
@@ -0,0 +1 @@
+ hello
"
        );
        // A word diff has no +/- column, so it is left alone.
        let word = "@@ -1 +1 @@\n    a [-b-]{+B+} c\n";
        let w = compact_command_output("git", &argv("diff --word-diff"), word, 0, 65_536, None);
        assert_eq!(w.text, word);
    }

    #[test]
    fn summarizes_multi_kind_gain_and_since_filter() {
        let dir = PathBuf::from(format!(
            "/tmp/boiler_gain_multi_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let old_ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            .saturating_sub(10 * 86400);
        fs::write(
            dir.join("gain.jsonl"),
            format!("{{\"ts\":{old_ts},\"kind\":\"exec\",\"cmd\":\"old\",\"raw_bytes\":1000,\"compact_bytes\":100}}\n"),
        )
        .unwrap();
        // A run that read 5000 B and printed 200 B, a mem query that read 8000 B and returned 400 B
        // after truncating 900 B of output: only the 500 B cut from the mem output is a saving.
        record_gain_event(&dir, "run", "<eval>", 5000, Some((200, 200)), 12.5, true);
        record_gain_event(&dir, "mem", "sql", 8000, Some((900, 400)), 3.0, false);
        // A CLI plate whose output went straight to the terminal: read 700 B, output not measured.
        record_gain_event(&dir, "plate", "plate:x", 700, None, 1.0, true);

        assert_eq!(parse_since_duration_secs("7d").unwrap(), 7 * 86400);
        let all = read_gain_summary(&dir).unwrap();
        assert_eq!(all["calls"], 4);
        assert_eq!(all["local_calls"], 3);
        assert_eq!(all["cache_hits"], 2);
        assert_eq!(all["saved_bytes"], 900 + 500);
        let recent = read_gain_summary_since(&dir, Some(24 * 3600)).unwrap();
        assert_eq!(recent["calls"], 3);
        assert_eq!(recent["input_bytes"], 13700);
        assert_eq!(recent["raw_bytes"], 1100);
        assert_eq!(recent["compact_bytes"], 600);
        assert_eq!(recent["saved_bytes"], 500);
        assert_eq!(recent["local_returned_bytes"], 600);
        assert_eq!(recent["output_unmeasured_calls"], 1);
        let kinds = recent["by_kind"].as_array().unwrap();
        assert_eq!(kinds.len(), 3);
        let plate = kinds.iter().find(|k| k["kind"] == "plate").unwrap();
        assert_eq!(plate["output_unmeasured_calls"], 1);
        assert_eq!(plate["input_bytes"], 700);
        assert_eq!(plate["raw_bytes"], 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_records_count_disk_input_as_read_not_saved_and_tool_reads_as_plate() {
        let dir = PathBuf::from(format!(
            "/tmp/boiler_gain_legacy_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        // Old format: no `input_bytes`; for run/mem/tool `raw_bytes` was the bytes read from disk.
        fs::write(
            dir.join("gain.jsonl"),
            concat!(
                "{\"ts\":1,\"kind\":\"run\",\"cmd\":\"<eval>\",\"raw_bytes\":300000000,\"compact_bytes\":12,\"duration_ms\":5.0,\"cache_hit\":true}\n",
                "{\"ts\":1,\"kind\":\"tool\",\"cmd\":\"tool:bundle-landing\",\"raw_bytes\":124886,\"compact_bytes\":0,\"cache_hit\":true}\n",
                "{\"ts\":1,\"kind\":\"exec\",\"cmd\":\"git log\",\"raw_bytes\":1000,\"compact_bytes\":100}\n",
                "not json\n",
            ),
        )
        .unwrap();
        let s = read_gain_summary(&dir).unwrap();
        assert_eq!(s["calls"], 3);
        assert_eq!(s["input_bytes"], 300_000_000 + 124_886);
        assert_eq!(
            s["saved_bytes"], 900,
            "only the exec compaction is saved: {s}"
        );
        assert_eq!(s["raw_bytes"], 12 + 1000);
        let kinds = s["by_kind"].as_array().unwrap();
        let plate = kinds.iter().find(|k| k["kind"] == "plate").unwrap();
        assert_eq!(plate["input_bytes"], 124_886);
        assert_eq!(plate["saved_bytes"], 0);
        assert!(!kinds.iter().any(|k| k["kind"] == "tool"));
        let cmds = s["by_command"].as_array().unwrap();
        assert_eq!(cmds[0]["cmd"], "git log");
        assert!(cmds.iter().any(|c| c["cmd"] == "plate:bundle-landing"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn compacts_diagnostics_test_runners_and_builds() {
        let mut tsc = String::new();
        for i in 0..40 {
            tsc.push_str(&format!(
                "src/file_{}.ts({i},1): error TS2339: Property 'foo' does not exist\n",
                i % 4
            ));
        }
        let c = compact_command_output("tsc", &argv("--noEmit"), &tsc, 2, 65_536, None);
        assert!(c.text.contains("[diagnostics: 40 total"), "{}", c.text);
        assert!(c.text.contains("TS2339 (40 in 4 files)"), "{}", c.text);
        assert!(c.text.contains("[+35 more of TS2339]"), "{}", c.text);

        let mut eslint = String::new();
        for i in 0..40 {
            eslint.push_str(&format!(
                "src/a{i}.ts:1:1 error no-unused-vars [no-unused-vars]\n"
            ));
        }
        let ce = compact_command_output("eslint", &argv("."), &eslint, 1, 65_536, None);
        assert!(ce.text.contains("no-unused-vars"), "{}", ce.text);

        let mut ruff = String::new();
        for i in 0..40 {
            ruff.push_str(&format!("app/m{i}.py:3:1: F401 'os' imported but unused\n"));
        }
        let cr = compact_command_output("ruff", &argv("check ."), &ruff, 1, 65_536, None);
        assert!(cr.text.contains("F401"), "{}", cr.text);

        let mut phpstan = String::new();
        for i in 0..40 {
            phpstan.push_str(&format!(
                "app/Model{i}.php:{i} [method.notFound] Undefined method\n"
            ));
        }
        let cp = compact_command_output("phpstan", &argv("analyse"), &phpstan, 1, 65_536, None);
        assert!(cp.text.contains("[diagnostics: 40 total"), "{}", cp.text);

        let mut go_test = String::new();
        for i in 0..10 {
            go_test.push_str(&format!("--- PASS: TestCase{i} (0.00s)\n"));
        }
        go_test.push_str("--- FAIL: TestBoom (0.01s)\n");
        let cg = compact_command_output("go", &argv("test ./..."), &go_test, 1, 65_536, None);
        assert!(cg.text.contains("10 passed lines omitted"), "{}", cg.text);
        assert!(cg.text.contains("TestBoom"), "{}", cg.text);

        let mut pest = String::new();
        pest.push_str("............\n");
        for i in 0..4 {
            pest.push_str(&format!(
                "FAIL: test_{i}\nIntegrity constraint violation: team_id cannot be null (row {i})\n    at Factory.php:12\n    at Test.php:40\n"
            ));
        }
        let cpest = compact_command_output("php", &argv("artisan test"), &pest, 1, 65_536, None);
        assert!(cpest.text.contains("[grouped failures]"), "{}", cpest.text);
        assert!(cpest.text.contains("4x:"), "{}", cpest.text);
        assert!(
            cpest.text.contains("duplicate stack frames omitted"),
            "{}",
            cpest.text
        );

        let vite =
            "transforming (1) src/main.ts\ntransforming (2) src/app.ts\ndist/index.js 42.1 kB\n";
        let cv = compact_command_output("vite", &argv("build"), vite, 0, 65_536, None);
        assert!(cv.text.contains("2 progress lines omitted"), "{}", cv.text);
        assert!(cv.text.contains("dist/index.js 42.1 kB"), "{}", cv.text);

        let docker = "#4 sha256:abc 1.2MB / 4.0MB\nSuccessfully built deadbeef\n";
        let cd = compact_command_output("docker", &argv("build ."), docker, 0, 65_536, None);
        assert!(cd.text.contains("1 progress lines omitted"), "{}", cd.text);
        assert!(cd.text.contains("Successfully built"), "{}", cd.text);
    }
}
