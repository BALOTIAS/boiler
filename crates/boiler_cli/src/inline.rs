//! Scripts that an agent writes straight into a shell command (`python3 -c`, `node <<EOF`): how to
//! see them, the tip for them, and how often they occur next to boiler calls.

use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The shell code of `cmd` without comments, heredoc bodies and quoted text, so that a commit
/// message about `python3 -c` is no script. `$(...)` in double quotes is code and stays, and so
/// does a quoted word without spaces and shell characters, such as a path.
pub fn shell_skeleton(cmd: &str) -> String {
    let c: Vec<char> = cmd.chars().collect();
    let mut out = String::new();
    // `)` for each open `$(`, `"` for each open double quote.
    let mut open: Vec<char> = Vec::new();
    // Start of the text of the double quotes in `out`, for each open one.
    let mut quoted_from: Vec<usize> = Vec::new();
    let mut heredocs: Vec<String> = Vec::new();
    let is_plain = |s: &str| {
        !s.is_empty() && !s.contains(|ch: char| ch.is_whitespace() || "'\"`;&|()<>".contains(ch))
    };
    let mut i = 0;
    while i < c.len() {
        let in_double = open.last() == Some(&'"');
        match c[i] {
            '\\' => {
                // A continued line is one line.
                if c.get(i + 1) != Some(&'\n') {
                    out.push('_');
                }
                i += 2;
                continue;
            }
            '"' if in_double => {
                open.pop();
                let from = quoted_from.pop().unwrap_or(0);
                // Text with `$(` keeps its code.
                if !out[from..].contains("$(") && !is_plain(&out[from..]) {
                    out.truncate(from);
                    out.push('_');
                }
            }
            '$' if c.get(i + 1) == Some(&'(') => {
                out.push_str("$(");
                open.push(')');
                i += 2;
                continue;
            }
            ch if in_double => out.push(if ";&|\n<>(".contains(ch) { '_' } else { ch }),
            '"' => {
                open.push('"');
                quoted_from.push(out.len());
            }
            '\'' => {
                let end = (i + 1..c.len()).find(|&k| c[k] == '\'').unwrap_or(c.len());
                let text: String = c[i + 1..end].iter().collect();
                out.push_str(if is_plain(&text) { &text } else { "_" });
                i = end + 1;
                continue;
            }
            ')' => {
                if open.last() == Some(&')') {
                    open.pop();
                }
                out.push(')');
            }
            '#' if out.is_empty() || out.ends_with(char::is_whitespace) => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            '<' if c[i..].starts_with(&['<', '<', '<']) => {
                out.push_str("<<<");
                i += 3;
                continue;
            }
            '<' if c.get(i + 1) == Some(&'<') => {
                out.push_str("<< ");
                i += 2;
                while matches!(c.get(i), Some('-' | ' ')) {
                    i += 1;
                }
                let mut word = String::new();
                while let Some(ch) = c.get(i).filter(|ch| {
                    ch.is_alphanumeric() || matches!(ch, '_' | '\'' | '"' | '\\' | '-' | '.')
                }) {
                    if ch.is_alphanumeric() || matches!(ch, '_' | '-' | '.') {
                        word.push(*ch);
                    }
                    i += 1;
                }
                if !word.is_empty() {
                    heredocs.push(word);
                }
                continue;
            }
            '\n' => {
                out.push('\n');
                for word in heredocs.drain(..) {
                    // Skip the lines up to the end word.
                    loop {
                        let start = i + 1;
                        if start >= c.len() {
                            break;
                        }
                        i = (start..c.len()).find(|&k| c[k] == '\n').unwrap_or(c.len());
                        let line: String = c[start..i].iter().collect();
                        if line.trim() == word {
                            break;
                        }
                    }
                }
            }
            ch => out.push(ch),
        }
        i += 1;
    }
    out
}

fn regex(pattern: &str) -> regex::Regex {
    regex::Regex::new(pattern).expect("a fixed pattern")
}

/// The patterns are compiled once, because `hook stats` tests every command of many sessions.
struct Patterns {
    /// An interpreter where a command starts, and its arguments.
    program: regex::Regex,
    python: regex::Regex,
    node: regex::Regex,
    perl: regex::Regex,
    /// A heredoc that writes a script file.
    written: [regex::Regex; 2],
    /// Packages that boiler has no replacement for.
    packages: regex::Regex,
    /// A module name that a node script loads, without `node:` names.
    loads: regex::Regex,
}

fn patterns() -> &'static Patterns {
    static P: std::sync::OnceLock<Patterns> = std::sync::OnceLock::new();
    P.get_or_init(|| Patterns {
        program: regex(
            r"(?m)(?:^|[;&|(]|\b(?:then|do|else)\s)[ \t]*(?:\w+=\S*[ \t]+)*(?:(?:time|env|exec|command|sudo)[ \t]+)*(?:[^\s;&|()<>]*/)?(python|node|perl)(?:3(?:\.\d+)?)?[ \t]+([^;&|()\n]*)",
        ),
        python: regex(r"^(?:-[A-Za-z]+\s+)*(?:-[A-Za-z]*c\b|-?\s*<<|-\s*$)"),
        node: regex(r"^(?:--\S+\s+)*(?:(?:-e|-p|-pe|--eval|--print)(?:[\s=]|$)|-?\s*<<|-\s*$)"),
        perl: regex(r"^(?:-\S+\s+)*(?:-[0-9A-Za-z.]*[enp](?:\s|_|$)|-?\s*<<)"),
        written: [
            regex(r"(?:>|\btee)\s*([^\s;&|<>]+\.(?:py|m?js|cjs|pl))\s*<<"),
            regex(r"<<\s*>\s*([^\s;&|<>]+\.(?:py|m?js|cjs|pl))\b"),
        ],
        packages: regex(
            r#"(?m)(?:^|[;'"\s])(?:import|from|require\(|import\()\s*['"]?(?:numpy|pandas|scipy|matplotlib|sklearn|torch|tensorflow|transformers|PIL|cv2|bs4|requests|httpx|selenium|playwright|@playwright|puppeteer|django|flask|sqlalchemy|boto3|openpyxl|docx|pptx)\b"#,
        ),
        loads: regex(
            r#"(?:\brequire\(|\bimport\(|\bimport|\bfrom)\s*\\?['"]([@\w./$-]+)\\?['"]"#,
        ),
    })
}

/// The interpreter of a script that stands in the shell command itself, or that a heredoc writes to
/// a file which the same command then runs. `None` for a script that boiler does not replace: one
/// with a third-party package, or with the comment `# no-boiler`.
pub fn inline_script(cmd: &str) -> Option<&'static str> {
    // Most commands end here.
    if !["python", "node", "perl"].iter().any(|p| cmd.contains(p)) {
        return None;
    }
    let p = patterns();
    let code = shell_skeleton(cmd);
    let written: Vec<&str> = p
        .written
        .iter()
        .flat_map(|re| re.captures_iter(&code))
        .map(|c| c.get(1).map_or("", |m| m.as_str()))
        .collect();
    let found = p.program.captures_iter(&code).find_map(|c| {
        let args = c[2].trim_start();
        let (name, pattern) = match &c[1] {
            "python" => ("python3", &p.python),
            "node" => ("node", &p.node),
            _ => ("perl", &p.perl),
        };
        let file = args.split_whitespace().find(|a| !a.starts_with('-'));
        let runs_written = file.is_some_and(|f| {
            let f = f.trim_start_matches("./");
            written.iter().any(|w| w.trim_start_matches("./") == f)
        });
        (pattern.is_match(args) || runs_written).then_some(name)
    })?;
    if cmd.contains("# no-boiler") || p.packages.is_match(cmd) {
        return None;
    }
    if found == "node" && uses_npm_package(cmd) {
        return None;
    }
    Some(found)
}

/// True when a node script loads a package that is not part of node, by name or from
/// `node_modules`.
fn uses_npm_package(cmd: &str) -> bool {
    const BUILT_IN: &[&str] = &[
        "assert",
        "async_hooks",
        "buffer",
        "child_process",
        "cluster",
        "console",
        "constants",
        "crypto",
        "dgram",
        "diagnostics_channel",
        "dns",
        "domain",
        "events",
        "fs",
        "http",
        "http2",
        "https",
        "inspector",
        "module",
        "net",
        "os",
        "path",
        "perf_hooks",
        "process",
        "punycode",
        "querystring",
        "readline",
        "repl",
        "stream",
        "string_decoder",
        "sys",
        "timers",
        "tls",
        "tty",
        "url",
        "util",
        "v8",
        "vm",
        "wasi",
        "worker_threads",
        "zlib",
    ];
    let loads = &patterns().loads;
    cmd.contains("node_modules/")
        || loads.captures_iter(cmd).any(|c| {
            let name = c[1].split('/').next().unwrap_or("");
            !name.is_empty() && !name.starts_with(['.', '$']) && !BUILT_IN.contains(&name)
        })
}

/// The answer of a Claude Code `PreToolUse` hook for a shell command with an inline script. It only
/// adds text for the agent. The command, the permission and the answers of other hooks stay as
/// they are.
pub fn tip_payload(input: &str) -> Option<String> {
    let v: Value = serde_json::from_str(input).ok()?;
    if v["tool_name"] != "Bash" {
        return None;
    }
    let cmd = v["tool_input"]["command"].as_str()?;
    let program = inline_script(cmd)?;
    let what = crate::mcp::habit_tip(cmd, false).unwrap_or(
        "`boiler_run` changes files with `edits` and runs scripts (Rust, or `lang=\"python\"`) without shell quoting, and `boiler_mem` answers questions about JSON, CSV and log files in SQL",
    );
    let text = format!(
        "[boiler tip: next time, use boiler for an inline {program} script like this one: {what}. The command itself is unchanged. A comment `# no-boiler` in the command turns this tip off.]"
    );
    let out = json!({
        "hookSpecificOutput": {"hookEventName": "PreToolUse", "additionalContext": text}
    });
    Some(out.to_string())
}

/// `YYYY-MM-DDTHH:MM:SS` in UTC, the form of the times in the session files.
fn utc_time(secs: u64) -> String {
    // Days to a date, from Howard Hinnant's `civil_from_days`.
    let (days, rest) = ((secs / 86_400) as i64 + 719_468, secs % 86_400);
    let (era, doe) = (days / 146_097, days % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

fn session_files(dir: &Path, changed_after: SystemTime, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        // `file_type` does not follow links, so there are no loops.
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            session_files(&path, changed_after, out);
        } else if path.extension().is_some_and(|x| x == "jsonl")
            && e.metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t >= changed_after)
        {
            out.push(path);
        }
    }
}

/// One tool call of a session: its id, its day, and the interpreter of an inline script, or
/// `boiler` for a call of a boiler MCP tool.
type Call = (String, String, &'static str);

fn calls_in(path: &Path, since: &str) -> Result<Vec<Call>> {
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let mut reader = BufReader::new(file);
    let mut calls = Vec::new();
    let mut line = Vec::new();
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            return Ok(calls);
        }
        let text = String::from_utf8_lossy(&line);
        if !text.contains("\"tool_use\"") {
            continue;
        }
        // The last line of a running session can be incomplete.
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let time = v["timestamp"].as_str().unwrap_or("");
        if time < since || time.len() < 10 {
            continue;
        }
        for part in v["message"]["content"].as_array().into_iter().flatten() {
            if part["type"] != "tool_use" {
                continue;
            }
            let name = part["name"].as_str().unwrap_or("");
            let kind = match name {
                "Bash" => part["input"]["command"].as_str().and_then(inline_script),
                _ if name.starts_with("mcp__") && name.contains("__boiler_") => Some("boiler"),
                _ => None,
            };
            if let Some(kind) = kind {
                let id = part["id"].as_str().unwrap_or("").to_string();
                calls.push((id, time[..10].to_string(), kind));
            }
        }
    }
}

/// How many inline scripts and boiler calls the Claude Code sessions in `dir` have, for each day.
/// Only counts leave this function, no text of a session.
pub fn session_stats(dir: &Path, since_secs: u64) -> Result<Value> {
    let start = SystemTime::now()
        .checked_sub(Duration::from_secs(since_secs))
        .unwrap_or(UNIX_EPOCH);
    let since = utc_time(
        start
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    );
    let mut files = Vec::new();
    session_files(dir, start, &mut files);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().div_ceil(2));
    let found: Vec<Result<Vec<Call>>> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut out = Vec::new();
                    while let Some(f) =
                        files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                    {
                        out.push(calls_in(f, &since));
                    }
                    out
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().expect("a counting thread stopped"))
            .collect()
    });
    // A resumed session repeats the calls of the first one, with the same ids.
    let mut seen = HashSet::new();
    let mut days: BTreeMap<String, BTreeMap<&str, u64>> = BTreeMap::new();
    let mut unread = 0;
    for calls in found {
        let Ok(calls) = calls else {
            unread += 1;
            continue;
        };
        for (id, day, kind) in calls {
            if id.is_empty() || seen.insert(id) {
                *days.entry(day).or_default().entry(kind).or_default() += 1;
            }
        }
    }
    let row = |counts: &BTreeMap<&str, u64>| {
        let n = |k: &str| counts.get(k).copied().unwrap_or(0);
        let inline = n("python3") + n("node") + n("perl");
        let all = inline + n("boiler");
        json!({
            "inline_scripts": inline,
            "python3": n("python3"),
            "node": n("node"),
            "perl": n("perl"),
            "boiler_calls": n("boiler"),
            "inline_pct": if all == 0 { 0.0 } else { (inline as f64 / all as f64 * 1000.0).round() / 10.0 },
        })
    };
    let mut total: BTreeMap<&str, u64> = BTreeMap::new();
    for (k, n) in days.values().flatten() {
        *total.entry(k).or_default() += n;
    }
    let by_day: Vec<Value> = days
        .iter()
        .map(|(day, counts)| {
            let mut r = row(counts);
            r["day"] = json!(day);
            r
        })
        .collect();
    Ok(json!({
        "sessions_dir": dir.display().to_string(),
        "since": since,
        "files": files.len(),
        "unread_files": unread,
        "total": row(&total),
        "by_day": by_day,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_scripts_are_found_where_a_command_starts() {
        for (cmd, program) in [
            ("python3 -c 'print(1)'", "python3"),
            ("python3 -I -c \"import json; print(1)\"", "python3"),
            ("python3 -Ic 'print(1)'", "python3"),
            ("python - <<'EOF'\nprint(1)\nEOF", "python3"),
            ("python3 <<EOF\nprint(1)\nEOF", "python3"),
            ("cd x && FOO=1 /usr/bin/python3.12 -c 'print(1)'", "python3"),
            ("curl -s u | python3 -c 'import sys'", "python3"),
            ("cat a.py | python3 -", "python3"),
            ("X=\"$(python3 -c 'print(1)')\"; echo $X", "python3"),
            ("for f in *; do python3 -c 'print(1)' $f; done", "python3"),
            ("git status \\\n  && python3 -c 'print(1)'", "python3"),
            ("node -e 'console.log(1)'", "node"),
            ("node --input-type=module -e \"let a\"", "node"),
            ("node -p '1+1'", "node"),
            (
                "node -e \"require('fs/promises'); require('./a.js')\"",
                "node",
            ),
            ("node -e \"import fs from 'node:fs'\"", "node"),
            ("node - <<'JS'\nlet a\nJS", "node"),
            ("perl -pi -e 's/a/b/' f", "perl"),
            ("perl -0pi -e 's/a/b/' f", "perl"),
            ("perl -MJSON -ne 'print' f", "perl"),
            // Written with a heredoc, then run.
            (
                "cat > /tmp/x.py <<'EOF'\nprint(1)\nEOF\npython3 /tmp/x.py",
                "python3",
            ),
            (
                "cat <<'EOF' > x.py\nprint(1)\nEOF\npython3 ./x.py --all",
                "python3",
            ),
            ("cat > \"$D/x.js\" <<EOF\n1\nEOF\nnode \"$D/x.js\"", "node"),
        ] {
            assert_eq!(inline_script(cmd), Some(program), "{cmd}");
        }
    }

    #[test]
    fn other_commands_are_no_inline_scripts() {
        for cmd in [
            "ls",
            "python3 script.py -c conf",
            "python3 -m pytest -q",
            "python3 --version",
            "node server.js",
            "node --version",
            "node --experimental-vm-modules test.js",
            "perl script.pl",
            "perl -v",
            "which python3 -c",
            "git commit -m 'use python3 -c less'",
            "git commit -m \"a; python3 -c 'x'\"",
            "echo hi # python3 -c 'print(1)'",
            "cat > notes.md <<'EOF'\npython3 -c 'print(1)'\nEOF",
            "cat > notes.md <<'EOF'\nfirst\npython3 -c 1\nEOF",
            "cat > x.py <<'EOF'\nprint(1)\nEOF",
            "cat > x.py <<'EOF'\nprint(1)\nEOF\npython3 other.py",
            "grep -rn 'python3 -c' .",
            "uv run --with numpy python -c 'import numpy'",
            // Packages that boiler has no replacement for, and the way out.
            "python3 -c 'import pandas as pd; print(1)'",
            "python3 - <<'EOF'\nfrom playwright.sync_api import x\nEOF",
            "node -e \"const { chromium } = require('playwright')\"",
            "node -e \"const p = require('postcss'); p()\"",
            "node --input-type=module -e \"import x from '@scope/y'\"",
            "node -e \"require('./node_modules/x/y.js')\"",
            "python3 -c 'print(1)' # no-boiler: needs this interpreter",
        ] {
            assert_eq!(inline_script(cmd), None, "{cmd}");
        }
    }

    #[test]
    fn a_broken_command_does_not_stop_the_hook() {
        for cmd in [
            "python3 -c '",
            "python3 \"",
            "python3 <<",
            "python3 <<EOF\nx",
            "node \\",
            "perl $(",
            ")\"')",
        ] {
            inline_script(cmd);
        }
    }

    #[test]
    fn the_tip_only_adds_text() {
        let ask = |cmd: &str| {
            tip_payload(&json!({"tool_name": "Bash", "tool_input": {"command": cmd}}).to_string())
        };
        let v: Value = serde_json::from_str(&ask("python3 -c 'print(1)'").unwrap()).unwrap();
        let answer = v["hookSpecificOutput"].as_object().unwrap();
        let keys: Vec<&String> = answer.keys().collect();
        // Any other key could change the command or the permission, or clash with another hook.
        assert_eq!(keys, ["hookEventName", "additionalContext"]);
        assert_eq!(v.as_object().unwrap().len(), 1);
        let text = answer["additionalContext"].as_str().unwrap();
        assert!(
            text.contains("python3") && text.contains("boiler_run") && text.contains("# no-boiler")
        );
        // The pipe has its own advice.
        assert!(ask("cat a.json | python3 -c 'import json'")
            .unwrap()
            .contains("boiler mem sql -"));
        assert!(ask("git status").is_none());
        assert!(tip_payload("not json").is_none());
        assert!(
            tip_payload(r#"{"tool_name":"Edit","tool_input":{"command":"python3 -c 1"}}"#)
                .is_none()
        );
    }

    #[test]
    fn utc_time_knows_leap_years() {
        assert_eq!(utc_time(0), "1970-01-01T00:00:00");
        assert_eq!(utc_time(951_827_696), "2000-02-29T12:34:56");
        assert_eq!(utc_time(1_798_761_599), "2026-12-31T23:59:59");
    }
}
