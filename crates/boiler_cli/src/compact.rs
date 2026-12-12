use crate::runner::truncate_head_tail;
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::collections::BTreeMap;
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

fn save_overflow_log(cache_root: &Path, raw: &str) -> Option<PathBuf> {
    let dir = cache_root.join("outputs");
    fs::create_dir_all(&dir).ok()?;
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let seq = LOG_SEQ.fetch_add(1, Ordering::Relaxed);
    let path = dir.join(format!("out_{now_ms}_{seq}.log"));
    fs::write(&path, raw.as_bytes()).ok()?;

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
    Some(path)
}

fn finalize_outcome(
    raw: &str,
    mut compact: String,
    max_bytes: usize,
    cache_root: Option<&Path>,
    label: &str,
    record: bool,
) -> CompactOutcome {
    let raw_bytes = raw.len();
    let truncated = max_bytes > 0 && compact.len() > max_bytes;
    if truncated {
        let trunc_bytes = truncate_head_tail(compact.as_bytes(), max_bytes);
        compact = String::from_utf8_lossy(&trunc_bytes).into_owned();
    }

    let saved_bytes = raw_bytes.saturating_sub(compact.len());
    let mut saved_log = None;
    if let Some(root) = cache_root {
        if truncated || saved_bytes >= 512 {
            if let Some(path) = save_overflow_log(root, raw) {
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
                saved_log = Some(path);
            }
        }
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
    finalize_outcome(raw, collapsed, max_bytes, cache_root, label, false)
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

fn compact_git_diff(text: &str) -> String {
    let mut out = Vec::new();
    let mut ctx_buf: Vec<&str> = Vec::new();

    let flush_ctx = |out: &mut Vec<String>, ctx: &mut Vec<&str>| {
        if ctx.len() > 3 {
            out.push(ctx[0].to_string());
            out.push(format!("  ... (+{} unchanged lines)", ctx.len() - 2));
            out.push(ctx[ctx.len() - 1].to_string());
        } else {
            for c in ctx.iter() {
                out.push((*c).to_string());
            }
        }
        ctx.clear();
    };

    for line in text.lines() {
        let is_ctx = line.starts_with(' ') && !line.starts_with("  ... (+");
        if is_ctx {
            ctx_buf.push(line);
        } else {
            flush_ctx(&mut out, &mut ctx_buf);
            out.push(line.to_string());
        }
    }
    flush_ctx(&mut out, &mut ctx_buf);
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

fn compact_test_runner(text: &str) -> String {
    let mut pass_count = 0usize;
    let is_pass_line = |l: &str| {
        let t = l.trim();
        t.contains(" PASSED") || t.starts_with("✓ ") || t.starts_with("PASS ")
    };
    for line in text.lines() {
        if is_pass_line(line) {
            pass_count += 1;
        }
    }
    if pass_count <= 10 {
        return text.to_string();
    }
    let mut out = Vec::new();
    let mut note_added = false;
    for line in text.lines() {
        if is_pass_line(line) {
            if !note_added {
                out.push(format!("[tests: {pass_count} passed lines omitted]"));
                note_added = true;
            }
            continue;
        }
        out.push(line.to_string());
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

/// Apply pure-Rust command-aware compaction over stdout/stderr for `boiler exec` and hooks.
pub fn compact_command_output(
    prog: &str,
    args: &[String],
    raw: &str,
    _exit_code: i32,
    max_bytes: usize,
    cache_root: Option<&Path>,
) -> CompactOutcome {
    let base = Path::new(prog)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(prog);
    let sub = args
        .iter()
        .find(|a| !a.starts_with('-'))
        .map(String::as_str)
        .unwrap_or("");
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
                if args.iter().any(|a| a == "--stat" || a == "--name-only") {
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
        "pytest" | "vitest" | "jest" | "npm" | "pnpm" => compact_test_runner(&stripped),
        "ls" => compact_ls(&stripped),
        _ => stripped,
    };
    let collapsed = collapse_repeats_and_blanks(&specialized);
    finalize_outcome(raw, collapsed, max_bytes, cache_root, &label, true)
}

/// Append a best-effort JSONL telemetry record for one `boiler exec` compaction.
pub fn record_gain(cache_root: &Path, label: &str, raw_bytes: usize, compact_bytes: usize) {
    record_gain_event(
        cache_root,
        "exec",
        label,
        0,
        raw_bytes,
        compact_bytes,
        0.0,
        false,
    );
}

/// Append a telemetry event (`kind`: `exec` | `run` | `mem` | `plate`) to `<cache_root>/gain.jsonl`.
/// `raw_bytes` is the output before compaction and `compact_bytes` the output returned, so their
/// difference is a real saving. `input_bytes` is what the call read from files: reported as local
/// processing, never as saved. No-op when `BOILER_NO_GAIN=1`.
#[allow(clippy::too_many_arguments)]
pub fn record_gain_event(
    cache_root: &Path,
    kind: &str,
    label: &str,
    input_bytes: usize,
    raw_bytes: usize,
    compact_bytes: usize,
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
    let rec = json!({
        "ts": ts,
        "kind": kind,
        "cmd": label,
        "input_bytes": input_bytes,
        "raw_bytes": raw_bytes,
        "compact_bytes": compact_bytes,
        "duration_ms": (duration_ms * 100.0).round() / 100.0,
        "cache_hit": cache_hit,
    });
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(gain_path) {
        let _ = writeln!(f, "{}", rec);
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
/// Kind `tool` and labels `tool:<name>` are reported as `plate`.
pub fn read_gain_summary_since(cache_root: &Path, since_secs: Option<u64>) -> Result<Value> {
    let gain_path = cache_root.join("gain.jsonl");
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let cutoff = since_secs.map(|s| now_secs.saturating_sub(s));

    // (calls, input, raw, compact)
    let mut total = (0u64, 0u64, 0u64, 0u64);
    let mut local_calls = 0u64;
    let mut local_returned = 0u64;
    let mut cache_hits = 0u64;
    let mut total_duration_ms = 0.0f64;
    let mut by_cmd: BTreeMap<String, (u64, u64, u64, u64)> = BTreeMap::new();
    let mut by_kind: BTreeMap<String, (u64, u64, u64, u64)> = BTreeMap::new();

    if gain_path.is_file() {
        let content = fs::read_to_string(&gain_path)
            .with_context(|| format!("failed to read {}", gain_path.display()))?;
        for line in content.lines() {
            let Ok(v) = serde_json::from_str::<Value>(line.trim()) else {
                continue;
            };
            if let Some(min_ts) = cutoff {
                if v.get("ts").and_then(|n| n.as_u64()).unwrap_or(0) < min_ts {
                    continue;
                }
            }
            let kind = match v.get("kind").and_then(|c| c.as_str()).unwrap_or("exec") {
                "tool" => "plate",
                k => k,
            }
            .to_string();
            let cmd = v.get("cmd").and_then(|c| c.as_str()).unwrap_or("unknown");
            let cmd = match cmd.strip_prefix("tool:") {
                Some(name) => format!("plate:{name}"),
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
    let row = |key: &str, name: String, (c, ib, rb, cb): (u64, u64, u64, u64)| {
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

    let (calls, input_total, raw_total, compact_total) = total;
    let saved_bytes = raw_total.saturating_sub(compact_total);
    Ok(json!({
        "calls": calls,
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
        assert!(d_out.text.contains("(+3 unchanged lines)"));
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
        record_gain_event(&dir, "run", "<eval>", 5000, 200, 200, 12.5, true);
        record_gain_event(&dir, "mem", "sql", 8000, 900, 400, 3.0, false);

        assert_eq!(parse_since_duration_secs("7d").unwrap(), 7 * 86400);
        let all = read_gain_summary(&dir).unwrap();
        assert_eq!(all["calls"], 3);
        assert_eq!(all["local_calls"], 2);
        assert_eq!(all["cache_hits"], 1);
        assert_eq!(all["cache_hit_pct"], 50.0);
        assert_eq!(all["saved_bytes"], 900 + 500);
        let recent = read_gain_summary_since(&dir, Some(24 * 3600)).unwrap();
        assert_eq!(recent["calls"], 2);
        assert_eq!(recent["input_bytes"], 13000);
        assert_eq!(recent["raw_bytes"], 1100);
        assert_eq!(recent["compact_bytes"], 600);
        assert_eq!(recent["saved_bytes"], 500);
        assert_eq!(recent["local_returned_bytes"], 600);
        let kinds = recent["by_kind"].as_array().unwrap();
        assert_eq!(kinds.len(), 2);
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
}
