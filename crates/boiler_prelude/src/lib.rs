pub use ::anyhow;
pub use ::anyhow::{anyhow, bail, ensure, Context, Error, Result};
pub use ::itertools::{self, Itertools};
pub use ::json5;
pub use ::libc;
pub use ahash::{self, AHashMap, AHashSet};
pub use aho_corasick;
pub use base64;
pub use blake3;
pub use brotli;
pub use bstr;
pub use bytes::{self, Bytes};
pub use calamine;
pub use chrono::{self, DateTime, NaiveDate, NaiveDateTime, Utc};
pub use chrono_tz;
pub use crc32fast;
pub use cron;
pub use csv;
pub use dotenvy;
pub use encoding_rs;
pub use fancy_regex;
pub use flate2;
pub use futures_util;
pub use globset;
pub use hex;
pub use hmac;
pub use humantime;
pub use ignore;
pub use image;
pub use indexmap::{self, IndexMap, IndexSet};
pub use ipnet;
pub use json_patch;
pub use jsonschema;
pub use lopdf;
pub use md5;
pub use md5 as md_5;
pub use memchr;
pub use memmap2;
pub use minijinja;
pub use pathdiff;
pub use pem;
pub use percent_encoding;
pub use petgraph;
pub use pulldown_cmark;
pub use qrcode;
pub use quick_xml;
pub use rand;
pub use rayon::{self, prelude::*};
pub use regex::{self, Regex};
pub use reqwest;
pub use roxmltree;
pub use rusqlite;
pub use rust_decimal::{self, Decimal};
pub use rust_xlsxwriter;
pub use scraper;
pub use semver;
pub use serde::{self, Deserialize, Serialize};
pub use serde_json::{self, json, Value};
pub use serde_json_path;
pub use serde_urlencoded;
pub use serde_yaml_ng as serde_yaml;
pub use sha2;
pub use shell_words;
pub use similar;
pub use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
pub use std::env;
pub use std::fs;
pub use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
pub use std::path::{Path, PathBuf};
pub use std::process::Command;
pub use std::sync::{Arc, Mutex, OnceLock};
pub use std::time::{Duration, Instant};
pub use strsim;
pub use tar;
pub use tokio;
pub use toml;
pub use toml_edit;
pub use unicode_normalization;
pub use unicode_segmentation;
pub use url::{self, Url};
pub use uuid;
pub use walkdir::{self, WalkDir};
pub use x509_cert;
pub use zip;
pub use zstd;

use base64::{
    engine::general_purpose::{STANDARD as B64_STD, URL_SAFE_NO_PAD as B64_URL_NP},
    Engine as _,
};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use std::sync::atomic::{AtomicU64, Ordering};

static LOCAL_READ_BYTES: AtomicU64 = AtomicU64::new(0);
static LOCAL_READ_FILES: AtomicU64 = AtomicU64::new(0);

/// Record bytes read locally by a prelude helper for universal `boiler gain` telemetry.
#[doc(hidden)]
pub fn __boiler_record_read(bytes: usize) {
    LOCAL_READ_BYTES.fetch_add(bytes as u64, Ordering::Relaxed);
    LOCAL_READ_FILES.fetch_add(1, Ordering::Relaxed);
    #[cfg(test)]
    TEST_THREAD_READS.with(|c| {
        let (b, f) = c.get();
        c.set((b + bytes as u64, f + 1));
    });
}

/// Process-exit/snippet-exit telemetry reporter invoked automatically by wrapped `boiler` snippets.
#[doc(hidden)]
pub struct __BoilerTelemetryGuard;

impl Default for __BoilerTelemetryGuard {
    fn default() -> Self {
        Self::new()
    }
}

/// Ensure the `rustls` ring crypto provider is installed once for `reqwest` 0.13+.
#[doc(hidden)]
pub fn __boiler_init_tls() {
    static INIT: OnceLock<()> = OnceLock::new();
    INIT.get_or_init(|| {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

impl __BoilerTelemetryGuard {
    pub fn new() -> Self {
        __boiler_init_tls();
        LOCAL_READ_BYTES.store(0, Ordering::Relaxed);
        LOCAL_READ_FILES.store(0, Ordering::Relaxed);
        #[cfg(test)]
        TEST_THREAD_READS.with(|c| c.set((0, 0)));
        Self
    }
}

#[cfg(test)]
thread_local! {
    static TEST_SAFETY_OVERRIDE: std::cell::RefCell<Option<(bool, bool, bool)>> = const { std::cell::RefCell::new(None) };
    static TEST_TEL_OVERRIDE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    static TEST_SESSION_DIR_OVERRIDE: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
    static TEST_WORKER_MODE_OVERRIDE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    static TEST_THREAD_READS: std::cell::Cell<(u64, u64)> = const { std::cell::Cell::new((0, 0)) };
}

impl Drop for __BoilerTelemetryGuard {
    fn drop(&mut self) {
        #[cfg(test)]
        {
            if let Some(trimmed) = TEST_TEL_OVERRIDE.with(|c| c.borrow().clone()) {
                let (bytes, files) = TEST_THREAD_READS.with(|c| c.get());
                let payload = format!(r#"{{"input_bytes":{bytes},"files_read":{files}}}"#);
                let _ = fs::write(trimmed.trim(), payload);
                return;
            }
        }
        if let Ok(path) = env::var("BOILER_TELEMETRY_FILE") {
            let trimmed = path.trim();
            if !trimmed.is_empty() {
                let bytes = LOCAL_READ_BYTES.load(Ordering::Relaxed);
                let files = LOCAL_READ_FILES.load(Ordering::Relaxed);
                let payload = format!(r#"{{"input_bytes":{bytes},"files_read":{files}}}"#);
                let _ = fs::write(trimmed, payload);
            }
        }
    }
}

fn is_read_only() -> bool {
    #[cfg(test)]
    if let Some((ro, _, _)) = TEST_SAFETY_OVERRIDE.with(|c| *c.borrow()) {
        return ro;
    }
    env::var("BOILER_READ_ONLY").as_deref() == Ok("1")
}

fn is_no_net() -> bool {
    #[cfg(test)]
    if let Some((_, nn, _)) = TEST_SAFETY_OVERRIDE.with(|c| *c.borrow()) {
        return nn;
    }
    env::var("BOILER_NO_NET").as_deref() == Ok("1")
}

fn is_dry_run() -> bool {
    #[cfg(test)]
    if let Some((_, _, dr)) = TEST_SAFETY_OVERRIDE.with(|c| *c.borrow()) {
        return dr;
    }
    env::var("BOILER_DRY_RUN").as_deref() == Ok("1")
}

fn check_write_allowed(op: &str, path: &Path) -> Result<bool> {
    if is_read_only() {
        bail!("blocked by --read-only: {op} {}", path.display());
    }
    if is_dry_run() {
        return Ok(true);
    }
    Ok(false)
}

fn emit_dry_run_diff(path: &Path, new_bytes: &[u8]) {
    match fs::read(path) {
        Ok(old_bytes) => {
            if old_bytes == new_bytes {
                println!(
                    "[dry-run] unchanged {} ({} bytes)",
                    path.display(),
                    new_bytes.len()
                );
                return;
            }
            if let (Ok(old_s), Ok(new_s)) = (
                std::str::from_utf8(&old_bytes),
                std::str::from_utf8(new_bytes),
            ) {
                println!(
                    "[dry-run] would modify {}\n{}",
                    path.display(),
                    diff_text(old_s, new_s)
                );
            } else {
                println!(
                    "[dry-run] would overwrite binary {} ({} -> {} bytes)",
                    path.display(),
                    old_bytes.len(),
                    new_bytes.len()
                );
            }
        }
        Err(_) => {
            if let Ok(new_s) = std::str::from_utf8(new_bytes) {
                let preview: String = new_s.lines().take(20).collect::<Vec<_>>().join("\n");
                println!(
                    "[dry-run] would create {} ({} bytes)\n{}",
                    path.display(),
                    new_bytes.len(),
                    preview
                );
            } else {
                println!(
                    "[dry-run] would create binary {} ({} bytes)",
                    path.display(),
                    new_bytes.len()
                );
            }
        }
    }
}

fn ensure_parent(p: &Path) -> Result<()> {
    if let Some(parent) = p.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    Ok(())
}

/// Ergonomic accessors for `serde_json::Value` to cut scratchpad boilerplate.
pub trait ValExt {
    fn str_at(&self, key: &str) -> &str;
    fn i64_at(&self, key: &str) -> i64;
    fn f64_at(&self, key: &str) -> f64;
    fn bool_at(&self, key: &str) -> bool;
    fn arr_at(&self, key: &str) -> &[Value];
    fn as_str_or<'a>(&'a self, default: &'a str) -> &'a str;
    fn has_str_in(&self, key: &str, pred: impl Fn(&str) -> bool) -> bool;
}

impl ValExt for Value {
    fn str_at(&self, key: &str) -> &str {
        self.get(key).and_then(|v| v.as_str()).unwrap_or("")
    }

    fn i64_at(&self, key: &str) -> i64 {
        self.get(key).and_then(|v| v.as_i64()).unwrap_or(0)
    }

    fn f64_at(&self, key: &str) -> f64 {
        self.get(key).and_then(|v| v.as_f64()).unwrap_or(0.0)
    }

    fn bool_at(&self, key: &str) -> bool {
        self.get(key).and_then(|v| v.as_bool()).unwrap_or(false)
    }

    fn arr_at(&self, key: &str) -> &[Value] {
        self.get(key)
            .and_then(|v| v.as_array())
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    fn as_str_or<'a>(&'a self, default: &'a str) -> &'a str {
        self.as_str().unwrap_or(default)
    }

    fn has_str_in(&self, key: &str, pred: impl Fn(&str) -> bool) -> bool {
        self.arr_at(key)
            .iter()
            .any(|v| v.as_str().map(&pred).unwrap_or(false))
    }
}

/// Read a UTF-8 file completely into a String.
pub fn read(path: impl AsRef<Path>) -> Result<String> {
    let p = path.as_ref();
    let s = fs::read_to_string(p).with_context(|| format!("failed to read {}", p.display()))?;
    __boiler_record_read(s.len());
    Ok(s)
}

/// Read raw bytes from a file.
pub fn read_bytes(path: impl AsRef<Path>) -> Result<Vec<u8>> {
    let p = path.as_ref();
    let b = fs::read(p).with_context(|| format!("failed to read bytes {}", p.display()))?;
    __boiler_record_read(b.len());
    Ok(b)
}

/// Read all of stdin as a UTF-8 String (supports warm worker stdin file override).
pub fn read_stdin() -> Result<String> {
    if let Ok(path) = std::env::var("BOILER_WORKER_STDIN_FILE") {
        if !path.is_empty() {
            return fs::read_to_string(&path)
                .with_context(|| format!("failed to read worker stdin from {path}"));
        }
    }
    let mut buf = String::new();
    io::stdin()
        .read_to_string(&mut buf)
        .context("failed to read stdin")?;
    Ok(buf)
}

/// Return CLI arguments passed to the script (excluding argv[0], supports warm worker args override).
pub fn args() -> Vec<String> {
    if let Ok(raw) = std::env::var("BOILER_WORKER_ARGS_JSON") {
        if let Ok(parsed) = serde_json::from_str::<Vec<String>>(&raw) {
            return parsed;
        }
    }
    std::env::args().skip(1).collect()
}

/// Stand-in for `std::env::args()` inside warm-worker snippets, where the process argv belongs to
/// the worker. `boiler` rewrites `std::env::args()` / `env::args()` to this at wrap time; yields
/// `["boiler", <script args>...]` so `.nth(1)` is the first script argument.
#[doc(hidden)]
pub fn __boiler_std_args() -> std::vec::IntoIter<String> {
    let mut v = vec!["boiler".to_string()];
    v.extend(args());
    v.into_iter()
}

/// Read an optional environment variable.
pub fn env_var(key: &str) -> Option<String> {
    std::env::var(key).ok()
}

/// Write bytes or string to a file, creating parent directories if needed.
pub fn write(path: impl AsRef<Path>, data: impl AsRef<[u8]>) -> Result<()> {
    let p = path.as_ref();
    let bytes = data.as_ref();
    if check_write_allowed("write", p)? {
        emit_dry_run_diff(p, bytes);
        return Ok(());
    }
    ensure_parent(p)?;
    fs::write(p, bytes).with_context(|| format!("failed to write {}", p.display()))
}

/// Write lines to a file via a buffered writer.
pub fn write_lines(path: impl AsRef<Path>, lines: &[String]) -> Result<()> {
    let p = path.as_ref();
    let mut buf = String::new();
    for line in lines {
        buf.push_str(line);
        buf.push('\n');
    }
    if check_write_allowed("write_lines", p)? {
        emit_dry_run_diff(p, buf.as_bytes());
        return Ok(());
    }
    ensure_parent(p)?;
    let file = fs::File::create(p).with_context(|| format!("failed to create {}", p.display()))?;
    let mut writer = BufWriter::new(file);
    writer.write_all(buf.as_bytes())?;
    writer.flush()?;
    Ok(())
}

/// Parse a JSON file into `serde_json::Value`.
pub fn json_file(path: impl AsRef<Path>) -> Result<Value> {
    let text = read(path)?;
    json_str(&text)
}

/// Parse a JSON string into `serde_json::Value`.
pub fn json_str(s: &str) -> Result<Value> {
    serde_json::from_str(s).context("failed to parse JSON")
}

/// Parse a TOML file into `toml::Value`.
pub fn toml_file(path: impl AsRef<Path>) -> Result<toml::Value> {
    let text = read(path)?;
    toml_str(&text)
}

/// Parse a TOML string into `toml::Value`.
pub fn toml_str(s: &str) -> Result<toml::Value> {
    toml::from_str(s).context("failed to parse TOML")
}

/// A command without the variables that boiler sets for this run only. A program that is itself
/// boiler, or a test of it, would take them for its own.
fn command(prog: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(prog);
    for name in [
        "BOILER_WORKER_MODE",
        "BOILER_WORKER_ARGS_JSON",
        "BOILER_WORKER_STDIN_FILE",
        "BOILER_TELEMETRY_FILE",
    ] {
        c.env_remove(name);
    }
    c
}

/// `git`, on macOS without the wrapper `/usr/bin/git`. The wrapper looks for the real program and
/// keeps the answer in a file. In a read-only run it cannot write that file, so every call took
/// 0.7 s.
fn git_command() -> Command {
    #[cfg(target_os = "macos")]
    {
        // Each call looks at PATH, because the runs of one worker can have different ones.
        let path = env::var_os("PATH").unwrap_or_default();
        let mut on_path = env::split_paths(&path).map(|d| d.join("git"));
        if on_path.find(|p| p.is_file()).as_deref() == Some(Path::new("/usr/bin/git")) {
            let real = developer_dir().map(|d| d.join("usr/bin/git"));
            if let Some(real) = real.filter(|p| p.is_file()) {
                return command(real);
            }
        }
    }
    command("git")
}

/// The folder with Apple's developer tools.
#[cfg(target_os = "macos")]
fn developer_dir() -> Option<PathBuf> {
    static SELECTED: OnceLock<Option<PathBuf>> = OnceLock::new();
    if let Some(dir) = env::var_os("DEVELOPER_DIR") {
        return Some(dir.into());
    }
    let selected = SELECTED.get_or_init(|| {
        let out = command("/usr/bin/xcode-select").arg("-p").output().ok()?;
        let dir = String::from_utf8(out.stdout).ok()?;
        Some(PathBuf::from(dir.trim_end())).filter(|d| d.is_dir())
    });
    selected.clone()
}

/// Run a shell command via `sh -c` and return trimmed stdout, or bail with the last 20 output lines
/// (stdout and stderr) on non-zero exit. For stdout and the exit code: `cmd_status("sh", &["-c", cmd])`.
pub fn sh(cmd: impl AsRef<str>) -> Result<String> {
    let cmd = cmd.as_ref();
    if is_read_only() || is_dry_run() {
        bail!("blocked by safety mode: sh({cmd})");
    }
    let out = command("sh")
        .arg("-c")
        .arg(cmd)
        .output()
        .with_context(|| format!("failed to run shell command: {cmd}"))?;
    if !out.status.success() {
        bail!(
            "command `{cmd}` exited with {}: {}",
            out.status,
            output_tail(&out, 20)
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

/// Run a shell command via `sh -c` and return stdout lines.
pub fn sh_lines(cmd: impl AsRef<str>) -> Result<Vec<String>> {
    let out = sh(cmd)?;
    if out.is_empty() {
        return Ok(Vec::new());
    }
    Ok(out.lines().map(|l| l.to_string()).collect())
}

/// Search a file line-by-line for a regex pattern, returning `(1-based line_num, line)`.
pub fn grep(pattern: &str, path: impl AsRef<Path>) -> Result<Vec<(usize, String)>> {
    let re = Regex::new(pattern).with_context(|| format!("invalid regex: {pattern}"))?;
    let p = path.as_ref();
    let file = fs::File::open(p).with_context(|| format!("failed to open {}", p.display()))?;
    let reader = BufReader::new(file);
    let mut hits = Vec::new();
    for (idx, line) in reader.lines().enumerate() {
        let l = line?;
        if re.is_match(&l) {
            hits.push((idx + 1, l));
        }
    }
    Ok(hits)
}

/// The text around each match of a regex, for files with very long lines such as minified JS.
/// Gives `before` and `after` characters next to the match, as `(byte offset of the match, text)`.
/// A match that the text before it already shows gets no entry. `max` limits the entries, 0 is all.
pub fn around(
    path: impl AsRef<Path>,
    pattern: &str,
    before: usize,
    after: usize,
    max: usize,
) -> Result<Vec<(usize, String)>> {
    let re = regex_cached(pattern)?;
    let text = read(path)?;
    let mut found = Vec::new();
    let mut shown_to = 0;
    for m in re.find_iter(&text) {
        if max > 0 && found.len() == max {
            break;
        }
        if m.end() <= shown_to {
            continue;
        }
        let from = text[..m.start()].char_indices().rev().take(before).last();
        let from = from.map_or(m.start(), |(at, _)| at);
        let to = text[m.end()..].char_indices().nth(after);
        shown_to = to.map_or(text.len(), |(at, _)| m.end() + at);
        found.push((m.start(), text[from..shown_to].to_string()));
    }
    Ok(found)
}

/// Numbered lines of several files as one text: `(path, first line, last line)`, counted from 1.
/// A range may end after the last line of the file, but must start in it.
pub fn show_lines<P: AsRef<Path>>(ranges: &[(P, usize, usize)]) -> Result<String> {
    let mut out = String::new();
    for (path, from, to) in ranges {
        let p = path.as_ref();
        let text = read(p)?;
        let count = text.lines().count();
        let from = (*from).max(1);
        if from > count || *to < from {
            bail!(
                "show_lines: no lines {from} to {to} in {} ({count} lines)",
                p.display()
            );
        }
        let to = (*to).min(count);
        let width = to.to_string().len();
        out.push_str(&format!("== {}:{from}-{to}\n", p.display()));
        for (i, line) in text.lines().enumerate().take(to).skip(from - 1) {
            out.push_str(&format!("{:>width$}  {line}\n", i + 1));
        }
    }
    Ok(out)
}

/// Every `path:line`, `path:from-to` and `path#Lline` in a text with the current text of these
/// lines, or `None` when the file or one of the lines does not exist. Relative paths start at
/// `root`. Each reference is listed once. A file name needs an extension, and URLs are left out.
pub fn line_refs(text: &str, root: impl AsRef<Path>) -> Result<Vec<(String, Option<String>)>> {
    let re = regex_cached(r"([\w$+~@./-]+\.[A-Za-z]\w*)(?::|#L)(\d+)(?:-L?(\d+))?")?;
    let mut files: HashMap<&str, Option<String>> = HashMap::new();
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for c in re.captures_iter(text) {
        let (all, path) = (c.get(0).map_or("", |m| m.as_str()), c.get(1));
        let path = path.map_or("", |m| m.as_str());
        if path.starts_with("//") || !seen.insert(all) {
            continue;
        }
        let from: usize = c[2].parse().unwrap_or(0);
        let to = c.get(3).map_or(from, |m| m.as_str().parse().unwrap_or(0));
        let file = files
            .entry(path)
            .or_insert_with(|| read(root.as_ref().join(path)).ok());
        let lines = file.as_deref().filter(|_| from > 0 && to >= from);
        let lines = lines.and_then(|t| {
            let lines: Vec<&str> = t.lines().skip(from - 1).take(to - from + 1).collect();
            (lines.len() == to - from + 1).then(|| lines.join("\n"))
        });
        found.push((all.to_string(), lines));
    }
    Ok(found)
}

/// Check quotes of files: `(path, line, quote)`. Each quote must occur exactly once in its file and
/// start on that line (0 when the line is not known). Returns one sentence per wrong quote, so an
/// empty list means that all are right. A file that does not exist is also such a sentence.
pub fn check_quotes<P: AsRef<Path>, S: AsRef<str>>(quotes: &[(P, usize, S)]) -> Vec<String> {
    let mut files: HashMap<&Path, Option<String>> = HashMap::new();
    let mut wrong = Vec::new();
    for (i, (path, line, quote)) in quotes.iter().enumerate() {
        let (path, quote) = (path.as_ref(), quote.as_ref());
        let text = files.entry(path).or_insert_with(|| read(path).ok());
        let problem = match text {
            None => "the file cannot be read".to_string(),
            Some(_) if quote.is_empty() => "the quote is empty".to_string(),
            Some(text) => {
                let at: Vec<usize> = text
                    .match_indices(quote)
                    .map(|(at, _)| text[..at].matches('\n').count() + 1)
                    .collect();
                match at[..] {
                    [] => "not found".to_string(),
                    [one] if *line == 0 || one == *line => continue,
                    [one] => format!("on line {one}, not {line}"),
                    _ => format!(
                        "occurs {} times, on lines {}",
                        at.len(),
                        at.iter().join(", ")
                    ),
                }
            }
        };
        let shown: String = quote.chars().take(60).collect();
        wrong.push(format!(
            "{}. {}: {problem}: {shown:?}",
            i + 1,
            path.display()
        ));
    }
    wrong
}

/// Parse CSV text into rows of fields (supports quoted fields, `""` escapes, and embedded newlines).
/// The separator is a comma, or `;`, a tab or `|` when the rows show it (see `csv_separator`). A byte
/// order mark at the start is left out.
pub fn csv_rows(text: &str) -> Vec<Vec<String>> {
    csv_parse(text).0
}

/// The rows of a CSV text, and its separator.
fn csv_parse(text: &str) -> (Vec<Vec<String>>, char) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let sep = csv_separator(text);
    (csv_split(text, sep), sep)
}

/// The separator of a CSV text. It is a comma unless commas do not fit and `;` (Excel in many
/// countries), a tab or `|` does. A separator fits when the header and most of the first rows
/// contain it. Commas must also give most rows as many fields as the header, and a header that has
/// a space after each comma has them in its text, as in `Name, first name;City`. One row alone
/// shows nothing, so a script can still parse a file line by line.
fn csv_separator(text: &str) -> char {
    const SAMPLE: usize = 64 * 1024;
    let sample = &text[..text.floor_char_boundary(SAMPLE)];
    if !sample.contains([';', '\t', '|']) {
        return ',';
    }
    let header = sample.lines().next().unwrap_or("");
    let commas_are_text = header.split(',').skip(1).all(|s| s.starts_with(' '));
    let mut best = (0, 0, ',');
    for sep in [',', ';', '\t', '|'] {
        // The end of the sample can cut the last row, which is one row of many.
        let mut rows = csv_split(sample, sep);
        rows.retain(|r| !is_blank_line(r));
        let Some((header, data)) = rows.split_first() else {
            continue;
        };
        let fields = header.len();
        let split = data.iter().filter(|r| r.len() > 1).count();
        let same = data.iter().filter(|r| r.len() == fields).count();
        if fields < 2 || 2 * split <= data.len() {
            continue;
        }
        if sep != ',' {
            if (same, fields) > (best.0, best.1) {
                best = (same, fields, sep);
            }
        } else if 2 * same > data.len() && !commas_are_text {
            return ',';
        }
    }
    best.2
}

fn is_blank_line(row: &[String]) -> bool {
    row.len() == 1 && row[0].is_empty()
}

/// CSV rows as a table: without blank lines, and with the values that have no header in one more
/// column `_extra`, because a text with an unquoted separator makes its row too long. The note
/// says so, for whoever reads the table.
fn csv_table(mut rows: Vec<Vec<String>>, sep: char) -> (Vec<Vec<String>>, Option<String>) {
    rows.retain(|r| !is_blank_line(r));
    let Some((header, data)) = rows.split_first_mut() else {
        return (rows, None);
    };
    let width = header.len();
    let (mut long, mut first) = (0, 0);
    for (i, row) in data.iter_mut().enumerate() {
        // A separator at the end of each line is common and loses nothing.
        if row.iter().skip(width).any(|v| !v.trim().is_empty()) {
            let extra = row.split_off(width).join(&sep.to_string());
            row.push(extra);
            long += 1;
            if long == 1 {
                first = i + 1;
            }
        }
    }
    if long == 0 {
        return (rows, None);
    }
    let mut name = "_extra".to_string();
    while header.contains(&name) {
        name.push('_');
    }
    let note = format!(
        "{long} of {} rows have more values than the header, the first is data row {first}. Their values can stand in the wrong columns, and the rest is in `{name}`. A common cause is a text with `{}` and no quotes.",
        data.len(),
        sep.escape_debug()
    );
    header.push(name);
    (rows, Some(note))
}

fn csv_split(text: &str, sep: char) -> Vec<Vec<String>> {
    // With a separator that is not a constant, the loop takes 10 % longer.
    match sep {
        ';' => csv_split_at::<';'>(text),
        '\t' => csv_split_at::<'\t'>(text),
        '|' => csv_split_at::<'|'>(text),
        _ => csv_split_at::<','>(text),
    }
}

fn csv_split_at<const SEP: char>(text: &str) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();

    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else {
            match c {
                '"' if field.is_empty() => {
                    in_quotes = true;
                }
                c if c == SEP => {
                    row.push(std::mem::take(&mut field));
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                _ => field.push(c),
            }
        }
    }

    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// Parse CSV text using the first row as header keys, with the separator that `csv_rows` finds.
/// Values of a row that is longer than the header are in `_extra`, and a line on stderr says so.
pub fn csv_records(text: &str) -> Vec<HashMap<String, String>> {
    let (rows, sep) = csv_parse(text);
    let (rows, note) = csv_table(rows, sep);
    if let Some(note) = note {
        eprintln!("boiler: csv_records: {note}");
    }
    let mut rows = rows.into_iter();
    let Some(headers) = rows.next() else {
        return Vec::new();
    };
    rows.map(|r| {
        headers
            .iter()
            .enumerate()
            .map(|(i, h)| (h.clone(), r.get(i).cloned().unwrap_or_default()))
            .collect()
    })
    .collect()
}

/// Compute lowercase hex SHA-256 digest of bytes.
pub fn sha256_hex(data: impl AsRef<[u8]>) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data.as_ref());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Standard Base64 encode.
pub fn b64_encode(data: impl AsRef<[u8]>) -> String {
    B64_STD.encode(data.as_ref())
}

/// Standard Base64 decode.
pub fn b64_decode(s: &str) -> Result<Vec<u8>> {
    B64_STD.decode(s.trim()).context("invalid base64 input")
}

/// Gzip compress bytes with `flate2` on the `zlib-rs` backend at level 6 (`Compression::default()`),
/// 10-byte header without file name (like `gzip -n`). zlib-rs follows zlib-ng's strategies, so
/// sizes differ slightly from the `gzip` CLI / C zlib at the same level.
pub fn gzip_compress(data: impl AsRef<[u8]>) -> Result<Vec<u8>> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(data.as_ref())?;
    enc.finish().context("failed to finish gzip stream")
}

/// Gzip decompress bytes.
pub fn gzip_decompress(data: impl AsRef<[u8]>) -> Result<Vec<u8>> {
    let mut dec = GzDecoder::new(data.as_ref());
    let mut out = Vec::new();
    dec.read_to_end(&mut out)
        .context("failed to decompress gzip stream")?;
    Ok(out)
}

/// Generate a random UUID v4 string.
pub fn uuid_v4() -> String {
    Uuid::new_v4().to_string()
}

/// Generate a time-ordered UUID v7 string.
pub fn uuid_v7() -> String {
    Uuid::now_v7().to_string()
}

/// Run an async snippet block on a multi-threaded Tokio runtime inside `boiler_prelude`.
pub fn run_async<F>(fut: F) -> Result<()>
where
    F: std::future::Future<Output = Result<()>>,
{
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("failed to build Tokio runtime")?;
    rt.block_on(fut)
}

/// Sort a frequency map descending by count then ascending by key, truncating to `n` (or all if `n == 0`).
pub fn top_n<K: Ord + Clone>(map: HashMap<K, usize>, n: usize) -> Vec<(K, usize)> {
    let mut vec: Vec<(K, usize)> = map.into_iter().collect();
    vec.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if n > 0 && vec.len() > n {
        vec.truncate(n);
    }
    vec
}

fn matches_exts(path: &Path, exts: &[&str]) -> bool {
    if exts.is_empty() {
        return true;
    }
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    exts.iter().any(|ext| {
        let dotted = if ext.starts_with('.') {
            ext.to_string()
        } else {
            format!(".{ext}")
        };
        name.ends_with(&dotted)
    })
}

/// A walk with at most 10 open folders. walkdir 3 keeps one open per level without this limit, so
/// a deep tree reaches the limit of the process (256 on macOS) and the rest of it is skipped.
fn walk_dir(dir: impl AsRef<Path>) -> WalkDir {
    WalkDir::new(dir).max_open(10)
}

/// Counts what a walk cannot read, for one line on stderr: a result with files missing must not
/// look complete. A path that does not exist is no such case.
struct Unread {
    helper: &'static str,
    count: usize,
    first: String,
}

impl Unread {
    fn new(helper: &'static str) -> Self {
        Self {
            helper,
            count: 0,
            first: String::new(),
        }
    }

    fn keep<T, E: std::fmt::Display>(
        &mut self,
        entry: std::result::Result<T, E>,
        io: fn(&E) -> Option<&std::io::Error>,
    ) -> Option<T> {
        match entry {
            Ok(e) => Some(e),
            Err(e) => {
                if io(&e).is_none_or(|e| e.kind() != std::io::ErrorKind::NotFound) {
                    if self.count == 0 {
                        self.first = e.to_string();
                    }
                    self.count += 1;
                }
                None
            }
        }
    }

    fn print(self) {
        if self.count > 0 {
            eprintln!(
                "boiler: {} skipped {} path(s) that it cannot read, first: {}",
                self.helper, self.count, self.first
            );
        }
    }
}

/// Walk a directory recursively and collect files matching any extension (or all files if `exts` is empty).
/// Prints one line to stderr when it cannot read a folder.
pub fn walk_files(dir: impl AsRef<Path>, exts: &[&str]) -> Vec<PathBuf> {
    let mut unread = Unread::new("walk_files");
    let files = walk_dir(dir)
        .into_iter()
        .filter_map(|e| unread.keep(e, walkdir::Error::io_error))
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| matches_exts(p, exts))
        .collect();
    unread.print();
    files
}

/// Walk a repository respecting `.gitignore`, `.ignore`, and hidden rules, filtering by optional extensions.
pub fn walk_repo(dir: impl AsRef<Path>, exts: &[&str]) -> Vec<PathBuf> {
    let mut unread = Unread::new("walk_repo");
    let files = ignore::WalkBuilder::new(dir.as_ref())
        .build()
        .filter_map(|e| unread.keep(e, ignore::Error::io_error))
        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
        .map(|e| e.into_path())
        .filter(|p| matches_exts(p, exts))
        .collect();
    unread.print();
    files
}

/// Async HTTP GET returning UTF-8 response body (checks HTTP error status).
pub async fn http_get(url: &str) -> Result<String> {
    __boiler_init_tls();
    let resp = reqwest::get(url).await?.error_for_status()?;
    Ok(resp.text().await?)
}

/// Async HTTP GET parsing JSON into `serde_json::Value`.
pub async fn http_get_json(url: &str) -> Result<Value> {
    __boiler_init_tls();
    let resp = reqwest::get(url).await?.error_for_status()?;
    Ok(resp.json::<Value>().await?)
}

/// Async HTTP POST with JSON payload returning parsed JSON `Value`.
pub async fn http_post_json(url: &str, body: &Value) -> Result<Value> {
    __boiler_init_tls();
    let resp = reqwest::Client::new()
        .post(url)
        .json(body)
        .send()
        .await?
        .error_for_status()?;
    Ok(resp.json::<Value>().await?)
}

/// Blocking HTTP GET returning UTF-8 response body.
pub fn http_get_sync(url: &str) -> Result<String> {
    if is_no_net() {
        bail!("blocked by --no-net: http_get_sync({url})");
    }
    __boiler_init_tls();
    let resp = reqwest::blocking::get(url)?.error_for_status()?;
    let body = resp.text()?;
    __boiler_record_read(body.len());
    Ok(body)
}

/// Blocking HTTP GET parsing JSON into `serde_json::Value`.
pub fn http_get_json_sync(url: &str) -> Result<Value> {
    if is_no_net() {
        bail!("blocked by --no-net: http_get_json_sync({url})");
    }
    let body = http_get_sync(url)?;
    serde_json::from_str(&body).context("failed to parse JSON HTTP response")
}

/// Select trimmed inner text for HTML elements matching a CSS selector.
pub fn html_select(html: &str, css: &str) -> Result<Vec<String>> {
    let doc = scraper::Html::parse_document(html);
    let sel = scraper::Selector::parse(css)
        .map_err(|e| anyhow!("invalid CSS selector `{css}`: {e:?}"))?;
    Ok(doc
        .select(&sel)
        .map(|el| el.text().collect::<String>().trim().to_string())
        .collect())
}

/// Select an attribute value for HTML elements matching a CSS selector.
pub fn html_select_attr(html: &str, css: &str, attr: &str) -> Result<Vec<String>> {
    let doc = scraper::Html::parse_document(html);
    let sel = scraper::Selector::parse(css)
        .map_err(|e| anyhow!("invalid CSS selector `{css}`: {e:?}"))?;
    Ok(doc
        .select(&sel)
        .filter_map(|el| el.value().attr(attr).map(str::to_string))
        .collect())
}

/// Memory-map a file read-only via `memmap2`.
pub fn mmap_file(path: impl AsRef<Path>) -> Result<memmap2::Mmap> {
    let p = path.as_ref();
    let file =
        fs::File::open(p).with_context(|| format!("failed to open {} for mmap", p.display()))?;
    let map = unsafe { memmap2::Mmap::map(&file) }
        .with_context(|| format!("failed to mmap {}", p.display()))?;
    __boiler_record_read(map.len());
    Ok(map)
}

fn sqlite_val_to_f64(v: rusqlite::types::ValueRef<'_>) -> Option<f64> {
    match v {
        rusqlite::types::ValueRef::Integer(i) => Some(i as f64),
        rusqlite::types::ValueRef::Real(f) if f.is_finite() => Some(f),
        rusqlite::types::ValueRef::Text(b) => std::str::from_utf8(b)
            .ok()
            .and_then(|s| s.trim().parse::<f64>().ok())
            .filter(|f| f.is_finite()),
        _ => None,
    }
}

fn normalize_sql_percentile_p(p: f64) -> rusqlite::Result<f64> {
    if !p.is_finite() || !(0.0..=100.0).contains(&p) {
        return Err(rusqlite::Error::UserFunctionError(
            format!("percentile p must be in 0..=100 (got {p})").into(),
        ));
    }
    Ok(if p > 0.0 && p < 1.0 { p * 100.0 } else { p })
}

struct SqlPercentileAgg {
    nearest: bool,
}

impl rusqlite::functions::Aggregate<(Vec<f64>, Option<f64>), Option<f64>> for SqlPercentileAgg {
    fn init(
        &self,
        _ctx: &mut rusqlite::functions::Context<'_>,
    ) -> rusqlite::Result<(Vec<f64>, Option<f64>)> {
        Ok((Vec::new(), None))
    }

    fn step(
        &self,
        ctx: &mut rusqlite::functions::Context<'_>,
        acc: &mut (Vec<f64>, Option<f64>),
    ) -> rusqlite::Result<()> {
        if ctx.len() != 2 {
            return Err(rusqlite::Error::UserFunctionError(
                format!("percentile expects 2 arguments, got {}", ctx.len()).into(),
            ));
        }
        if acc.1.is_none() {
            let p_raw = ctx.get_raw(1);
            if p_raw != rusqlite::types::ValueRef::Null {
                let p = sqlite_val_to_f64(p_raw).ok_or_else(|| {
                    rusqlite::Error::UserFunctionError("invalid percentile argument".into())
                })?;
                acc.1 = Some(normalize_sql_percentile_p(p)?);
            }
        }
        if let Some(v) = sqlite_val_to_f64(ctx.get_raw(0)) {
            acc.0.push(v);
        }
        Ok(())
    }

    fn finalize(
        &self,
        _ctx: &mut rusqlite::functions::Context<'_>,
        acc: Option<(Vec<f64>, Option<f64>)>,
    ) -> rusqlite::Result<Option<f64>> {
        let Some((vals, p_opt)) = acc else {
            return Ok(None);
        };
        if vals.is_empty() {
            return Ok(None);
        }
        let p = p_opt.ok_or_else(|| {
            rusqlite::Error::UserFunctionError("percentile argument must not be NULL".into())
        })?;
        Ok(Some(if self.nearest {
            percentile_nearest(&vals, p)
        } else {
            percentile(&vals, p)
        }))
    }
}

struct SqlMedianAgg;

impl rusqlite::functions::Aggregate<Vec<f64>, Option<f64>> for SqlMedianAgg {
    fn init(&self, _ctx: &mut rusqlite::functions::Context<'_>) -> rusqlite::Result<Vec<f64>> {
        Ok(Vec::new())
    }

    fn step(
        &self,
        ctx: &mut rusqlite::functions::Context<'_>,
        acc: &mut Vec<f64>,
    ) -> rusqlite::Result<()> {
        if let Some(v) = sqlite_val_to_f64(ctx.get_raw(0)) {
            acc.push(v);
        }
        Ok(())
    }

    fn finalize(
        &self,
        _ctx: &mut rusqlite::functions::Context<'_>,
        acc: Option<Vec<f64>>,
    ) -> rusqlite::Result<Option<f64>> {
        match acc {
            Some(vals) if !vals.is_empty() => Ok(Some(percentile(&vals, 50.0))),
            _ => Ok(None),
        }
    }
}

struct SqlStddevAgg {
    ddof: usize,
}

impl rusqlite::functions::Aggregate<Vec<f64>, Option<f64>> for SqlStddevAgg {
    fn init(&self, _ctx: &mut rusqlite::functions::Context<'_>) -> rusqlite::Result<Vec<f64>> {
        Ok(Vec::new())
    }

    fn step(
        &self,
        ctx: &mut rusqlite::functions::Context<'_>,
        acc: &mut Vec<f64>,
    ) -> rusqlite::Result<()> {
        if let Some(v) = sqlite_val_to_f64(ctx.get_raw(0)) {
            acc.push(v);
        }
        Ok(())
    }

    fn finalize(
        &self,
        _ctx: &mut rusqlite::functions::Context<'_>,
        acc: Option<Vec<f64>>,
    ) -> rusqlite::Result<Option<f64>> {
        let Some(vals) = acc else {
            return Ok(None);
        };
        if vals.is_empty() {
            return Ok(None);
        }
        if vals.len() <= self.ddof {
            return Ok(Some(0.0));
        }
        Ok(Some(mean_std(&vals, self.ddof).1))
    }
}

fn sqlite_arg_opt_string(v: rusqlite::types::ValueRef<'_>) -> Option<String> {
    match v {
        rusqlite::types::ValueRef::Text(b) => Some(String::from_utf8_lossy(b).into_owned()),
        rusqlite::types::ValueRef::Integer(i) => Some(i.to_string()),
        rusqlite::types::ValueRef::Real(f) => Some(f.to_string()),
        _ => None,
    }
}

fn sql_cached_selector(
    ctx: &rusqlite::functions::Context<'_>,
    arg_idx: usize,
) -> rusqlite::Result<std::sync::Arc<scraper::Selector>> {
    ctx.get_or_create_aux(arg_idx as std::os::raw::c_int, |vr| {
        let css = vr.as_str()?;
        scraper::Selector::parse(css).map_err(|e| -> Box<dyn std::error::Error + Send + Sync> {
            format!("invalid CSS selector `{css}`: {e:?}").into()
        })
    })
}

fn register_sql_functions(conn: &rusqlite::Connection) -> Result<()> {
    use rusqlite::functions::FunctionFlags;
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;

    conn.create_aggregate_function("percentile", 2, flags, SqlPercentileAgg { nearest: false })?;
    conn.create_aggregate_function(
        "percentile_nearest",
        2,
        flags,
        SqlPercentileAgg { nearest: true },
    )?;
    conn.create_aggregate_function("median", 1, flags, SqlMedianAgg)?;
    conn.create_aggregate_function("stddev", 1, flags, SqlStddevAgg { ddof: 1 })?;
    conn.create_aggregate_function("stddev_pop", 1, flags, SqlStddevAgg { ddof: 0 })?;

    conn.create_scalar_function("regexp", 2, flags, |ctx| {
        let pat_raw = ctx.get_raw(0);
        let txt_raw = ctx.get_raw(1);
        if pat_raw == rusqlite::types::ValueRef::Null || txt_raw == rusqlite::types::ValueRef::Null
        {
            return Ok(false);
        }
        let re: std::sync::Arc<Regex> = ctx.get_or_create_aux(
            0,
            |vr| -> std::result::Result<Regex, Box<dyn std::error::Error + Send + Sync>> {
                Ok(Regex::new(vr.as_str()?)?)
            },
        )?;
        Ok(match txt_raw {
            rusqlite::types::ValueRef::Text(b) => re.is_match(&String::from_utf8_lossy(b)),
            rusqlite::types::ValueRef::Integer(i) => re.is_match(&i.to_string()),
            rusqlite::types::ValueRef::Real(f) => re.is_match(&f.to_string()),
            _ => false,
        })
    })?;

    conn.create_scalar_function("sha256", 1, flags, |ctx| {
        Ok(match ctx.get_raw(0) {
            rusqlite::types::ValueRef::Null => rusqlite::types::Value::Null,
            rusqlite::types::ValueRef::Text(b) | rusqlite::types::ValueRef::Blob(b) => {
                rusqlite::types::Value::Text(sha256_hex(b))
            }
            rusqlite::types::ValueRef::Integer(i) => {
                rusqlite::types::Value::Text(sha256_hex(i.to_string().as_bytes()))
            }
            rusqlite::types::ValueRef::Real(f) => {
                rusqlite::types::Value::Text(sha256_hex(f.to_string().as_bytes()))
            }
        })
    })?;

    conn.create_scalar_function("html_select", 2, flags, |ctx| {
        let (Some(html_str), true) = (
            sqlite_arg_opt_string(ctx.get_raw(0)),
            ctx.get_raw(1) != rusqlite::types::ValueRef::Null,
        ) else {
            return Ok(None::<String>);
        };
        let sel = sql_cached_selector(ctx, 1)?;
        let doc = scraper::Html::parse_document(&html_str);
        Ok(doc
            .select(&sel)
            .next()
            .map(|el| el.text().collect::<String>().trim().to_string()))
    })?;

    conn.create_scalar_function("html_select_all", 2, flags, |ctx| {
        let (Some(html_str), true) = (
            sqlite_arg_opt_string(ctx.get_raw(0)),
            ctx.get_raw(1) != rusqlite::types::ValueRef::Null,
        ) else {
            return Ok(None::<String>);
        };
        let sel = sql_cached_selector(ctx, 1)?;
        let doc = scraper::Html::parse_document(&html_str);
        let items: Vec<String> = doc
            .select(&sel)
            .map(|el| el.text().collect::<String>().trim().to_string())
            .collect();
        let json_s = serde_json::to_string(&items)
            .map_err(|e| rusqlite::Error::UserFunctionError(e.into()))?;
        Ok(Some(json_s))
    })?;

    conn.create_scalar_function("html_attr", 3, flags, |ctx| {
        let (Some(html_str), true, Some(attr_name)) = (
            sqlite_arg_opt_string(ctx.get_raw(0)),
            ctx.get_raw(1) != rusqlite::types::ValueRef::Null,
            sqlite_arg_opt_string(ctx.get_raw(2)),
        ) else {
            return Ok(None::<String>);
        };
        let sel = sql_cached_selector(ctx, 1)?;
        let doc = scraper::Html::parse_document(&html_str);
        Ok(doc
            .select(&sel)
            .find_map(|el| el.value().attr(&attr_name).map(str::to_string)))
    })?;

    conn.create_scalar_function("html_attr_all", 3, flags, |ctx| {
        let (Some(html_str), true, Some(attr_name)) = (
            sqlite_arg_opt_string(ctx.get_raw(0)),
            ctx.get_raw(1) != rusqlite::types::ValueRef::Null,
            sqlite_arg_opt_string(ctx.get_raw(2)),
        ) else {
            return Ok(None::<String>);
        };
        let sel = sql_cached_selector(ctx, 1)?;
        let doc = scraper::Html::parse_document(&html_str);
        let items: Vec<String> = doc
            .select(&sel)
            .filter_map(|el| el.value().attr(&attr_name).map(str::to_string))
            .collect();
        let json_s = serde_json::to_string(&items)
            .map_err(|e| rusqlite::Error::UserFunctionError(e.into()))?;
        Ok(Some(json_s))
    })?;

    conn.create_scalar_function("html_count", 2, flags, |ctx| {
        let (Some(html_str), true) = (
            sqlite_arg_opt_string(ctx.get_raw(0)),
            ctx.get_raw(1) != rusqlite::types::ValueRef::Null,
        ) else {
            return Ok(0i64);
        };
        let sel = sql_cached_selector(ctx, 1)?;
        let doc = scraper::Html::parse_document(&html_str);
        Ok(doc.select(&sel).count() as i64)
    })?;

    Ok(())
}

/// Open an on-disk SQLite database via bundled `rusqlite` (with stats, `REGEXP`, and `sha256` registered).
pub fn sqlite_open(path: impl AsRef<Path>) -> Result<rusqlite::Connection> {
    let p = path.as_ref();
    let conn = rusqlite::Connection::open(p)
        .with_context(|| format!("failed to open sqlite database {}", p.display()))?;
    register_sql_functions(&conn)?;
    Ok(conn)
}

/// Open a fresh in-memory SQLite database (with stats, `REGEXP`, and `sha256` registered).
pub fn sqlite_memory() -> Result<rusqlite::Connection> {
    let conn = rusqlite::Connection::open_in_memory()
        .context("failed to open in-memory sqlite database")?;
    register_sql_functions(&conn)?;
    Ok(conn)
}

/// Parse a YAML file into `serde_yaml::Value`.
pub fn yaml_file(path: impl AsRef<Path>) -> Result<serde_yaml::Value> {
    let text = read(path)?;
    yaml_str(&text)
}

/// Parse a YAML string into `serde_yaml::Value`.
pub fn yaml_str(s: &str) -> Result<serde_yaml::Value> {
    serde_yaml::from_str(s).context("failed to parse YAML")
}

/// Parse a YAML string directly into `serde_json::Value` for use with `ValExt`.
pub fn yaml_to_json(s: &str) -> Result<Value> {
    serde_yaml::from_str::<Value>(s).context("failed to convert YAML to JSON Value")
}

/// List entry names inside a ZIP archive.
pub fn zip_list(path: impl AsRef<Path>) -> Result<Vec<String>> {
    let p = path.as_ref();
    let file = fs::File::open(p).with_context(|| format!("failed to open zip {}", p.display()))?;
    let mut archive = zip::ZipArchive::new(file).context("failed to read zip archive")?;
    let mut names = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        names.push(entry.name()?.into_owned());
    }
    Ok(names)
}

/// Read raw bytes of a named entry inside a ZIP archive.
pub fn zip_read_entry(path: impl AsRef<Path>, entry_name: &str) -> Result<Vec<u8>> {
    let p = path.as_ref();
    let file = fs::File::open(p).with_context(|| format!("failed to open zip {}", p.display()))?;
    let mut archive = zip::ZipArchive::new(file).context("failed to read zip archive")?;
    let mut entry = archive
        .by_name(entry_name)
        .with_context(|| format!("zip entry `{entry_name}` not found"))?;
    let mut out = Vec::new();
    entry.read_to_end(&mut out)?;
    Ok(out)
}

#[inline(never)]
fn zstd_compress_slice(data: &[u8]) -> Result<Vec<u8>> {
    zstd::encode_all(data, 3).context("failed to zstd-compress data")
}

#[inline(never)]
fn zstd_decompress_slice(data: &[u8]) -> Result<Vec<u8>> {
    zstd::decode_all(data).context("failed to zstd-decompress data")
}

/// Compress bytes with Zstandard (level 3).
pub fn zstd_compress(data: impl AsRef<[u8]>) -> Result<Vec<u8>> {
    zstd_compress_slice(data.as_ref())
}

/// Decompress Zstandard bytes.
pub fn zstd_decompress(data: impl AsRef<[u8]>) -> Result<Vec<u8>> {
    zstd_decompress_slice(data.as_ref())
}

/// Parse a `.env` file into a map without mutating process environment variables.
pub fn dotenv_file(path: impl AsRef<Path>) -> Result<HashMap<String, String>> {
    let p = path.as_ref();
    let iter = dotenvy::from_path_iter(p)
        .with_context(|| format!("failed to read dotenv {}", p.display()))?;
    let mut map = HashMap::new();
    for item in iter {
        let (k, v) = item.with_context(|| format!("invalid dotenv entry in {}", p.display()))?;
        map.insert(k, v);
    }
    Ok(map)
}

/// Produce a unified diff between two text strings.
pub fn diff_text(old: &str, new: &str) -> String {
    similar::TextDiff::from_lines(old, new)
        .unified_diff()
        .header("old", "new")
        .to_string()
}

/// Compute lowercase hex BLAKE3 digest of bytes.
pub fn blake3_hex(data: impl AsRef<[u8]>) -> String {
    blake3::hash(data.as_ref()).to_hex().to_string()
}

/// Compute lowercase hex HMAC-SHA256 signature of bytes.
pub fn hmac_sha256_hex(secret: impl AsRef<[u8]>, data: impl AsRef<[u8]>) -> Result<String> {
    use hmac::{KeyInit as _, Mac as _};
    type HmacSha256 = hmac::Hmac<Sha256>;
    let mut mac = HmacSha256::new_from_slice(secret.as_ref())
        .map_err(|e| anyhow!("invalid HMAC key: {e}"))?;
    mac.update(data.as_ref());
    Ok(hex::encode(mac.finalize().into_bytes()))
}

/// Lowercase hex encode bytes.
pub fn hex_encode(data: impl AsRef<[u8]>) -> String {
    hex::encode(data.as_ref())
}

/// Decode hex string to bytes.
pub fn hex_decode(s: &str) -> Result<Vec<u8>> {
    hex::decode(s.trim()).context("invalid hex input")
}

/// Generate a random integer in `[low, high)` (returns `low` when `low >= high`).
pub fn rand_range(low: i64, high: i64) -> i64 {
    if low >= high {
        return low;
    }
    rand::RngExt::random_range(&mut rand::rng(), low..high)
}

/// The differences of two JSON values, one line per path: `~ db.host: "a" -> "b"` (changed),
/// `+ new: 1` (only in `b`), `- gone: 2` (only in `a`). Lists are compared item by item at the
/// same position. The lines are sorted by path, and a long value is cut.
pub fn json_diff(a: &Value, b: &Value) -> Vec<String> {
    fn short(v: &Value) -> String {
        let s = v.to_string();
        match s.char_indices().nth(40) {
            Some((cut, _)) => format!("{}...", &s[..cut]),
            None => s,
        }
    }
    fn walk(path: &str, a: Option<&Value>, b: Option<&Value>, out: &mut Vec<String>) {
        let name = if path.is_empty() { "(root)" } else { path };
        match (a, b) {
            (Some(Value::Object(x)), Some(Value::Object(y))) => {
                let keys: BTreeSet<&String> = x.keys().chain(y.keys()).collect();
                for k in keys {
                    let plain = !k.is_empty()
                        && k.chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
                    let sub = match (plain, path.is_empty()) {
                        (false, _) => format!("{path}[{}]", Value::from(k.as_str())),
                        (true, true) => k.clone(),
                        (true, false) => format!("{path}.{k}"),
                    };
                    walk(&sub, x.get(k), y.get(k), out);
                }
            }
            (Some(Value::Array(x)), Some(Value::Array(y))) => {
                for i in 0..x.len().max(y.len()) {
                    walk(&format!("{path}[{i}]"), x.get(i), y.get(i), out);
                }
            }
            (Some(x), Some(y)) if x == y => {}
            (Some(x), Some(y)) => out.push(format!("~ {name}: {} -> {}", short(x), short(y))),
            (Some(x), None) => out.push(format!("- {name}: {}", short(x))),
            (None, Some(y)) => out.push(format!("+ {name}: {}", short(y))),
            (None, None) => {}
        }
    }
    let mut out = Vec::new();
    walk("", Some(a), Some(b), &mut out);
    out
}

/// Compare two folders by file content. Returns `(added, removed, changed)` as sorted paths
/// relative to the folders: only in `b`, only in `a`, and in both with other content. It reads
/// every file, also hidden ones and those that git ignores, such as build output.
pub fn diff_dirs(
    a: impl AsRef<Path>,
    b: impl AsRef<Path>,
) -> Result<(Vec<String>, Vec<String>, Vec<String>)> {
    let list = |root: &Path| -> Result<BTreeSet<String>> {
        if !root.is_dir() {
            bail!("{} is not a folder", root.display());
        }
        Ok(walk_files(root, &[])
            .iter()
            .filter_map(|p| p.strip_prefix(root).ok())
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .collect())
    };
    let (a, b) = (a.as_ref(), b.as_ref());
    let (in_a, in_b) = (list(a)?, list(b)?);
    let both: Vec<&String> = in_a.intersection(&in_b).collect();
    let changed: Result<Vec<Option<String>>> = both
        .par_iter()
        .map(|rel| {
            let (x, y) = (a.join(rel), b.join(rel));
            let same = fs::metadata(&x)?.len() == fs::metadata(&y)?.len()
                && fs::read(&x)? == fs::read(&y)?;
            Ok((!same).then(|| rel.to_string()))
        })
        .collect();
    Ok((
        in_b.difference(&in_a).cloned().collect(),
        in_a.difference(&in_b).cloned().collect(),
        changed?.into_iter().flatten().collect(),
    ))
}

/// Generate a uniform random `f64` in `[0.0, 1.0)`.
pub fn rand_f64() -> f64 {
    rand::RngExt::random::<f64>(&mut rand::rng())
}

/// List sheet names inside an Excel or ODS workbook (`.xlsx`, `.xls`, `.xlsb`, `.ods`).
pub fn xlsx_sheets(path: impl AsRef<Path>) -> Result<Vec<String>> {
    use calamine::Reader as _;
    let p = path.as_ref();
    let wb = calamine::open_workbook_auto(p)
        .with_context(|| format!("failed to open workbook {}", p.display()))?;
    Ok(wb.sheet_names().to_vec())
}

/// Read rows from a sheet in an Excel or ODS workbook (pass `""` to read the first sheet).
pub fn xlsx_rows(path: impl AsRef<Path>, sheet: &str) -> Result<Vec<Vec<String>>> {
    use calamine::Reader as _;
    let p = path.as_ref();
    let mut wb = calamine::open_workbook_auto(p)
        .with_context(|| format!("failed to open workbook {}", p.display()))?;
    let target = if sheet.is_empty() {
        wb.sheet_names()
            .first()
            .cloned()
            .ok_or_else(|| anyhow!("workbook {} has no sheets", p.display()))?
    } else {
        sheet.to_string()
    };
    let range = wb.worksheet_range(&target).with_context(|| {
        let names = wb.sheet_names();
        format!(
            "sheet `{target}` not found in {}; sheets: {}",
            p.display(),
            names
                .iter()
                .take(20)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        )
    })?;
    if let Ok(meta) = fs::metadata(p) {
        __boiler_record_read(meta.len() as usize);
    }
    Ok(range
        .rows()
        .map(|row| row.iter().map(|cell| cell.to_string()).collect())
        .collect())
}

/// A row for `xlsx_write_values`: a `Vec` or an array of text, numbers, `bool`, `Option` or `Value`, or a
/// JSON array.
pub trait XlsxRow {
    fn cells(&self) -> Result<Vec<Value>>;
}

impl<T: Clone + Into<Value>> XlsxRow for Vec<T> {
    fn cells(&self) -> Result<Vec<Value>> {
        Ok(self.iter().cloned().map(Into::into).collect())
    }
}

impl<T: Clone + Into<Value>, const N: usize> XlsxRow for [T; N] {
    fn cells(&self) -> Result<Vec<Value>> {
        Ok(self.iter().cloned().map(Into::into).collect())
    }
}

impl XlsxRow for Value {
    fn cells(&self) -> Result<Vec<Value>> {
        let cells = self.as_array().cloned();
        cells.ok_or_else(|| {
            anyhow!("xlsx_write_values: a row must be a JSON array, for example json!([\"a\", 1])")
        })
    }
}

/// Write rows of strings to a `.xlsx` workbook with autofit columns. For numbers and JSON values:
/// `xlsx_write_values`.
pub fn xlsx_write(path: impl AsRef<Path>, sheet: &str, rows: &[Vec<String>]) -> Result<()> {
    xlsx_write_values(path, sheet, rows)
}

/// Write rows of text, numbers, `bool`, `Option` or JSON values to a `.xlsx` workbook with autofit
/// columns. A cell keeps its type. `null` is an empty cell, and an array or object is JSON text.
pub fn xlsx_write_values<R: XlsxRow>(
    path: impl AsRef<Path>,
    sheet: &str,
    rows: &[R],
) -> Result<()> {
    let rows: Vec<Vec<Value>> = rows.iter().map(XlsxRow::cells).collect::<Result<_>>()?;
    xlsx_write_cells(path.as_ref(), sheet, &rows)
}

fn xlsx_write_cells(p: &Path, sheet: &str, rows: &[Vec<Value>]) -> Result<()> {
    if check_write_allowed("xlsx_write", p)? {
        println!(
            "[dry-run] would write {} rows to xlsx {} (sheet={})",
            rows.len(),
            p.display(),
            sheet
        );
        return Ok(());
    }
    ensure_parent(p)?;
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    if !sheet.is_empty() {
        ws.set_name(sheet).context("invalid worksheet name")?;
    }
    for (r, row) in rows.iter().enumerate() {
        for (c, val) in row.iter().enumerate() {
            let (r, c) = (r as u32, c as u16);
            // Excel stores numbers as f64: a longer integer, such as an id, stays exact as text.
            let exact = |n: &serde_json::Number| {
                n.is_f64() || n.as_i64().is_some_and(|i| i.unsigned_abs() <= 1 << 53)
            };
            match val {
                Value::Null => continue,
                Value::Bool(b) => ws.write_boolean(r, c, *b)?,
                Value::String(s) => ws.write_string(r, c, s)?,
                Value::Number(n) if exact(n) => {
                    ws.write_number(r, c, n.as_f64().unwrap_or_default())?
                }
                other => ws.write_string(r, c, other.to_string())?,
            };
        }
    }
    ws.autofit();
    wb.save(p)
        .with_context(|| format!("failed to save workbook {}", p.display()))?;
    Ok(())
}

/// Extract plain paragraph text from a Word `.docx` file via bundled `zip` and `quick_xml`.
pub fn docx_text(path: impl AsRef<Path>) -> Result<String> {
    let xml_bytes = zip_read_entry(path, "word/document.xml")?;
    let xml = String::from_utf8(xml_bytes).context("word/document.xml is not valid UTF-8")?;
    let out = extract_xml_runs_text(&xml, "failed to parse word/document.xml")?;
    Ok(out.trim_end().to_string())
}

/// Inspect image `(width, height, format)` without decoding full pixel buffers.
pub fn img_info(path: impl AsRef<Path>) -> Result<(u32, u32, String)> {
    let p = path.as_ref();
    let reader = image::ImageReader::open(p)
        .with_context(|| format!("failed to open image {}", p.display()))?
        .with_guessed_format()
        .with_context(|| format!("failed to detect image format for {}", p.display()))?;
    let fmt = reader
        .format()
        .map(|f| format!("{f:?}").to_ascii_lowercase())
        .unwrap_or_else(|| "unknown".to_string());
    let (w, h) = reader
        .into_dimensions()
        .with_context(|| format!("failed to read dimensions for {}", p.display()))?;
    Ok((w, h, fmt))
}

/// Resize an image keeping aspect ratio inside `(width, height)` using Lanczos3 filtering.
pub fn img_resize(
    src: impl AsRef<Path>,
    dst: impl AsRef<Path>,
    width: u32,
    height: u32,
) -> Result<()> {
    let src_p = src.as_ref();
    let dst_p = dst.as_ref();
    if check_write_allowed("img_resize", dst_p)? {
        println!(
            "[dry-run] would resize {} -> {} ({width}x{height})",
            src_p.display(),
            dst_p.display()
        );
        return Ok(());
    }
    ensure_parent(dst_p)?;
    let img =
        image::open(src_p).with_context(|| format!("failed to open image {}", src_p.display()))?;
    img.resize(width, height, image::imageops::FilterType::Lanczos3)
        .save(dst_p)
        .with_context(|| format!("failed to save resized image {}", dst_p.display()))?;
    Ok(())
}

/// Convert an image between supported formats (`png`, `jpeg`, `webp`, `gif`, `bmp`, `ico`) by extension.
pub fn img_convert(src: impl AsRef<Path>, dst: impl AsRef<Path>) -> Result<()> {
    let src_p = src.as_ref();
    let dst_p = dst.as_ref();
    if check_write_allowed("img_convert", dst_p)? {
        println!(
            "[dry-run] would convert {} -> {}",
            src_p.display(),
            dst_p.display()
        );
        return Ok(());
    }
    ensure_parent(dst_p)?;
    let img =
        image::open(src_p).with_context(|| format!("failed to open image {}", src_p.display()))?;
    img.save(dst_p)
        .with_context(|| format!("failed to save image {}", dst_p.display()))?;
    Ok(())
}

fn img_open_rgba(path: &Path) -> Result<image::RgbaImage> {
    let img =
        image::open(path).with_context(|| format!("failed to open image {}", path.display()))?;
    Ok(img.to_rgba8())
}

/// Count the pixels that differ between two images, for example two screenshots. A pixel differs
/// when one of its color or alpha values is more than `fuzz` (0 to 255) apart. When the sizes
/// differ, every pixel that only one image has counts too.
pub fn img_diff(a: impl AsRef<Path>, b: impl AsRef<Path>, fuzz: u8) -> Result<u64> {
    let (x, y) = (img_open_rgba(a.as_ref())?, img_open_rgba(b.as_ref())?);
    let (w, h) = (x.width().min(y.width()), x.height().min(y.height()));
    let all = u64::from(x.width().max(y.width())) * u64::from(x.height().max(y.height()));
    let mut changed = all - u64::from(w) * u64::from(h);
    for py in 0..h {
        for px in 0..w {
            let (p, q) = (x.get_pixel(px, py).0, y.get_pixel(px, py).0);
            if p.iter().zip(q).any(|(c, d)| c.abs_diff(d) > fuzz) {
                changed += 1;
            }
        }
    }
    Ok(changed)
}

/// Join images into one grid image with `columns` per row, for a side by side view. Each cell has
/// the size of the largest image, on a white background. Returns the size of the result.
pub fn img_tile<P: AsRef<Path>>(
    srcs: &[P],
    columns: u32,
    dst: impl AsRef<Path>,
) -> Result<(u32, u32)> {
    let dst_p = dst.as_ref();
    if srcs.is_empty() || columns == 0 {
        bail!("img_tile needs at least one image and one column");
    }
    if check_write_allowed("img_tile", dst_p)? {
        println!(
            "[dry-run] would join {} images -> {}",
            srcs.len(),
            dst_p.display()
        );
        return Ok((0, 0));
    }
    let imgs = srcs
        .iter()
        .map(|p| img_open_rgba(p.as_ref()))
        .collect::<Result<Vec<_>>>()?;
    let cell_w = imgs.iter().map(|i| i.width()).max().unwrap_or(0);
    let cell_h = imgs.iter().map(|i| i.height()).max().unwrap_or(0);
    let cols = columns.min(imgs.len() as u32);
    let rows = (imgs.len() as u32).div_ceil(cols);
    let white = image::Rgba([255; 4]);
    let mut sheet = image::RgbaImage::from_pixel(cell_w * cols, cell_h * rows, white);
    for (i, img) in imgs.iter().enumerate() {
        let (x, y) = (i as u32 % cols * cell_w, i as u32 / cols * cell_h);
        image::imageops::overlay(&mut sheet, img, i64::from(x), i64::from(y));
    }
    ensure_parent(dst_p)?;
    let size = sheet.dimensions();
    let sheet = image::DynamicImage::ImageRgba8(sheet);
    // JPEG has no alpha value.
    let is_jpeg = matches!(
        dst_p.extension().and_then(|e| e.to_str()),
        Some(e) if e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg")
    );
    let saved = if is_jpeg {
        sheet.to_rgb8().save(dst_p)
    } else {
        sheet.save(dst_p)
    };
    saved.with_context(|| format!("failed to save image {}", dst_p.display()))?;
    Ok(size)
}

/// Count pages in a PDF file using pure-Rust `lopdf`.
pub fn pdf_pages(path: impl AsRef<Path>) -> Result<usize> {
    let p = path.as_ref();
    let doc =
        lopdf::Document::load(p).with_context(|| format!("failed to load PDF {}", p.display()))?;
    Ok(doc.get_pages().len())
}

/// Extract text across all pages of a PDF file using pure-Rust `lopdf`.
pub fn pdf_text(path: impl AsRef<Path>) -> Result<String> {
    let p = path.as_ref();
    let doc =
        lopdf::Document::load(p).with_context(|| format!("failed to load PDF {}", p.display()))?;
    let pages: Vec<u32> = doc.get_pages().keys().copied().collect();
    let txt = doc
        .extract_text(&pages)
        .with_context(|| format!("failed to extract PDF text from {}", p.display()))?;
    if txt.trim().is_empty() && !pages.is_empty() {
        eprintln!(
            "note: pdf_text: {} has {} page(s) and no text layer (image only, needs OCR)",
            p.display(),
            pages.len()
        );
    }
    __boiler_record_read(txt.len());
    Ok(txt)
}

/// Convert Markdown (with tables, strikethrough, and task lists) to HTML.
pub fn md_to_html(md: &str) -> String {
    use pulldown_cmark::{html, Options, Parser};
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let parser = Parser::new_ext(md, opts);
    let mut out = String::new();
    html::push_html(&mut out, parser);
    out
}

/// Compute Jaro-Winkler string similarity score in `[0.0, 1.0]`.
pub fn fuzzy_score(a: &str, b: &str) -> f64 {
    strsim::jaro_winkler(a, b)
}

fn encode_qr(data: &str) -> Result<qrcode::QrCode> {
    qrcode::QrCode::new(data.as_bytes()).map_err(|e| anyhow!("failed to encode QR data: {e:?}"))
}

/// Render a QR code as an SVG string.
pub fn qr_svg(data: &str) -> Result<String> {
    Ok(encode_qr(data)?
        .render::<qrcode::render::svg::Color>()
        .build())
}

/// Render a QR code as compact terminal Unicode text.
pub fn qr_text(data: &str) -> Result<String> {
    Ok(encode_qr(data)?
        .render::<qrcode::render::unicode::Dense1x2>()
        .build())
}

/// Compute the next `count` UTC timestamps for a 5-, 6-, or 7-field cron expression.
pub fn cron_next(expr: &str, count: usize) -> Result<Vec<DateTime<Utc>>> {
    use std::str::FromStr as _;
    let trimmed = expr.trim();
    let normalized = if trimmed.split_whitespace().count() == 5 {
        format!("0 {trimmed}")
    } else {
        trimmed.to_string()
    };
    let schedule = cron::Schedule::from_str(&normalized)
        .with_context(|| format!("invalid cron expression `{expr}`"))?;
    Ok(schedule.upcoming(Utc).take(count).collect())
}

/// Decode an unverified JWT token into `(header, payload)` JSON values for debugging.
pub fn jwt_decode(token: &str) -> Result<(Value, Value)> {
    let parts: Vec<&str> = token.trim().split('.').collect();
    if parts.len() != 3 {
        bail!("invalid JWT: expected 3 dot-separated segments");
    }
    let header_bytes = B64_URL_NP
        .decode(parts[0].trim_end_matches('='))
        .context("invalid base64url in JWT header")?;
    let payload_bytes = B64_URL_NP
        .decode(parts[1].trim_end_matches('='))
        .context("invalid base64url in JWT payload")?;
    let header: Value =
        serde_json::from_slice(&header_bytes).context("JWT header is not valid JSON")?;
    let payload: Value =
        serde_json::from_slice(&payload_bytes).context("JWT payload is not valid JSON")?;
    Ok((header, payload))
}

/// Format headers and rows as an aligned Markdown/ASCII table.
pub fn format_table(headers: &[&str], rows: &[Vec<String>]) -> String {
    if headers.is_empty() && rows.is_empty() {
        return String::new();
    }
    let ncols = headers
        .len()
        .max(rows.iter().map(Vec::len).max().unwrap_or(0));
    let mut widths = vec![1usize; ncols];
    for (i, h) in headers.iter().enumerate() {
        widths[i] = widths[i].max(h.chars().count());
    }
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            widths[i] = widths[i].max(cell.chars().count());
        }
    }

    let format_row = |cells: &[String]| -> String {
        let mut line = String::from("|");
        for (i, w) in widths.iter().enumerate() {
            let val = cells.get(i).map(String::as_str).unwrap_or("");
            let pad = w.saturating_sub(val.chars().count());
            line.push(' ');
            line.push_str(val);
            for _ in 0..pad {
                line.push(' ');
            }
            line.push_str(" |");
        }
        line.push('\n');
        line
    };

    let mut out = String::new();
    if !headers.is_empty() {
        let hdr_strings: Vec<String> = headers.iter().map(|s| (*s).to_string()).collect();
        out.push_str(&format_row(&hdr_strings));
        out.push('|');
        for w in &widths {
            out.push(' ');
            for _ in 0..*w {
                out.push('-');
            }
            out.push_str(" |");
        }
        out.push('\n');
    }
    for row in rows {
        out.push_str(&format_row(row));
    }
    out
}

/// Print an aligned Markdown/ASCII table to stdout.
pub fn print_table(headers: &[&str], rows: &[Vec<String>]) {
    print!("{}", format_table(headers, rows));
}

/// Parse a JSON5/JSONC string (comments, trailing commas, unquoted keys) into `serde_json::Value`.
pub fn json5_str(s: &str) -> Result<Value> {
    json5::from_str::<Value>(s).context("failed to parse JSON5")
}

/// Parse a JSON5/JSONC file (such as `tsconfig.json`) into `serde_json::Value`.
pub fn json5_file(path: impl AsRef<Path>) -> Result<Value> {
    let text = read(path)?;
    json5_str(&text)
}

/// Compute `path` relative to `base` (falling back to `path` if no relative path exists).
pub fn rel_path(path: impl AsRef<Path>, base: impl AsRef<Path>) -> PathBuf {
    let p = path.as_ref();
    pathdiff::diff_paths(p, base.as_ref()).unwrap_or_else(|| p.to_path_buf())
}

/// Safely POSIX shell-quote a string argument.
pub fn shell_quote(s: &str) -> String {
    shell_words::quote(s).into_owned()
}

fn strip_think_tags(s: &str) -> String {
    let mut out = s.to_string();
    while let Some(start) = out.find("<think>") {
        if let Some(rel_end) = out[start..].find("</think>") {
            let end = start + rel_end + "</think>".len();
            out.replace_range(start..end, "");
        } else {
            out.truncate(start);
            break;
        }
    }
    out.trim().to_string()
}

/// Query an OpenAI-compatible chat completions endpoint with configurable request options.
/// Control keys in `opts`: `timeout_secs` (default env `BOILER_LOCAL_LLM_TIMEOUT_SECS` or 120),
/// `no_think` (default env `BOILER_LOCAL_LLM_NO_THINK`; sets `think: false` / `chat_template_kwargs.enable_thinking: false` and strips `<think>` blocks),
/// `api_key` (sent as Bearer token), and `messages` (replaces `[system, prompt]`).
/// All other keys (e.g. `temperature`, `max_tokens`, `top_p`, `stop`, `seed`, `response_format`) are merged into the request body.
pub fn local_llm_opts(
    url: &str,
    model: &str,
    system: &str,
    prompt: &str,
    opts: &Value,
) -> Result<String> {
    if is_no_net() {
        bail!("blocked by --no-net: local_llm_opts({url})");
    }
    __boiler_init_tls();
    let opts_obj = opts.as_object();
    let env_timeout = env_var("BOILER_LOCAL_LLM_TIMEOUT_SECS")
        .and_then(|s| s.trim().parse::<u64>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(120);
    let timeout_secs = opts_obj
        .and_then(|m| m.get("timeout_secs"))
        .and_then(|v| v.as_u64())
        .filter(|&n| n > 0)
        .unwrap_or(env_timeout);
    let env_no_think = env_var("BOILER_LOCAL_LLM_NO_THINK")
        .is_some_and(|s| matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"));
    let no_think = opts_obj
        .and_then(|m| m.get("no_think"))
        .and_then(|v| v.as_bool())
        .unwrap_or(env_no_think);
    let api_key = opts_obj
        .and_then(|m| m.get("api_key"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty());

    let mut body = serde_json::Map::new();
    body.insert("model".into(), json!(model));
    let messages = opts_obj
        .and_then(|m| m.get("messages"))
        .filter(|v| v.is_array())
        .cloned()
        .unwrap_or_else(|| {
            json!([
                { "role": "system", "content": system },
                { "role": "user", "content": prompt }
            ])
        });
    body.insert("messages".into(), messages);

    if let Some(m) = opts_obj {
        for (k, v) in m {
            if matches!(
                k.as_str(),
                "timeout_secs" | "no_think" | "api_key" | "messages"
            ) {
                continue;
            }
            body.insert(k.clone(), v.clone());
        }
    }
    if no_think {
        body.insert("think".into(), json!(false));
        let kwargs = body
            .entry("chat_template_kwargs".to_string())
            .or_insert_with(|| json!({}));
        if let Some(km) = kwargs.as_object_mut() {
            km.entry("enable_thinking".to_string())
                .or_insert_with(|| json!(false));
        }
    }

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .context("failed to build HTTP client for local LLM")?;
    let mut req = client.post(url).json(&Value::Object(body));
    if let Some(key) = api_key {
        req = req.bearer_auth(key);
    }
    let resp = req
        .send()
        .with_context(|| {
            format!(
                "could not reach local LLM at {url} (start LM Studio/Ollama or set BOILER_LOCAL_LLM_URL)"
            )
        })?
        .error_for_status()
        .with_context(|| format!("local LLM endpoint {url} returned an error status"))?;
    let val: Value = resp
        .json()
        .context("failed to parse JSON response from local LLM")?;
    let content = val
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .ok_or_else(|| anyhow!("missing choices[0].message.content in local LLM response"))?;
    if no_think {
        Ok(strip_think_tags(&content))
    } else {
        Ok(content)
    }
}

/// Query an OpenAI-compatible local LLM server (LM Studio, Ollama, vLLM) via blocking HTTP.
/// Honors `BOILER_LOCAL_LLM_TIMEOUT_SECS`, `BOILER_LOCAL_LLM_TEMP`, and `BOILER_LOCAL_LLM_NO_THINK`.
pub fn local_llm_with(url: &str, model: &str, system: &str, prompt: &str) -> Result<String> {
    let mut opts = serde_json::Map::new();
    if let Some(temp) = env_var("BOILER_LOCAL_LLM_TEMP").and_then(|s| s.trim().parse::<f64>().ok())
    {
        opts.insert("temperature".into(), json!(temp));
    }
    local_llm_opts(url, model, system, prompt, &Value::Object(opts))
}

/// Query a local LLM using `BOILER_LOCAL_LLM_URL` (default `http://127.0.0.1:1234/v1/chat/completions`) and `BOILER_LOCAL_LLM_MODEL` (default `local-model`).
pub fn local_llm(prompt: &str) -> Result<String> {
    let url = env_var("BOILER_LOCAL_LLM_URL")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "http://127.0.0.1:1234/v1/chat/completions".to_string());
    let model = env_var("BOILER_LOCAL_LLM_MODEL")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "local-model".to_string());
    local_llm_with(&url, &model, "Be concise and direct.", prompt)
}

/// Decode raw bytes using an encoding label (e.g. `"windows-1252"`, `"utf-16le"`, `"shift_jis"`).
pub fn decode_bytes(bytes: &[u8], label: &str) -> Result<String> {
    let enc = encoding_rs::Encoding::for_label(label.as_bytes())
        .ok_or_else(|| anyhow!("unknown encoding label: {label}"))?;
    Ok(enc.decode(bytes).0.into_owned())
}

/// Read a text file with BOM/encoding auto-detection (UTF-8, UTF-16 BOM, or Windows-1252 fallback).
pub fn read_text_auto(path: impl AsRef<Path>) -> Result<String> {
    Ok(decode_text_auto(&read_bytes(path)?))
}

fn decode_text_auto(bytes: &[u8]) -> String {
    if let Some((enc, bom_len)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc.decode(&bytes[bom_len..]).0.into_owned();
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned()
}

/// Count occurrences of multiple literal patterns across `haystack` in one Aho-Corasick pass.
pub fn multi_match_counts(haystack: &str, patterns: &[&str]) -> Result<HashMap<String, usize>> {
    let ac = aho_corasick::AhoCorasick::new(patterns)?;
    let mut counts = HashMap::new();
    for mat in ac.find_iter(haystack) {
        *counts
            .entry(patterns[mat.pattern().as_usize()].to_string())
            .or_insert(0) += 1;
    }
    Ok(counts)
}

/// Return true if IPv4/IPv6 string `ip` belongs to CIDR block `cidr`.
pub fn ip_in_cidr(ip: &str, cidr: &str) -> Result<bool> {
    let addr: std::net::IpAddr = ip
        .trim()
        .parse()
        .with_context(|| format!("invalid IP address: {ip}"))?;
    let net: ipnet::IpNet = cidr
        .trim()
        .parse()
        .with_context(|| format!("invalid CIDR block: {cidr}"))?;
    Ok(net.contains(&addr))
}

fn json_to_minijinja(v: &Value) -> minijinja::Value {
    match v {
        Value::Null => minijinja::Value::from(()),
        Value::Bool(b) => minijinja::Value::from(*b),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                minijinja::Value::from(i)
            } else if let Some(u) = n.as_u64() {
                minijinja::Value::from(u)
            } else {
                minijinja::Value::from(n.as_f64().unwrap_or(0.0))
            }
        }
        Value::String(s) => minijinja::Value::from(s.as_str()),
        Value::Array(arr) => {
            minijinja::Value::from(arr.iter().map(json_to_minijinja).collect::<Vec<_>>())
        }
        Value::Object(map) => minijinja::Value::from_pairs(
            map.iter()
                .map(|(k, val)| (k.as_str(), json_to_minijinja(val))),
        ),
    }
}

/// Render a Jinja2 template (`minijinja`) using a `serde_json::Value` context.
pub fn render_template(template: &str, ctx: &Value) -> Result<String> {
    let mut env = minijinja::Environment::new();
    env.add_template("t", template)?;
    Ok(env.get_template("t")?.render(json_to_minijinja(ctx))?)
}

/// Parse an exact base-10 decimal string into `rust_decimal::Decimal`.
pub fn dec(s: &str) -> Result<Decimal> {
    s.trim()
        .parse::<Decimal>()
        .with_context(|| format!("invalid decimal: {s}"))
}

/// Extract trimmed non-empty text of all elements matching `tag` from an XML document (`roxmltree`).
pub fn xml_texts(xml: &str, tag: &str) -> Result<Vec<String>> {
    let doc = roxmltree::Document::parse(xml).context("failed to parse XML document")?;
    Ok(doc
        .descendants()
        .filter(|n| n.has_tag_name(tag))
        .filter_map(|n| n.text().map(str::trim).filter(|t| !t.is_empty()))
        .map(str::to_string)
        .collect())
}

/// Parse an IANA timezone name (e.g. `"Europe/Berlin"`, `"America/New_York"`).
pub fn parse_tz(name: &str) -> Result<chrono_tz::Tz> {
    name.trim()
        .parse::<chrono_tz::Tz>()
        .map_err(|e| anyhow!("invalid timezone {name}: {e}"))
}

fn bridge_post(endpoint: &str, payload: &Value) -> Result<Value> {
    __boiler_init_tls();
    let url = env_var("BOILER_BRIDGE_URL")
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            anyhow!("BOILER_BRIDGE_URL not set (configure an upstream with `boiler upstream add` or run via `boiler mcp`)")
        })?;
    let token = env_var("BOILER_BRIDGE_TOKEN").unwrap_or_default();
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(60))
        .build()
        .context("failed to build HTTP client for Local Code Mode bridge")?;
    let target = format!("{}{}", url.trim_end_matches('/'), endpoint);
    let mut req = client.post(&target).json(payload);
    if !token.is_empty() {
        req = req.bearer_auth(token);
    }
    let resp = req
        .send()
        .with_context(|| format!("failed to reach Boiler MCP bridge at {target}"))?;
    let status = resp.status();
    let body: Value = resp
        .json()
        .with_context(|| format!("invalid JSON from MCP bridge ({status})"))?;
    if body.get("ok").and_then(|v| v.as_bool()) == Some(true) {
        return Ok(body.get("result").cloned().unwrap_or(Value::Null));
    }
    let err_msg = body
        .get("error")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown MCP bridge error");
    bail!("{err_msg}");
}

/// List configured upstream MCP server names exposed to Local Code Mode.
pub fn mcp_servers() -> Result<Vec<String>> {
    let res = bridge_post("/servers", &json!({}))?;
    Ok(res
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default())
}

/// List or search cached MCP tool schemas on an upstream server (or `""` for all servers).
pub fn mcp_tools(server: &str, query: Option<&str>) -> Result<Vec<Value>> {
    let res = bridge_post("/tools", &json!({ "server": server, "query": query }))?;
    Ok(res.as_array().cloned().unwrap_or_default())
}

fn extract_mcp_text(res: &Value) -> Vec<String> {
    res.get("content")
        .and_then(|c| c.as_array())
        .map(|arr| {
            arr.iter()
                .filter(|item| item.get("type").and_then(|t| t.as_str()) == Some("text"))
                .filter_map(|item| {
                    item.get("text")
                        .and_then(|t| t.as_str())
                        .map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Call an upstream MCP tool and return structured JSON (auto-unwrapping single JSON text blocks).
pub fn mcp_call(server: &str, tool: &str, args: &Value) -> Result<Value> {
    if is_no_net() {
        bail!("blocked by --no-net: mcp_call({server}, {tool})");
    }
    let res = bridge_post(
        "/call",
        &json!({ "server": server, "tool": tool, "arguments": args }),
    )?;
    let texts = extract_mcp_text(&res);
    let joined = texts.join("\n");
    if res.get("isError").and_then(|v| v.as_bool()) == Some(true) {
        let detail = if joined.is_empty() {
            res.to_string()
        } else {
            joined
        };
        bail!("upstream `{server}.{tool}` error: {detail}");
    }
    if let Some(sc) = res.get("structuredContent").filter(|v| !v.is_null()) {
        return Ok(sc.clone());
    }
    if texts.len() == 1 {
        if let Ok(parsed) = serde_json::from_str::<Value>(texts[0].trim()) {
            return Ok(parsed);
        }
    }
    if !joined.is_empty() {
        return Ok(
            json!({ "text": joined, "content": res.get("content").cloned().unwrap_or(json!([])) }),
        );
    }
    Ok(res)
}

/// Call an upstream MCP tool and return its plain-text output.
pub fn mcp_call_text(server: &str, tool: &str, args: &Value) -> Result<String> {
    if is_no_net() {
        bail!("blocked by --no-net: mcp_call_text({server}, {tool})");
    }
    let res = bridge_post(
        "/call",
        &json!({ "server": server, "tool": tool, "arguments": args }),
    )?;
    let texts = extract_mcp_text(&res);
    let joined = texts.join("\n");
    if res.get("isError").and_then(|v| v.as_bool()) == Some(true) {
        let detail = if joined.is_empty() {
            res.to_string()
        } else {
            joined
        };
        bail!("upstream `{server}.{tool}` error: {detail}");
    }
    if !joined.is_empty() {
        return Ok(joined);
    }
    if let Some(sc) = res.get("structuredContent").filter(|v| !v.is_null()) {
        return Ok(serde_json::to_string_pretty(sc)?);
    }
    Ok(serde_json::to_string_pretty(&res)?)
}

/// Persist a JSON value in `.boiler_cache/state/<key>.json` for multi-turn scratchpad state.
pub fn store(key: &str, val: &Value) -> Result<()> {
    let sanitized: String = key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = PathBuf::from(".boiler_cache/state").join(format!("{sanitized}.json"));
    let data = serde_json::to_vec(val)?;
    write(path, data)
}

/// Load a JSON value from `.boiler_cache/state/<key>.json`.
pub fn load(key: &str) -> Result<Value> {
    let sanitized: String = key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = PathBuf::from(".boiler_cache/state").join(format!("{sanitized}.json"));
    json_file(path)
}

/// Deterministic 64-bit FNV-1a hash formatted as 16 lowercase hex chars.
pub fn fnv1a_hex(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in s.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// Execute a binary directly (no shell) and return trimmed stdout, or bail on non-zero exit.
pub fn cmd(prog: &str, args: &[&str]) -> Result<String> {
    if is_read_only() || is_dry_run() {
        bail!("blocked by safety mode: cmd({prog})");
    }
    let out = command(prog)
        .args(args)
        .output()
        .with_context(|| format!("failed to execute `{prog}`"))?;
    if !out.status.success() {
        bail!(
            "`{prog} {}` exited with {}: {}",
            args.join(" "),
            out.status,
            output_tail(&out, 20)
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

/// Execute a binary directly and return `(exit_code, stdout, stderr)`.
pub fn cmd_status(prog: &str, args: &[&str]) -> Result<(i32, String, String)> {
    if is_read_only() || is_dry_run() {
        bail!("blocked by safety mode: cmd_status({prog})");
    }
    let out = command(prog)
        .args(args)
        .output()
        .with_context(|| format!("failed to execute `{prog}`"))?;
    Ok((
        out.status.code().unwrap_or(1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

fn strip_ansi_bytes_for_compact(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0x1b {
            i += 1;
            if i >= bytes.len() {
                break;
            }
            match bytes[i] {
                b'[' => {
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
                _ => i += 1,
            }
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Compact noisy CLI command output by stripping ANSI escapes, CR spinners, progress/hint lines, and >=3 repeated lines.
pub fn cmd_compact(prog: &str, args: &[&str]) -> Result<String> {
    if is_read_only() || is_dry_run() {
        bail!("blocked by safety mode: cmd_compact({prog})");
    }
    let out = command(prog)
        .args(args)
        .output()
        .with_context(|| format!("failed to execute `{prog}`"))?;
    let mut combined = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        bail!(
            "`{prog} {}` exited with {}: {}",
            args.join(" "),
            out.status,
            strip_ansi_bytes_for_compact(stderr.trim())
        );
    }
    if !stderr.is_empty() {
        if !combined.is_empty() && !combined.ends_with('\n') {
            combined.push('\n');
        }
        combined.push_str(&stderr);
    }
    let clean = strip_ansi_bytes_for_compact(&combined);
    let mut result_lines = Vec::new();
    let mut prev: Option<String> = None;
    let mut run = 0usize;
    let flush = |out_v: &mut Vec<String>, p: &Option<String>, r: usize| {
        if r >= 3 {
            out_v.push(format!("  [... repeated {} more times]", r - 1));
        } else if r == 2 {
            if let Some(s) = p {
                out_v.push(s.clone());
            }
        }
    };
    for raw_line in clean.lines() {
        let cr_trimmed = raw_line.trim_end_matches('\r');
        let line = cr_trimmed
            .rsplit_once('\r')
            .map(|(_, t)| t)
            .unwrap_or(cr_trimmed);
        let t = line.trim_start();
        if t.starts_with("Compiling ")
            || t.starts_with("Downloading ")
            || t.starts_with("Downloaded ")
            || t.starts_with("Fresh ")
            || t.starts_with("(use \"git ")
        {
            continue;
        }
        if prev.as_deref() == Some(line) {
            run += 1;
        } else {
            flush(&mut result_lines, &prev, run);
            result_lines.push(line.to_string());
            prev = Some(line.to_string());
            run = 1;
        }
    }
    flush(&mut result_lines, &prev, run);
    Ok(result_lines.join("\n"))
}

/// Walk files matching a glob pattern (e.g. `"src/**/*.rs"` or `"*.json"`), sorted deterministically.
pub fn glob_files(pattern: &str) -> Result<Vec<PathBuf>> {
    let matcher = globset::Glob::new(pattern)
        .with_context(|| format!("invalid glob pattern: {pattern}"))?
        .compile_matcher();

    let norm = pattern.replace('\\', "/");
    let first_meta = norm.find(['*', '?', '[', '{']).unwrap_or(norm.len());
    let prefix = &norm[..first_meta];
    let root_str = if first_meta == norm.len() {
        if Path::new(pattern).is_dir() {
            pattern
        } else {
            Path::new(pattern)
                .parent()
                .and_then(|p| p.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(".")
        }
    } else if let Some(slash) = prefix.rfind('/') {
        let dir = &prefix[..slash];
        if dir.is_empty() && norm.starts_with('/') {
            "/"
        } else if dir.is_empty() {
            "."
        } else {
            dir
        }
    } else {
        "."
    };

    let strip_dot_slash = !pattern.starts_with("./") && !Path::new(pattern).is_absolute();
    let mut hits = Vec::new();
    let mut unread = Unread::new("glob_files");
    let walk = walk_dir(root_str).into_iter();
    for entry in walk.filter_map(|e| unread.keep(e, walkdir::Error::io_error)) {
        if !entry.file_type().is_file() {
            continue;
        }
        let p = entry.path();
        let candidate = if strip_dot_slash {
            p.strip_prefix("./").unwrap_or(p)
        } else {
            p
        };
        if matcher.is_match(candidate) || matcher.is_match(p) {
            hits.push(candidate.to_path_buf());
        }
    }
    unread.print();
    hits.sort();
    Ok(hits)
}

/// Read a UTF-8 file into a `Vec<String>` of lines.
pub fn read_lines(path: impl AsRef<Path>) -> Result<Vec<String>> {
    Ok(read(path)?.lines().map(|l| l.to_string()).collect())
}

/// Pretty-print a JSON value and write it to disk with a trailing newline.
pub fn write_json(path: impl AsRef<Path>, val: &Value) -> Result<()> {
    let mut s = serde_json::to_string_pretty(val)?;
    s.push('\n');
    write(path, s.as_bytes())
}

static REGEX_CACHE: OnceLock<Mutex<AHashMap<String, Regex>>> = OnceLock::new();

/// Compile (and cache process-wide in warm workers) a regular expression.
pub fn regex_cached(pattern: &str) -> Result<Regex> {
    let cache = REGEX_CACHE.get_or_init(|| Mutex::new(AHashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(re) = guard.get(pattern) {
            return Ok(re.clone());
        }
    }
    let compiled = Regex::new(pattern).with_context(|| format!("invalid regex: {pattern}"))?;
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 1024 {
            guard.clear();
        }
        guard.insert(pattern.to_string(), compiled.clone());
    }
    Ok(compiled)
}

/// Pre-monomorphized parallel UTF-8 file reader compiled inside `libboiler_prelude`.
pub fn par_read_files(paths: &[PathBuf]) -> Vec<(PathBuf, String)> {
    let res: Vec<(PathBuf, String)> = paths
        .par_iter()
        .filter_map(|p| fs::read_to_string(p).ok().map(|s| (p.clone(), s)))
        .collect();
    let total: usize = res.iter().map(|(_, s)| s.len()).sum();
    if total > 0 || !res.is_empty() {
        LOCAL_READ_BYTES.fetch_add(total as u64, Ordering::Relaxed);
        LOCAL_READ_FILES.fetch_add(res.len() as u64, Ordering::Relaxed);
    }
    res
}

/// Pre-monomorphized parallel regex match counter using `regex_cached` + `rayon`.
pub fn par_count_regex_matches(paths: &[PathBuf], pattern: &str) -> Result<usize> {
    let re = regex_cached(pattern)?;
    let bytes = AtomicU64::new(0);
    let files_n = AtomicU64::new(0);
    let sum = paths
        .par_iter()
        .map(|p| {
            fs::read_to_string(p)
                .map(|s| {
                    bytes.fetch_add(s.len() as u64, Ordering::Relaxed);
                    files_n.fetch_add(1, Ordering::Relaxed);
                    re.find_iter(&s).count()
                })
                .unwrap_or(0)
        })
        .sum();
    LOCAL_READ_BYTES.fetch_add(bytes.load(Ordering::Relaxed), Ordering::Relaxed);
    LOCAL_READ_FILES.fetch_add(files_n.load(Ordering::Relaxed), Ordering::Relaxed);
    Ok(sum)
}

/// Pre-monomorphized parallel `(path, raw_len, gz_len, sha256_hex)` audit using `zlib-rs` + `sha2`.
/// `gz_len` is `gzip_compress(..).len()` (zlib-rs, level 6), not the `gzip` CLI's byte count.
pub fn par_gzip_sizes(paths: &[PathBuf]) -> Result<Vec<(PathBuf, usize, usize, String)>> {
    let bytes = AtomicU64::new(0);
    let files_n = AtomicU64::new(0);
    let out = paths
        .par_iter()
        .map(|p| {
            let data = fs::read(p).with_context(|| format!("failed to read {}", p.display()))?;
            let raw_len = data.len();
            bytes.fetch_add(raw_len as u64, Ordering::Relaxed);
            files_n.fetch_add(1, Ordering::Relaxed);
            let digest = sha256_hex(&data);
            let gz = gzip_compress(&data)?;
            Ok((p.clone(), raw_len, gz.len(), digest))
        })
        .collect();
    LOCAL_READ_BYTES.fetch_add(bytes.load(Ordering::Relaxed), Ordering::Relaxed);
    LOCAL_READ_FILES.fetch_add(files_n.load(Ordering::Relaxed), Ordering::Relaxed);
    out
}

/// Count frequencies of hashable items into a `HashMap<T, usize>`.
pub fn counter<I, T>(iter: I) -> HashMap<T, usize>
where
    I: IntoIterator<Item = T>,
    T: Eq + std::hash::Hash,
{
    let mut map = HashMap::new();
    for item in iter {
        *map.entry(item).or_insert(0) += 1;
    }
    map
}

/// Load a JSON Lines file into values, parsing lines in parallel. Blank lines are skipped; the
/// first bad line (in file order) fails with `path:LINE: invalid JSON line` (1-based).
pub fn jsonl_file(path: impl AsRef<Path>) -> Result<Vec<Value>> {
    let p = path.as_ref();
    let text = read(p)?;
    let lines: Vec<(usize, &str)> = text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .collect();
    let parsed: Vec<Result<Value>> = lines
        .par_iter()
        .map(|(i, l)| json_line(p, i + 1, l.as_bytes()))
        .collect();
    parsed.into_iter().collect()
}

/// One line of a JSON Lines file. The error names the file and the line.
fn json_line(path: &Path, line_no: usize, line: &[u8]) -> Result<Value> {
    // Some Windows programs put a byte order mark in front of the first line.
    let line = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line);
    serde_json::from_slice(line).map_err(|e| {
        // serde counts from the start of this text, so its "line 1" would mislead.
        let e = e.to_string().replace(" at line 1 column ", " at column ");
        anyhow!("{}:{line_no}: invalid JSON line: {e}", path.display())
    })
}

/// Mean and standard deviation. `ddof` is numpy's delta degrees of freedom: `0` = population
/// std (`np.std` default), `1` = sample std (pandas `.std()`, `statistics.stdev`).
/// Empty input gives NaN mean; `len <= ddof` gives NaN std.
pub fn mean_std(xs: &[f64], ddof: usize) -> (f64, f64) {
    let n = xs.len() as f64;
    let mean = xs.iter().sum::<f64>() / n;
    let ss: f64 = xs.iter().map(|x| (x - mean).powi(2)).sum();
    (mean, (ss / (n - ddof as f64)).sqrt())
}

fn sorted_f64(xs: &[f64]) -> Vec<f64> {
    let mut s = xs.to_vec();
    s.sort_by(f64::total_cmp);
    s
}

/// Percentile `p` (0..=100) with linear interpolation between closest ranks: numpy's default
/// `np.percentile(xs, p)` (method "linear"), same arithmetic. Input need not be sorted.
/// NaN for empty input.
pub fn percentile(xs: &[f64], p: f64) -> f64 {
    let s = sorted_f64(xs);
    if s.is_empty() {
        return f64::NAN;
    }
    let pos = (s.len() - 1) as f64 * (p.clamp(0.0, 100.0) / 100.0);
    let lo = pos.floor() as usize;
    let (a, b) = (s[lo], s[(lo + 1).min(s.len() - 1)]);
    let t = pos - lo as f64;
    if t >= 0.5 {
        b - (b - a) * (1.0 - t)
    } else {
        a + (b - a) * t
    }
}

/// Nearest-rank percentile `p` (0..=100): sorted element number `ceil(p/100 * n)` (1-based,
/// `p = 0` gives the minimum), so the result is always a value from `xs`. NaN for empty input.
pub fn percentile_nearest(xs: &[f64], p: f64) -> f64 {
    let s = sorted_f64(xs);
    if s.is_empty() {
        return f64::NAN;
    }
    let rank = (p.clamp(0.0, 100.0) * s.len() as f64 / 100.0).ceil() as usize;
    s[rank.clamp(1, s.len()) - 1]
}

/// Set `path` (`"table.key"`, `"a.b.key"`, or `"key"` for the root) in a `toml_edit` document
/// without disturbing formatting. An existing value keeps its inline `# comment` and spacing;
/// a new key goes right after the sibling key `after` (if given and present) or at the end of
/// the table (root keys land above the first table header and its leading comments).
/// Missing tables and non-value targets are errors.
pub fn toml_set(
    doc: &mut toml_edit::DocumentMut,
    path: &str,
    value: impl Into<toml_edit::Value>,
    after: Option<&str>,
) -> Result<()> {
    let (table_path, key) = path.rsplit_once('.').unwrap_or(("", path));
    let mut table = doc.as_table_mut();
    for part in table_path.split('.').filter(|s| !s.is_empty()) {
        table = table
            .get_mut(part)
            .and_then(|i| i.as_table_mut())
            .with_context(|| format!("toml_set: no table `{part}` for `{path}`"))?;
    }
    let mut new = value.into();
    if let Some(item) = table.get_mut(key) {
        let old = item
            .as_value_mut()
            .with_context(|| format!("toml_set: `{path}` is a table, not a value"))?;
        *new.decor_mut() = old.decor().clone();
        *old = new;
        return Ok(());
    }
    let keys: Vec<String> = table.iter().map(|(k, _)| k.to_string()).collect();
    let tail: Vec<(toml_edit::Key, toml_edit::Item)> =
        match after.and_then(|a| keys.iter().position(|k| k == a)) {
            Some(pos) => keys[pos + 1..]
                .iter()
                .filter_map(|k| table.remove_entry(k))
                .collect(),
            None => Vec::new(),
        };
    table.insert(key, toml_edit::Item::Value(new));
    for (k, item) in tail {
        table.insert_formatted(&k, item);
    }
    Ok(())
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Render a clean horizontal bar chart as a self-contained SVG string.
pub fn svg_bar_chart(title: &str, items: &[(&str, f64)]) -> String {
    let width = 720usize;
    let pad_top = 56usize;
    let row_h = 34usize;
    let pad_bottom = 24usize;
    let height = pad_top + items.len().max(1) * row_h + pad_bottom;
    let label_x = 18usize;
    let bar_x = 200usize;
    let bar_max_w = 410usize;
    let val_x = bar_x + bar_max_w + 14;

    let max_val = items
        .iter()
        .map(|(_, v)| if v.is_finite() { v.max(0.0) } else { 0.0 })
        .fold(0.0_f64, f64::max)
        .max(1e-9);

    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" width=\"{width}\" height=\"{height}\" font-family=\"ui-sans-serif, -apple-system, sans-serif\">\n\
         <rect width=\"100%\" height=\"100%\" rx=\"8\" fill=\"#faf9f6\"/>\n\
         <text x=\"{label_x}\" y=\"32\" font-size=\"16\" font-weight=\"700\" fill=\"#141413\">{}</text>\n",
        xml_escape(title)
    );

    if items.is_empty() {
        svg.push_str(
            "<text x=\"18\" y=\"76\" font-size=\"13\" fill=\"#57534e\">No data</text>\n</svg>",
        );
        return svg;
    }

    for (idx, (label, val)) in items.iter().enumerate() {
        let v = if val.is_finite() { val.max(0.0) } else { 0.0 };
        let y = pad_top + idx * row_h;
        let bar_w = ((v / max_val) * bar_max_w as f64)
            .round()
            .max(if v > 0.0 { 2.0 } else { 0.0 });
        let val_str = if (v - v.round()).abs() < 1e-6 {
            format!("{:.0}", v)
        } else {
            format!("{:.2}", v)
        };
        svg.push_str(&format!(
            "<text x=\"{label_x}\" y=\"{}\" font-size=\"13\" fill=\"#141413\">{}</text>\n\
             <rect x=\"{bar_x}\" y=\"{}\" width=\"{bar_max_w}\" height=\"18\" rx=\"3\" fill=\"#ece9df\"/>\n\
             <rect x=\"{bar_x}\" y=\"{}\" width=\"{bar_w:.1}\" height=\"18\" rx=\"3\" fill=\"#d9441a\"/>\n\
             <text x=\"{val_x}\" y=\"{}\" font-size=\"12\" font-family=\"ui-monospace, monospace\" font-weight=\"600\" fill=\"#141413\">{val_str}</text>\n",
            y + 15,
            xml_escape(label),
            y + 2,
            y + 2,
            y + 15,
        ));
    }
    svg.push_str("</svg>");
    svg
}

/// Render a multi-series line chart as a self-contained SVG string.
pub fn svg_line_chart(title: &str, series: &[(&str, &[(f64, f64)])]) -> String {
    let width = 720usize;
    let height = 380usize;
    let pl = 64.0_f64;
    let pr = 24.0_f64;
    let pt = 58.0_f64;
    let pb = 48.0_f64;
    let pw = width as f64 - pl - pr;
    let ph = height as f64 - pt - pb;
    let colors = [
        "#d9441a", "#2563eb", "#059669", "#7c3aed", "#b45309", "#0f766e",
    ];

    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut any_pts = false;

    for (_, pts) in series {
        for &(x, y) in *pts {
            if x.is_finite() && y.is_finite() {
                any_pts = true;
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }

    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" width=\"{width}\" height=\"{height}\" font-family=\"ui-sans-serif, -apple-system, sans-serif\">\n\
         <rect width=\"100%\" height=\"100%\" rx=\"8\" fill=\"#faf9f6\"/>\n\
         <text x=\"20\" y=\"32\" font-size=\"16\" font-weight=\"700\" fill=\"#141413\">{}</text>\n",
        xml_escape(title)
    );

    if !any_pts {
        svg.push_str("<text x=\"20\" y=\"76\" font-size=\"13\" fill=\"#57534e\">No series data</text>\n</svg>");
        return svg;
    }

    if (max_x - min_x).abs() < 1e-12 {
        min_x -= 1.0;
        max_x += 1.0;
    }
    if (max_y - min_y).abs() < 1e-12 {
        min_y -= 1.0;
        max_y += 1.0;
    }

    for step in 0..=4 {
        let frac = step as f64 / 4.0;
        let gy = pt + ph * (1.0 - frac);
        let yval = min_y + (max_y - min_y) * frac;
        svg.push_str(&format!(
            "<line x1=\"{pl}\" y1=\"{gy:.1}\" x2=\"{}\" y2=\"{gy:.1}\" stroke=\"#dfdcd3\" stroke-width=\"1\"/>\n\
             <text x=\"{}\" y=\"{:.1}\" text-anchor=\"end\" font-size=\"11\" font-family=\"ui-monospace, monospace\" fill=\"#57534e\">{yval:.2}</text>\n",
            pl + pw,
            pl - 8.0,
            gy + 4.0
        ));
    }

    svg.push_str(&format!(
        "<text x=\"{pl}\" y=\"{}\" font-size=\"11\" font-family=\"ui-monospace, monospace\" fill=\"#57534e\">{min_x:.2}</text>\n\
         <text x=\"{}\" y=\"{}\" text-anchor=\"end\" font-size=\"11\" font-family=\"ui-monospace, monospace\" fill=\"#57534e\">{max_x:.2}</text>\n",
        pt + ph + 20.0,
        pl + pw,
        pt + ph + 20.0
    ));

    for (idx, (name, pts)) in series.iter().enumerate() {
        let color = colors[idx % colors.len()];
        let mut coords = Vec::new();
        for &(x, y) in *pts {
            if !x.is_finite() || !y.is_finite() {
                continue;
            }
            let px = pl + ((x - min_x) / (max_x - min_x)) * pw;
            let py = pt + ph * (1.0 - (y - min_y) / (max_y - min_y));
            coords.push(format!("{px:.1},{py:.1}"));
        }
        if coords.len() == 1 {
            let parts: Vec<&str> = coords[0].split(',').collect();
            svg.push_str(&format!(
                "<circle cx=\"{}\" cy=\"{}\" r=\"4\" fill=\"{color}\"/>\n",
                parts[0], parts[1]
            ));
        } else if !coords.is_empty() {
            svg.push_str(&format!(
                "<polyline fill=\"none\" stroke=\"{color}\" stroke-width=\"2.5\" stroke-linejoin=\"round\" stroke-linecap=\"round\" points=\"{}\"/>\n",
                coords.join(" ")
            ));
        }
        let lx = 220 + idx * 140;
        if lx + 60 < width {
            svg.push_str(&format!(
                "<rect x=\"{lx}\" y=\"21\" width=\"12\" height=\"12\" rx=\"2\" fill=\"{color}\"/>\n\
                 <text x=\"{}\" y=\"31\" font-size=\"12\" fill=\"#141413\">{}</text>\n",
                lx + 17,
                xml_escape(name)
            ));
        }
    }

    svg.push_str("</svg>");
    svg
}

fn mem_worker_mode() -> bool {
    #[cfg(test)]
    if let Some(v) = TEST_WORKER_MODE_OVERRIDE.with(|c| c.get()) {
        return v;
    }
    std::env::var("BOILER_WORKER_MODE").as_deref() == Ok("1")
}

fn sanitize_mem_key(key: &str) -> Result<String> {
    if key.is_empty()
        || key.contains("..")
        || !key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        bail!("invalid session memory key `{key}`");
    }
    Ok(key.to_string())
}

fn mem_session_dir() -> PathBuf {
    #[cfg(test)]
    if let Some(p) = TEST_SESSION_DIR_OVERRIDE.with(|c| c.borrow().clone()) {
        return p;
    }
    env_var("BOILER_SESSION_DIR")
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(".boiler_cache/session"))
}

/// Path, sheet, size, time of change, rows and note.
type LoadedFileEntry = (PathBuf, Option<String>, u64, u128, usize, Option<String>);

static WORKER_KV: OnceLock<Mutex<BTreeMap<String, Vec<u8>>>> = OnceLock::new();
static WORKER_SQL: OnceLock<Mutex<rusqlite::Connection>> = OnceLock::new();
static WORKER_LOADED_FILES: OnceLock<Mutex<HashMap<String, LoadedFileEntry>>> = OnceLock::new();
static WORKER_SQL_ALIASES: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

fn worker_kv() -> &'static Mutex<BTreeMap<String, Vec<u8>>> {
    WORKER_KV.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn worker_loaded_files() -> &'static Mutex<HashMap<String, LoadedFileEntry>> {
    WORKER_LOADED_FILES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn worker_sql_aliases() -> &'static Mutex<HashMap<String, String>> {
    WORKER_SQL_ALIASES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn clear_loaded_file_cache() {
    if let Ok(mut guard) = worker_loaded_files().lock() {
        guard.clear();
    }
}

fn sql_aliases_path() -> PathBuf {
    mem_session_dir().join("sql_aliases.json")
}

/// Not needed in the worker, which keeps the names in memory.
fn lock_sql_aliases() -> Option<fs::File> {
    if mem_worker_mode() {
        return None;
    }
    let list = sql_aliases_path();
    fs::create_dir_all(list.parent()?).ok()?;
    lock_beside(&list)
}

fn load_sql_aliases() -> HashMap<String, String> {
    if mem_worker_mode() {
        return worker_sql_aliases()
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
    }
    let p = sql_aliases_path();
    fs::read(&p)
        .ok()
        .and_then(|b| serde_json::from_slice::<HashMap<String, String>>(&b).ok())
        .unwrap_or_default()
}

fn save_sql_aliases(map: &HashMap<String, String>) {
    if mem_worker_mode() {
        if let Ok(mut g) = worker_sql_aliases().lock() {
            *g = map.clone();
        }
        return;
    }
    let p = sql_aliases_path();
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if map.is_empty() {
        let _ = fs::remove_file(&p);
    } else if let Ok(bytes) = serde_json::to_vec(map) {
        let _ = fs::write(&p, bytes);
    }
}

fn clear_sql_aliases() {
    if mem_worker_mode() {
        if let Ok(mut g) = worker_sql_aliases().lock() {
            g.clear();
        }
    }
    let _ = fs::remove_file(sql_aliases_path());
}

fn strip_known_loader_prefix(raw: &str) -> &str {
    for prefix in [
        "fs:", "text:", "lines:", "pdf:", "docx:", "pptx:", "logs:", "env:", "git:", "symbols:",
        "imports:", "deps:", "schema:",
    ] {
        if let Some(rest) = raw.strip_prefix(prefix) {
            return rest;
        }
    }
    raw
}

fn register_sql_source_aliases(table: &str, raw_spec: &str, sheet: Option<&str>) {
    let trimmed = raw_spec.trim();
    if trimmed.is_empty() || table.is_empty() {
        return;
    }
    let _lock = lock_sql_aliases();
    let mut map = load_sql_aliases();
    let mut insert = |alias: &str| {
        let a = alias.trim();
        if !a.is_empty() && a != table {
            map.insert(a.to_string(), table.to_string());
        }
    };
    insert(trimmed);
    let normalized = trimmed.replace('\\', "/");
    insert(&normalized);
    let stripped = strip_known_loader_prefix(&normalized);
    insert(stripped);

    let (actual_path, spec_sheet) = split_sql_path_and_sheet(Path::new(stripped));
    let actual_str = actual_path.to_string_lossy().replace('\\', "/");
    insert(&actual_str);
    let effective_sheet = sheet.map(str::trim).filter(|s| !s.is_empty()).or_else(|| {
        spec_sheet
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    });

    if let Some(fname) = actual_path.file_name().and_then(|s| s.to_str()) {
        insert(fname);
        if let Some(sh) = effective_sheet {
            insert(&format!("{fname}@{sh}"));
            insert(&format!("{actual_str}@{sh}"));
        }
    }
    if let Some(stem) = actual_path.file_stem().and_then(|s| s.to_str()) {
        if stem != table {
            insert(stem);
        }
    }
    if let Some(sh) = effective_sheet {
        if sh != "*" {
            insert(sh);
            insert(&sh.to_ascii_lowercase());
        }
    }
    save_sql_aliases(&map);
}

fn is_sql_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_sql_source_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'/' | b'-' | b'@' | b'*')
}

/// Rewrite natural file/sheet references in SQL table position (`FROM`/`JOIN`/comma table list)
/// to their loaded SQLite table name, leaving string literals, comments, and real tables intact.
#[doc(hidden)]
pub fn rewrite_mem_sql_aliases(conn: &rusqlite::Connection, sql: &str) -> String {
    let aliases = {
        let _lock = lock_sql_aliases();
        load_sql_aliases()
    };
    if aliases.is_empty() {
        return sql.to_string();
    }
    let existing_tables: HashSet<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type IN ('table', 'view') AND name NOT LIKE 'sqlite_%'")
        .and_then(|mut s| {
            s.query_map([], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .unwrap_or_default()
        .into_iter()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    let attached_dbs: HashSet<String> = conn
        .prepare("PRAGMA database_list")
        .and_then(|mut s| {
            s.query_map([], |r| r.get::<_, String>(1))?
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .unwrap_or_default()
        .into_iter()
        .map(|s| s.to_ascii_lowercase())
        .collect();

    let lookup = |raw_tok: &str| -> Option<String> {
        let lower = raw_tok.to_ascii_lowercase();
        if existing_tables.contains(&lower) {
            return None;
        }
        if let Some((prefix, _)) = raw_tok.split_once('.') {
            if attached_dbs.contains(&prefix.to_ascii_lowercase()) {
                return None;
            }
        }
        if let Some(target) = aliases.get(raw_tok) {
            return Some(target.clone());
        }
        if let Some(target) = aliases.get(&lower) {
            return Some(target.clone());
        }
        let norm = raw_tok.replace('\\', "/");
        if let Some(target) = aliases.get(&norm) {
            return Some(target.clone());
        }
        aliases.get(&norm.to_ascii_lowercase()).cloned()
    };

    let bytes = sql.as_bytes();
    let mut out = String::with_capacity(sql.len());
    let mut i = 0;
    let mut expect_table = false;
    let mut in_from_list = false;

    while i < bytes.len() {
        let b = bytes[i];
        // Line comment `-- ... \n`
        if b == b'-' && i + 1 < bytes.len() && bytes[i + 1] == b'-' {
            let start = i;
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            out.push_str(&sql[start..i]);
            continue;
        }
        // Block comment `/* ... */`
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            if i + 1 < bytes.len() {
                i += 2;
            } else {
                i = bytes.len();
            }
            out.push_str(&sql[start..i]);
            continue;
        }
        // Single-quoted string literal
        if b == b'\'' {
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\'' {
                    i += 1;
                    if i < bytes.len() && bytes[i] == b'\'' {
                        i += 1;
                        continue;
                    }
                    break;
                }
                i += 1;
            }
            out.push_str(&sql[start..i]);
            expect_table = false;
            continue;
        }
        // Whitespace
        if b.is_ascii_whitespace() {
            out.push(b as char);
            i += 1;
            continue;
        }
        // Table-position quoted identifier (`"..."` or `` `...` ``)
        if expect_table && (b == b'"' || b == b'`') {
            let q = b;
            let start = i;
            i += 1;
            let inner_start = i;
            while i < bytes.len() && bytes[i] != q {
                i += 1;
            }
            let inner_end = i;
            if i < bytes.len() {
                i += 1;
            }
            let inner = &sql[inner_start..inner_end];
            if let Some(target) = lookup(inner) {
                out.push_str(&target);
            } else {
                out.push_str(&sql[start..i]);
            }
            expect_table = false;
            continue;
        }
        // Table-position unquoted token (may include `.`, `/`, `-`, `@`, `*`)
        if expect_table && is_sql_source_char(b) {
            let start = i;
            while i < bytes.len() && is_sql_source_char(bytes[i]) {
                // Stop before a `--` comment attached right after an identifier
                if bytes[i] == b'-' && i + 1 < bytes.len() && bytes[i + 1] == b'-' {
                    break;
                }
                i += 1;
            }
            let tok = &sql[start..i];
            if let Some(target) = lookup(tok) {
                out.push_str(&target);
            } else {
                out.push_str(tok);
            }
            expect_table = false;
            continue;
        }
        // Comma inside FROM table list expects another table
        if b == b',' {
            out.push(',');
            i += 1;
            if in_from_list {
                expect_table = true;
            }
            continue;
        }
        // Statement/subquery boundary resets FROM state
        if b == b';' || b == b')' {
            out.push(b as char);
            i += 1;
            expect_table = false;
            in_from_list = false;
            continue;
        }
        // Subquery `FROM (` resets expecting a bare table token
        if b == b'(' {
            out.push('(');
            i += 1;
            expect_table = false;
            in_from_list = false;
            continue;
        }
        // Double-quoted/backtick identifier outside table position
        if b == b'"' || b == b'`' {
            let q = b;
            let start = i;
            i += 1;
            while i < bytes.len() && bytes[i] != q {
                i += 1;
            }
            if i < bytes.len() {
                i += 1;
            }
            out.push_str(&sql[start..i]);
            continue;
        }
        // Word token — detect FROM / JOIN / clause-terminating keywords
        if is_sql_ident_char(b) {
            let start = i;
            while i < bytes.len() && is_sql_ident_char(bytes[i]) {
                i += 1;
            }
            let word = &sql[start..i];
            let upper = word.to_ascii_uppercase();
            if upper == "FROM" || upper == "JOIN" {
                expect_table = true;
                if upper == "FROM" {
                    in_from_list = true;
                }
            } else if matches!(
                upper.as_str(),
                "WHERE"
                    | "ON"
                    | "USING"
                    | "GROUP"
                    | "ORDER"
                    | "HAVING"
                    | "LIMIT"
                    | "UNION"
                    | "INTERSECT"
                    | "EXCEPT"
                    | "SET"
                    | "VALUES"
                    | "OFFSET"
                    | "WINDOW"
            ) {
                expect_table = false;
                in_from_list = false;
            }
            out.push_str(word);
            continue;
        }
        out.push(b as char);
        i += 1;
    }
    out
}

fn strip_windows_verbatim_path(raw: &str) -> String {
    let p = raw.replace('\\', "/");
    if let Some(rest) = p.strip_prefix("//?/UNC/") {
        format!("//{rest}")
    } else if let Some(rest) = p.strip_prefix("//?/") {
        rest.to_string()
    } else {
        p
    }
}

fn sqlite_ro_uri(canon: &Path) -> String {
    let p = strip_windows_verbatim_path(&canon.to_string_lossy());
    let encoded = p
        .replace('%', "%25")
        .replace('?', "%3f")
        .replace('#', "%23");
    if encoded.starts_with("//") {
        format!("file://{encoded}?mode=ro")
    } else if encoded.starts_with('/') {
        format!("file:{encoded}?mode=ro")
    } else {
        format!("file:///{encoded}?mode=ro")
    }
}

fn auto_sql_loader_kind(raw: &str) -> Option<&'static str> {
    let (actual_path, _) = split_sql_path_and_sheet(Path::new(raw.trim()));
    let ext = actual_path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())?;
    match ext.as_str() {
        "pdf" => Some("pdf"),
        "docx" => Some("docx"),
        "pptx" => Some("pptx"),
        "html" | "htm" | "md" => Some("text"),
        "sqlite" | "db" => Some("sqlite"),
        _ => None,
    }
}

fn mem_sql_attach_readonly(table: &str, raw_path: &str) -> Result<(usize, Vec<String>)> {
    validate_sql_ident(table)?;
    let p = Path::new(raw_path.trim());
    let canon = fs::canonicalize(p)
        .with_context(|| format!("failed to stat `{}` for SQLite attach", p.display()))?;
    let uri = sqlite_ro_uri(&canon);
    let escaped_alias = table.replace('"', "\"\"");
    with_mem_conn(|conn| {
        // Skip re-attaching if already attached to the exact same canonical path.
        let already: Option<String> = conn
            .prepare("PRAGMA database_list")
            .and_then(|mut s| {
                let mut rows = s.query([])?;
                while let Some(r) = rows.next()? {
                    let name: String = r.get(1)?;
                    let file: String = r.get(2)?;
                    if name.eq_ignore_ascii_case(table) {
                        return Ok(Some(file));
                    }
                }
                Ok(None)
            })
            .unwrap_or(None);
        let canon_norm = strip_windows_verbatim_path(&canon.to_string_lossy());
        let need_attach = match already {
            Some(existing) if strip_windows_verbatim_path(&existing) == canon_norm => false,
            Some(_) => {
                let _ = conn.execute(&format!("DETACH DATABASE \"{escaped_alias}\""), []);
                true
            }
            None => true,
        };
        if need_attach {
            conn.execute(
                &format!("ATTACH DATABASE ?1 AS \"{escaped_alias}\""),
                [&uri],
            )
            .with_context(|| {
                format!("failed to attach SQLite DB `{}` as `{table}`", p.display())
            })?;
        }
        let tbls: Vec<String> = conn
            .prepare(&format!(
                "SELECT name FROM \"{escaped_alias}\".sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name"
            ))
            .and_then(|mut s| {
                s.query_map([], |r| r.get::<_, String>(0))?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .unwrap_or_default();
        Ok((tbls.len(), tbls))
    })
}

/// Derive SQLite table names for a batch of load specs, resolving collisions when multiple
/// concrete sheets from the same workbook are loaded without explicit `table=` aliases.
#[doc(hidden)]
pub fn derive_sql_table_names(specs: &[Value]) -> Vec<String> {
    let mut names: Vec<String> = specs
        .iter()
        .map(|spec| {
            let explicit = spec
                .get("table")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if let Some(t) = explicit {
                t.to_string()
            } else {
                let path = spec
                    .get("path")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .unwrap_or("data");
                derive_sql_table_name(Path::new(path))
            }
        })
        .collect();

    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for (idx, spec) in specs.iter().enumerate() {
        let explicit = spec
            .get("table")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if explicit.is_some() {
            continue;
        }
        let path = spec
            .get("path")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        let (_, path_sheet) = split_sql_path_and_sheet(Path::new(path));
        let sheet = spec
            .get("sheet")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or(path_sheet);
        if sheet.as_deref().is_some_and(|s| s != "*") {
            groups.entry(names[idx].clone()).or_default().push(idx);
        }
    }

    let mut used: HashSet<String> = names.iter().cloned().collect();
    for (_base, idxs) in groups {
        if idxs.len() < 2 {
            continue;
        }
        for idx in idxs {
            let spec = &specs[idx];
            let path = spec
                .get("path")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            let (_, path_sheet) = split_sql_path_and_sheet(Path::new(path));
            let sheet = spec
                .get("sheet")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .or(path_sheet)
                .unwrap_or_default();
            let mut clean: String = sheet
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '_' {
                        c.to_ascii_lowercase()
                    } else {
                        '_'
                    }
                })
                .collect();
            if clean.is_empty() || clean.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                clean.insert_str(0, "t_");
            }
            let mut candidate = clean.clone();
            let mut n = 2usize;
            while used.contains(&candidate) && candidate != names[idx] {
                candidate = format!("{clean}_{n}");
                n += 1;
            }
            used.insert(candidate.clone());
            names[idx] = candidate;
        }
    }
    names
}

fn with_mem_conn<F, R>(f: F) -> Result<R>
where
    F: FnOnce(&mut rusqlite::Connection) -> Result<R>,
{
    if mem_worker_mode() {
        let mut init_err: Option<anyhow::Error> = None;
        let lock = WORKER_SQL.get_or_init(|| match sqlite_memory() {
            Ok(c) => Mutex::new(c),
            Err(e) => {
                init_err = Some(anyhow!("failed to open in-memory SQLite: {e}"));
                Mutex::new(rusqlite::Connection::open_in_memory().unwrap())
            }
        });
        if let Some(e) = init_err {
            return Err(e);
        }
        let mut conn = lock
            .lock()
            .map_err(|_| anyhow!("session SQLite lock poisoned"))?;
        f(&mut conn)
    } else {
        let dir = mem_session_dir();
        fs::create_dir_all(&dir)?;
        let mut conn = sqlite_open(dir.join("mem.db")).context("failed to open session SQLite")?;
        // Each CLI call opens a new connection, so the session remembers its ATTACHed databases.
        let attached = dir.join("attached.json");
        let before = {
            let _lock = lock_beside(&attached);
            // SQLite does not wait when two calls switch a new file to WAL at the same time: one
            // of them fails with "database is locked".
            conn.execute_batch(
                "PRAGMA journal_mode=WAL; PRAGMA synchronous=OFF; PRAGMA mmap_size=268435456;",
            )?;
            read_session_dbs(&attached)
        };
        let notes = reattach_session_dbs(&conn, &before);
        let res = f(&mut conn);
        remember_session_dbs(&conn, &before, &attached);
        if notes.is_empty() {
            return res;
        }
        let notes = notes.join("\n");
        match res {
            Ok(v) => {
                eprintln!("{notes}");
                Ok(v)
            }
            Err(e) => Err(e.context(notes)),
        }
    }
}

/// A database that a session attached: alias, absolute path, read-only.
type SessionDb = (String, String, bool);

fn read_session_dbs(list: &Path) -> Vec<SessionDb> {
    let bytes = fs::read(list).unwrap_or_default();
    serde_json::from_slice(&bytes).unwrap_or_default()
}

/// Held while a small state file of a session is read or changed, because calls of one session can
/// run at the same time. The lock is a file next to it.
fn lock_beside(list: &Path) -> Option<fs::File> {
    let file = fs::File::create(list.with_extension("lock")).ok()?;
    file.lock().ok()?;
    Some(file)
}

/// Re-attach the databases a disk-backed session remembered.
/// A file that is gone is not attached (SQLite would create an empty one); the returned notes name
/// it, and the session forgets it once this call ends.
fn reattach_session_dbs(conn: &rusqlite::Connection, entries: &[SessionDb]) -> Vec<String> {
    let mut notes = Vec::new();
    for (alias, path, read_only) in entries {
        if !Path::new(path).is_file() {
            notes.push(format!(
                "attached database `{alias}` ({path}) no longer exists: it is not attached and the session forgets it; ATTACH it again once the file is back"
            ));
            continue;
        }
        let target = if *read_only {
            sqlite_ro_uri(Path::new(path))
        } else {
            path.clone()
        };
        if let Err(e) = conn.execute("ATTACH DATABASE ?1 AS ?2", [&target, alias]) {
            notes.push(format!(
                "could not re-attach database `{alias}` ({path}): {e}; the session forgets it"
            ));
        }
    }
    notes
}

/// Save the connection's attached databases (`PRAGMA database_list`, which gives absolute paths)
/// so the next call re-attaches them. In-memory and temporary attachments are not kept. `before`
/// is the list at the start of the call: only what this call changed is saved, so another call
/// of the session that ran meanwhile keeps its databases.
fn remember_session_dbs(conn: &rusqlite::Connection, before: &[SessionDb], list: &Path) {
    let now: Vec<SessionDb> = conn
        .prepare("PRAGMA database_list")
        .and_then(|mut s| {
            s.query_map([], |r| Ok((r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .unwrap_or_default()
        .into_iter()
        .filter(|(name, file)| name != "main" && name != "temp" && !file.is_empty())
        .map(|(name, file)| {
            let ro = conn.is_readonly(name.as_str()).unwrap_or(false);
            (name, file, ro)
        })
        .collect();
    let added: Vec<&SessionDb> = now.iter().filter(|db| !before.contains(db)).collect();
    let gone: Vec<&SessionDb> = before.iter().filter(|db| !now.contains(db)).collect();
    if added.is_empty() && gone.is_empty() {
        return;
    }
    let _lock = lock_beside(list);
    let mut dbs = read_session_dbs(list);
    dbs.retain(|db| !gone.contains(&db) && !added.iter().any(|new| new.0 == db.0));
    dbs.extend(added.into_iter().cloned());
    if dbs.is_empty() {
        let _ = fs::remove_file(list);
    } else if let Ok(json) = serde_json::to_vec(&dbs) {
        let _ = fs::write(list, json);
    }
}

/// Store raw bytes in the live session KV store (RAM in worker mode, mmap/file-backed across CLI turns).
pub fn mem_bytes_set(key: &str, data: &[u8]) -> Result<()> {
    let k = sanitize_mem_key(key)?;
    if mem_worker_mode() {
        let mut guard = worker_kv()
            .lock()
            .map_err(|_| anyhow!("session KV lock poisoned"))?;
        guard.insert(k, data.to_vec());
        return Ok(());
    }
    let path = mem_session_dir().join("kv").join(format!("{k}.bin"));
    write(path, data)
}

/// Retrieve raw bytes from the live session KV store.
pub fn mem_bytes_get(key: &str) -> Result<Vec<u8>> {
    let k = sanitize_mem_key(key)?;
    if mem_worker_mode() {
        let guard = worker_kv()
            .lock()
            .map_err(|_| anyhow!("session KV lock poisoned"))?;
        return guard.get(&k).cloned().ok_or_else(|| {
            let mut keys: Vec<&String> = guard.keys().collect();
            keys.sort();
            let keys: Vec<&str> = keys.iter().take(20).map(|s| s.as_str()).collect();
            let keys = if keys.is_empty() {
                "none".to_string()
            } else {
                keys.join(", ")
            };
            anyhow!("session key `{k}` not found; keys: {keys}")
        });
    }
    let path = mem_session_dir().join("kv").join(format!("{k}.bin"));
    read_bytes(path)
}

/// Store a JSON value in the live session store.
pub fn mem_set(key: &str, val: &Value) -> Result<()> {
    let bytes = serde_json::to_vec(val)?;
    mem_bytes_set(key, &bytes)
}

/// Retrieve a JSON value from the live session store.
pub fn mem_get(key: &str) -> Result<Value> {
    let bytes = mem_bytes_get(key)?;
    serde_json::from_slice(&bytes).with_context(|| format!("invalid JSON at session key `{key}`"))
}

/// Memory-map a binary session key cleanly via `memmap2::Mmap`.
pub fn mem_mmap(key: &str) -> Result<memmap2::Mmap> {
    let k = sanitize_mem_key(key)?;
    let path = mem_session_dir().join("kv").join(format!("{k}.bin"));
    if mem_worker_mode() {
        let bytes = mem_bytes_get(&k)?;
        write(&path, &bytes)?;
    }
    mmap_file(path)
}

/// List all keys currently stored in the live session KV store.
pub fn mem_keys() -> Result<Vec<String>> {
    if mem_worker_mode() {
        let guard = worker_kv()
            .lock()
            .map_err(|_| anyhow!("session KV lock poisoned"))?;
        return Ok(guard.keys().cloned().collect());
    }
    let kv_dir = mem_session_dir().join("kv");
    if !kv_dir.exists() {
        return Ok(Vec::new());
    }
    let mut keys = Vec::new();
    for e in fs::read_dir(kv_dir)?.flatten() {
        let p = e.path();
        if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("bin") {
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                keys.push(stem.to_string());
            }
        }
    }
    keys.sort();
    Ok(keys)
}

/// Remove a key from the live session KV store. Returns `true` if it existed.
pub fn mem_rm(key: &str) -> Result<bool> {
    let k = sanitize_mem_key(key)?;
    if mem_worker_mode() {
        let mut guard = worker_kv()
            .lock()
            .map_err(|_| anyhow!("session KV lock poisoned"))?;
        return Ok(guard.remove(&k).is_some());
    }
    let path = mem_session_dir().join("kv").join(format!("{k}.bin"));
    if path.exists() {
        fs::remove_file(path)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Clear all KV entries and user tables in the live session store.
pub fn mem_clear() -> Result<()> {
    clear_loaded_file_cache();
    clear_sql_aliases();
    if mem_worker_mode() {
        if let Ok(mut guard) = worker_kv().lock() {
            guard.clear();
        }
        let mut conn = sqlite_memory()?;
        let lock = WORKER_SQL.get_or_init(|| Mutex::new(sqlite_memory().unwrap()));
        if let Ok(mut sql_guard) = lock.lock() {
            std::mem::swap(&mut *sql_guard, &mut conn);
        }
    }
    let dir = mem_session_dir();
    if dir.exists() {
        let _ = fs::remove_dir_all(&dir);
    }
    Ok(())
}

/// Execute one or more SQL statements against the live session SQLite database, returning affected rows.
pub fn mem_sql_exec(sql: &str) -> Result<usize> {
    clear_loaded_file_cache();
    with_mem_conn(|conn| {
        let before = conn.total_changes();
        conn.execute_batch(sql)
            .map_err(|e| sql_error(conn, "mem_sql_exec", sql, e))?;
        let after = conn.total_changes();
        Ok(after.saturating_sub(before) as usize)
    })
}

/// `boiler mem sql` / MCP `boiler_mem`: run `sql` statement by statement, split by SQLite itself
/// (a `;` inside a string literal, comment or trigger body stays in its statement). Returns
/// `{"rows": [...]}` from the last statement that produces a result set, or `{"affected": n}`
/// (rows changed by the whole batch) when no statement does.
#[doc(hidden)]
pub fn mem_sql_run(sql: &str) -> Result<Value> {
    use rusqlite::fallible_iterator::FallibleIterator;
    let mut wrote = false;
    let res = with_mem_conn(|conn| {
        let conn: &rusqlite::Connection = conn;
        let rewritten = rewrite_mem_sql_aliases(conn, sql);
        let err = |e| sql_error(conn, "mem sql", &rewritten, e);
        let before = conn.total_changes();
        let mut last_rows = None;
        let mut batch = rusqlite::Batch::new(conn, &rewritten);
        while let Some(mut stmt) = batch.next().map_err(err)? {
            wrote |= !stmt.readonly();
            if stmt.column_count() == 0 {
                stmt.execute([]).map_err(err)?;
                continue;
            }
            let cols: Vec<String> = stmt.column_names().map(str::to_string).collect();
            let mut out = Vec::new();
            let mut rows = stmt.query([]).map_err(err)?;
            while let Some(row) = rows.next().map_err(err)? {
                let mut obj = serde_json::Map::with_capacity(cols.len());
                for (idx, name) in cols.iter().enumerate() {
                    obj.insert(name.clone(), sqlite_val_to_json(row.get_ref(idx)?));
                }
                out.push(Value::Object(obj));
            }
            last_rows = Some(out);
        }
        Ok(match last_rows {
            Some(rows) => serde_json::json!({ "rows": rows }),
            None => serde_json::json!({ "affected": conn.total_changes().saturating_sub(before) }),
        })
    });
    // A write may replace a table loaded from a file, so the next load re-reads it.
    if wrote {
        clear_loaded_file_cache();
    }
    res
}

fn sqlite_val_to_json(v: rusqlite::types::ValueRef<'_>) -> Value {
    match v {
        rusqlite::types::ValueRef::Null => Value::Null,
        rusqlite::types::ValueRef::Integer(i) => serde_json::json!(i),
        rusqlite::types::ValueRef::Real(f) => serde_json::Number::from_f64(f)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        rusqlite::types::ValueRef::Text(b) => {
            Value::String(String::from_utf8_lossy(b).into_owned())
        }
        rusqlite::types::ValueRef::Blob(b) => Value::String(b64_encode(b)),
    }
}

/// `{what} failed: <SQLite reason>`, then the statement (cut at 300 chars), plus the tables when a
/// table or column is unknown.
fn sql_error(
    conn: &rusqlite::Connection,
    what: &str,
    sql: &str,
    e: rusqlite::Error,
) -> anyhow::Error {
    // A prepare error names the failing statement itself (one statement of a batch).
    let (reason, sql) = match &e {
        rusqlite::Error::SqlInputError {
            msg, sql, offset, ..
        } => (format!("{msg} at offset {offset}"), sql.as_str()),
        _ => (e.to_string(), sql),
    };
    let mut msg = format!("{what} failed: {reason}");
    if reason.contains("aggregate functions are not allowed in the GROUP BY")
        && regex_cached(r"(?i)\bGROUP\s+BY\s+\d").is_ok_and(|re| re.is_match(sql))
    {
        msg.push_str(" (`GROUP BY n` means the n-th select column, which here is an aggregate)");
    }
    msg.push_str(&format!("\nsql: {}", cut_chars(sql.trim(), 300)));
    if reason.contains("no such table") || reason.contains("no such column") {
        let names: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
            .and_then(|mut s| s.query_map([], |r| r.get(0))?.collect())
            .unwrap_or_default();
        // A session can have very many tables: the columns only of those that the query names, or
        // of all when they are few.
        let few = names.len() <= 3;
        let (named, others): (Vec<String>, Vec<String>) = names.into_iter().partition(|t| {
            let word = format!(r"(?i)(?:^|\W){}(?:\W|$)", regex::escape(t));
            few || Regex::new(&word).is_ok_and(|re| re.is_match(sql))
        });
        let with_columns = |t: &String| {
            let cols = sqlite_table_columns(conn, t).map_or(Vec::new(), |(_, c)| c);
            format!("{t}({})", cols.join(", "))
        };
        let named = named
            .iter()
            .map(with_columns)
            .collect::<Vec<_>>()
            .join("; ");
        let others = cut_chars(&others.join(", "), 600);
        msg.push_str(&match (named.is_empty(), others.is_empty()) {
            (true, true) => "\nno tables loaded (pass `path`/`load`)".to_string(),
            (true, false) => format!("\ntables: {others}"),
            (false, true) => format!("\ntables: {named}"),
            (false, false) => format!("\ntables: {named}\nother tables: {others}"),
        });
    }
    anyhow!(msg)
}

/// Run a SQL query against the live session SQLite database and return rows as JSON objects.
pub fn mem_sql_query(sql: &str) -> Result<Vec<Value>> {
    with_mem_conn(|conn| {
        let rewritten = rewrite_mem_sql_aliases(conn, sql);
        let err = |e| sql_error(conn, "mem_sql_query", &rewritten, e);
        let mut stmt = conn.prepare(&rewritten).map_err(err)?;
        let col_names: Vec<String> = stmt.column_names().map(str::to_string).collect();
        let mut rows_out = Vec::new();
        let mut rows = stmt.query([]).map_err(err)?;
        while let Some(row) = rows.next().map_err(err)? {
            let mut obj = serde_json::Map::with_capacity(col_names.len());
            for (idx, name) in col_names.iter().enumerate() {
                let val_ref = row.get_ref(idx)?;
                obj.insert(name.clone(), sqlite_val_to_json(val_ref));
            }
            rows_out.push(Value::Object(obj));
        }
        Ok(rows_out)
    })
}

fn validate_sql_ident(name: &str) -> Result<()> {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        bail!("SQL identifier must not be empty");
    };
    if !(first.is_ascii_alphabetic() || first == '_')
        || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        bail!("invalid SQL identifier `{name}` (expected [A-Za-z_][A-Za-z0-9_]*)");
    }
    Ok(())
}

fn sanitize_sql_columns(headers: &[String]) -> Vec<String> {
    let mut used = HashSet::new();
    let mut cols = Vec::with_capacity(headers.len());
    for (idx, raw) in headers.iter().enumerate() {
        let mut clean: String = raw
            .trim()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        if clean.is_empty() || clean.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            clean = format!("col_{idx}");
        }
        let base = clean.clone();
        let mut suffix = 1usize;
        while !used.insert(clean.clone()) {
            suffix += 1;
            clean = format!("{base}_{suffix}");
        }
        cols.push(clean);
    }
    cols
}

fn parse_csv_cell_value(raw: &str) -> rusqlite::types::Value {
    let s = raw.trim();
    if s.is_empty() {
        return rusqlite::types::Value::Null;
    }
    let digits_part = s
        .strip_prefix('-')
        .or_else(|| s.strip_prefix('+'))
        .unwrap_or(s);
    let has_leading_zero_int = digits_part.len() > 1
        && digits_part.starts_with('0')
        && digits_part.as_bytes()[1].is_ascii_digit();
    if !has_leading_zero_int {
        if let Ok(i) = s.parse::<i64>() {
            return rusqlite::types::Value::Integer(i);
        }
        if let Ok(x) = s.parse::<f64>() {
            if x.is_finite() {
                return rusqlite::types::Value::Real(x);
            }
        }
    }
    rusqlite::types::Value::Text(raw.to_string())
}

fn insert_tabular_rows(table: &str, cols: &[String], data_rows: &[Vec<String>]) -> Result<usize> {
    if cols.is_empty() {
        bail!("tabular file has no header columns");
    }
    with_mem_conn(|conn| {
        let col_defs: Vec<String> = cols.iter().map(|c| format!("\"{c}\"")).collect();
        let placeholders: Vec<&str> = cols.iter().map(|_| "?").collect();
        let ddl = format!(
            "DROP TABLE IF EXISTS \"{table}\"; CREATE TABLE \"{table}\" ({});",
            col_defs.join(", ")
        );
        let insert_sql = format!(
            "INSERT INTO \"{table}\" ({}) VALUES ({})",
            col_defs.join(", "),
            placeholders.join(", ")
        );

        conn.execute_batch(&ddl)?;
        conn.execute_batch("BEGIN IMMEDIATE;")?;
        let mut count = 0usize;
        let res: Result<()> = (|| {
            let mut stmt = conn.prepare(&insert_sql)?;
            let mut params: Vec<rusqlite::types::Value> = Vec::with_capacity(cols.len());
            for row in data_rows {
                params.clear();
                for c_idx in 0..cols.len() {
                    let cell = row.get(c_idx).map(String::as_str).unwrap_or("");
                    params.push(parse_csv_cell_value(cell));
                }
                stmt.execute(rusqlite::params_from_iter(params.iter()))?;
                count += 1;
            }
            Ok(())
        })();
        if let Err(e) = res {
            let _ = conn.execute_batch("ROLLBACK;");
            return Err(e);
        }
        conn.execute_batch("COMMIT;")?;
        Ok(count)
    })
}

/// Bulk-load a CSV or TSV file (with header row and automatic numeric typing) into a session SQLite table inside one transaction.
/// The separator is found as in `csv_rows`. Values of a row that is longer than the header are in the
/// column `_extra`, and a line on stderr says so.
pub fn mem_sql_load_csv(table: &str, path: impl AsRef<Path>) -> Result<usize> {
    let (count, note) = mem_sql_load_csv_filtered(table, path, None)?;
    print_load_note(table, note);
    Ok(count)
}

/// A script gets only the row count of a load, so what it has to know about the data goes to stderr.
fn print_load_note(table: &str, note: Option<String>) {
    if let Some(note) = note {
        eprintln!("boiler: table `{table}`: {note}");
    }
}

fn mem_sql_load_csv_filtered(
    table: &str,
    path: impl AsRef<Path>,
    filter_regex: Option<&str>,
) -> Result<(usize, Option<String>)> {
    validate_sql_ident(table)?;
    let p = path.as_ref();
    let text = read_text_auto(p)?;
    let is_tsv = p
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("tsv"));
    let (rows, note) = parse_delimited(&text, is_tsv)?;
    if rows.is_empty() {
        bail!("CSV/TSV file is empty");
    }
    let cols = sanitize_sql_columns(&rows[0]);
    let filtered: Vec<Vec<String>>;
    let mut data = &rows[1..];
    if let Some(pat) = filter_regex.map(str::trim).filter(|s| !s.is_empty()) {
        let re = regex_cached(pat)?;
        filtered = data
            .par_iter()
            .filter(|r| re.is_match(&r.join(",")))
            .cloned()
            .collect();
        data = &filtered;
    }
    let count = insert_tabular_rows(table, &cols, data)?;
    let notes = [note, comma_number_note(&cols, data)];
    let notes: Vec<String> = notes.into_iter().flatten().collect();
    Ok((count, Some(notes.join(" ")).filter(|n| !n.is_empty())))
}

/// SQLite keeps `1.234,56` as text, and SUM reads only the part before the comma. The note names
/// the columns in which most values are numbers, and some of them with a comma.
fn comma_number_note(cols: &[String], data: &[Vec<String>]) -> Option<String> {
    let is_number = |v: &str| {
        v.starts_with(|c: char| c.is_ascii_digit() || "+-".contains(c))
            && v.bytes()
                .all(|b| b.is_ascii_digit() || b".,+-".contains(&b))
    };
    let has_comma_numbers = |at: usize| {
        let values = || data.iter().filter_map(|r| r.get(at)).map(|v| v.trim());
        if !values().any(|v| v.contains(',')) {
            return false;
        }
        let (mut filled, mut numbers, mut commas) = (0, 0, 0);
        for v in values().filter(|v| !v.is_empty()) {
            // Without a unit, as in `3,50 €`.
            let number = v.trim_end_matches(|c: char| !c.is_ascii_digit());
            filled += 1;
            if is_number(number) {
                numbers += 1;
                commas += usize::from(number.contains(','));
            }
            if filled == 100 && 2 * numbers <= filled {
                return false; // a column of text
            }
        }
        commas > 0 && 2 * numbers > filled
    };
    let found: Vec<&str> = (0..cols.len())
        .into_par_iter()
        .filter(|at| has_comma_numbers(*at))
        .map(|at| cols[at].as_str())
        .collect();
    let first = found.first()?;
    let more = match found.len() {
        0..=5 => String::new(),
        n => format!(" and {} more", n - 5),
    };
    Some(format!(
        "Numbers with a comma are text, and SUM reads only the part before the comma: `{}`{more}. For a decimal comma use SUM(REPLACE(REPLACE({first}, '.', ''), ',', '.')), else SUM(REPLACE({first}, ',', '')).",
        found[..found.len().min(5)].join("`, `")
    ))
}

/// The rows of a CSV or TSV text with the header, as the SQL loader stores them, and what to know
/// about them (see `csv_table`).
fn parse_delimited(text: &str, is_tsv: bool) -> Result<(Vec<Vec<String>>, Option<String>)> {
    if !is_tsv {
        let (rows, sep) = csv_parse(text);
        return Ok(csv_table(rows, sep));
    }
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(b'\t')
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes());
    let mut out = Vec::new();
    for rec in rdr.records() {
        let rec = rec.context("invalid TSV row")?;
        out.push(rec.iter().map(str::to_string).collect());
    }
    Ok(csv_table(out, '\t'))
}

fn json_to_rusqlite_value(v: &Value) -> rusqlite::types::Value {
    match v {
        Value::Null => rusqlite::types::Value::Null,
        Value::Bool(b) => rusqlite::types::Value::Integer(if *b { 1 } else { 0 }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                rusqlite::types::Value::Integer(i)
            } else if let Some(f) = n.as_f64() {
                rusqlite::types::Value::Real(f)
            } else {
                rusqlite::types::Value::Text(n.to_string())
            }
        }
        Value::String(s) => rusqlite::types::Value::Text(s.clone()),
        other => rusqlite::types::Value::Text(other.to_string()),
    }
}

fn insert_json_objects(table: &str, maps: &[serde_json::Map<String, Value>]) -> Result<usize> {
    let mut key_set = BTreeSet::new();
    for map in maps {
        for k in map.keys() {
            key_set.insert(k.clone());
        }
    }
    if key_set.is_empty() {
        key_set.insert("_raw".to_string());
    }
    let keys: Vec<String> = key_set.into_iter().collect();

    with_mem_conn(|conn| {
        let col_defs: Vec<String> = keys
            .iter()
            .map(|c| format!("\"{}\"", c.replace('"', "\"\"")))
            .collect();
        let placeholders: Vec<&str> = keys.iter().map(|_| "?").collect();
        let ddl = format!(
            "DROP TABLE IF EXISTS \"{table}\"; CREATE TABLE \"{table}\" ({});",
            col_defs.join(", ")
        );
        let insert_sql = format!(
            "INSERT INTO \"{table}\" ({}) VALUES ({})",
            col_defs.join(", "),
            placeholders.join(", ")
        );

        conn.execute_batch(&ddl)?;
        conn.execute_batch("BEGIN IMMEDIATE;")?;
        let mut count = 0usize;
        let res: Result<()> = (|| {
            let mut stmt = conn.prepare(&insert_sql)?;
            let mut params: Vec<rusqlite::types::Value> = Vec::with_capacity(keys.len());
            for map in maps {
                params.clear();
                for k in &keys {
                    params.push(
                        map.get(k)
                            .map(json_to_rusqlite_value)
                            .unwrap_or(rusqlite::types::Value::Null),
                    );
                }
                stmt.execute(rusqlite::params_from_iter(params.iter()))?;
                count += 1;
            }
            Ok(())
        })();
        if let Err(e) = res {
            let _ = conn.execute_batch("ROLLBACK;");
            return Err(e);
        }
        conn.execute_batch("COMMIT;")?;
        Ok(count)
    })
}

/// Bulk-load a JSONL file into a session SQLite table inside one transaction (parallel mmap JSON parse).
pub fn mem_sql_load_jsonl(table: &str, path: impl AsRef<Path>) -> Result<usize> {
    mem_sql_load_jsonl_filtered(table, path, None)
}

fn mem_sql_load_jsonl_filtered(
    table: &str,
    path: impl AsRef<Path>,
    filter_regex: Option<&str>,
) -> Result<usize> {
    validate_sql_ident(table)?;
    let p = path.as_ref();
    let re_opt = match filter_regex.map(str::trim).filter(|s| !s.is_empty()) {
        Some(pat) => Some(regex_cached(pat)?),
        None => None,
    };
    let meta = fs::metadata(p).with_context(|| format!("failed to stat {}", p.display()))?;
    if meta.len() == 0 {
        return insert_json_objects(table, &[]);
    }
    let mapped = mmap_file(p).ok();
    let fallback_bytes = if mapped.is_none() {
        Some(read_bytes(p)?)
    } else {
        None
    };
    let raw_bytes: &[u8] = match (&mapped, &fallback_bytes) {
        (Some(m), _) => &m[..],
        (None, Some(v)) => v.as_slice(),
        _ => &[],
    };
    let lines: Vec<(usize, &[u8])> = raw_bytes
        .split(|&b| b == b'\n')
        .map(|l| l.strip_suffix(b"\r").unwrap_or(l).trim_ascii())
        .enumerate()
        .filter(|(_, l)| !l.is_empty())
        .collect();
    // All results first: the error is then the first bad line of the file, not of any thread.
    let parsed: Vec<Result<Option<serde_json::Map<String, Value>>>> = lines
        .par_iter()
        .map(|(i, line)| {
            if let Some(ref re) = re_opt {
                if let Ok(s) = std::str::from_utf8(line) {
                    if !re.is_match(s) {
                        return Ok(None);
                    }
                }
            }
            match json_line(p, i + 1, line)? {
                Value::Object(map) => Ok(Some(map)),
                _ => bail!(
                    "{}:{}: expected a JSON object in each line",
                    p.display(),
                    i + 1
                ),
            }
        })
        .collect();
    let maps: Vec<Option<serde_json::Map<String, Value>>> =
        parsed.into_iter().collect::<Result<_>>()?;
    let maps: Vec<_> = maps.into_iter().flatten().collect();
    insert_json_objects(table, &maps)
}

/// Bulk-load an Excel sheet (`sheet = None` uses the first sheet) into a session SQLite table inside one transaction.
pub fn mem_sql_load_xlsx(
    table: &str,
    path: impl AsRef<Path>,
    sheet: Option<&str>,
) -> Result<usize> {
    validate_sql_ident(table)?;
    let p = path.as_ref();
    let trimmed_sheet = sheet.map(str::trim).filter(|s| !s.is_empty());
    if trimmed_sheet == Some("*") {
        let sheets = xlsx_sheets(p)?;
        if sheets.is_empty() {
            bail!("workbook {} has no worksheets", p.display());
        }
        let mut all_cols: Vec<String> = vec!["_sheet".to_string()];
        let mut per_sheet: Vec<(String, Vec<String>, Vec<Vec<String>>)> = Vec::new();
        for s_name in sheets {
            let rows = xlsx_rows(p, &s_name)?;
            if rows.is_empty() || rows[0].is_empty() {
                continue;
            }
            let raw_cols = sanitize_sql_columns(&rows[0]);
            let s_cols: Vec<String> = raw_cols
                .into_iter()
                .map(|c| {
                    if c == "_sheet" {
                        "sheet_col".to_string()
                    } else {
                        c
                    }
                })
                .collect();
            for c in &s_cols {
                if !all_cols.iter().any(|existing| existing == c) {
                    all_cols.push(c.clone());
                }
            }
            per_sheet.push((s_name, s_cols, rows[1..].to_vec()));
        }
        if per_sheet.is_empty() {
            bail!("workbook {} has no non-empty worksheets", p.display());
        }
        let mut combined_rows: Vec<Vec<String>> = Vec::new();
        for (s_name, s_cols, data_rows) in per_sheet {
            let col_positions: Vec<usize> = s_cols
                .iter()
                .filter_map(|c| all_cols.iter().position(|ac| ac == c))
                .collect();
            for row in data_rows {
                let mut aligned = vec![String::new(); all_cols.len()];
                aligned[0] = s_name.clone();
                for (src_idx, dst_idx) in col_positions.iter().copied().enumerate() {
                    if let Some(cell) = row.get(src_idx) {
                        aligned[dst_idx] = cell.clone();
                    }
                }
                combined_rows.push(aligned);
            }
        }
        return insert_tabular_rows(table, &all_cols, &combined_rows);
    }

    let chosen_sheet = match trimmed_sheet {
        Some(s) => s.to_string(),
        None => {
            let sheets = xlsx_sheets(p)?;
            sheets
                .into_iter()
                .next()
                .ok_or_else(|| anyhow!("workbook {} has no worksheets", p.display()))?
        }
    };
    let rows = xlsx_rows(p, &chosen_sheet)?;
    if rows.is_empty() {
        bail!("worksheet `{chosen_sheet}` in {} is empty", p.display());
    }
    let cols = sanitize_sql_columns(&rows[0]);
    insert_tabular_rows(table, &cols, &rows[1..])
}

fn split_sql_path_and_sheet(raw: &Path) -> (PathBuf, Option<String>) {
    let s = raw.to_string_lossy();
    if let Some((left, right)) = s.rsplit_once('@') {
        let low = left.to_ascii_lowercase();
        if (low.ends_with(".xlsx")
            || low.ends_with(".xls")
            || low.ends_with(".ods")
            || low.ends_with(".json")
            || low.ends_with(".yaml")
            || low.ends_with(".yml")
            || low.ends_with(".toml"))
            && !right.trim().is_empty()
        {
            return (PathBuf::from(left), Some(right.to_string()));
        }
    }
    (raw.to_path_buf(), None)
}

fn expand_sql_path_spec(spec: &str) -> Result<Vec<PathBuf>> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        bail!("empty directory/glob path spec");
    }
    let has_glob = trimmed.contains('*') || trimmed.contains('?') || trimmed.contains('[');
    let mut files: Vec<PathBuf> = if has_glob {
        glob_files(trimmed)?
            .into_iter()
            .filter(|p| p.is_file())
            .collect()
    } else {
        let p = Path::new(trimmed);
        if p.is_dir() {
            walk_files(p, &[])
        } else if p.is_file() {
            vec![p.to_path_buf()]
        } else {
            bail!("SQL loader path `{trimmed}` not found");
        }
    };
    files.sort();
    Ok(files)
}

fn bulk_insert_sqlite_rows(
    table: &str,
    cols: &[&str],
    rows: &[Vec<rusqlite::types::Value>],
) -> Result<usize> {
    with_mem_conn(|conn| {
        let col_defs: Vec<String> = cols.iter().map(|c| format!("\"{c}\"")).collect();
        let placeholders: Vec<&str> = cols.iter().map(|_| "?").collect();
        let ddl = format!(
            "DROP TABLE IF EXISTS \"{table}\"; CREATE TABLE \"{table}\" ({});",
            col_defs.join(", ")
        );
        let insert_sql = format!(
            "INSERT INTO \"{table}\" ({}) VALUES ({})",
            col_defs.join(", "),
            placeholders.join(", ")
        );

        conn.execute_batch(&ddl)?;
        conn.execute_batch("BEGIN IMMEDIATE;")?;
        let mut count = 0usize;
        let res: Result<()> = (|| {
            let mut stmt = conn.prepare(&insert_sql)?;
            for row in rows {
                stmt.execute(rusqlite::params_from_iter(row.iter()))?;
                count += 1;
            }
            Ok(())
        })();
        if let Err(e) = res {
            let _ = conn.execute_batch("ROLLBACK;");
            return Err(e);
        }
        conn.execute_batch("COMMIT;")?;
        Ok(count)
    })
}

fn mem_sql_load_fs(table: &str, spec: &str) -> Result<usize> {
    validate_sql_ident(table)?;
    let files = expand_sql_path_spec(spec)?;
    let rows: Result<Vec<Vec<rusqlite::types::Value>>> = files
        .par_iter()
        .map(|p| {
            let data = fs::read(p).with_context(|| format!("failed to read {}", p.display()))?;
            let raw_bytes = data.len() as i64;
            let gzip_bytes = gzip_compress(&data)?.len() as i64;
            let digest = sha256_hex(&data);
            let ext = p
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            let name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            let (img_w, img_h) = if matches!(
                ext.as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "ico"
            ) {
                match image::image_dimensions(p) {
                    Ok((w, h)) => (
                        rusqlite::types::Value::Integer(w as i64),
                        rusqlite::types::Value::Integer(h as i64),
                    ),
                    Err(_) => (rusqlite::types::Value::Null, rusqlite::types::Value::Null),
                }
            } else {
                (rusqlite::types::Value::Null, rusqlite::types::Value::Null)
            };
            Ok(vec![
                rusqlite::types::Value::Text(p.to_string_lossy().into_owned()),
                rusqlite::types::Value::Text(name),
                rusqlite::types::Value::Text(ext),
                rusqlite::types::Value::Integer(raw_bytes),
                rusqlite::types::Value::Integer(gzip_bytes),
                rusqlite::types::Value::Text(digest),
                img_w,
                img_h,
            ])
        })
        .collect();
    let rows = rows?;
    bulk_insert_sqlite_rows(
        table,
        &[
            "path",
            "name",
            "ext",
            "raw_bytes",
            "gzip_bytes",
            "sha256",
            "img_width",
            "img_height",
        ],
        &rows,
    )
}

fn mem_sql_load_text(table: &str, spec: &str) -> Result<usize> {
    validate_sql_ident(table)?;
    let files = expand_sql_path_spec(spec)?;
    let rows: Result<Vec<Vec<rusqlite::types::Value>>> = files
        .par_iter()
        .map(|p| {
            let content = match read_text_auto(p) {
                Ok(t) => t,
                Err(_) => {
                    let bytes =
                        fs::read(p).with_context(|| format!("failed to read {}", p.display()))?;
                    String::from_utf8_lossy(&bytes).into_owned()
                }
            };
            let bytes = content.len() as i64;
            let lines = content.lines().count() as i64;
            let ext = p
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            let name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            Ok(vec![
                rusqlite::types::Value::Text(p.to_string_lossy().into_owned()),
                rusqlite::types::Value::Text(name),
                rusqlite::types::Value::Text(ext),
                rusqlite::types::Value::Integer(bytes),
                rusqlite::types::Value::Integer(lines),
                rusqlite::types::Value::Text(content),
            ])
        })
        .collect();
    let rows = rows?;
    bulk_insert_sqlite_rows(
        table,
        &["path", "name", "ext", "bytes", "lines", "content"],
        &rows,
    )
}

/// One row per line, untrimmed and with blank lines, so that `line_no` can join neighbours.
/// Binary files are skipped.
fn mem_sql_load_lines(table: &str, spec: &str, filter_regex: Option<&str>) -> Result<usize> {
    use rusqlite::types::Value as Sql;
    let files = expand_sql_path_spec(spec)?;
    let re = match filter_regex.map(str::trim).filter(|s| !s.is_empty()) {
        Some(pat) => Some(regex_cached(pat)?),
        None => None,
    };
    let per_file: Result<Vec<Vec<Vec<Sql>>>> = files
        .par_iter()
        .map(|p| {
            let text = read_text_auto(p)?;
            if text.contains('\0') {
                return Ok(Vec::new());
            }
            let path = p.to_string_lossy();
            Ok(text
                .lines()
                .enumerate()
                .filter(|(_, l)| re.as_ref().is_none_or(|re| re.is_match(l)))
                .map(|(i, l)| {
                    vec![
                        Sql::Text(path.to_string()),
                        Sql::Integer(i as i64 + 1),
                        Sql::Text(l.to_string()),
                    ]
                })
                .collect())
        })
        .collect();
    let rows: Vec<Vec<Sql>> = per_file?.into_iter().flatten().collect();
    bulk_insert_sqlite_rows(table, &["path", "line_no", "line"], &rows)
}

fn expand_doc_paths(spec: &str, dir_ext: Option<&str>) -> Result<Vec<PathBuf>> {
    let mut files = expand_sql_path_spec(spec)?;
    if let Some(ext) = dir_ext {
        if Path::new(spec.trim()).is_dir() {
            files.retain(|p| {
                p.extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case(ext))
            });
        }
    }
    Ok(files)
}

fn mem_sql_load_pdf(table: &str, spec: &str) -> Result<usize> {
    validate_sql_ident(table)?;
    let files = expand_doc_paths(spec, Some("pdf"))?;
    let rows: Result<Vec<Vec<rusqlite::types::Value>>> = files
        .par_iter()
        .map(|p| {
            let pages = pdf_pages(p)? as i64;
            let content = pdf_text(p)?;
            let bytes = fs::metadata(p)
                .map(|m| m.len() as i64)
                .unwrap_or(content.len() as i64);
            let name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            Ok(vec![
                rusqlite::types::Value::Text(p.to_string_lossy().into_owned()),
                rusqlite::types::Value::Text(name),
                rusqlite::types::Value::Integer(pages),
                rusqlite::types::Value::Integer(bytes),
                rusqlite::types::Value::Text(content),
            ])
        })
        .collect();
    let rows = rows?;
    bulk_insert_sqlite_rows(table, &["path", "name", "pages", "bytes", "content"], &rows)
}

fn mem_sql_load_docx(table: &str, spec: &str) -> Result<usize> {
    validate_sql_ident(table)?;
    let files = expand_doc_paths(spec, Some("docx"))?;
    let rows: Result<Vec<Vec<rusqlite::types::Value>>> = files
        .par_iter()
        .map(|p| {
            let content = docx_text(p)?;
            let bytes = fs::metadata(p)
                .map(|m| m.len() as i64)
                .unwrap_or(content.len() as i64);
            let name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            Ok(vec![
                rusqlite::types::Value::Text(p.to_string_lossy().into_owned()),
                rusqlite::types::Value::Text(name),
                rusqlite::types::Value::Integer(bytes),
                rusqlite::types::Value::Text(content),
            ])
        })
        .collect();
    let rows = rows?;
    bulk_insert_sqlite_rows(table, &["path", "name", "bytes", "content"], &rows)
}

/// What `env:` shows in place of a secret. A password inside a URL becomes `***`. The value of a
/// key that names a secret becomes its length, with its first 4 characters when it is long
/// (they tell a test key from a live key). `None` when the value can be shown as it is.
fn mask_env_value(key: &str, value: &str) -> Option<String> {
    if value.is_empty() {
        return None;
    }
    let upper = key.to_ascii_uppercase();
    let part = [
        "PASSWORD",
        "PASSWD",
        "PASSPHRASE",
        "SECRET",
        "TOKEN",
        "CREDENTIAL",
        "PRIVATE",
        "APIKEY",
        "ACCESSKEY",
    ];
    let word = ["KEY", "PASS", "PWD", "SALT", "SIGNATURE"];
    let named = part.iter().any(|p| upper.contains(p))
        || upper
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| word.contains(&w));
    if named {
        let chars = value.chars().count();
        let head: String = value
            .chars()
            .take(if chars >= 20 { 4 } else { 0 })
            .collect();
        return Some(format!("{head}*** ({chars} chars)"));
    }
    let in_url = regex_cached(r"(://[^:/\s@]*):[^/\s]+@").ok()?;
    match in_url.replace_all(value, "$1:***@") {
        std::borrow::Cow::Borrowed(_) => None,
        std::borrow::Cow::Owned(masked) => Some(masked),
    }
}

/// `env:<file|glob>` masks secret values, `env:raw:<file|glob>` keeps them.
fn mem_sql_load_env(table: &str, spec: &str) -> Result<usize> {
    type EnvRow = (String, String, String, String);
    validate_sql_ident(table)?;
    let (spec, unmask) = match spec.strip_prefix("raw:") {
        Some(rest) => (rest, true),
        None => (spec, false),
    };
    let files = expand_doc_paths(spec, None)?;
    let per_file: Result<Vec<Vec<EnvRow>>> = files
        .par_iter()
        .map(|p| {
            let map = dotenv_file(p)?;
            let p_str = p.to_string_lossy().into_owned();
            let name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            let entries = map
                .into_iter()
                .map(|(k, v)| (p_str.clone(), name.clone(), k, v))
                .collect();
            Ok(entries)
        })
        .collect();
    let mut flat: Vec<(String, String, String, String)> = per_file?.into_iter().flatten().collect();
    flat.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(&b.2)));
    let rows: Vec<Vec<rusqlite::types::Value>> = flat
        .into_iter()
        .map(|(p_str, name, k, v)| {
            let masked = (!unmask).then(|| mask_env_value(&k, &v)).flatten();
            let is_masked = masked.is_some() as i64;
            vec![
                rusqlite::types::Value::Text(p_str),
                rusqlite::types::Value::Text(name),
                rusqlite::types::Value::Text(k),
                rusqlite::types::Value::Text(masked.unwrap_or(v)),
                rusqlite::types::Value::Integer(is_masked),
            ]
        })
        .collect();
    bulk_insert_sqlite_rows(table, &["path", "name", "key", "value", "masked"], &rows)
}

fn mem_sql_load_pptx(table: &str, spec: &str) -> Result<usize> {
    validate_sql_ident(table)?;
    let files = expand_doc_paths(spec, Some("pptx"))?;
    let rows: Result<Vec<Vec<rusqlite::types::Value>>> = files
        .par_iter()
        .map(|p| {
            let slides_vec = pptx_read(p, true)?;
            let slide_count = slides_vec.len() as i64;
            let content = pptx_format(&slides_vec, false);
            let notes = slides_vec
                .iter()
                .enumerate()
                .filter(|(_, (_, n))| !n.is_empty())
                .map(|(i, (_, n))| format!("--- Slide {} notes ---\n{}", i + 1, n))
                .collect::<Vec<_>>()
                .join("\n\n");
            let bytes = fs::metadata(p)
                .map(|m| m.len() as i64)
                .unwrap_or(content.len() as i64);
            let name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            Ok(vec![
                rusqlite::types::Value::Text(p.to_string_lossy().into_owned()),
                rusqlite::types::Value::Text(name),
                rusqlite::types::Value::Integer(slide_count),
                rusqlite::types::Value::Integer(bytes),
                rusqlite::types::Value::Text(content),
                rusqlite::types::Value::Text(notes),
            ])
        })
        .collect();
    let rows = rows?;
    bulk_insert_sqlite_rows(
        table,
        &["path", "name", "slides", "bytes", "content", "notes"],
        &rows,
    )
}

fn is_stack_continuation(raw_line: &str, trimmed: &str) -> bool {
    if raw_line.starts_with(' ') || raw_line.starts_with('\t') {
        return true;
    }
    if trimmed.starts_with("at ")
        || trimmed.starts_with("Caused by:")
        || trimmed.starts_with("Traceback (most recent call last):")
        || trimmed.starts_with("File \"")
        || trimmed.starts_with("Stack trace:")
        || trimmed.starts_with("goroutine ")
        || trimmed.starts_with("[stacktrace]")
        || trimmed == "\"}"
        || trimmed == "}"
    {
        return true;
    }
    if let Some(rest) = trimmed.strip_prefix('#') {
        if rest.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            return true;
        }
    }
    if let Some(rest) = trimmed.strip_prefix("... ") {
        if rest.ends_with(" more") && rest.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            return true;
        }
    }
    false
}

fn log_fingerprint(msg: &str) -> String {
    let s = if let Ok(re) =
        regex_cached(r"\b\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:?\d{2})?\b")
    {
        re.replace_all(msg, "<TS>").into_owned()
    } else {
        msg.to_string()
    };
    let s = if let Ok(re) = regex_cached(
        r"\b[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\b",
    ) {
        re.replace_all(&s, "<UUID>").into_owned()
    } else {
        s
    };
    let s = if let Ok(re) = regex_cached(r"\b\d{1,3}(?:\.\d{1,3}){3}(?::\d+)?\b") {
        re.replace_all(&s, "<IP>").into_owned()
    } else {
        s
    };
    let s = if let Ok(re) = regex_cached(r"\b0x[0-9a-fA-F]+\b|\b[0-9a-fA-F]{12,}\b") {
        re.replace_all(&s, "<HEX>").into_owned()
    } else {
        s
    };
    let s = if let Ok(re) = regex_cached(r"\b\d+\b") {
        re.replace_all(&s, "<N>").into_owned()
    } else {
        s
    };
    let collapsed = s.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(160).collect()
}

fn mem_sql_load_logs(table: &str, spec: &str, filter_regex: Option<&str>) -> Result<usize> {
    validate_sql_ident(table)?;
    let files = expand_doc_paths(spec, None)?;
    let re_opt = match filter_regex.map(str::trim).filter(|s| !s.is_empty()) {
        Some(pat) => Some(regex_cached(pat)?),
        None => None,
    };
    struct LogEvent {
        line_no: usize,
        raw: String,
        stack: Vec<String>,
    }
    let per_file: Result<Vec<Vec<Vec<rusqlite::types::Value>>>> = files
        .par_iter()
        .map(|p| {
            let raw = read_text_auto(p)?;
            let f_str = p.to_string_lossy().into_owned();
            let mut events: Vec<LogEvent> = Vec::new();
            for (idx, line) in raw.lines().enumerate() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Some(last) = events.last_mut() {
                    if is_stack_continuation(line, trimmed) {
                        last.stack.push(trimmed.to_string());
                        continue;
                    }
                }
                events.push(LogEvent {
                    line_no: idx + 1,
                    raw: trimmed.to_string(),
                    stack: Vec::new(),
                });
            }

            let mut local_rows = Vec::new();
            for ev in events {
                let stack_text = if ev.stack.is_empty() {
                    None
                } else {
                    Some(ev.stack.join("\n"))
                };
                if let Some(ref re) = re_opt {
                    let matched = re.is_match(&ev.raw)
                        || stack_text.as_deref().is_some_and(|st| re.is_match(st));
                    if !matched {
                        continue;
                    }
                }
                let parsed = parse_log_line(&ev.raw);
                let opt_str = |k: &str| {
                    parsed
                        .get(k)
                        .and_then(|v| v.as_str())
                        .map(|s| rusqlite::types::Value::Text(s.to_string()))
                        .unwrap_or(rusqlite::types::Value::Null)
                };
                let opt_i64 = |k: &str| {
                    parsed
                        .get(k)
                        .and_then(|v| v.as_i64())
                        .map(rusqlite::types::Value::Integer)
                        .unwrap_or(rusqlite::types::Value::Null)
                };
                let opt_f64 = |k: &str| {
                    parsed
                        .get(k)
                        .and_then(|v| v.as_f64())
                        .map(rusqlite::types::Value::Real)
                        .unwrap_or(rusqlite::types::Value::Null)
                };
                let fp_src = parsed
                    .get("msg")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&ev.raw);
                let fp = log_fingerprint(fp_src);
                local_rows.push(vec![
                    rusqlite::types::Value::Text(f_str.clone()),
                    rusqlite::types::Value::Integer(ev.line_no as i64),
                    opt_str("format"),
                    opt_str("ts"),
                    opt_str("level"),
                    opt_str("method"),
                    opt_str("path"),
                    opt_i64("status"),
                    opt_i64("bytes"),
                    opt_f64("latency_ms"),
                    opt_str("ip"),
                    opt_str("service"),
                    opt_str("msg"),
                    rusqlite::types::Value::Text(ev.raw),
                    stack_text
                        .map(rusqlite::types::Value::Text)
                        .unwrap_or(rusqlite::types::Value::Null),
                    rusqlite::types::Value::Text(fp),
                ]);
            }
            Ok(local_rows)
        })
        .collect();
    let rows: Vec<Vec<rusqlite::types::Value>> = per_file?.into_iter().flatten().collect();
    bulk_insert_sqlite_rows(
        table,
        &[
            "file",
            "line_no",
            "format",
            "ts",
            "level",
            "method",
            "path",
            "status",
            "bytes",
            "latency_ms",
            "ip",
            "service",
            "msg",
            "raw",
            "stack",
            "fingerprint",
        ],
        &rows,
    )
}

fn expand_code_paths(spec: &str) -> Result<Vec<PathBuf>> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        bail!("empty directory/glob path spec");
    }
    let has_glob = trimmed.contains('*') || trimmed.contains('?') || trimmed.contains('[');
    if !has_glob && Path::new(trimmed).is_dir() {
        let mut files = walk_repo(trimmed, DEFAULT_CODE_EXTS);
        files.sort();
        Ok(files)
    } else {
        expand_sql_path_spec(trimmed)
    }
}

fn mem_sql_load_symbols(table: &str, spec: &str) -> Result<usize> {
    use rusqlite::types::Value as Sql;
    validate_sql_ident(table)?;
    let files = expand_code_paths(spec)?;
    let per_file: Vec<Vec<Vec<Sql>>> = files
        .par_iter()
        .filter_map(|p| {
            let syms = code_symbols(p).ok()?;
            let path = p.to_string_lossy().into_owned();
            Some(
                syms.into_iter()
                    .map(|s| {
                        let line = s.i64_at("line");
                        let end_line = s.i64_at("end_line").max(line);
                        vec![
                            Sql::Text(path.clone()),
                            Sql::Text(s.str_at("kind").to_string()),
                            Sql::Text(s.str_at("name").to_string()),
                            Sql::Text(s.str_at("parent").to_string()),
                            Sql::Integer(line),
                            Sql::Integer(end_line),
                            Sql::Integer(end_line - line + 1),
                            Sql::Text(s.str_at("visibility").to_string()),
                            Sql::Text(s.str_at("signature").to_string()),
                        ]
                    })
                    .collect(),
            )
        })
        .collect();
    let rows: Vec<Vec<Sql>> = per_file.into_iter().flatten().collect();
    bulk_insert_sqlite_rows(
        table,
        &[
            "path",
            "kind",
            "name",
            "parent",
            "line",
            "end_line",
            "lines",
            "visibility",
            "signature",
        ],
        &rows,
    )
}

fn mem_sql_load_imports(table: &str, spec: &str) -> Result<usize> {
    use rusqlite::types::Value as Sql;
    validate_sql_ident(table)?;
    let files = expand_code_paths(spec)?;
    let per_file: Vec<Vec<Vec<Sql>>> = files
        .par_iter()
        .filter_map(|p| {
            let imps = code_imports_detailed(p).ok()?;
            let path = p.to_string_lossy().into_owned();
            Some(
                imps.into_iter()
                    .map(|(raw, target)| {
                        vec![Sql::Text(path.clone()), Sql::Text(target), Sql::Text(raw)]
                    })
                    .collect(),
            )
        })
        .collect();
    let rows: Vec<Vec<Sql>> = per_file.into_iter().flatten().collect();
    bulk_insert_sqlite_rows(table, &["path", "target", "raw"], &rows)
}

fn is_dep_manifest(p: &Path) -> bool {
    let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    matches!(
        name,
        "package.json" | "composer.json" | "Cargo.toml" | "pyproject.toml" | "go.mod"
    ) || (name.starts_with("requirements") && name.ends_with(".txt"))
}

fn parse_dep_manifest(p: &Path) -> Vec<(String, String, String, String, String, i64)> {
    let name = p
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    let manifest = p.to_string_lossy().into_owned();
    let mut out = Vec::new();
    let Ok(text) = read_text_auto(p) else {
        return out;
    };
    match name.as_str() {
        "package.json" => {
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                for (sec, dev) in [
                    ("dependencies", 0i64),
                    ("devDependencies", 1),
                    ("peerDependencies", 0),
                    ("optionalDependencies", 0),
                ] {
                    if let Some(obj) = v.get(sec).and_then(|x| x.as_object()) {
                        for (k, ver) in obj {
                            out.push((
                                manifest.clone(),
                                "npm".to_string(),
                                k.clone(),
                                ver.as_str().unwrap_or("").to_string(),
                                sec.to_string(),
                                dev,
                            ));
                        }
                    }
                }
            }
        }
        "composer.json" => {
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                for (sec, dev) in [("require", 0i64), ("require-dev", 1)] {
                    if let Some(obj) = v.get(sec).and_then(|x| x.as_object()) {
                        for (k, ver) in obj {
                            out.push((
                                manifest.clone(),
                                "composer".to_string(),
                                k.clone(),
                                ver.as_str().unwrap_or("").to_string(),
                                sec.to_string(),
                                dev,
                            ));
                        }
                    }
                }
            }
        }
        "Cargo.toml" => {
            if let Ok(v) = toml_str(&text) {
                let mut push_tbl =
                    |tbl: &toml::map::Map<String, toml::Value>, sec: &str, dev: i64| {
                        for (k, spec) in tbl {
                            let ver = match spec {
                                toml::Value::String(s) => s.clone(),
                                toml::Value::Table(t) => t
                                    .get("version")
                                    .and_then(|x| x.as_str())
                                    .map(str::to_string)
                                    .or_else(|| {
                                        t.get("path")
                                            .and_then(|x| x.as_str())
                                            .map(|s| format!("path:{s}"))
                                    })
                                    .or_else(|| {
                                        t.get("git")
                                            .and_then(|x| x.as_str())
                                            .map(|s| format!("git:{s}"))
                                    })
                                    .or_else(|| {
                                        t.get("workspace")
                                            .and_then(|x| x.as_bool())
                                            .filter(|b| *b)
                                            .map(|_| "workspace".to_string())
                                    })
                                    .unwrap_or_default(),
                                _ => String::new(),
                            };
                            out.push((
                                manifest.clone(),
                                "cargo".to_string(),
                                k.clone(),
                                ver,
                                sec.to_string(),
                                dev,
                            ));
                        }
                    };
                for (sec, dev) in [
                    ("dependencies", 0i64),
                    ("dev-dependencies", 1),
                    ("build-dependencies", 1),
                ] {
                    if let Some(tbl) = v.get(sec).and_then(|x| x.as_table()) {
                        push_tbl(tbl, sec, dev);
                    }
                }
                if let Some(tbl) = v
                    .get("workspace")
                    .and_then(|w| w.get("dependencies"))
                    .and_then(|x| x.as_table())
                {
                    push_tbl(tbl, "workspace.dependencies", 0);
                }
            }
        }
        "pyproject.toml" => {
            if let Ok(v) = toml_str(&text) {
                let split_pep508 = |raw: &str| -> (String, String) {
                    let s = raw.split(';').next().unwrap_or(raw).trim();
                    for op in ["==", ">=", "<=", "~=", "!=", ">", "<"] {
                        if let Some((pkg, rest)) = s.split_once(op) {
                            let pkg_name = pkg.split('[').next().unwrap_or(pkg).trim().to_string();
                            return (pkg_name, format!("{op}{}", rest.trim()));
                        }
                    }
                    let pkg_name = s.split('[').next().unwrap_or(s).trim().to_string();
                    (pkg_name, String::new())
                };
                if let Some(arr) = v
                    .get("project")
                    .and_then(|p| p.get("dependencies"))
                    .and_then(|d| d.as_array())
                {
                    for item in arr.iter().filter_map(|x| x.as_str()) {
                        let (pkg, ver) = split_pep508(item);
                        if !pkg.is_empty() {
                            out.push((
                                manifest.clone(),
                                "python".to_string(),
                                pkg,
                                ver,
                                "project.dependencies".to_string(),
                                0,
                            ));
                        }
                    }
                }
                if let Some(opt_tbl) = v
                    .get("project")
                    .and_then(|p| p.get("optional-dependencies"))
                    .and_then(|d| d.as_table())
                {
                    for (grp, arr_val) in opt_tbl {
                        if let Some(arr) = arr_val.as_array() {
                            for item in arr.iter().filter_map(|x| x.as_str()) {
                                let (pkg, ver) = split_pep508(item);
                                if !pkg.is_empty() {
                                    out.push((
                                        manifest.clone(),
                                        "python".to_string(),
                                        pkg,
                                        ver,
                                        format!("project.optional-dependencies.{grp}"),
                                        1,
                                    ));
                                }
                            }
                        }
                    }
                }
                if let Some(poetry) = v
                    .get("tool")
                    .and_then(|t| t.get("poetry"))
                    .and_then(|p| p.as_table())
                {
                    if let Some(tbl) = poetry.get("dependencies").and_then(|d| d.as_table()) {
                        for (k, spec) in tbl {
                            let ver = match spec {
                                toml::Value::String(s) => s.clone(),
                                toml::Value::Table(t) => t
                                    .get("version")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                                _ => String::new(),
                            };
                            out.push((
                                manifest.clone(),
                                "poetry".to_string(),
                                k.clone(),
                                ver,
                                "tool.poetry.dependencies".to_string(),
                                0,
                            ));
                        }
                    }
                    if let Some(groups) = poetry.get("group").and_then(|g| g.as_table()) {
                        for (grp, gval) in groups {
                            if let Some(tbl) = gval.get("dependencies").and_then(|d| d.as_table()) {
                                for (k, spec) in tbl {
                                    let ver = match spec {
                                        toml::Value::String(s) => s.clone(),
                                        toml::Value::Table(t) => t
                                            .get("version")
                                            .and_then(|x| x.as_str())
                                            .unwrap_or("")
                                            .to_string(),
                                        _ => String::new(),
                                    };
                                    out.push((
                                        manifest.clone(),
                                        "poetry".to_string(),
                                        k.clone(),
                                        ver,
                                        format!("tool.poetry.group.{grp}.dependencies"),
                                        1,
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
        "go.mod" => {
            let mut in_require = false;
            for raw in text.lines() {
                let line = raw.split("//").next().unwrap_or(raw).trim();
                if line.is_empty() {
                    continue;
                }
                if line.starts_with("require (") || line == "require(" {
                    in_require = true;
                    continue;
                }
                if in_require && line == ")" {
                    in_require = false;
                    continue;
                }
                let entry = if in_require {
                    Some(line)
                } else {
                    line.strip_prefix("require ").map(str::trim)
                };
                if let Some(e) = entry {
                    let parts: Vec<&str> = e.split_whitespace().collect();
                    if parts.len() >= 2 {
                        let indirect = raw.contains("// indirect");
                        out.push((
                            manifest.clone(),
                            "go".to_string(),
                            parts[0].to_string(),
                            parts[1].to_string(),
                            if indirect { "indirect" } else { "require" }.to_string(),
                            0,
                        ));
                    }
                }
            }
        }
        other if other.starts_with("requirements") && other.ends_with(".txt") => {
            for raw in text.lines() {
                let line = raw.split('#').next().unwrap_or(raw).trim();
                if line.is_empty() || line.starts_with('-') {
                    continue;
                }
                let s = line.split(';').next().unwrap_or(line).trim();
                let mut found = None;
                for op in ["==", ">=", "<=", "~=", "!=", ">", "<"] {
                    if let Some((pkg, rest)) = s.split_once(op) {
                        found = Some((pkg.trim().to_string(), format!("{op}{}", rest.trim())));
                        break;
                    }
                }
                let (pkg, ver) = found.unwrap_or_else(|| (s.to_string(), String::new()));
                if !pkg.is_empty() {
                    out.push((
                        manifest.clone(),
                        "python".to_string(),
                        pkg,
                        ver,
                        "requirements".to_string(),
                        0,
                    ));
                }
            }
        }
        lock if is_dep_lock(p) => {
            for (eco, pkg, ver, sec, dev) in parse_dep_lock(lock, &text) {
                out.push((
                    manifest.clone(),
                    eco.to_string(),
                    pkg,
                    ver,
                    sec.to_string(),
                    dev,
                ));
            }
        }
        _ => {}
    }
    out
}

/// Lock files that `deps:` reads when the path or the glob names them. A folder gives only the
/// manifests, because a lock file has thousands of rows.
fn is_dep_lock(p: &Path) -> bool {
    matches!(
        p.file_name().and_then(|s| s.to_str()),
        Some(
            "composer.lock"
                | "package-lock.json"
                | "yarn.lock"
                | "pnpm-lock.yaml"
                | "Cargo.lock"
                | "poetry.lock"
                | "uv.lock"
        )
    )
}

/// Split `name@rest` at the first `@` that is not the start of a scope (`@vue/shared@3.5.1`).
/// The rest can have more of them (`a@npm:b@1.0.0`, `a@git+ssh://git@host/a.git`).
fn split_pkg_at(spec: &str) -> Option<(&str, &str)> {
    let at = spec.get(1..)?.find('@')? + 1;
    Some((&spec[..at], &spec[at + 1..]))
}

/// The resolved packages of a lock file as `(ecosystem, name, version, section, dev)`.
fn parse_dep_lock(
    file: &str,
    text: &str,
) -> Vec<(&'static str, String, String, &'static str, i64)> {
    let mut out = Vec::new();
    let version = |pkg: &Value| {
        pkg.get("version")
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let is_dev = |pkg: &Value| (pkg.get("dev") == Some(&Value::Bool(true))) as i64;
    match file {
        "composer.lock" => {
            let v: Value = serde_json::from_str(text).unwrap_or_default();
            for (sec, dev) in [("packages", 0), ("packages-dev", 1)] {
                for pkg in v.get(sec).and_then(Value::as_array).into_iter().flatten() {
                    if let (Some(name), Some(ver)) =
                        (pkg.get("name").and_then(Value::as_str), version(pkg))
                    {
                        out.push(("composer", name.to_string(), ver, sec, dev));
                    }
                }
            }
        }
        "package-lock.json" => {
            // Format 1 has packages inside of packages.
            fn nested(
                deps: Option<&Value>,
                out: &mut Vec<(&'static str, String, String, &'static str, i64)>,
            ) {
                for (name, pkg) in deps.and_then(Value::as_object).into_iter().flatten() {
                    if let Some(ver) = pkg.get("version").and_then(Value::as_str) {
                        let dev = (pkg.get("dev") == Some(&Value::Bool(true))) as i64;
                        out.push(("npm", name.clone(), ver.to_string(), "dependencies", dev));
                    }
                    nested(pkg.get("dependencies"), out);
                }
            }
            let v: Value = serde_json::from_str(text).unwrap_or_default();
            match v.get("packages").and_then(Value::as_object) {
                Some(pkgs) => {
                    for (path, pkg) in pkgs {
                        // The key is the folder: the project itself is "" and has no name here.
                        let name = path.rsplit_once("node_modules/").map(|(_, n)| n);
                        if let (Some(name), Some(ver)) = (name, version(pkg)) {
                            out.push(("npm", name.to_string(), ver, "packages", is_dev(pkg)));
                        }
                    }
                }
                None => nested(v.get("dependencies"), &mut out),
            }
        }
        "yarn.lock" => {
            // Yarn 1 (`version "1.2.3"`) and later (`version: 1.2.3`). A block starts at column 0
            // with all ranges that gave this version.
            let mut name: Option<String> = None;
            for line in text.lines() {
                if line.starts_with('#') || line.trim().is_empty() {
                    continue;
                }
                if !line.starts_with(' ') {
                    let first = line.trim_end().trim_end_matches(':');
                    let first = first.trim_matches('"').split(',').next().unwrap_or("");
                    name = split_pkg_at(first.trim_matches('"')).map(|(n, _)| n.to_string());
                    continue;
                }
                let ver = line
                    .strip_prefix("  version")
                    .filter(|rest| rest.starts_with([' ', ':']));
                if let (Some(n), Some(ver)) = (&name, ver) {
                    let ver = ver.trim_start_matches(':').trim().trim_matches('"');
                    out.push(("npm", n.clone(), ver.to_string(), "yarn.lock", 0));
                    name = None;
                }
            }
        }
        "pnpm-lock.yaml" => {
            let v = yaml_to_json(text).unwrap_or_default();
            for (key, pkg) in v
                .get("packages")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
            {
                // `/name@1.2.3`, `name@1.2.3(peer@2.0.0)`, and `/name/1.2.3` before pnpm 8.
                let key = key.trim_start_matches('/');
                let key = key.split('(').next().unwrap_or(key);
                if let Some((name, ver)) = split_pkg_at(key).or_else(|| key.rsplit_once('/')) {
                    out.push((
                        "npm",
                        name.to_string(),
                        ver.to_string(),
                        "packages",
                        is_dev(pkg),
                    ));
                }
            }
        }
        _ => {
            let eco = if file == "Cargo.lock" {
                "cargo"
            } else {
                "python"
            };
            let v = toml_str(text).ok();
            let pkgs = v
                .as_ref()
                .and_then(|v| v.get("package"))
                .and_then(|p| p.as_array());
            for pkg in pkgs.into_iter().flatten() {
                let field = |k: &str| pkg.get(k).and_then(|x| x.as_str()).map(str::to_string);
                if let (Some(name), Some(ver)) = (field("name"), field("version")) {
                    out.push((eco, name, ver, "package", 0));
                }
            }
        }
    }
    out
}

fn mem_sql_load_deps(table: &str, spec: &str) -> Result<usize> {
    use rusqlite::types::Value as Sql;
    validate_sql_ident(table)?;
    let trimmed = spec.trim();
    let mut files: Vec<PathBuf> = if Path::new(trimmed).is_file() {
        let root_file = PathBuf::from(trimmed);
        let mut found = vec![root_file.clone()];
        if root_file
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("Cargo.toml"))
        {
            if let Ok(tv) = toml_file(&root_file) {
                let members = tv
                    .get("workspace")
                    .and_then(|w| w.get("members"))
                    .and_then(|m| m.as_array());
                if let Some(arr) = members {
                    let base = root_file
                        .parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .unwrap_or_else(|| Path::new("."));
                    for item in arr {
                        let Some(pat) = item.as_str().map(str::trim).filter(|s| !s.is_empty())
                        else {
                            continue;
                        };
                        let joined = base.join(pat);
                        let joined_str = joined.to_string_lossy();
                        if joined_str.contains('*')
                            || joined_str.contains('?')
                            || joined_str.contains('[')
                        {
                            let cargo_pat = format!(
                                "{}/Cargo.toml",
                                joined_str.replace('\\', "/").trim_end_matches('/')
                            );
                            if let Ok(matches) = glob_files(&cargo_pat) {
                                for cand in matches {
                                    if cand.is_file() {
                                        found.push(cand);
                                    }
                                }
                            }
                        } else {
                            let cand = joined.join("Cargo.toml");
                            if cand.is_file() {
                                found.push(cand);
                            }
                        }
                    }
                }
            }
        }
        found
    } else if Path::new(trimmed).is_dir() {
        walk_repo(trimmed, &[])
            .into_iter()
            .filter(|p| is_dep_manifest(p))
            .collect()
    } else {
        expand_sql_path_spec(trimmed)?
            .into_iter()
            .filter(|p| is_dep_manifest(p) || is_dep_lock(p))
            .collect()
    };
    files.sort();
    files.dedup();
    let mut rows = Vec::new();
    for f in files {
        for (manifest, eco, name, ver, sec, dev) in parse_dep_manifest(&f) {
            rows.push(vec![
                Sql::Text(manifest),
                Sql::Text(eco),
                Sql::Text(name),
                Sql::Text(ver),
                Sql::Text(sec),
                Sql::Integer(dev),
            ]);
        }
    }
    bulk_insert_sqlite_rows(
        table,
        &["manifest", "ecosystem", "name", "version", "section", "dev"],
        &rows,
    )
}

#[derive(Default)]
struct SchemaCol {
    table_name: String,
    column_name: String,
    col_type: String,
    nullable: i64,
    primary_key: i64,
    indexed: i64,
    fk_table: String,
    fk_col: String,
    source_file: String,
    line: i64,
}

fn strip_sql_ident_quotes(s: &str) -> String {
    s.trim()
        .trim_matches(|c| matches!(c, '"' | '`' | '[' | ']' | '\''))
        .to_string()
}

fn parse_schema_sql(src_path: &str, text: &str, cols: &mut Vec<SchemaCol>) {
    let re_create = regex_cached(
        r#"(?i)^\s*CREATE\s+TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?([`"\[]?[A-Za-z0-9_.\-]+[`"\]]?)\s*\("#,
    )
    .ok();
    let re_alter = regex_cached(
        r#"(?i)^\s*ALTER\s+TABLE\s+([`"\[]?[A-Za-z0-9_.\-]+[`"\]]?)\s+ADD\s+(?:COLUMN\s+)?([`"\[]?[A-Za-z0-9_]+[`"\]]?)\s+([A-Za-z0-9_().,]+)(.*)$"#,
    )
    .ok();
    let re_index = regex_cached(
        r#"(?i)^\s*CREATE\s+(?:UNIQUE\s+)?INDEX\s+(?:IF\s+NOT\s+EXISTS\s+)?\S+\s+ON\s+([`"\[]?[A-Za-z0-9_.\-]+[`"\]]?)\s*\(([^)]+)\)"#,
    )
    .ok();
    let re_fk_tbl = regex_cached(
        r#"(?i)FOREIGN\s+KEY\s*\(([^)]+)\)\s+REFERENCES\s+([`"\[]?[A-Za-z0-9_.\-]+[`"\]]?)\s*\(([^)]+)\)"#,
    )
    .ok();
    let re_pk_tbl =
        regex_cached(r#"(?i)^\s*(?:CONSTRAINT\s+\S+\s+)?PRIMARY\s+KEY\s*\(([^)]+)\)"#).ok();
    let re_inline_ref =
        regex_cached(r#"(?i)REFERENCES\s+([`"\[]?[A-Za-z0-9_.\-]+[`"\]]?)\s*\(([^)]+)\)"#).ok();

    let mut cur_table: Option<String> = None;
    let mut indexes: Vec<(String, String)> = Vec::new();
    let mut fks: Vec<(String, String, String, String)> = Vec::new();
    let mut pks: Vec<(String, String)> = Vec::new();

    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx as i64 + 1;
        let line = raw.split("--").next().unwrap_or(raw).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(ref tbl) = cur_table {
            if line.starts_with(')') {
                cur_table = None;
                continue;
            }
            let entry = line.trim_end_matches([',', ';']).trim();
            if entry.is_empty() {
                continue;
            }
            let up = entry.to_ascii_uppercase();
            if let Some(c) = re_fk_tbl.as_ref().and_then(|r| r.captures(entry)) {
                let col_n = strip_sql_ident_quotes(&c[1]);
                let fk_t = strip_sql_ident_quotes(&c[2]);
                let fk_c = strip_sql_ident_quotes(&c[3]);
                fks.push((tbl.clone(), col_n, fk_t, fk_c));
                continue;
            }
            if let Some(c) = re_pk_tbl.as_ref().and_then(|r| r.captures(entry)) {
                for part in c[1].split(',') {
                    pks.push((tbl.clone(), strip_sql_ident_quotes(part)));
                }
                continue;
            }
            if up.starts_with("UNIQUE ")
                || up.starts_with("CHECK ")
                || up.starts_with("CONSTRAINT ")
                || up.starts_with("KEY ")
                || up.starts_with("INDEX ")
            {
                continue;
            }
            let mut parts = entry.split_whitespace();
            let (Some(col_raw), Some(col_ty)) = (parts.next(), parts.next()) else {
                continue;
            };
            let col_name = strip_sql_ident_quotes(col_raw);
            let is_pk = up.contains("PRIMARY KEY");
            let is_not_null = up.contains("NOT NULL") || is_pk;
            let is_unique = up.contains("UNIQUE") || is_pk;
            let (fk_table, fk_col) = re_inline_ref
                .as_ref()
                .and_then(|r| r.captures(entry))
                .map(|c| (strip_sql_ident_quotes(&c[1]), strip_sql_ident_quotes(&c[2])))
                .unwrap_or_default();
            cols.push(SchemaCol {
                table_name: tbl.clone(),
                column_name: col_name,
                col_type: col_ty.trim_end_matches(',').to_string(),
                nullable: if is_not_null { 0 } else { 1 },
                primary_key: if is_pk { 1 } else { 0 },
                indexed: if is_unique { 1 } else { 0 },
                fk_table,
                fk_col,
                source_file: src_path.to_string(),
                line: line_no,
            });
            continue;
        }
        if let Some(c) = re_create.as_ref().and_then(|r| r.captures(line)) {
            let tbl = strip_sql_ident_quotes(&c[1]);
            if !line.contains(");") {
                cur_table = Some(tbl);
            }
            continue;
        }
        if let Some(c) = re_alter.as_ref().and_then(|r| r.captures(line)) {
            let tbl = strip_sql_ident_quotes(&c[1]);
            let col_name = strip_sql_ident_quotes(&c[2]);
            let col_ty = c[3].trim_end_matches(';').to_string();
            let rest = &c[4];
            let up = rest.to_ascii_uppercase();
            let is_pk = up.contains("PRIMARY KEY");
            let is_not_null = up.contains("NOT NULL") || is_pk;
            let is_unique = up.contains("UNIQUE") || is_pk;
            let (fk_table, fk_col) = re_inline_ref
                .as_ref()
                .and_then(|r| r.captures(rest))
                .map(|rc| {
                    (
                        strip_sql_ident_quotes(&rc[1]),
                        strip_sql_ident_quotes(&rc[2]),
                    )
                })
                .unwrap_or_default();
            cols.push(SchemaCol {
                table_name: tbl,
                column_name: col_name,
                col_type: col_ty,
                nullable: if is_not_null { 0 } else { 1 },
                primary_key: if is_pk { 1 } else { 0 },
                indexed: if is_unique { 1 } else { 0 },
                fk_table,
                fk_col,
                source_file: src_path.to_string(),
                line: line_no,
            });
            continue;
        }
        if let Some(c) = re_index.as_ref().and_then(|r| r.captures(line)) {
            let tbl = strip_sql_ident_quotes(&c[1]);
            for part in c[2].split(',') {
                indexes.push((tbl.clone(), strip_sql_ident_quotes(part)));
            }
        }
    }
    for (t, c, ft, fc) in fks {
        for col in cols.iter_mut() {
            if col.table_name.eq_ignore_ascii_case(&t) && col.column_name.eq_ignore_ascii_case(&c) {
                col.fk_table = ft.clone();
                col.fk_col = fc.clone();
            }
        }
    }
    for (t, c) in pks {
        for col in cols.iter_mut() {
            if col.table_name.eq_ignore_ascii_case(&t) && col.column_name.eq_ignore_ascii_case(&c) {
                col.primary_key = 1;
                col.nullable = 0;
                col.indexed = 1;
            }
        }
    }
    for (t, c) in indexes {
        for col in cols.iter_mut() {
            if col.table_name.eq_ignore_ascii_case(&t) && col.column_name.eq_ignore_ascii_case(&c) {
                col.indexed = 1;
            }
        }
    }
}

fn parse_schema_prisma(src_path: &str, text: &str, cols: &mut Vec<SchemaCol>) {
    let re_model = regex_cached(r#"^\s*model\s+([A-Za-z_][A-Za-z0-9_]*)\s*\{"#).ok();
    let re_map = regex_cached(r#"@@map\s*\(\s*"([^"]+)"\s*\)"#).ok();
    let re_idx = regex_cached(r#"@@(?:index|unique)\s*\(\s*\[([^\]]+)\]"#).ok();
    let re_rel =
        regex_cached(r#"@relation\s*\([^)]*fields:\s*\[([^\]]+)\][^)]*references:\s*\[([^\]]+)\]"#)
            .ok();

    let mut cur_model: Option<String> = None;
    let mut start_idx = 0usize;
    let mut model_map: Option<String> = None;
    let mut model_indexes: Vec<String> = Vec::new();
    let mut model_fks: Vec<(String, String, String)> = Vec::new();

    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx as i64 + 1;
        let line = raw.split("//").next().unwrap_or(raw).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(mname) = cur_model.clone() {
            if line == "}" {
                let final_name = model_map.take().unwrap_or(mname);
                for c in cols[start_idx..].iter_mut() {
                    c.table_name = final_name.clone();
                    if model_indexes.iter().any(|x| x == &c.column_name) {
                        c.indexed = 1;
                    }
                    if let Some((_, ft, fc)) = model_fks
                        .iter()
                        .find(|(col_n, _, _)| col_n == &c.column_name)
                    {
                        c.fk_table = ft.clone();
                        c.fk_col = fc.clone();
                    }
                }
                model_indexes.clear();
                model_fks.clear();
                cur_model = None;
                continue;
            }
            if let Some(c) = re_map.as_ref().and_then(|r| r.captures(line)) {
                model_map = Some(c[1].to_string());
                continue;
            }
            if let Some(c) = re_idx.as_ref().and_then(|r| r.captures(line)) {
                for part in c[1].split(',') {
                    model_indexes.push(part.trim().to_string());
                }
                continue;
            }
            if line.starts_with("@@") {
                continue;
            }
            if let Some(c) = re_rel.as_ref().and_then(|r| r.captures(line)) {
                let target_model = line
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("")
                    .trim_end_matches(['?', '[', ']'])
                    .to_string();
                let fk_field = c[1].split(',').next().unwrap_or("").trim().to_string();
                let fk_ref = c[2].split(',').next().unwrap_or("").trim().to_string();
                if !fk_field.is_empty() {
                    model_fks.push((fk_field, target_model, fk_ref));
                }
                continue;
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 {
                let col_name = parts[0].to_string();
                let raw_ty = parts[1];
                let nullable = raw_ty.ends_with('?');
                let clean_ty = raw_ty.trim_end_matches('?').to_string();
                let is_pk = line.contains("@id");
                let is_idx = is_pk || line.contains("@unique");
                cols.push(SchemaCol {
                    table_name: mname,
                    column_name: col_name,
                    col_type: clean_ty,
                    nullable: if nullable { 1 } else { 0 },
                    primary_key: if is_pk { 1 } else { 0 },
                    indexed: if is_idx { 1 } else { 0 },
                    fk_table: String::new(),
                    fk_col: String::new(),
                    source_file: src_path.to_string(),
                    line: line_no,
                });
            }
            continue;
        }
        if let Some(c) = re_model.as_ref().and_then(|r| r.captures(line)) {
            cur_model = Some(c[1].to_string());
            start_idx = cols.len();
            model_map = None;
            model_indexes.clear();
            model_fks.clear();
        }
    }
}

fn parse_schema_laravel(src_path: &str, text: &str, cols: &mut Vec<SchemaCol>) {
    let re_schema = regex_cached(r#"Schema::(?:create|table)\s*\(\s*['"]([^'"]+)['"]"#).ok();
    let re_col =
        regex_cached(r#"\$table->([A-Za-z_][A-Za-z0-9_]*)\s*\(\s*(?:['"]([^'"]+)['"])?"#).ok();
    let re_constrained = regex_cached(r#"->constrained\s*\(\s*(?:['"]([^'"]+)['"])?"#).ok();
    let re_fk = regex_cached(
        r#"->foreign\s*\(\s*['"]([^'"]+)['"]\s*\).*?->references\s*\(\s*['"]([^'"]+)['"]\s*\).*?->on\s*\(\s*['"]([^'"]+)['"]"#,
    )
    .ok();

    let mut cur_table: Option<String> = None;
    let mut brace_depth: i32 = 0;

    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx as i64 + 1;
        let line = raw.trim();
        if let Some(c) = re_schema.as_ref().and_then(|r| r.captures(line)) {
            cur_table = Some(c[1].to_string());
            brace_depth = line.chars().filter(|&ch| ch == '{').count() as i32
                - line.chars().filter(|&ch| ch == '}').count() as i32;
            continue;
        }
        if let Some(ref tbl) = cur_table.clone() {
            brace_depth += line.chars().filter(|&ch| ch == '{').count() as i32;
            brace_depth -= line.chars().filter(|&ch| ch == '}').count() as i32;
            if let Some(c) = re_fk.as_ref().and_then(|r| r.captures(line)) {
                let col_n = &c[1];
                let fk_c = &c[2];
                let fk_t = &c[3];
                for col in cols.iter_mut() {
                    if col.table_name == *tbl && col.column_name == col_n {
                        col.fk_table = fk_t.to_string();
                        col.fk_col = fk_c.to_string();
                    }
                }
            } else if let Some(c) = re_col.as_ref().and_then(|r| r.captures(line)) {
                let method = &c[1];
                let col_opt = c.get(2).map(|m| m.as_str());
                match method {
                    "timestamps" | "nullableTimestamps" => {
                        for ts_col in ["created_at", "updated_at"] {
                            cols.push(SchemaCol {
                                table_name: tbl.clone(),
                                column_name: ts_col.to_string(),
                                col_type: "timestamp".to_string(),
                                nullable: 1,
                                primary_key: 0,
                                indexed: 0,
                                fk_table: String::new(),
                                fk_col: String::new(),
                                source_file: src_path.to_string(),
                                line: line_no,
                            });
                        }
                    }
                    "softDeletes" => {
                        let cn = col_opt.unwrap_or("deleted_at");
                        cols.push(SchemaCol {
                            table_name: tbl.clone(),
                            column_name: cn.to_string(),
                            col_type: "timestamp".to_string(),
                            nullable: 1,
                            primary_key: 0,
                            indexed: 0,
                            fk_table: String::new(),
                            fk_col: String::new(),
                            source_file: src_path.to_string(),
                            line: line_no,
                        });
                    }
                    "index" | "unique" | "primary" => {
                        if let Some(cn) = col_opt {
                            for col in cols.iter_mut() {
                                if col.table_name == *tbl && col.column_name == cn {
                                    col.indexed = 1;
                                    if method == "primary" {
                                        col.primary_key = 1;
                                    }
                                }
                            }
                        }
                    }
                    "id" => {
                        cols.push(SchemaCol {
                            table_name: tbl.clone(),
                            column_name: col_opt.unwrap_or("id").to_string(),
                            col_type: "bigint".to_string(),
                            nullable: 0,
                            primary_key: 1,
                            indexed: 1,
                            fk_table: String::new(),
                            fk_col: String::new(),
                            source_file: src_path.to_string(),
                            line: line_no,
                        });
                    }
                    "foreign" | "dropColumn" | "dropForeign" | "dropIndex" | "renameColumn" => {}
                    _ => {
                        if let Some(cn) = col_opt {
                            let is_pk = line.contains("->primary()");
                            let is_idx =
                                is_pk || line.contains("->index()") || line.contains("->unique()");
                            let nullable = line.contains("->nullable()") && !is_pk;
                            let (mut fk_table, mut fk_col) = (String::new(), String::new());
                            if method == "foreignId" {
                                if let Some(cc) =
                                    re_constrained.as_ref().and_then(|r| r.captures(line))
                                {
                                    fk_table =
                                        cc.get(1).map(|m| m.as_str().to_string()).unwrap_or_else(
                                            || format!("{}s", cn.strip_suffix("_id").unwrap_or(cn)),
                                        );
                                    fk_col = "id".to_string();
                                }
                            }
                            cols.push(SchemaCol {
                                table_name: tbl.clone(),
                                column_name: cn.to_string(),
                                col_type: method.to_string(),
                                nullable: if nullable { 1 } else { 0 },
                                primary_key: if is_pk { 1 } else { 0 },
                                indexed: if is_idx { 1 } else { 0 },
                                fk_table,
                                fk_col,
                                source_file: src_path.to_string(),
                                line: line_no,
                            });
                        }
                    }
                }
            }
            if brace_depth <= 0 && line.contains("});") {
                cur_table = None;
            }
        }
    }
}

fn mem_sql_load_schema(table: &str, spec: &str) -> Result<usize> {
    use rusqlite::types::Value as Sql;
    validate_sql_ident(table)?;
    let trimmed = spec.trim();
    let files: Vec<PathBuf> = if !trimmed.contains('*')
        && !trimmed.contains('?')
        && !trimmed.contains('[')
        && Path::new(trimmed).is_dir()
    {
        let mut v = walk_repo(trimmed, &["sql", "prisma", "php"]);
        v.sort();
        v
    } else {
        expand_sql_path_spec(trimmed)?
    };
    let mut cols: Vec<SchemaCol> = Vec::new();
    for f in files {
        let ext = f
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        let Ok(text) = read_text_auto(&f) else {
            continue;
        };
        let src_path = f.to_string_lossy().into_owned();
        match ext.as_str() {
            "sql" => parse_schema_sql(&src_path, &text, &mut cols),
            "prisma" => parse_schema_prisma(&src_path, &text, &mut cols),
            "php" if text.contains("Schema::create") || text.contains("Schema::table") => {
                parse_schema_laravel(&src_path, &text, &mut cols);
            }
            _ => {}
        }
    }
    let rows: Vec<Vec<Sql>> = cols
        .into_iter()
        .map(|c| {
            vec![
                Sql::Text(c.table_name),
                Sql::Text(c.column_name),
                Sql::Text(c.col_type),
                Sql::Integer(c.nullable),
                Sql::Integer(c.primary_key),
                Sql::Integer(c.indexed),
                Sql::Text(c.fk_table),
                Sql::Text(c.fk_col),
                Sql::Text(c.source_file),
                Sql::Integer(c.line),
            ]
        })
        .collect();
    bulk_insert_sqlite_rows(
        table,
        &[
            "table_name",
            "column_name",
            "col_type",
            "nullable",
            "primary_key",
            "indexed",
            "fk_table",
            "fk_col",
            "source_file",
            "line",
        ],
        &rows,
    )
}

/// Load a JSONL, NDJSON, CSV, TSV, Excel (`path.xlsx`, `path.xlsx@Sheet`, or `path.xlsx@*`), JSON (`path.json@nested.rows`), YAML (`path.yaml@nested.rows`), TOML (`path.toml@nested.rows`), `git:[log|files|blame|diff] [args]`, `fs:<dir|glob>`, `text:<dir|glob>`, `lines:<dir|glob>`, `pdf:<file|glob>`, `docx:<file|glob>`, `pptx:<file|glob>`, `logs:<file|glob>`, `env:<file|glob>`, `symbols:<dir|glob>`, `imports:<dir|glob>`, `deps:<dir|file>`, or `schema:<dir|glob>` source into a session SQLite table.
pub fn mem_sql_load_file(table: &str, path: impl AsRef<Path>) -> Result<usize> {
    validate_sql_ident(table)?;
    let raw = path.as_ref().to_string_lossy();
    if let Some(spec) = raw.strip_prefix("fs:") {
        return mem_sql_load_fs(table, spec);
    }
    if let Some(spec) = raw.strip_prefix("text:") {
        return mem_sql_load_text(table, spec);
    }
    if let Some(spec) = raw.strip_prefix("lines:") {
        return mem_sql_load_lines(table, spec, None);
    }
    if let Some(spec) = raw.strip_prefix("pdf:") {
        return mem_sql_load_pdf(table, spec);
    }
    if let Some(spec) = raw.strip_prefix("docx:") {
        return mem_sql_load_docx(table, spec);
    }
    if let Some(spec) = raw.strip_prefix("pptx:") {
        return mem_sql_load_pptx(table, spec);
    }
    if let Some(spec) = raw.strip_prefix("logs:") {
        return mem_sql_load_logs(table, spec, None);
    }
    if let Some(spec) = raw.strip_prefix("env:") {
        return mem_sql_load_env(table, spec);
    }
    if let Some(spec) = raw.strip_prefix("git:") {
        return mem_sql_load_git(table, spec);
    }
    if let Some(spec) = raw.strip_prefix("symbols:") {
        return mem_sql_load_symbols(table, spec);
    }
    if let Some(spec) = raw.strip_prefix("imports:") {
        return mem_sql_load_imports(table, spec);
    }
    if let Some(spec) = raw.strip_prefix("deps:") {
        return mem_sql_load_deps(table, spec);
    }
    if let Some(spec) = raw.strip_prefix("schema:") {
        let n = mem_sql_load_schema(table, spec)?;
        register_sql_source_aliases(table, &raw, None);
        return Ok(n);
    }
    if let Some(kind) = auto_sql_loader_kind(&raw) {
        let n = match kind {
            "pdf" => mem_sql_load_pdf(table, &raw)?,
            "docx" => mem_sql_load_docx(table, &raw)?,
            "pptx" => mem_sql_load_pptx(table, &raw)?,
            "text" => mem_sql_load_text(table, &raw)?,
            "sqlite" => mem_sql_attach_readonly(table, &raw)?.0,
            _ => unreachable!(),
        };
        register_sql_source_aliases(table, &raw, None);
        return Ok(n);
    }
    let (actual_path, sheet) = split_sql_path_and_sheet(path.as_ref());
    let (n, note) = load_file_with_opts(table, &actual_path, sheet.as_deref(), None)?;
    print_load_note(table, note);
    register_sql_source_aliases(table, &raw, sheet.as_deref());
    Ok(n)
}

fn load_structured_items(
    table: &str,
    path: &Path,
    items: Vec<Value>,
    sheet: Option<&str>,
) -> Result<usize> {
    let maps = match sheet.map(str::trim).filter(|s| !s.is_empty()) {
        Some(at) => {
            let rows = json_rows_at(items, at);
            if rows.is_empty() {
                bail!("no rows at `{at}` in {}", path.display());
            }
            rows
        }
        None => items
            .into_iter()
            .map(|item| match item {
                Value::Object(map) => Ok(map),
                _ => bail!(
                    "expected object or array of objects in {} (for a nested array use `{}@key.path`)",
                    path.display(),
                    path.display()
                ),
            })
            .collect::<Result<Vec<_>>>()?,
    };
    insert_json_objects(table, &maps)
}

/// Load a file by its extension. Returns the row count, and a note when the data needs attention.
fn load_file_with_opts(
    table: &str,
    path: &Path,
    sheet: Option<&str>,
    filter_regex: Option<&str>,
) -> Result<(usize, Option<String>)> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let count = match ext.as_str() {
        "jsonl" | "ndjson" => mem_sql_load_jsonl_filtered(table, path, filter_regex),
        "csv" | "tsv" => return mem_sql_load_csv_filtered(table, path, filter_regex),
        "xlsx" | "xls" | "ods" => mem_sql_load_xlsx(table, path, sheet),
        "json" => {
            // One JSON value or several back to back; `sheet` (`file.json@a.b`) picks nested rows.
            let items = json_stream_file(path)?;
            load_structured_items(table, path, items, sheet)
        }
        "yaml" | "yml" => {
            use serde::Deserialize;
            let raw = read_text_auto(path)?;
            let mut items = Vec::new();
            for doc in serde_yaml::Deserializer::from_str(&raw) {
                let v = Value::deserialize(doc)
                    .with_context(|| format!("failed to parse YAML {}", path.display()))?;
                match v {
                    Value::Array(arr) => items.extend(arr),
                    Value::Null => {}
                    other => items.push(other),
                }
            }
            load_structured_items(table, path, items, sheet)
        }
        "toml" => {
            let tv = toml_file(path)?;
            let v = serde_json::to_value(tv)
                .with_context(|| format!("failed to convert TOML {}", path.display()))?;
            let items = match v {
                Value::Array(arr) => arr,
                other => vec![other],
            };
            load_structured_items(table, path, items, sheet)
        }
        other => bail!(
            "unsupported SQL load extension `.{other}` for `{}` (expected one of: {SQL_LOAD_SOURCES})",
            path.display()
        ),
    }?;
    Ok((count, None))
}

/// Every extension `load_file_with_opts` matches and every prefix `mem_sql_load_file` strips;
/// `test_sql_load_sources_listed` fails when one is missing.
const SQL_LOAD_SOURCES: &str =
    "jsonl, ndjson, csv, tsv, xlsx, xls, ods, json, yaml, yml, toml, pdf, docx, pptx, html, htm, md, sqlite, db, fs:, text:, lines:, pdf:, docx:, pptx:, logs:, env:, git:, symbols:, imports:, deps:, schema:";

#[doc(hidden)]
pub fn derive_sql_table_name(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if let Some(spec) = raw.strip_prefix("git:") {
        return match spec.trim_start().split([' ', ':']).next() {
            Some("show") => "git_show",
            Some("files") => "git_files",
            Some("blame") => "git_blame",
            Some("diff") => "git_diff",
            _ => "git_log",
        }
        .to_string();
    }
    for (prefix, default_name) in [
        ("symbols:", "symbols"),
        ("imports:", "imports"),
        ("deps:", "deps"),
        ("schema:", "schema"),
    ] {
        if raw.starts_with(prefix) {
            return default_name.to_string();
        }
    }
    let stripped = raw
        .strip_prefix("fs:")
        .or_else(|| raw.strip_prefix("text:"))
        .or_else(|| raw.strip_prefix("lines:"))
        .or_else(|| raw.strip_prefix("pdf:"))
        .or_else(|| raw.strip_prefix("docx:"))
        .or_else(|| raw.strip_prefix("pptx:"))
        .or_else(|| raw.strip_prefix("logs:"))
        .or_else(|| raw.strip_prefix("env:raw:"))
        .or_else(|| raw.strip_prefix("env:"))
        .unwrap_or(&raw)
        .trim_end_matches(['/', '\\']);
    let stem_str: String =
        if stripped.contains('*') || stripped.contains('?') || stripped.contains('[') {
            Path::new(stripped)
                .ancestors()
                .skip(1)
                .find_map(|anc| {
                    let s = anc.to_string_lossy();
                    if s.is_empty() || s.contains('*') || s.contains('?') || s.contains('[') {
                        None
                    } else {
                        anc.file_name().and_then(|n| n.to_str()).map(str::to_string)
                    }
                })
                .unwrap_or_else(|| "data".to_string())
        } else {
            let (actual_path, _) = split_sql_path_and_sheet(Path::new(stripped));
            actual_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("data")
                .to_string()
        };
    let mut name: String = stem_str
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if name.is_empty() || name.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        name.insert_str(0, "t_");
    }
    name
}

fn sqlite_table_columns(conn: &rusqlite::Connection, table: &str) -> Result<(bool, Vec<String>)> {
    let exists: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1 LIMIT 1",
            [table],
            |row| row.get(0),
        )
        .ok();
    if exists.is_none() {
        return Ok((false, Vec::new()));
    }
    let escaped = table.replace('"', "\"\"");
    let mut stmt = conn.prepare(&format!("PRAGMA table_info(\"{escaped}\")"))?;
    let mut cols = Vec::new();
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let col_name: String = row.get(1)?;
        cols.push(col_name);
    }
    Ok((true, cols))
}

fn create_table_indexes(table: &str, indexes: &[String]) -> Result<()> {
    if indexes.is_empty() {
        return Ok(());
    }
    let mut stmts = String::new();
    for col in indexes {
        let trimmed = col.trim();
        if trimmed.is_empty() {
            continue;
        }
        validate_sql_ident(trimmed)?;
        stmts.push_str(&format!(
            "CREATE INDEX IF NOT EXISTS \"idx_{table}_{trimmed}\" ON \"{table}\"(\"{trimmed}\");\n"
        ));
    }
    if !stmts.is_empty() {
        with_mem_conn(|conn| {
            conn.execute_batch(&stmts)
                .context("failed creating SQLite index")?;
            Ok(())
        })?;
    }
    Ok(())
}

#[doc(hidden)]
pub fn mem_sql_load_cached(
    table: &str,
    path: impl AsRef<Path>,
    sheet: Option<&str>,
) -> Result<Value> {
    mem_sql_load_cached_opts(table, path, sheet, None, &[])
}

/// Load a source and describe the table for the `loaded` list of `boiler mem`: `cached` is true when
/// the table was still there, and `note` says what to know about the data.
#[doc(hidden)]
pub fn mem_sql_load_cached_opts(
    table: &str,
    path: impl AsRef<Path>,
    sheet: Option<&str>,
    filter_regex: Option<&str>,
    indexes: &[String],
) -> Result<Value> {
    validate_sql_ident(table)?;
    let filter_norm = filter_regex.map(str::trim).filter(|s| !s.is_empty());
    let raw_str = path.as_ref().to_string_lossy();
    let describe = |rows: usize, cached: bool, cols: Vec<String>, note: Option<String>| {
        let mut v = json!({"table": table, "rows": rows, "cached": cached, "columns": cols});
        if let Some(note) = note {
            v["note"] = note.into();
        }
        v
    };
    let loaded = |rows: usize| -> Result<Value> {
        create_table_indexes(table, indexes)?;
        register_sql_source_aliases(table, &raw_str, None);
        let (_, cols) = with_mem_conn(|conn| sqlite_table_columns(conn, table))?;
        Ok(describe(rows, false, cols, None))
    };
    if let Some(spec) = raw_str.strip_prefix("fs:") {
        return loaded(mem_sql_load_fs(table, spec)?);
    }
    if let Some(spec) = raw_str.strip_prefix("text:") {
        return loaded(mem_sql_load_text(table, spec)?);
    }
    if let Some(spec) = raw_str.strip_prefix("lines:") {
        return loaded(mem_sql_load_lines(table, spec, filter_norm)?);
    }
    if let Some(spec) = raw_str.strip_prefix("pdf:") {
        return loaded(mem_sql_load_pdf(table, spec)?);
    }
    if let Some(spec) = raw_str.strip_prefix("docx:") {
        return loaded(mem_sql_load_docx(table, spec)?);
    }
    if let Some(spec) = raw_str.strip_prefix("pptx:") {
        return loaded(mem_sql_load_pptx(table, spec)?);
    }
    if let Some(spec) = raw_str.strip_prefix("logs:") {
        return loaded(mem_sql_load_logs(table, spec, filter_norm)?);
    }
    if let Some(spec) = raw_str.strip_prefix("env:") {
        return loaded(mem_sql_load_env(table, spec)?);
    }
    if let Some(spec) = raw_str.strip_prefix("git:") {
        return loaded(mem_sql_load_git(table, spec)?);
    }
    if let Some(spec) = raw_str.strip_prefix("symbols:") {
        return loaded(mem_sql_load_symbols(table, spec)?);
    }
    if let Some(spec) = raw_str.strip_prefix("imports:") {
        return loaded(mem_sql_load_imports(table, spec)?);
    }
    if let Some(spec) = raw_str.strip_prefix("deps:") {
        return loaded(mem_sql_load_deps(table, spec)?);
    }
    if let Some(spec) = raw_str.strip_prefix("schema:") {
        return loaded(mem_sql_load_schema(table, spec)?);
    }
    if let Some(kind) = auto_sql_loader_kind(&raw_str) {
        let has_glob = raw_str.contains('*') || raw_str.contains('?') || raw_str.contains('[');
        if kind != "sqlite" || !has_glob {
            let (count, cols) = match kind {
                "pdf" => {
                    let c = mem_sql_load_pdf(table, &raw_str)?;
                    create_table_indexes(table, indexes)?;
                    let (_, cols) = with_mem_conn(|conn| sqlite_table_columns(conn, table))?;
                    (c, cols)
                }
                "docx" => {
                    let c = mem_sql_load_docx(table, &raw_str)?;
                    create_table_indexes(table, indexes)?;
                    let (_, cols) = with_mem_conn(|conn| sqlite_table_columns(conn, table))?;
                    (c, cols)
                }
                "pptx" => {
                    let c = mem_sql_load_pptx(table, &raw_str)?;
                    create_table_indexes(table, indexes)?;
                    let (_, cols) = with_mem_conn(|conn| sqlite_table_columns(conn, table))?;
                    (c, cols)
                }
                "text" => {
                    let c = mem_sql_load_text(table, &raw_str)?;
                    create_table_indexes(table, indexes)?;
                    let (_, cols) = with_mem_conn(|conn| sqlite_table_columns(conn, table))?;
                    (c, cols)
                }
                "sqlite" => mem_sql_attach_readonly(table, &raw_str)?,
                _ => unreachable!(),
            };
            register_sql_source_aliases(table, &raw_str, None);
            return Ok(describe(count, false, cols, None));
        }
    }
    let (actual_path, path_sheet) = split_sql_path_and_sheet(path.as_ref());
    let effective_sheet = sheet
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or(path_sheet);
    let canon = fs::canonicalize(&actual_path).unwrap_or_else(|_| actual_path.clone());
    let meta = fs::metadata(&canon)
        .with_context(|| format!("failed to stat `{}` for SQL load", actual_path.display()))?;
    let len = meta.len();
    let mtime_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);

    if mem_worker_mode() && filter_norm.is_none() {
        let cached_entry = {
            let guard = worker_loaded_files()
                .lock()
                .map_err(|_| anyhow!("loaded-file cache lock poisoned"))?;
            guard.get(table).cloned()
        };
        if let Some((c_path, c_sheet, c_len, c_mtime, c_rows, c_note)) = cached_entry {
            if c_path == canon
                && c_sheet == effective_sheet
                && c_len == len
                && c_mtime == mtime_nanos
            {
                let (exists, cols) = with_mem_conn(|conn| sqlite_table_columns(conn, table))?;
                if exists {
                    create_table_indexes(table, indexes)?;
                    register_sql_source_aliases(table, &raw_str, effective_sheet.as_deref());
                    return Ok(describe(c_rows, true, cols, c_note));
                }
            }
        }
    }

    let (count, note) =
        load_file_with_opts(table, &actual_path, effective_sheet.as_deref(), filter_norm)?;
    create_table_indexes(table, indexes)?;
    register_sql_source_aliases(table, &raw_str, effective_sheet.as_deref());
    let (_, cols) = with_mem_conn(|conn| sqlite_table_columns(conn, table))?;
    if mem_worker_mode() && filter_norm.is_none() {
        if let Ok(mut guard) = worker_loaded_files().lock() {
            guard.insert(
                table.to_string(),
                (
                    canon,
                    effective_sheet,
                    len,
                    mtime_nanos,
                    count,
                    note.clone(),
                ),
            );
        }
    }
    Ok(describe(count, false, cols, note))
}

#[doc(hidden)]
pub fn mem_sql_list_tables() -> Result<Vec<Value>> {
    with_mem_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
        )?;
        let mut names = Vec::new();
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let name: String = row.get(0)?;
            names.push(name);
        }
        drop(rows);
        drop(stmt);

        let mut out = Vec::with_capacity(names.len());
        for name in names {
            let (_, cols) = sqlite_table_columns(conn, &name)?;
            out.push(serde_json::json!({
                "table": name,
                "columns": cols,
            }));
        }
        Ok(out)
    })
}

fn sqlite_val_to_csv_cell(v: rusqlite::types::ValueRef<'_>) -> String {
    match v {
        rusqlite::types::ValueRef::Null => String::new(),
        rusqlite::types::ValueRef::Integer(i) => i.to_string(),
        rusqlite::types::ValueRef::Real(f) => f.to_string(),
        rusqlite::types::ValueRef::Text(b) => String::from_utf8_lossy(b).into_owned(),
        rusqlite::types::ValueRef::Blob(b) => b64_encode(b),
    }
}

#[doc(hidden)]
pub fn mem_sql_write_query(sql: &str, out_path: impl AsRef<Path>) -> Result<usize> {
    mem_sql_write_query_opts(sql, out_path, None)
}

#[doc(hidden)]
pub fn mem_sql_write_query_opts(
    sql: &str,
    out_path: impl AsRef<Path>,
    title: Option<&str>,
) -> Result<usize> {
    let out = out_path.as_ref();
    if check_write_allowed("mem_sql_write_query", out)? {
        println!("[dry-run] would write query result to {}", out.display());
        return Ok(0);
    }
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let ext = out
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    with_mem_conn(|conn| {
        let rewritten = rewrite_mem_sql_aliases(conn, sql);
        let err = |e| sql_error(conn, "mem_sql_write_query", &rewritten, e);
        let mut stmt = conn.prepare(&rewritten).map_err(err)?;
        let col_names: Vec<String> = stmt.column_names().map(str::to_string).collect();
        let mut rows = stmt.query([]).map_err(err)?;

        let mut count = 0usize;
        match ext.as_str() {
            "svg" => {
                if col_names.len() < 2 {
                    bail!("SVG bar chart query must return at least 2 columns (label, value)");
                }
                let mut items = Vec::new();
                while let Some(row) = rows.next().map_err(err)? {
                    let label = sqlite_val_to_csv_cell(row.get_ref(0)?);
                    let val = sqlite_val_to_f64(row.get_ref(1)?).unwrap_or(0.0);
                    items.push((label, val));
                }
                count = items.len();
                let refs: Vec<(&str, f64)> = items.iter().map(|(l, v)| (l.as_str(), *v)).collect();
                let chart_title = title
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Query Results");
                let svg = svg_bar_chart(chart_title, &refs);
                write(out, svg.as_bytes())?;
            }
            "jsonl" | "ndjson" => {
                let file = fs::File::create(out)
                    .with_context(|| format!("failed to create {}", out.display()))?;
                let mut w = BufWriter::new(file);
                while let Some(row) = rows.next().map_err(err)? {
                    let mut obj = serde_json::Map::with_capacity(col_names.len());
                    for (idx, name) in col_names.iter().enumerate() {
                        obj.insert(name.clone(), sqlite_val_to_json(row.get_ref(idx)?));
                    }
                    serde_json::to_writer(&mut w, &Value::Object(obj))?;
                    w.write_all(b"\n")?;
                    count += 1;
                }
                w.flush()?;
            }
            "csv" => {
                let file = fs::File::create(out)
                    .with_context(|| format!("failed to create {}", out.display()))?;
                let mut wtr = csv::Writer::from_writer(BufWriter::new(file));
                wtr.write_record(&col_names)?;
                let mut cells = Vec::with_capacity(col_names.len());
                while let Some(row) = rows.next().map_err(err)? {
                    cells.clear();
                    for idx in 0..col_names.len() {
                        cells.push(sqlite_val_to_csv_cell(row.get_ref(idx)?));
                    }
                    wtr.write_record(&cells)?;
                    count += 1;
                }
                wtr.flush()?;
            }
            _ => {
                let mut rows_out = Vec::new();
                while let Some(row) = rows.next().map_err(err)? {
                    let mut obj = serde_json::Map::with_capacity(col_names.len());
                    for (idx, name) in col_names.iter().enumerate() {
                        obj.insert(name.clone(), sqlite_val_to_json(row.get_ref(idx)?));
                    }
                    rows_out.push(Value::Object(obj));
                    count += 1;
                }
                let file = fs::File::create(out)
                    .with_context(|| format!("failed to create {}", out.display()))?;
                let mut w = BufWriter::new(file);
                serde_json::to_writer_pretty(&mut w, &rows_out)?;
                w.write_all(b"\n")?;
                w.flush()?;
            }
        }
        Ok(count)
    })
}

/// JSON that keeps object key order: the prelude's `Value` sorts keys, and a `queries` report
/// keeps the order the queries, the selected columns and `json_object(...)` keys were written in.
// ponytail: separate from `Value` because serde_json's `preserve_order` made JSON-heavy snippets
// 8 to 19% slower; switch to `Value` if that feature ever gets cheap.
enum OrderedJson {
    Leaf(Value),
    Arr(Vec<OrderedJson>),
    Obj(Vec<(String, OrderedJson)>),
}

impl Serialize for OrderedJson {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::{SerializeMap, SerializeSeq};
        match self {
            OrderedJson::Leaf(v) => v.serialize(s),
            OrderedJson::Arr(items) => {
                let mut seq = s.serialize_seq(Some(items.len()))?;
                for it in items {
                    seq.serialize_element(it)?;
                }
                seq.end()
            }
            OrderedJson::Obj(pairs) => {
                let mut map = s.serialize_map(Some(pairs.len()))?;
                for (k, v) in pairs {
                    map.serialize_entry(k, v)?;
                }
                map.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for OrderedJson {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = OrderedJson;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("JSON")
            }
            fn visit_bool<E>(self, b: bool) -> std::result::Result<OrderedJson, E> {
                Ok(OrderedJson::Leaf(Value::Bool(b)))
            }
            fn visit_i64<E>(self, n: i64) -> std::result::Result<OrderedJson, E> {
                Ok(OrderedJson::Leaf(n.into()))
            }
            fn visit_u64<E>(self, n: u64) -> std::result::Result<OrderedJson, E> {
                Ok(OrderedJson::Leaf(n.into()))
            }
            fn visit_f64<E>(self, n: f64) -> std::result::Result<OrderedJson, E> {
                Ok(OrderedJson::Leaf(n.into()))
            }
            fn visit_str<E>(self, s: &str) -> std::result::Result<OrderedJson, E> {
                Ok(OrderedJson::Leaf(Value::String(s.to_string())))
            }
            fn visit_unit<E>(self) -> std::result::Result<OrderedJson, E> {
                Ok(OrderedJson::Leaf(Value::Null))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut a: A,
            ) -> std::result::Result<OrderedJson, A::Error> {
                let mut items = Vec::new();
                while let Some(it) = a.next_element()? {
                    items.push(it);
                }
                Ok(OrderedJson::Arr(items))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut a: A,
            ) -> std::result::Result<OrderedJson, A::Error> {
                let mut pairs = Vec::new();
                while let Some(kv) = a.next_entry()? {
                    pairs.push(kv);
                }
                Ok(OrderedJson::Obj(pairs))
            }
        }
        d.deserialize_any(V)
    }
}

/// Run named queries in the given order. Each query fails on its own: the others still run, and
/// its error is reported under `errors`. Errors only when every query failed, or when `out_path`
/// is set and any query failed (no report with holes is written). `max_rows > 0` caps each
/// query's rows (`truncated` plus `total_rows` per capped query); a written report is never capped.
/// Returns compact JSON text, so the order survives the trip back through `Value`-based callers.
#[doc(hidden)]
pub fn mem_sql_run_queries(
    queries: &[(String, String)],
    flatten_single_col: bool,
    out_path: Option<&Path>,
    max_rows: usize,
) -> Result<String> {
    use OrderedJson::{Arr, Leaf};
    let max_rows = if out_path.is_some() { 0 } else { max_rows };
    let (assembled, counts, errors, capped) = with_mem_conn(|conn| {
        let (mut assembled, mut counts, mut errors, mut capped) = (vec![], vec![], vec![], vec![]);
        for (key, sql) in queries {
            let run = || -> Result<(OrderedJson, usize)> {
                let rewritten = rewrite_mem_sql_aliases(conn, sql);
                let err = |e| sql_error(conn, &format!("query `{key}`"), &rewritten, e);
                let mut stmt = conn.prepare(&rewritten).map_err(err)?;
                let col_names: Vec<String> = stmt.column_names().map(str::to_string).collect();
                let one_col = flatten_single_col && col_names.len() == 1;
                let mut rows = stmt.query([]).map_err(err)?;
                let mut arr = Vec::new();
                while let Some(row) = rows.next().map_err(err)? {
                    if one_col {
                        arr.push(Leaf(sqlite_val_to_json(row.get_ref(0)?)));
                    } else {
                        let mut obj = Vec::with_capacity(col_names.len());
                        for (idx, name) in col_names.iter().enumerate() {
                            obj.push((name.clone(), Leaf(sqlite_val_to_json(row.get_ref(idx)?))));
                        }
                        arr.push(OrderedJson::Obj(obj));
                    }
                }
                let n = arr.len();
                // One row, one TEXT column: JSON object/array text (json_group_object) comes back
                // parsed, and so does any JSON value when the SQL calls a JSON function
                // (`json(round(x, 1))`, `json_quote(name)`). A plain `SELECT 123` stays `[123]`.
                let parsed = match arr.as_slice() {
                    [Leaf(Value::String(s))] if one_col => {
                        serde_json::from_str::<OrderedJson>(s).ok().filter(|v| {
                            !matches!(v, Leaf(_)) || sql.to_ascii_lowercase().contains("json")
                        })
                    }
                    _ => None,
                };
                Ok((parsed.unwrap_or(Arr(arr)), n))
            };
            match run() {
                Ok((mut val, n)) => {
                    if let Arr(rows) = &mut val {
                        if max_rows > 0 && rows.len() > max_rows {
                            rows.truncate(max_rows);
                            capped.push((key.clone(), Leaf(n.into())));
                        }
                    }
                    counts.push((key.clone(), Leaf(n.into())));
                    assembled.push((key.clone(), val));
                }
                Err(e) => errors.push((key.clone(), format!("{e:#}"))),
            }
        }
        Ok((assembled, counts, errors, capped))
    })?;

    if !errors.is_empty() && (assembled.is_empty() || out_path.is_some()) {
        let mut msg = match out_path {
            Some(out) => format!(
                "{} not written: {} of {} queries failed",
                out.display(),
                errors.len(),
                queries.len()
            ),
            None => format!("all {} queries failed", queries.len()),
        };
        for (_, e) in &errors {
            msg.push_str(&format!("\n- {e}"));
        }
        bail!(msg);
    }

    let res = if let Some(out) = out_path {
        if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        let file =
            fs::File::create(out).with_context(|| format!("failed to create {}", out.display()))?;
        let mut w = BufWriter::new(file);
        serde_json::to_writer_pretty(&mut w, &OrderedJson::Obj(assembled))?;
        w.write_all(b"\n")?;
        w.flush()?;
        let mut res = vec![
            ("written_path".into(), Leaf(out.to_string_lossy().into())),
            ("counts".into(), OrderedJson::Obj(counts)),
        ];
        res.extend(mem_written_info(out).into_iter().map(|(k, v)| (k, Leaf(v))));
        OrderedJson::Obj(res)
    } else {
        let mut res = Vec::new();
        if !errors.is_empty() {
            let errs = errors
                .into_iter()
                .map(|(k, e)| (k, Leaf(e.into())))
                .collect();
            res.push(("errors".into(), OrderedJson::Obj(errs)));
        }
        res.push(("results".into(), OrderedJson::Obj(assembled)));
        if !capped.is_empty() {
            res.push(("truncated".into(), Leaf(true.into())));
            res.push(("total_rows".into(), OrderedJson::Obj(capped)));
        }
        OrderedJson::Obj(res)
    };
    Ok(serde_json::to_string(&res)?)
}

/// `bytes` of a file `out=` just wrote and, unless it is SVG or binary, a `preview`: the whole
/// text up to 1500 bytes, else the first ~1000 bytes and the total size.
#[doc(hidden)]
pub fn mem_written_info(path: impl AsRef<Path>) -> serde_json::Map<String, Value> {
    let p = path.as_ref();
    let mut info = serde_json::Map::new();
    let Ok(bytes) = fs::metadata(p).map(|m| m.len()) else {
        return info;
    };
    info.insert("bytes".into(), json!(bytes));
    let whole = bytes <= 1500;
    let svg = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    let mut head = Vec::new();
    let read = fs::File::open(p).and_then(|f| {
        f.take(if whole { 1500 } else { 1000 })
            .read_to_end(&mut head)
    });
    if svg || read.is_err() {
        return info;
    }
    let text = match std::str::from_utf8(&head) {
        Ok(s) => s,
        // The cut split a char: keep what comes before it.
        Err(e) if !whole && e.error_len().is_none() => {
            std::str::from_utf8(&head[..e.valid_up_to()]).unwrap_or_default()
        }
        Err(_) => return info,
    };
    if text.contains('\0') {
        return info;
    }
    let preview = if whole {
        text.to_string()
    } else {
        format!("{text}...[first {} of {bytes} bytes]", text.len())
    };
    info.insert("preview".into(), json!(preview));
    info
}

// ponytail: a file past this size is profiled on its first rows only (`whole_file: false`).
const PROFILE_MAX_BYTES: usize = 2 << 20;
const PROFILE_MAX_COLS: usize = 40;
const PROFILE_MAX_VALUES: usize = 12;
const PROFILE_VALUE_CHARS: usize = 40;
const SAMPLE_VALUE_CHARS: usize = 200;

/// `s` cut to `max` chars, with a marker naming how many chars were dropped.
fn cut_chars(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}...[+{} chars]", &s[..i], s[i..].chars().count()),
        None => s.to_string(),
    }
}

/// A sample row with each long cell cut; a long nested cell becomes its cut JSON text.
fn cap_sample(row: Value) -> Value {
    let cell = |v: Value| match v {
        Value::String(s) => Value::String(cut_chars(&s, SAMPLE_VALUE_CHARS)),
        Value::Array(_) | Value::Object(_) => {
            let text = v.to_string();
            if text.chars().count() > SAMPLE_VALUE_CHARS {
                Value::String(cut_chars(&text, SAMPLE_VALUE_CHARS))
            } else {
                v
            }
        }
        other => other,
    };
    match row {
        Value::Object(m) => Value::Object(m.into_iter().map(|(k, v)| (k, cell(v))).collect()),
        Value::Array(a) => Value::Array(a.into_iter().map(cell).collect()),
        other => cell(other),
    }
}

/// A loaded SQLite value as a profile key (SQLite counts 2 and 2.0 as one distinct value).
#[derive(PartialEq, Eq, Hash)]
enum ProfKey {
    Int(i64),
    Real(u64),
    Text(String),
}

impl ProfKey {
    fn num(&self) -> f64 {
        match self {
            ProfKey::Int(i) => *i as f64,
            ProfKey::Real(b) => f64::from_bits(*b),
            ProfKey::Text(_) => f64::NAN,
        }
    }
    fn to_json(&self) -> Value {
        match self {
            ProfKey::Int(i) => json!(i),
            ProfKey::Real(b) => json!(f64::from_bits(*b)),
            ProfKey::Text(s) => json!(cut_chars(s, PROFILE_VALUE_CHARS)),
        }
    }
}

/// SQLite's order for `min()`/`max()`: numbers before text, text by bytes.
fn sql_order(a: &ProfKey, b: &ProfKey) -> std::cmp::Ordering {
    use std::cmp::Ordering::{Greater, Less};
    match (a, b) {
        (ProfKey::Text(x), ProfKey::Text(y)) => x.cmp(y),
        (ProfKey::Text(_), _) => Greater,
        (_, ProfKey::Text(_)) => Less,
        _ => a.num().total_cmp(&b.num()),
    }
}

#[derive(Default)]
struct ColStats {
    types: BTreeMap<&'static str, usize>,
    empty: usize,
    counts: HashMap<ProfKey, usize>,
}

impl ColStats {
    fn add(&mut self, v: rusqlite::types::Value) {
        use rusqlite::types::Value as S;
        let (ty, key) = match v {
            S::Integer(i) => ("integer", ProfKey::Int(i)),
            S::Real(f) if f.fract() == 0.0 && f.abs() < 9e15 => ("real", ProfKey::Int(f as i64)),
            S::Real(f) => ("real", ProfKey::Real(f.to_bits())),
            S::Text(s) => ("text", ProfKey::Text(s)),
            S::Null | S::Blob(_) => return, // nulls are counted from the row count; loaders store no blobs
        };
        *self.types.entry(ty).or_default() += 1;
        self.empty += usize::from(matches!(&key, ProfKey::Text(s) if s.is_empty()));
        *self.counts.entry(key).or_default() += 1;
    }
}

/// Per-column profile of `rows` rows: the types `typeof()` gives after a load, null or empty
/// count, distinct count, and each value with its count when few, else min and max.
fn column_profile(names: &[String], stats: Vec<ColStats>, rows: usize, whole_file: bool) -> Value {
    let mut cols = serde_json::Map::new();
    let left_out = names.len() - stats.len();
    for (name, st) in names.iter().zip(stats) {
        let typed: usize = st.types.values().sum();
        let mut c = json!({
            "types": st.types,
            "null_or_empty": rows - typed + st.empty,
            "distinct": st.counts.len(),
        });
        let mut vals: Vec<(ProfKey, usize)> = st.counts.into_iter().collect();
        if vals.len() <= PROFILE_MAX_VALUES {
            vals.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| sql_order(&a.0, &b.0)));
            c["values"] = vals.iter().map(|(k, n)| json!([k.to_json(), n])).collect();
        } else {
            let keys = || vals.iter().map(|v| &v.0);
            c["min"] = keys()
                .min_by(|a, b| sql_order(a, b))
                .map(ProfKey::to_json)
                .into();
            c["max"] = keys()
                .max_by(|a, b| sql_order(a, b))
                .map(ProfKey::to_json)
                .into();
        }
        cols.insert(name.clone(), c);
    }
    let mut out = json!({ "rows": rows, "whole_file": whole_file, "columns": cols });
    if left_out > 0 {
        out["columns_left_out"] = json!(left_out);
    }
    out
}

/// Profile of header + data rows as `insert_tabular_rows` stores them (CSV, TSV, sheets).
fn tabular_profile(rows: &[Vec<String>], whole_file: bool) -> Option<Value> {
    let (header, data) = rows.split_first()?;
    let names = sanitize_sql_columns(header);
    let mut stats: Vec<ColStats> = (0..names.len().min(PROFILE_MAX_COLS))
        .map(|_| ColStats::default())
        .collect();
    for row in data {
        for (i, st) in stats.iter_mut().enumerate() {
            st.add(parse_csv_cell_value(row.get(i).map_or("", String::as_str)));
        }
    }
    Some(column_profile(&names, stats, data.len(), whole_file))
}

/// Profile of JSON objects as `insert_json_objects` stores them (a column per key, sorted).
fn objects_profile(maps: &[&serde_json::Map<String, Value>], whole_file: bool) -> Value {
    let names: Vec<String> = maps
        .iter()
        .flat_map(|m| m.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .cloned()
        .collect();
    let idx: HashMap<&str, usize> = names
        .iter()
        .take(PROFILE_MAX_COLS)
        .enumerate()
        .map(|(i, n)| (n.as_str(), i))
        .collect();
    let mut stats: Vec<ColStats> = (0..idx.len()).map(|_| ColStats::default()).collect();
    for m in maps {
        for (k, v) in m.iter() {
            if let Some(&i) = idx.get(k.as_str()) {
                stats[i].add(json_to_rusqlite_value(v));
            }
        }
    }
    column_profile(&names, stats, maps.len(), whole_file)
}

fn inspect_single_file(p: &Path) -> Value {
    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let bytes = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    let mut info = serde_json::Map::new();
    info.insert("path".to_string(), serde_json::json!(p.to_string_lossy()));
    info.insert("ext".to_string(), serde_json::json!(ext));
    info.insert("bytes".to_string(), serde_json::json!(bytes));

    match ext.as_str() {
        "jsonl" | "ndjson" => {
            if let Ok(mm) = mmap_file(p) {
                let lines: Vec<&[u8]> = mm[..]
                    .split(|&b| b == b'\n')
                    .map(|l| l.strip_suffix(b"\r").unwrap_or(l).trim_ascii())
                    .filter(|l| !l.is_empty())
                    .collect();
                info.insert("rows".to_string(), serde_json::json!(lines.len()));
                let mut sample = Vec::new();
                for l in lines.iter().take(2) {
                    if let Ok(v) = serde_json::from_slice::<Value>(l) {
                        if let (true, Some(obj)) = (sample.is_empty(), v.as_object()) {
                            let keys: Vec<String> = obj.keys().cloned().collect();
                            info.insert("keys".to_string(), serde_json::json!(keys));
                        }
                        sample.push(cap_sample(v));
                    }
                }
                info.insert("sample".to_string(), Value::Array(sample));
                let mut budget = 0;
                let head = lines
                    .iter()
                    .take_while(|l| {
                        budget += l.len() + 1;
                        budget <= PROFILE_MAX_BYTES
                    })
                    .count();
                let maps: Vec<serde_json::Map<String, Value>> = lines[..head]
                    .par_iter()
                    .filter_map(|l| match serde_json::from_slice(l) {
                        Ok(Value::Object(m)) => Some(m),
                        _ => None,
                    })
                    .collect();
                let refs: Vec<&serde_json::Map<String, Value>> = maps.iter().collect();
                info.insert(
                    "profile".to_string(),
                    objects_profile(&refs, head == lines.len()),
                );
            }
        }
        "csv" | "tsv" => {
            if let Ok(mm) = mmap_file(p) {
                let line_count = mm[..].iter().filter(|&&b| b == b'\n').count();
                info.insert(
                    "approx_rows".to_string(),
                    serde_json::json!(line_count.saturating_sub(1)),
                );
                let whole = mm.len() <= PROFILE_MAX_BYTES;
                let head = if whole {
                    &mm[..]
                } else {
                    let cut = mm[..PROFILE_MAX_BYTES].iter().rposition(|&b| b == b'\n');
                    &mm[..cut.map_or(0, |i| i + 1)]
                };
                let text = decode_text_auto(head);
                let samples: Vec<String> = text
                    .lines()
                    .skip(1)
                    .take(2)
                    .map(|l| cut_chars(l, 2 * SAMPLE_VALUE_CHARS))
                    .collect();
                info.insert("sample_lines".to_string(), serde_json::json!(samples));
                if let Ok((mut rows, note)) = parse_delimited(&text, ext == "tsv") {
                    if !whole && rows.len() > 1 {
                        rows.pop(); // the cut may split the last row
                    }
                    if let Some(header) = rows.first() {
                        info.insert("columns".to_string(), serde_json::json!(header));
                    }
                    if let Some(note) = note {
                        info.insert("note".to_string(), note.into());
                    }
                    if let Some(profile) = tabular_profile(&rows, whole) {
                        info.insert("profile".to_string(), profile);
                    }
                }
            }
        }
        "xlsx" | "xls" | "ods" => {
            if let Ok(sheets) = xlsx_sheets(p) {
                info.insert("sheets".to_string(), serde_json::json!(sheets));
                if let Some(first_sheet) = sheets.first() {
                    if let Ok(rows) = xlsx_rows(p, first_sheet) {
                        info.insert(
                            "first_sheet_rows".to_string(),
                            serde_json::json!(rows.len().saturating_sub(1)),
                        );
                        if let Some(hdr) = rows.first() {
                            info.insert("columns".to_string(), serde_json::json!(hdr));
                        }
                        if rows.len() > 1 {
                            let end = rows.len().min(3);
                            let sample = rows[1..end].iter().map(|r| cap_sample(json!(r)));
                            info.insert("sample".to_string(), sample.collect());
                        }
                        if let Some(profile) = tabular_profile(&rows, true) {
                            info.insert("profile".to_string(), profile);
                        }
                    }
                }
            }
        }
        "json" => {
            if let Ok(v) = json_file(p).map(unwrap_json_string) {
                match &v {
                    Value::Object(map) => {
                        let keys: Vec<String> = map.keys().cloned().collect();
                        info.insert("keys".to_string(), serde_json::json!(keys));
                    }
                    Value::Array(arr) => {
                        info.insert("array_len".to_string(), serde_json::json!(arr.len()));
                        if let Some(Value::Object(map)) = arr.first() {
                            let keys: Vec<String> = map.keys().cloned().collect();
                            info.insert("item_keys".to_string(), serde_json::json!(keys));
                        }
                        let maps: Option<Vec<_>> = arr.iter().map(Value::as_object).collect();
                        if let Some(maps) = maps.filter(|m| !m.is_empty()) {
                            info.insert("profile".to_string(), objects_profile(&maps, true));
                        }
                    }
                    _ => {}
                }
            }
        }
        "yaml" | "yml" => {
            if let Ok(s) = read_text_auto(p) {
                if let Ok(v) = yaml_to_json(&s) {
                    if let Some(map) = v.as_object() {
                        let keys: Vec<String> = map.keys().cloned().collect();
                        info.insert("keys".to_string(), serde_json::json!(keys));
                    }
                }
            }
        }
        "toml" => {
            if let Ok(v) = toml_file(p) {
                if let Some(tbl) = v.as_table() {
                    let keys: Vec<String> = tbl.keys().cloned().collect();
                    info.insert("keys".to_string(), serde_json::json!(keys));
                }
            }
        }
        "pdf" => {
            if let Ok(pages) = pdf_pages(p) {
                info.insert("pages".to_string(), serde_json::json!(pages));
            }
            if let Ok(txt) = pdf_text(p) {
                let preview: String = txt.chars().take(250).collect();
                info.insert("preview".to_string(), serde_json::json!(preview));
            }
        }
        "docx" => {
            if let Ok(txt) = docx_text(p) {
                let preview: String = txt.chars().take(250).collect();
                info.insert("preview".to_string(), serde_json::json!(preview));
            }
        }
        "pptx" => {
            if let Ok(slides) = pptx_slides(p) {
                info.insert("slides".to_string(), serde_json::json!(slides.len()));
            }
            if let Ok(txt) = pptx_text(p) {
                let preview: String = txt.chars().take(250).collect();
                info.insert("preview".to_string(), serde_json::json!(preview));
            }
        }
        "log" | "txt" => {
            if let Ok(txt) = read_text_auto(p) {
                let total_lines = txt.lines().count();
                let sample_lines: Vec<String> = txt
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .take(3)
                    .map(|l| cut_chars(l, 200))
                    .collect();
                info.insert("lines".to_string(), serde_json::json!(total_lines));
                info.insert("sample_lines".to_string(), serde_json::json!(sample_lines));
            }
        }
        "sqlite" | "db" => {
            if let Ok(conn) = sqlite_open(p) {
                let tbl_names: Vec<String> = conn
                    .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
                    .and_then(|mut s| {
                        s.query_map([], |r| r.get::<_, String>(0))?
                            .collect::<rusqlite::Result<Vec<_>>>()
                    })
                    .unwrap_or_default();
                let tables: Vec<Value> = tbl_names
                    .into_iter()
                    .take(12)
                    .map(|t| {
                        let (_, cols) = sqlite_table_columns(&conn, &t).unwrap_or((false, vec![]));
                        serde_json::json!({ "table": t, "columns": cols })
                    })
                    .collect();
                info.insert("tables".to_string(), Value::Array(tables));
            }
        }
        "xml" => {
            if let Ok(txt) = read_text_auto(p) {
                if let Ok(doc) = roxmltree::Document::parse(&txt) {
                    let root = doc.root_element().tag_name().name().to_string();
                    info.insert("root_tag".to_string(), serde_json::json!(root));
                }
                let sample_lines: Vec<String> = txt
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .take(3)
                    .map(|l| cut_chars(l, 200))
                    .collect();
                info.insert("sample_lines".to_string(), serde_json::json!(sample_lines));
            }
        }
        "html" | "htm" => {
            if let Ok(txt) = read_text_auto(p) {
                if let Ok(titles) = html_select(&txt, "title") {
                    info.insert("title".to_string(), serde_json::json!(titles.first()));
                }
                if let Ok(metas) = html_select_attr(&txt, "meta[name=\"description\"]", "content") {
                    info.insert(
                        "meta_description".to_string(),
                        serde_json::json!(metas.first()),
                    );
                }
                info.insert(
                    "links".to_string(),
                    serde_json::json!(html_select_attr(&txt, "a[href]", "href")
                        .map(|v| v.len())
                        .unwrap_or(0)),
                );
                info.insert(
                    "imgs".to_string(),
                    serde_json::json!(html_select(&txt, "img").map(|v| v.len()).unwrap_or(0)),
                );
                info.insert(
                    "scripts".to_string(),
                    serde_json::json!(html_select(&txt, "script").map(|v| v.len()).unwrap_or(0)),
                );
            }
        }
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "ico" => {
            if let Ok((w, h, fmt)) = img_info(p) {
                info.insert("width".to_string(), serde_json::json!(w));
                info.insert("height".to_string(), serde_json::json!(h));
                info.insert("format".to_string(), serde_json::json!(fmt));
            }
        }
        _ => {}
    }

    Value::Object(info)
}

#[doc(hidden)]
/// Produce a compact, deterministic overview of a repository directory (manifests, stack, scripts, git status).
pub fn repo_overview(dir: impl AsRef<Path>) -> Result<Value> {
    let root = dir.as_ref();
    if !root.is_dir() {
        bail!("directory `{}` does not exist", root.display());
    }
    let known_manifests = [
        "Cargo.toml",
        "package.json",
        "composer.json",
        "pyproject.toml",
        "go.mod",
        "pom.xml",
        "build.gradle",
        "build.gradle.kts",
        "Gemfile",
        "Makefile",
        "Dockerfile",
        "docker-compose.yml",
        "docker-compose.yaml",
        "compose.yml",
        "compose.yaml",
        "prisma/schema.prisma",
        ".env.example",
    ];
    let mut manifests = Vec::new();
    let mut stack = BTreeSet::new();
    let mut scripts = serde_json::Map::new();

    for m in known_manifests {
        if root.join(m).is_file() {
            manifests.push(m.to_string());
        }
    }
    if root.join("Cargo.toml").is_file() {
        stack.insert("rust");
        if scripts.len() < 12 {
            scripts.insert("test".into(), json!("cargo test"));
            scripts.insert("build".into(), json!("cargo build"));
        }
    }
    if root.join("go.mod").is_file() {
        stack.insert("go");
        if scripts.len() < 12 {
            scripts
                .entry("test")
                .or_insert_with(|| json!("go test ./..."));
        }
    }
    if root.join("Gemfile").is_file() {
        stack.insert("ruby");
    }
    if root.join("pom.xml").is_file()
        || root.join("build.gradle").is_file()
        || root.join("build.gradle.kts").is_file()
    {
        stack.insert("java");
    }
    if root.join("Dockerfile").is_file()
        || root.join("docker-compose.yml").is_file()
        || root.join("compose.yml").is_file()
    {
        stack.insert("docker");
    }
    if root.join("package.json").is_file() {
        stack.insert("node");
        if let Ok(pkg) = json_file(root.join("package.json")) {
            let has_dep = |name: &str| {
                pkg.get("dependencies").and_then(|d| d.get(name)).is_some()
                    || pkg
                        .get("devDependencies")
                        .and_then(|d| d.get(name))
                        .is_some()
            };
            if has_dep("typescript") || root.join("tsconfig.json").is_file() {
                stack.insert("typescript");
            } else {
                stack.insert("javascript");
            }
            if has_dep("react") {
                stack.insert("react");
            }
            if has_dep("next") {
                stack.insert("next");
            }
            if has_dep("vue") {
                stack.insert("vue");
            }
            if has_dep("svelte") {
                stack.insert("svelte");
            }
            if has_dep("vite") {
                stack.insert("vite");
            }
            if let Some(sc) = pkg.get("scripts").and_then(|x| x.as_object()) {
                for (k, v) in sc {
                    if scripts.len() >= 12 {
                        break;
                    }
                    if let Some(cmd_s) = v.as_str() {
                        scripts.insert(k.clone(), json!(cmd_s));
                    }
                }
            }
        }
    }
    if root.join("composer.json").is_file() {
        stack.insert("php");
        if let Ok(cmp) = json_file(root.join("composer.json")) {
            let has_dep = |name: &str| {
                cmp.get("require").and_then(|d| d.get(name)).is_some()
                    || cmp.get("require-dev").and_then(|d| d.get(name)).is_some()
            };
            if has_dep("laravel/framework") || root.join("artisan").is_file() {
                stack.insert("laravel");
            }
            if let Some(sc) = cmp.get("scripts").and_then(|x| x.as_object()) {
                for (k, v) in sc {
                    if scripts.len() >= 12 {
                        break;
                    }
                    if let Some(cmd_s) = v.as_str() {
                        scripts.entry(k.clone()).or_insert_with(|| json!(cmd_s));
                    }
                }
            }
        }
    }
    if root.join("pyproject.toml").is_file() {
        stack.insert("python");
        if let Ok(raw) = read_text_auto(root.join("pyproject.toml")) {
            let low = raw.to_ascii_lowercase();
            if low.contains("fastapi") {
                stack.insert("fastapi");
            }
            if low.contains("django") {
                stack.insert("django");
            }
            if low.contains("pytest") {
                scripts.entry("pytest").or_insert_with(|| json!("pytest"));
            }
        }
    }
    if root.join("Makefile").is_file() && scripts.len() < 12 {
        if let Ok(mk) = read_text_auto(root.join("Makefile")) {
            if let Ok(re_tgt) = regex_cached(r"^([a-zA-Z0-9_-]+):\s*(?:[^=]|$)") {
                for l in mk.lines() {
                    if scripts.len() >= 12 {
                        break;
                    }
                    if let Some(c) = re_tgt.captures(l) {
                        let t = &c[1];
                        if !t.starts_with('.') {
                            scripts
                                .entry(format!("make:{t}"))
                                .or_insert_with(|| json!(format!("make {t}")));
                        }
                    }
                }
            }
        }
    }
    let mut out = serde_json::Map::new();
    out.insert("manifests".into(), json!(manifests));
    out.insert("stack".into(), json!(stack.into_iter().collect::<Vec<_>>()));
    out.insert("scripts".into(), Value::Object(scripts));
    if root.join(".git").exists() {
        let branch = git_in(root, &["rev-parse", "--abbrev-ref", "HEAD"])
            .ok()
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let dirty_files = git_in(root, &["status", "--porcelain"])
            .ok()
            .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count())
            .unwrap_or(0);
        out.insert(
            "git".into(),
            json!({
                "branch": branch,
                "dirty_files": dirty_files,
            }),
        );
    }
    Ok(Value::Object(out))
}

pub fn mem_inspect_path(path: impl AsRef<Path>) -> Result<Value> {
    let p = path.as_ref();
    if !p.exists() {
        bail!("path `{}` does not exist", p.display());
    }
    if p.is_file() {
        return Ok(inspect_single_file(p));
    }

    let mut entries = Vec::new();
    if let Ok(rd) = fs::read_dir(p) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if matches!(
                name.as_str(),
                ".git"
                    | "node_modules"
                    | ".boiler_cache"
                    | "target"
                    | "vendor"
                    | "dist"
                    | "build"
                    | ".next"
                    | "__pycache__"
                    | ".venv"
                    | "venv"
            ) {
                continue;
            }
            if e.path().is_dir() {
                entries.push(format!("{name}/"));
            } else {
                entries.push(name);
            }
        }
    }
    entries.sort();

    let mut by_ext: BTreeMap<String, usize> = BTreeMap::new();
    let mut data_candidates: Vec<PathBuf> = Vec::new();
    let mut total_files = 0usize;

    let walker = walk_dir(p).into_iter().filter_entry(|e| {
        !matches!(
            e.file_name().to_str(),
            Some(
                ".git"
                    | "node_modules"
                    | ".boiler_cache"
                    | "target"
                    | "vendor"
                    | "dist"
                    | "build"
                    | ".next"
                    | "__pycache__"
                    | ".venv"
                    | "venv"
            )
        )
    });
    for entry in walker.flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        total_files += 1;
        let ep = entry.path();
        let ext = ep
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_else(|| "(none)".to_string());
        *by_ext.entry(ext.clone()).or_insert(0) += 1;
        if matches!(
            ext.as_str(),
            "jsonl"
                | "ndjson"
                | "csv"
                | "tsv"
                | "xlsx"
                | "xls"
                | "ods"
                | "json"
                | "yaml"
                | "yml"
                | "toml"
                | "pdf"
                | "docx"
                | "pptx"
                | "log"
                | "txt"
                | "sqlite"
                | "db"
                | "xml"
        ) {
            data_candidates.push(ep.to_path_buf());
        }
    }
    data_candidates.sort();
    let data_files: Vec<Value> = data_candidates
        .into_iter()
        .take(12)
        .map(|dp| inspect_single_file(&dp))
        .collect();

    let mut out = serde_json::json!({
        "path": p.to_string_lossy(),
        "total_files": total_files,
        "by_ext": by_ext,
        "entries": entries,
        "data_files": data_files,
    });
    let has_manifest = p.join(".git").exists()
        || p.join("Cargo.toml").is_file()
        || p.join("package.json").is_file()
        || p.join("composer.json").is_file()
        || p.join("pyproject.toml").is_file()
        || p.join("go.mod").is_file();
    if has_manifest {
        if let Ok(ov) = repo_overview(p) {
            out.as_object_mut().unwrap().insert("repo".into(), ov);
        }
    }
    Ok(out)
}

/// Dispatch Python code transparently via `python3` (when `packages` is empty) or `uv run --with ...`.
pub fn py_run(code: &str, packages: &[&str]) -> Result<String> {
    py_run_with_stdin(code, packages, None)
}

fn py_run_with_stdin(code: &str, packages: &[&str], input_json: Option<&str>) -> Result<String> {
    let mut command = if packages.is_empty() {
        let mut c = command("python3");
        c.arg("-c").arg(code);
        c
    } else {
        let uv_bin = env_var("BOILER_UV_BIN")
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "uv".to_string());
        let mut c = command(uv_bin);
        c.arg("run").arg("--no-project");
        for pkg in packages {
            c.arg("--with").arg(pkg);
        }
        c.arg("python").arg("-c").arg(code);
        c
    };

    if let Some(json_str) = input_json {
        command.env("BOILER_PY_INPUT", json_str);
        command.stdin(std::process::Stdio::piped());
    }
    command.stdout(std::process::Stdio::piped());
    command.stderr(std::process::Stdio::piped());

    let mut child = command
        .spawn()
        .context("failed to spawn Python / uv runner")?;
    if let Some(json_str) = input_json {
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(json_str.as_bytes())?;
        }
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!("python exited with {}: {}", out.status, stderr.trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

/// Execute Python code receiving JSON on stdin (`sys.stdin` and `$BOILER_PY_INPUT`), returning parsed JSON stdout.
pub fn py_json(code: &str, packages: &[&str], input: &Value) -> Result<Value> {
    let payload = serde_json::to_string(input)?;
    let out = py_run_with_stdin(code, packages, Some(&payload))?;
    serde_json::from_str(&out).with_context(|| format!("Python did not emit valid JSON: {out}"))
}

/// Write a UTF-8 string cleanly to a file (creating parent directories, honoring `--read-only`/`--dry-run`).
pub fn write_text(path: impl AsRef<Path>, text: &str) -> Result<()> {
    write(path, text.as_bytes())
}

/// Match repository files respecting `.gitignore` via `globset` (falls back to `glob_files` for relative dot/absolute patterns).
pub fn files(pattern: &str) -> Result<Vec<PathBuf>> {
    if pattern.starts_with('.') || pattern.starts_with('/') {
        return glob_files(pattern);
    }
    let normalized = pattern.replace('\\', "/");
    let normalized = normalized.strip_prefix("./").unwrap_or(&normalized);
    let glob = globset::Glob::new(normalized)
        .with_context(|| format!("invalid glob pattern: {pattern}"))?
        .compile_matcher();
    let mut hits = Vec::new();
    for entry in walk_repo(".", &[]) {
        let rel = entry.strip_prefix("./").unwrap_or(&entry);
        let rel_s = rel.to_string_lossy().replace('\\', "/");
        if glob.is_match(rel_s.as_str()) {
            hits.push(rel.to_path_buf());
        }
    }
    hits.sort();
    Ok(hits)
}

/// Alias for `print_table`.
pub fn table(headers: &[&str], rows: &[Vec<String>]) {
    print_table(headers, rows);
}

/// Alias for `diff_text`.
pub fn diff(old: &str, new: &str) -> String {
    diff_text(old, new)
}

/// Convert HTML into compact, readable Markdown (stripping `<script>`, `<style>`, `<nav>`, `<footer>`, `<svg>`).
pub fn html_to_md(html: &str) -> String {
    use scraper::{ElementRef, Html, Node};

    fn render_inline_el(c_el: ElementRef<'_>, out: &mut String) {
        let e = c_el.value();
        match e.name() {
            "script" | "style" | "noscript" | "svg" | "template" | "nav" | "footer" => {}
            "br" => out.push('\n'),
            "code" => {
                let inner: String = c_el.text().collect();
                let trimmed = inner.trim();
                if !trimmed.is_empty() {
                    out.push('`');
                    out.push_str(trimmed);
                    out.push('`');
                }
            }
            "a" => {
                let mut txt = String::new();
                render_inline(c_el, &mut txt);
                let txt = txt.split_whitespace().collect::<Vec<_>>().join(" ");
                if let Some(href) = e
                    .attr("href")
                    .filter(|h| !h.trim().is_empty() && !h.starts_with("javascript:"))
                {
                    if !txt.is_empty() {
                        out.push('[');
                        out.push_str(&txt);
                        out.push_str("](");
                        out.push_str(href.trim());
                        out.push(')');
                    }
                } else {
                    out.push_str(&txt);
                }
            }
            "strong" | "b" => {
                let mut txt = String::new();
                render_inline(c_el, &mut txt);
                let t = txt.trim();
                if !t.is_empty() {
                    out.push_str("**");
                    out.push_str(t);
                    out.push_str("**");
                }
            }
            "em" | "i" => {
                let mut txt = String::new();
                render_inline(c_el, &mut txt);
                let t = txt.trim();
                if !t.is_empty() {
                    out.push('*');
                    out.push_str(t);
                    out.push('*');
                }
            }
            _ => render_inline(c_el, out),
        }
    }

    fn render_inline(el: ElementRef<'_>, out: &mut String) {
        for child in el.children() {
            match child.value() {
                Node::Text(t) => out.push_str(&t.text),
                Node::Element(_) => {
                    if let Some(c_el) = ElementRef::wrap(child) {
                        render_inline_el(c_el, out);
                    }
                }
                _ => {}
            }
        }
    }

    fn walk_el(el: ElementRef<'_>, out: &mut String, list_depth: usize) {
        let e = el.value();
        let tag = e.name();
        if matches!(
            tag,
            "script" | "style" | "noscript" | "svg" | "template" | "nav" | "footer"
        ) {
            return;
        }
        match tag {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let lvl = tag[1..].parse::<usize>().unwrap_or(1);
                let mut txt = String::new();
                render_inline(el, &mut txt);
                let txt = txt.split_whitespace().collect::<Vec<_>>().join(" ");
                if !txt.is_empty() {
                    if !out.ends_with("\n\n") {
                        if !out.is_empty() && !out.ends_with('\n') {
                            out.push('\n');
                        }
                        if !out.is_empty() {
                            out.push('\n');
                        }
                    }
                    for _ in 0..lvl {
                        out.push('#');
                    }
                    out.push(' ');
                    out.push_str(&txt);
                    out.push_str("\n\n");
                }
            }
            "pre" => {
                let raw: String = el.text().collect();
                let trimmed = raw.trim_matches('\n');
                if !trimmed.is_empty() {
                    if !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                    out.push_str("\n```\n");
                    out.push_str(trimmed);
                    out.push_str("\n```\n\n");
                }
            }
            "li" => {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                for _ in 0..list_depth.saturating_sub(1) {
                    out.push_str("  ");
                }
                out.push_str("- ");
                let mut txt = String::new();
                render_inline(el, &mut txt);
                out.push_str(&txt.split_whitespace().collect::<Vec<_>>().join(" "));
                out.push('\n');
            }
            "ul" | "ol" => {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                walk_children(el, out, list_depth + 1);
                if !out.ends_with('\n') {
                    out.push('\n');
                }
            }
            "p" | "div" | "section" | "article" | "main" | "blockquote" | "tr" => {
                let before_len = out.len();
                walk_children(el, out, list_depth);
                if out.len() > before_len && !out.ends_with("\n\n") {
                    if !out.ends_with('\n') {
                        out.push('\n');
                    }
                    if matches!(tag, "p" | "blockquote") {
                        out.push('\n');
                    }
                }
            }
            "a" | "code" | "strong" | "b" | "em" | "i" => {
                if !out.is_empty() && !out.ends_with(['\n', ' ']) {
                    out.push(' ');
                }
                let mut tmp = String::new();
                render_inline_el(el, &mut tmp);
                out.push_str(tmp.trim());
            }
            _ => walk_children(el, out, list_depth),
        }
    }

    fn walk_children(el: ElementRef<'_>, out: &mut String, list_depth: usize) {
        for c in el.children() {
            match c.value() {
                Node::Text(t) => {
                    let collapsed = t.text.split_whitespace().collect::<Vec<_>>().join(" ");
                    if !collapsed.is_empty() {
                        if !out.is_empty() && !out.ends_with(['\n', ' ']) {
                            out.push(' ');
                        }
                        out.push_str(&collapsed);
                    }
                }
                Node::Element(_) => {
                    if let Some(child_el) = ElementRef::wrap(c) {
                        walk_el(child_el, out, list_depth);
                    }
                }
                _ => {}
            }
        }
    }

    let doc = Html::parse_document(html);
    let mut raw_md = String::new();
    walk_el(doc.root_element(), &mut raw_md, 0);
    let mut cleaned = String::with_capacity(raw_md.len());
    let mut blank_run = 0usize;
    for line in raw_md.lines() {
        let t = line.trim_end();
        if t.is_empty() {
            blank_run += 1;
            if blank_run <= 1 && !cleaned.is_empty() {
                cleaned.push('\n');
            }
        } else {
            blank_run = 0;
            cleaned.push_str(t);
            cleaned.push('\n');
        }
    }
    cleaned.trim().to_string()
}

/// Fetch an HTTP(S) web page and convert HTML into clean Markdown.
pub fn fetch_md(url: &str) -> Result<String> {
    let html = http_get_sync(url)?;
    Ok(html_to_md(&html))
}

fn summarize_json_depth(val: &Value, depth: usize) -> Value {
    if depth >= 6 {
        return json!("...");
    }
    match val {
        Value::Null => json!("null"),
        Value::Bool(_) => json!("bool"),
        Value::Number(_) => json!("number"),
        Value::String(_) => json!("string"),
        Value::Array(arr) => {
            if let Some(first) = arr.first() {
                json!({
                    "_type": "array",
                    "len": arr.len(),
                    "sample": summarize_json_depth(first, depth + 1),
                })
            } else {
                json!({"_type": "array", "len": 0})
            }
        }
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (idx, (k, v)) in map.iter().enumerate() {
                if idx >= 50 {
                    out.insert("_truncated_keys".to_string(), json!(map.len() - 50));
                    break;
                }
                out.insert(k.clone(), summarize_json_depth(v, depth + 1));
            }
            Value::Object(out)
        }
    }
}

/// Produce a compact structural schema summary of any JSON value (capping arrays & deep objects).
pub fn summarize_json(val: &Value) -> Value {
    summarize_json_depth(val, 0)
}

fn run_git_read_only(args: &[&str]) -> Result<String> {
    let out = git_command()
        .args(args)
        .output()
        .context("failed to spawn git")?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!("git {} failed: {}", args.join(" "), stderr.trim());
    }
    let s = String::from_utf8_lossy(&out.stdout).into_owned();
    __boiler_record_read(s.len());
    Ok(s)
}

/// Return structured `git status --porcelain=v1` entries.
pub fn git_status() -> Result<Vec<Value>> {
    let out = run_git_read_only(&["status", "--porcelain=v1"])?;
    let mut items = Vec::new();
    for line in out.lines() {
        if line.len() < 4 {
            continue;
        }
        let index = &line[0..1];
        let worktree = &line[1..2];
        let path = line[3..].trim();
        items.push(json!({
            "index": index,
            "worktree": worktree,
            "status": &line[0..2],
            "path": path,
        }));
    }
    Ok(items)
}

/// Return structured per-file insertions/deletions from `git diff --numstat`.
pub fn git_diff_files(rev_range: Option<&str>) -> Result<Vec<Value>> {
    let mut args = vec!["diff", "--numstat"];
    if let Some(r) = rev_range.map(str::trim).filter(|s| !s.is_empty()) {
        args.push(r);
    }
    let out = run_git_read_only(&args)?;
    let mut items = Vec::new();
    for line in out.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() >= 3 {
            let ins = parts[0].parse::<u64>().unwrap_or(0);
            let del = parts[1].parse::<u64>().unwrap_or(0);
            items.push(json!({
                "path": parts[2..].join("\t"),
                "insertions": ins,
                "deletions": del,
            }));
        }
    }
    Ok(items)
}

/// Return structured git commit history (`hash`, `short_hash`, `author`, `date`, `subject`).
pub fn git_log(limit: usize, path: Option<&str>) -> Result<Vec<Value>> {
    let n_str = limit.max(1).to_string();
    let mut args = vec!["log", "-n", &n_str, "--format=%H%x1f%h%x1f%an%x1f%aI%x1f%s"];
    if let Some(p) = path.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--");
        args.push(p);
    }
    let out = run_git_read_only(&args)?;
    let mut items = Vec::new();
    for line in out.lines() {
        let cols: Vec<&str> = line.split('\x1f').collect();
        if cols.len() >= 5 {
            items.push(json!({
                "hash": cols[0],
                "short_hash": cols[1],
                "author": cols[2],
                "date": cols[3],
                "subject": cols[4],
            }));
        }
    }
    Ok(items)
}

/// One line of `git blame --line-porcelain`.
struct BlameLine<'a> {
    line: usize,
    hash: &'a str,
    author: &'a str,
    /// ISO 8601 with the author's time zone, as `git log --format=%aI` writes it.
    date: String,
    text: &'a str,
}

fn parse_blame(out: &str) -> Vec<BlameLine<'_>> {
    let mut items = Vec::new();
    let (mut hash, mut author, mut line, mut time, mut zone) = ("", "", 0usize, 0i64, 0i32);
    for raw in out.lines() {
        if let Some(text) = raw.strip_prefix('\t') {
            let date = chrono::FixedOffset::east_opt(zone)
                .zip(chrono::DateTime::from_timestamp(time, 0))
                .map(|(tz, t)| {
                    t.with_timezone(&tz)
                        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
                })
                .unwrap_or_default();
            items.push(BlameLine {
                line,
                hash,
                author,
                date,
                text,
            });
        } else if let Some(a) = raw.strip_prefix("author ") {
            author = a;
        } else if let Some(t) = raw.strip_prefix("author-time ") {
            time = t.parse().unwrap_or(0);
        } else if let Some(z) = raw.strip_prefix("author-tz ") {
            // `+0130` is 1 hour and 30 minutes.
            let n: i32 = z.parse().unwrap_or(0);
            zone = (n / 100 * 60 + n % 100) * 60;
        } else {
            let mut words = raw.split(' ');
            if let (Some(h), Some(_), Some(n)) = (words.next(), words.next(), words.next()) {
                if h.len() >= 40 && h.bytes().all(|b| b.is_ascii_hexdigit()) {
                    (hash, line) = (h, n.parse().unwrap_or(0));
                }
            }
        }
    }
    items
}

/// Return structured line-by-line blame (`line`, `hash`, `author`, `text`) for a file.
pub fn git_blame_lines(path: impl AsRef<Path>) -> Result<Vec<Value>> {
    let p_str = path.as_ref().to_string_lossy().into_owned();
    let out = run_git_read_only(&["blame", "--line-porcelain", "--", &p_str])?;
    Ok(parse_blame(&out)
        .into_iter()
        .map(|b| json!({"line": b.line, "hash": &b.hash[..8], "author": b.author, "text": b.text}))
        .collect())
}

/// Return top `limit` most frequently modified files in the last `days` days.
pub fn git_hot_files(days: usize, limit: usize) -> Result<Vec<(String, usize)>> {
    let since = format!("{}.days", days.max(1));
    let out = run_git_read_only(&["log", "--since", &since, "--name-only", "--pretty=format:"])?;
    let mut counts: HashMap<String, usize> = HashMap::new();
    for line in out.lines() {
        let t = line.trim();
        if !t.is_empty() {
            *counts.entry(t.to_string()).or_insert(0) += 1;
        }
    }
    Ok(top_n(counts, limit))
}

const DEFAULT_CODE_EXTS: &[&str] = &[
    "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "vue", "svelte", "py", "go", "php", "java", "cs",
    "kt", "rb", "swift", "c", "cc", "cpp", "h", "hpp",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum CodeLang {
    Rust,
    JsTs,
    Python,
    Go,
    Php,
    JavaCs,
    Ruby,
    CStyle,
}

fn detect_code_lang(path: &Path) -> CodeLang {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "rs" => CodeLang::Rust,
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "vue" | "svelte" => CodeLang::JsTs,
        "py" | "pyi" => CodeLang::Python,
        "go" => CodeLang::Go,
        "php" => CodeLang::Php,
        "java" | "cs" | "kt" | "kts" | "swift" => CodeLang::JavaCs,
        "rb" => CodeLang::Ruby,
        _ => CodeLang::CStyle,
    }
}

fn is_sfc_file(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("vue") || e.eq_ignore_ascii_case("svelte"))
}

fn extract_sfc_script_lines(src: &str) -> String {
    let mut in_script = false;
    let mut out = Vec::new();
    for line in src.lines() {
        let low = line.to_ascii_lowercase();
        let opens = low.contains("<script");
        let closes = low.contains("</script>");
        if opens && closes {
            out.push("");
            continue;
        }
        if opens {
            in_script = true;
            out.push("");
            continue;
        }
        if closes {
            in_script = false;
            out.push("");
            continue;
        }
        if in_script {
            out.push(line);
        } else {
            out.push("");
        }
    }
    out.join("\n")
}

fn sanitize_code_mask_comments_and_strings(
    src: &str,
    hash_comments: bool,
    slash_comments: bool,
) -> String {
    let b = src.as_bytes();
    let n = b.len();
    let mut out = vec![b' '; n];
    let mut i = 0;
    let mut in_block = false;
    let mut quote: Option<u8> = None;

    while i < n {
        if let Some(q) = quote {
            if b[i] == b'\n' {
                out[i] = b'\n';
                if q != b'`' {
                    quote = None;
                }
            } else if b[i] == b'\\' && i + 1 < n {
                i += 1;
            } else if b[i] == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if in_block {
            if b[i] == b'\n' {
                out[i] = b'\n';
            } else if b[i] == b'*' && i + 1 < n && b[i + 1] == b'/' {
                in_block = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if hash_comments && b[i] == b'#' {
            while i < n && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if slash_comments && b[i] == b'/' && i + 1 < n && b[i + 1] == b'/' {
            while i < n && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if slash_comments && b[i] == b'/' && i + 1 < n && b[i + 1] == b'*' {
            in_block = true;
            i += 2;
            continue;
        }
        if matches!(b[i], b'"' | b'\'' | b'`') {
            quote = Some(b[i]);
            i += 1;
            continue;
        }
        out[i] = b[i];
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn lang_comment_flags(lang: CodeLang) -> (bool, bool) {
    match lang {
        CodeLang::Python | CodeLang::Ruby => (true, false),
        CodeLang::Php => (true, true),
        _ => (false, true),
    }
}

fn first_ident_token(s: &str) -> Option<String> {
    let trimmed = s.trim_start();
    let mut end = 0;
    for (idx, ch) in trimmed.char_indices() {
        if (idx == 0 && (ch.is_ascii_alphabetic() || ch == '_' || ch == '$'))
            || (idx > 0 && (ch.is_ascii_alphanumeric() || ch == '_' || ch == '$'))
        {
            end = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    if end > 0 {
        Some(trimmed[..end].to_string())
    } else {
        None
    }
}

fn find_brace_end_line(clean_lines: &[&str], start_idx: usize) -> usize {
    let mut depth: i32 = 0;
    let mut seen_open = false;
    for (offset, line) in clean_lines[start_idx..].iter().enumerate() {
        for ch in line.chars() {
            if ch == '{' {
                depth += 1;
                seen_open = true;
            } else if ch == '}' && seen_open {
                depth -= 1;
                if depth <= 0 {
                    return start_idx + offset + 1;
                }
            }
        }
        if !seen_open && line.trim_end().ends_with(';') {
            return start_idx + offset + 1;
        }
    }
    clean_lines.len().max(start_idx + 1)
}

fn find_python_end_line(raw_lines: &[&str], start_idx: usize) -> usize {
    let base_indent = raw_lines[start_idx]
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .count();
    let mut last_body = start_idx + 1;
    for (offset, line) in raw_lines[start_idx + 1..].iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.chars().take_while(|c| *c == ' ' || *c == '\t').count();
        if indent <= base_indent {
            return last_body;
        }
        last_body = start_idx + 1 + offset + 1;
    }
    last_body
}

fn find_ruby_end_line(raw_lines: &[&str], start_idx: usize) -> usize {
    let base_indent = raw_lines[start_idx]
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .count();
    for (offset, line) in raw_lines[start_idx + 1..].iter().enumerate() {
        let trimmed = line.trim();
        if trimmed == "end" || trimmed.starts_with("end ") || trimmed.starts_with("end#") {
            let indent = line.chars().take_while(|c| *c == ' ' || *c == '\t').count();
            if indent <= base_indent {
                return start_idx + 1 + offset + 1;
            }
        }
    }
    find_python_end_line(raw_lines, start_idx)
}

fn is_control_flow_word(name: &str) -> bool {
    matches!(
        name,
        "if" | "for"
            | "while"
            | "switch"
            | "catch"
            | "return"
            | "else"
            | "try"
            | "do"
            | "new"
            | "throw"
            | "yield"
            | "await"
            | "typeof"
            | "instanceof"
            | "super"
    )
}

/// Extract structural symbols (`fn`, `method`, `struct`, `enum`, `trait`, `impl`, `class`, `interface`, `type`, `const`, `module`, `namespace`) from a source file.
/// Includes `parent` for members nested inside a class, trait, impl, interface, or module.
pub fn code_symbols(path: impl AsRef<Path>) -> Result<Vec<Value>> {
    let p = path.as_ref();
    let src = read(p)?;
    let lang = detect_code_lang(p);
    let effective_src = if is_sfc_file(p) {
        extract_sfc_script_lines(&src)
    } else {
        src.clone()
    };
    let (hash_c, slash_c) = lang_comment_flags(lang);
    let masked = sanitize_code_mask_comments_and_strings(&effective_src, hash_c, slash_c);
    let raw_lines: Vec<&str> = src.lines().collect();
    let clean_lines: Vec<&str> = masked.lines().collect();
    let mut syms = Vec::new();
    let mut containers: Vec<(String, usize)> = Vec::new();

    for (idx, clean) in clean_lines.iter().enumerate() {
        let line_no = idx + 1;
        while containers.last().is_some_and(|(_, end)| line_no > *end) {
            containers.pop();
        }
        let trimmed = clean.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        let raw_sig = raw_lines.get(idx).map(|s| s.trim()).unwrap_or(trimmed);
        let mut vis = "private";
        let mut kind: Option<&str> = None;
        let mut name: Option<String> = None;
        let in_container = !containers.is_empty();

        match lang {
            CodeLang::Rust => {
                let mut rest = trimmed;
                if let Some(r) = rest.strip_prefix("pub(crate) ") {
                    vis = "pub";
                    rest = r.trim_start();
                } else if let Some(r) = rest.strip_prefix("pub(super) ") {
                    vis = "pub";
                    rest = r.trim_start();
                } else if let Some(r) = rest.strip_prefix("pub ") {
                    vis = "pub";
                    rest = r.trim_start();
                }
                for prefix in ["async ", "unsafe ", "const ", "extern \"C\" "] {
                    if let Some(r) = rest.strip_prefix(prefix) {
                        if prefix == "const " && !r.starts_with("fn ") {
                            kind = Some("const");
                            name = first_ident_token(r);
                            break;
                        }
                        rest = r.trim_start();
                    }
                }
                if kind.is_none() {
                    if let Some(r) = rest.strip_prefix("fn ") {
                        kind = Some("fn");
                        name = first_ident_token(r);
                    } else if let Some(r) = rest.strip_prefix("struct ") {
                        kind = Some("struct");
                        name = first_ident_token(r);
                    } else if let Some(r) = rest.strip_prefix("enum ") {
                        kind = Some("enum");
                        name = first_ident_token(r);
                    } else if let Some(r) = rest.strip_prefix("trait ") {
                        kind = Some("trait");
                        name = first_ident_token(r);
                    } else if let Some(r) = rest.strip_prefix("type ") {
                        kind = Some("type");
                        name = first_ident_token(r);
                    } else if let Some(r) = rest.strip_prefix("impl ") {
                        kind = Some("impl");
                        let hdr = r.split('{').next().unwrap_or(r).trim();
                        if !hdr.is_empty() {
                            name = Some(hdr.to_string());
                        }
                    } else if let Some(r) = rest.strip_prefix("mod ") {
                        kind = Some("mod");
                        name = first_ident_token(r);
                    }
                }
            }
            CodeLang::JsTs => {
                let mut rest = trimmed;
                if let Some(r) = rest.strip_prefix("export ") {
                    vis = "export";
                    rest = r.trim_start();
                }
                if let Some(r) = rest.strip_prefix("default ") {
                    rest = r.trim_start();
                }
                for m in [
                    "public ",
                    "private ",
                    "protected ",
                    "static ",
                    "abstract ",
                    "readonly ",
                    "override ",
                    "async ",
                    "get ",
                    "set ",
                ] {
                    if let Some(r) = rest.strip_prefix(m) {
                        if m == "public " {
                            vis = "pub";
                        } else if m == "protected " {
                            vis = "protected";
                        }
                        rest = r.trim_start();
                    }
                }
                if let Some(r) = rest.strip_prefix("function ") {
                    kind = Some("fn");
                    name = first_ident_token(r);
                } else if let Some(r) = rest.strip_prefix("class ") {
                    kind = Some("class");
                    name = first_ident_token(r);
                } else if let Some(r) = rest.strip_prefix("interface ") {
                    kind = Some("interface");
                    name = first_ident_token(r);
                } else if let Some(r) = rest.strip_prefix("type ") {
                    kind = Some("type");
                    name = first_ident_token(r);
                } else if let Some(r) = rest.strip_prefix("enum ") {
                    kind = Some("enum");
                    name = first_ident_token(r);
                } else if let Some(r) = rest.strip_prefix("const ") {
                    if let Some(ident) = first_ident_token(r) {
                        if r.contains("=>") || r.contains("function(") || r.contains("function ") {
                            kind = Some("fn");
                        } else {
                            kind = Some("const");
                        }
                        name = Some(ident);
                    }
                } else if in_container {
                    if let Some(ident) = first_ident_token(rest) {
                        let after = rest[ident.len()..].trim_start();
                        if !is_control_flow_word(&ident)
                            && (after.starts_with('(') || after.starts_with('<'))
                            && trimmed.contains('{')
                            && !rest.starts_with("new ")
                        {
                            kind = Some("method");
                            name = Some(ident);
                        }
                    }
                }
            }
            CodeLang::Python => {
                let mut rest = trimmed;
                if let Some(r) = rest.strip_prefix("async ") {
                    rest = r.trim_start();
                }
                if let Some(r) = rest.strip_prefix("def ") {
                    kind = Some(if in_container { "method" } else { "fn" });
                    name = first_ident_token(r);
                    if name.as_deref().is_some_and(|n| !n.starts_with('_')) {
                        vis = "pub";
                    }
                } else if let Some(r) = rest.strip_prefix("class ") {
                    kind = Some("class");
                    name = first_ident_token(r);
                    if name.as_deref().is_some_and(|n| !n.starts_with('_')) {
                        vis = "pub";
                    }
                }
            }
            CodeLang::Go => {
                if let Some(r) = trimmed.strip_prefix("func ") {
                    kind = Some("fn");
                    let after_recv = if r.starts_with('(') {
                        r.split_once(')')
                            .map(|(_, tail)| tail.trim_start())
                            .unwrap_or(r)
                    } else {
                        r
                    };
                    name = first_ident_token(after_recv);
                } else if let Some(r) = trimmed.strip_prefix("type ") {
                    if let Some(ident) = first_ident_token(r) {
                        kind = Some(if r.contains(" struct") {
                            "struct"
                        } else if r.contains(" interface") {
                            "interface"
                        } else {
                            "type"
                        });
                        name = Some(ident);
                    }
                }
                if name
                    .as_deref()
                    .is_some_and(|n| n.chars().next().is_some_and(|c| c.is_ascii_uppercase()))
                {
                    vis = "pub";
                }
            }
            CodeLang::Php => {
                let mut rest = trimmed;
                loop {
                    let mut matched = false;
                    for m in [
                        "public ",
                        "protected ",
                        "private ",
                        "static ",
                        "abstract ",
                        "final ",
                        "readonly ",
                    ] {
                        if let Some(r) = rest.strip_prefix(m) {
                            match m {
                                "public " => vis = "pub",
                                "protected " => vis = "protected",
                                "private " => vis = "private",
                                _ => {}
                            }
                            rest = r.trim_start();
                            matched = true;
                            break;
                        }
                    }
                    if !matched {
                        break;
                    }
                }
                if let Some(r) = rest.strip_prefix("namespace ") {
                    kind = Some("namespace");
                    let ns = r.split([';', '{']).next().unwrap_or(r).trim();
                    if !ns.is_empty() {
                        name = Some(ns.to_string());
                    }
                    vis = "pub";
                } else if let Some(r) = rest.strip_prefix("class ") {
                    kind = Some("class");
                    name = first_ident_token(r);
                    vis = "pub";
                } else if let Some(r) = rest.strip_prefix("interface ") {
                    kind = Some("interface");
                    name = first_ident_token(r);
                    vis = "pub";
                } else if let Some(r) = rest.strip_prefix("trait ") {
                    kind = Some("trait");
                    name = first_ident_token(r);
                    vis = "pub";
                } else if let Some(r) = rest.strip_prefix("enum ") {
                    kind = Some("enum");
                    name = first_ident_token(r);
                    vis = "pub";
                } else if let Some(r) = rest.strip_prefix("function ") {
                    kind = Some(if in_container { "method" } else { "fn" });
                    let r = r.strip_prefix('&').unwrap_or(r);
                    name = first_ident_token(r);
                }
            }
            CodeLang::JavaCs => {
                let mut rest = trimmed;
                let mut saw_mod = false;
                loop {
                    let mut matched = false;
                    for m in [
                        "public ",
                        "private ",
                        "protected ",
                        "internal ",
                        "abstract ",
                        "final ",
                        "sealed ",
                        "static ",
                        "partial ",
                        "data ",
                        "open ",
                        "override ",
                        "virtual ",
                        "async ",
                        "suspend ",
                        "fileprivate ",
                    ] {
                        if let Some(r) = rest.strip_prefix(m) {
                            match m {
                                "public " | "open " => vis = "pub",
                                "protected " | "internal " => vis = "protected",
                                "private " | "fileprivate " => vis = "private",
                                _ => {}
                            }
                            rest = r.trim_start();
                            saw_mod = true;
                            matched = true;
                            break;
                        }
                    }
                    if !matched {
                        break;
                    }
                }
                if let Some(r) = rest.strip_prefix("class ") {
                    kind = Some("class");
                    name = first_ident_token(r);
                } else if let Some(r) = rest.strip_prefix("interface ") {
                    kind = Some("interface");
                    name = first_ident_token(r);
                } else if let Some(r) = rest.strip_prefix("protocol ") {
                    kind = Some("interface");
                    name = first_ident_token(r);
                } else if let Some(r) = rest.strip_prefix("enum ") {
                    kind = Some("enum");
                    name = first_ident_token(r);
                } else if let Some(r) = rest.strip_prefix("record ") {
                    kind = Some("struct");
                    name = first_ident_token(r);
                } else if let Some(r) = rest.strip_prefix("struct ") {
                    kind = Some("struct");
                    name = first_ident_token(r);
                } else if let Some(r) = rest.strip_prefix("fun ") {
                    kind = Some(if in_container { "method" } else { "fn" });
                    name = first_ident_token(r);
                } else if let Some(r) = rest.strip_prefix("func ") {
                    kind = Some(if in_container { "method" } else { "fn" });
                    name = first_ident_token(r);
                } else if in_container
                    && saw_mod
                    && trimmed.contains('(')
                    && (trimmed.contains('{') || trimmed.contains("=>"))
                {
                    let before_paren = rest.split('(').next().unwrap_or("").trim();
                    if let Some(last_tok) = before_paren.split_whitespace().last() {
                        let clean_tok = last_tok.split('<').next().unwrap_or(last_tok);
                        if !clean_tok.is_empty() && !is_control_flow_word(clean_tok) {
                            kind = Some("method");
                            name = Some(clean_tok.to_string());
                        }
                    }
                }
            }
            CodeLang::Ruby => {
                if let Some(r) = trimmed.strip_prefix("module ") {
                    kind = Some("module");
                    name = first_ident_token(r);
                    vis = "pub";
                } else if let Some(r) = trimmed.strip_prefix("class ") {
                    kind = Some("class");
                    name = first_ident_token(r);
                    vis = "pub";
                } else if let Some(r) = trimmed.strip_prefix("def ") {
                    kind = Some(if in_container { "method" } else { "fn" });
                    let after_self = r.strip_prefix("self.").unwrap_or(r);
                    name = first_ident_token(after_self);
                    vis = "pub";
                }
            }
            CodeLang::CStyle => {
                if let Some(r) = trimmed.strip_prefix("class ") {
                    kind = Some("class");
                    name = first_ident_token(r);
                } else if let Some(r) = trimmed.strip_prefix("struct ") {
                    kind = Some("struct");
                    name = first_ident_token(r);
                } else if let Some(r) = trimmed.strip_prefix("enum ") {
                    kind = Some("enum");
                    name = first_ident_token(r);
                } else if let Some(r) = trimmed.strip_prefix("interface ") {
                    kind = Some("interface");
                    name = first_ident_token(r);
                }
            }
        }

        if let (Some(k), Some(n)) = (kind, name) {
            let end_line = match lang {
                CodeLang::Python => find_python_end_line(&raw_lines, idx),
                CodeLang::Ruby => find_ruby_end_line(&raw_lines, idx),
                _ => find_brace_end_line(&clean_lines, idx),
            };
            let parent = containers
                .last()
                .map(|(p, _)| p.as_str())
                .unwrap_or("")
                .to_string();
            syms.push(json!({
                "kind": k,
                "name": n,
                "parent": parent,
                "line": line_no,
                "end_line": end_line,
                "visibility": vis,
                "signature": raw_sig.chars().take(160).collect::<String>(),
            }));
            if matches!(
                k,
                "class" | "interface" | "trait" | "impl" | "module" | "struct"
            ) && end_line > line_no
            {
                containers.push((n, end_line));
            }
        }
    }
    Ok(syms)
}

/// Read the source lines of a single symbol (`name` or `Parent::name` / `Parent.name`) from a file.
pub fn read_symbol(path: impl AsRef<Path>, name: &str) -> Result<String> {
    let p = path.as_ref();
    let target = name.trim();
    if target.is_empty() {
        bail!("symbol name must not be empty");
    }
    let syms = code_symbols(p)?;
    let src = read(p)?;
    let lines: Vec<&str> = src.lines().collect();
    let matches: Vec<&Value> = syms
        .iter()
        .filter(|s| {
            let sname = s.str_at("name");
            let parent = s.str_at("parent");
            sname == target
                || (!parent.is_empty()
                    && (format!("{parent}::{sname}") == target
                        || format!("{parent}.{sname}") == target))
        })
        .collect();
    if matches.is_empty() {
        let avail: Vec<String> = syms
            .iter()
            .take(15)
            .map(|s| s.str_at("name").to_string())
            .collect();
        bail!(
            "symbol `{target}` not found in {} (available: {})",
            p.display(),
            avail.join(", ")
        );
    }
    let slice_body = |s: &Value| -> String {
        let start = (s.i64_at("line").max(1) as usize) - 1;
        let end = (s.i64_at("end_line").max(s.i64_at("line")) as usize).min(lines.len());
        if start >= lines.len() {
            String::new()
        } else {
            lines[start..end].join("\n")
        }
    };
    if matches.len() == 1 {
        return Ok(slice_body(matches[0]));
    }
    let blocks: Vec<String> = matches
        .into_iter()
        .map(|s| {
            format!(
                "// {}:{}-{}\n{}",
                p.display(),
                s.i64_at("line"),
                s.i64_at("end_line"),
                slice_body(s)
            )
        })
        .collect();
    Ok(blocks.join("\n\n"))
}

fn extract_quoted_value(s: &str) -> Option<String> {
    let re = regex_cached(r#"["']([^"']+)["']"#).ok()?;
    re.captures(s).map(|c| c[1].to_string())
}

fn code_imports_detailed(path: impl AsRef<Path>) -> Result<Vec<(String, String)>> {
    let p = path.as_ref();
    let src = read(p)?;
    let lang = detect_code_lang(p);
    let effective_src = if is_sfc_file(p) {
        extract_sfc_script_lines(&src)
    } else {
        src
    };
    let lines: Vec<&str> = effective_src.lines().collect();
    let mut out: Vec<(String, String)> = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let t = lines[i].trim();
        if t.is_empty() || t.starts_with("//") || t.starts_with("/*") || t.starts_with('#') {
            i += 1;
            continue;
        }
        match lang {
            CodeLang::Rust => {
                if t.starts_with("use ") || t.starts_with("pub use ") {
                    let mut buf = t.to_string();
                    while !buf.contains(';') && i + 1 < lines.len() {
                        i += 1;
                        buf.push(' ');
                        buf.push_str(lines[i].trim());
                    }
                    let rest = buf
                        .strip_prefix("pub use ")
                        .or_else(|| buf.strip_prefix("use "))
                        .unwrap_or(&buf);
                    let target = rest
                        .split(['{', ';'])
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_end_matches("::")
                        .to_string();
                    out.push((buf, target));
                }
            }
            CodeLang::JsTs => {
                if t.starts_with("import ") && !t.starts_with("import(") {
                    let mut buf = t.to_string();
                    let has_from = |s: &str| {
                        s.contains(" from '")
                            || s.contains(" from \"")
                            || s.contains("from'")
                            || s.contains("from\"")
                    };
                    while !(has_from(&buf)
                        || buf.ends_with(';')
                        || buf.starts_with("import '")
                        || buf.starts_with("import \""))
                        && i + 1 < lines.len()
                    {
                        i += 1;
                        buf.push(' ');
                        buf.push_str(lines[i].trim());
                    }
                    let target = buf
                        .rsplit_once("from")
                        .and_then(|(_, r)| extract_quoted_value(r))
                        .or_else(|| extract_quoted_value(&buf))
                        .unwrap_or_default();
                    out.push((buf, target));
                } else if t.contains("require(") || t.contains("import(") {
                    let target = extract_quoted_value(t).unwrap_or_default();
                    out.push((t.to_string(), target));
                }
            }
            CodeLang::Python => {
                if t.starts_with("import ") {
                    let target = t
                        .strip_prefix("import ")
                        .unwrap_or("")
                        .split([',', ' '])
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    out.push((t.to_string(), target));
                } else if t.starts_with("from ") {
                    let mut buf = t.to_string();
                    if buf.contains('(') && !buf.contains(')') {
                        while !buf.contains(')') && i + 1 < lines.len() {
                            i += 1;
                            buf.push(' ');
                            buf.push_str(lines[i].trim());
                        }
                    }
                    let target = buf
                        .strip_prefix("from ")
                        .and_then(|r| r.split_whitespace().next())
                        .unwrap_or("")
                        .to_string();
                    out.push((buf, target));
                }
            }
            CodeLang::Go => {
                if t == "import (" || t.starts_with("import(") {
                    while i + 1 < lines.len() {
                        i += 1;
                        let inner = lines[i].trim();
                        if inner == ")" {
                            break;
                        }
                        if inner.is_empty() || inner.starts_with("//") {
                            continue;
                        }
                        if let Some(q) = extract_quoted_value(inner) {
                            out.push((inner.to_string(), q));
                        }
                    }
                } else if t.starts_with("import ") {
                    let target = extract_quoted_value(t).unwrap_or_default();
                    out.push((t.to_string(), target));
                }
            }
            CodeLang::Php => {
                if t.starts_with("use ") {
                    let target = t
                        .strip_prefix("use ")
                        .unwrap_or("")
                        .split([';', ' '])
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    out.push((t.to_string(), target));
                } else if t.starts_with("require") || t.starts_with("include") {
                    let target = extract_quoted_value(t).unwrap_or_default();
                    if !target.is_empty() {
                        out.push((t.to_string(), target));
                    }
                }
            }
            CodeLang::JavaCs => {
                if t.starts_with("import ") || t.starts_with("using ") {
                    let rest = t
                        .strip_prefix("import ")
                        .or_else(|| t.strip_prefix("using "))
                        .unwrap_or("");
                    let target = rest.trim_end_matches(';').trim().to_string();
                    out.push((t.to_string(), target));
                }
            }
            CodeLang::Ruby => {
                if t.starts_with("require ") || t.starts_with("require_relative ") {
                    let target = extract_quoted_value(t).unwrap_or_default();
                    out.push((t.to_string(), target));
                }
            }
            CodeLang::CStyle => {
                if t.starts_with("import ") || t.starts_with("#include ") {
                    let target = extract_quoted_value(t)
                        .or_else(|| {
                            t.split_once('<')
                                .and_then(|(_, r)| r.split_once('>').map(|(m, _)| m.to_string()))
                        })
                        .unwrap_or_default();
                    out.push((t.to_string(), target));
                }
            }
        }
        i += 1;
    }
    Ok(out)
}

/// Extract import/`use`/`require` statements from a source file (handles multi-line imports).
pub fn code_imports(path: impl AsRef<Path>) -> Result<Vec<String>> {
    Ok(code_imports_detailed(path)?
        .into_iter()
        .map(|(raw, _)| raw)
        .collect())
}

/// Build a parallel symbol outline across source files in `dir`. Empty `exts` defaults to common code extensions.
pub fn code_outline(dir: impl AsRef<Path>, exts: &[&str]) -> Result<Vec<Value>> {
    let effective = if exts.is_empty() {
        DEFAULT_CODE_EXTS
    } else {
        exts
    };
    let mut paths = walk_repo(dir, effective);
    paths.sort();
    let entries: Vec<Value> = paths
        .par_iter()
        .filter_map(|p| {
            let syms = code_symbols(p).ok()?;
            if syms.is_empty() {
                return None;
            }
            Some(json!({
                "file": p.to_string_lossy(),
                "symbols": syms,
            }))
        })
        .collect();
    Ok(entries)
}

/// Find word-boundary identifier references across repository files (skipping comments and string literals).
pub fn code_find_refs(dir: impl AsRef<Path>, symbol: &str, exts: &[&str]) -> Result<Vec<Value>> {
    let sym = symbol.trim();
    if sym.is_empty() {
        bail!("symbol must not be empty");
    }
    let pattern = format!(r"\b{}\b", regex::escape(sym));
    let re = regex_cached(&pattern)?;
    let effective = if exts.is_empty() {
        DEFAULT_CODE_EXTS
    } else {
        exts
    };
    let paths = walk_repo(dir, effective);

    let mut hits: Vec<(String, usize, usize, String)> = paths
        .par_iter()
        .flat_map(|p| {
            let Ok(raw) = fs::read_to_string(p) else {
                return Vec::new();
            };
            LOCAL_READ_BYTES.fetch_add(raw.len() as u64, Ordering::Relaxed);
            LOCAL_READ_FILES.fetch_add(1, Ordering::Relaxed);
            let lang = detect_code_lang(p);
            let (hash_c, slash_c) = lang_comment_flags(lang);
            let masked = sanitize_code_mask_comments_and_strings(&raw, hash_c, slash_c);
            let raw_lines: Vec<&str> = raw.lines().collect();
            let mut local = Vec::new();
            let f_str = p.to_string_lossy().into_owned();
            for (idx, clean_line) in masked.lines().enumerate() {
                for m in re.find_iter(clean_line) {
                    let ctx = raw_lines
                        .get(idx)
                        .map(|s| s.trim())
                        .unwrap_or("")
                        .to_string();
                    local.push((f_str.clone(), idx + 1, m.start() + 1, ctx));
                }
            }
            local
        })
        .collect();

    hits.sort();
    Ok(hits
        .into_iter()
        .map(|(file, line, col, context)| {
            json!({
                "file": file,
                "line": line,
                "col": col,
                "context": context,
            })
        })
        .collect())
}

fn extract_xml_runs_text(xml: &str, err_ctx: &str) -> Result<String> {
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut out = String::new();
    let mut in_text = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                "t" => in_text = true,
                "tab" => out.push('\t'),
                "br" | "cr" => out.push('\n'),
                _ => {}
            },
            Ok(Event::Empty(e)) => match e.local_name().as_ref() {
                "tab" => out.push('\t'),
                "br" | "cr" => out.push('\n'),
                _ => {}
            },
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                "t" => in_text = false,
                "p" if !out.is_empty() && !out.ends_with('\n') => {
                    out.push('\n');
                }
                _ => {}
            },
            Ok(Event::Text(t)) if in_text => {
                let s = t.as_ref();
                match quick_xml::escape::unescape(s) {
                    Ok(decoded) => out.push_str(&decoded),
                    Err(_) => out.push_str(s),
                }
            }
            Ok(Event::GeneralRef(e)) if in_text => match e.as_ref() {
                "amp" => out.push('&'),
                "lt" => out.push('<'),
                "gt" => out.push('>'),
                "quot" => out.push('"'),
                "apos" => out.push('\''),
                _ => {
                    if let Ok(Some(ch)) = e.resolve_char_ref() {
                        out.push(ch);
                    }
                }
            },
            Ok(Event::Eof) => break,
            Err(e) => bail!("{err_ctx}: {e}"),
            _ => {}
        }
    }
    Ok(out)
}

/// Resolve an OPC relationship target against the folder of its source part (`ppt/slides` +
/// `../notesSlides/notesSlide2.xml` -> `ppt/notesSlides/notesSlide2.xml`); `/`-rooted targets are absolute.
fn opc_resolve(base_dir: &str, target: &str) -> String {
    let mut parts: Vec<&str> = match target.strip_prefix('/') {
        Some(_) => Vec::new(),
        None => base_dir.split('/').filter(|s| !s.is_empty()).collect(),
    };
    for seg in target.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn zip_entry_string<R: Read + io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
) -> Option<String> {
    let mut entry = archive.by_name(name).ok()?;
    let mut s = String::new();
    entry.read_to_string(&mut s).ok()?;
    Some(s)
}

/// `(Id, Type, resolved target)` of each internal relationship in an OPC `.rels` part.
fn opc_rels(rels_xml: &str, base_dir: &str) -> Vec<(String, String, String)> {
    let Ok(doc) = roxmltree::Document::parse(rels_xml) else {
        return Vec::new();
    };
    doc.descendants()
        .filter(|n| n.tag_name().name() == "Relationship")
        .filter(|n| n.attribute("TargetMode") != Some("External"))
        .filter_map(|n| {
            Some((
                n.attribute("Id")?.to_string(),
                n.attribute("Type").unwrap_or("").to_string(),
                opc_resolve(base_dir, n.attribute("Target")?),
            ))
        })
        .collect()
}

/// Slide part names in presentation order (`ppt/presentation.xml` `sldIdLst`), or `None` when the deck has no usable
/// presentation part (hand-built archives), in which case callers fall back to `slideN.xml` number order.
fn pptx_slide_order<R: Read + io::Seek>(archive: &mut zip::ZipArchive<R>) -> Option<Vec<String>> {
    let pres = zip_entry_string(archive, "ppt/presentation.xml")?;
    let rels = opc_rels(
        &zip_entry_string(archive, "ppt/_rels/presentation.xml.rels")?,
        "ppt",
    );
    let doc = roxmltree::Document::parse(&pres).ok()?;
    let r_ns = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let order: Vec<String> = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "sldId")
        .filter_map(|n| {
            let rid = n.attribute((r_ns, "id"))?;
            rels.iter()
                .find(|(id, _, _)| id == rid)
                .map(|(_, _, t)| t.clone())
        })
        // A dangling `sldId` (no such part) is skipped, as the old file-name scan never saw it.
        .filter(|t| archive.index_for_name(t).is_some())
        .collect();
    (!order.is_empty()).then_some(order)
}

/// Text of the body placeholder(s) of a notes slide: skips the slide image and the slide number / date / footer fields.
fn pptx_notes_body_text(xml: &str) -> Result<String> {
    let doc = roxmltree::Document::parse(xml).context("failed to parse notes slide XML")?;
    let mut out = Vec::new();
    for sp in doc.descendants().filter(|n| n.tag_name().name() == "sp") {
        let is_body = sp
            .descendants()
            .any(|n| n.tag_name().name() == "ph" && n.attribute("type") == Some("body"));
        let body = sp.children().find(|n| n.tag_name().name() == "txBody");
        if let (true, Some(body)) = (is_body, body) {
            let text = extract_xml_runs_text(&xml[body.range()], "failed to parse notes text")?;
            let text = text.trim();
            if !text.is_empty() {
                out.push(text.to_string());
            }
        }
    }
    Ok(out.join("\n"))
}

/// `(slide text, speaker notes)` per slide in presentation order; notes are read only when `with_notes`.
fn pptx_read(p: &Path, with_notes: bool) -> Result<Vec<(String, String)>> {
    let file = fs::File::open(p).with_context(|| format!("failed to open {}", p.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .with_context(|| format!("invalid zip archive {}", p.display()))?;

    let slide_names = match pptx_slide_order(&mut archive) {
        Some(order) => order,
        None => {
            let mut numbered: Vec<(usize, String)> = archive
                .file_names()
                .filter_map(|name| {
                    let name = name.ok()?;
                    let num = name
                        .strip_prefix("ppt/slides/slide")?
                        .strip_suffix(".xml")?
                        .parse::<usize>()
                        .ok()?;
                    Some((num, name.into_owned()))
                })
                .collect();
            numbered.sort_by_key(|(n, _)| *n);
            numbered.into_iter().map(|(_, name)| name).collect()
        }
    };

    let mut total_bytes = 0usize;
    let mut out = Vec::with_capacity(slide_names.len());
    for name in slide_names {
        let xml = {
            let mut entry = archive
                .by_name(&name)
                .with_context(|| format!("missing slide part {name} in {}", p.display()))?;
            let mut xml = String::new();
            entry.read_to_string(&mut xml)?;
            xml
        };
        total_bytes += xml.len();
        let text = extract_xml_runs_text(&xml, "failed to parse slide XML")?
            .trim()
            .to_string();

        let mut notes = String::new();
        if with_notes {
            let (dir, file_name) = name.rsplit_once('/').unwrap_or(("", name.as_str()));
            let rels_xml = zip_entry_string(&mut archive, &format!("{dir}/_rels/{file_name}.rels"));
            let notes_part = rels_xml.and_then(|r| {
                opc_rels(&r, dir)
                    .into_iter()
                    .find(|(_, ty, _)| ty.ends_with("/notesSlide"))
                    .map(|(_, _, target)| target)
            });
            if let Some(notes_xml) = notes_part.and_then(|t| zip_entry_string(&mut archive, &t)) {
                total_bytes += notes_xml.len();
                notes = pptx_notes_body_text(&notes_xml)?;
            }
        }
        out.push((text, notes));
    }
    __boiler_record_read(total_bytes);
    Ok(out)
}

/// Extract slide-by-slide plain text from a PowerPoint `.pptx` file via bundled `zip` + `quick_xml`, in presentation order.
pub fn pptx_slides(path: impl AsRef<Path>) -> Result<Vec<String>> {
    Ok(pptx_read(path.as_ref(), false)?
        .into_iter()
        .map(|(text, _)| text)
        .collect())
}

/// Extract the speaker notes of each slide of a `.pptx` (aligned with `pptx_slides`, `""` for a slide without notes).
pub fn pptx_notes(path: impl AsRef<Path>) -> Result<Vec<String>> {
    Ok(pptx_read(path.as_ref(), true)?
        .into_iter()
        .map(|(_, notes)| notes)
        .collect())
}

/// `--- Slide N ---` blocks; with `with_notes`, a `--- Slide N notes ---` block follows each slide that has notes.
fn pptx_format(slides: &[(String, String)], with_notes: bool) -> String {
    slides
        .iter()
        .enumerate()
        .map(|(i, (text, notes))| {
            let mut block = format!("--- Slide {} ---\n{}", i + 1, text);
            if with_notes && !notes.is_empty() {
                block.push_str(&format!("\n--- Slide {} notes ---\n{}", i + 1, notes));
            }
            block
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Extract all slides from a PowerPoint `.pptx` file as formatted plain text, each followed by its speaker notes when it has any.
pub fn pptx_text(path: impl AsRef<Path>) -> Result<String> {
    Ok(pptx_format(&pptx_read(path.as_ref(), true)?, true))
}

/// Extract all `<table>` elements in HTML as a `Vec` of tables, each a `Vec<Vec<String>>` of trimmed cell texts.
pub fn html_tables(html: &str) -> Vec<Vec<Vec<String>>> {
    let doc = scraper::Html::parse_document(html);
    let tbl_sel = scraper::Selector::parse("table").unwrap();
    let tr_sel = scraper::Selector::parse("tr").unwrap();
    let cell_sel = scraper::Selector::parse("th, td").unwrap();

    let mut tables = Vec::new();
    for tbl in doc.select(&tbl_sel) {
        let mut rows = Vec::new();
        for tr in tbl.select(&tr_sel) {
            let cells: Vec<String> = tr
                .select(&cell_sel)
                .map(|c| {
                    c.text()
                        .collect::<String>()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect();
            if !cells.is_empty() {
                rows.push(cells);
            }
        }
        if !rows.is_empty() {
            tables.push(rows);
        }
    }
    tables
}

/// Parse one log line (JSON, Nginx/Apache access, Syslog, or generic timestamped text) into normalized fields.
pub fn parse_log_line(line: &str) -> Value {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return json!({ "format": "empty" });
    }
    if trimmed.starts_with('{') {
        if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(trimmed) {
            let pick_str = |keys: &[&str]| -> Option<String> {
                keys.iter().find_map(|k| {
                    map.get(*k).and_then(|v| {
                        v.as_str()
                            .map(str::to_string)
                            .or_else(|| v.as_i64().map(|n| n.to_string()))
                    })
                })
            };
            let pick_i64 = |keys: &[&str]| -> Option<i64> {
                keys.iter().find_map(|k| {
                    map.get(*k).and_then(|v| {
                        v.as_i64()
                            .or_else(|| v.as_str().and_then(|s| s.parse::<i64>().ok()))
                    })
                })
            };
            let pick_f64 = |keys: &[&str]| -> Option<f64> {
                keys.iter().find_map(|k| {
                    map.get(*k).and_then(|v| {
                        v.as_f64().or_else(|| {
                            v.as_str()
                                .and_then(|s| s.trim_end_matches("ms").parse::<f64>().ok())
                        })
                    })
                })
            };
            return json!({
                "format": "json",
                "ts": pick_str(&["ts", "timestamp", "time", "@timestamp"]),
                "level": pick_str(&["level", "severity", "lvl"]).map(|s| s.to_ascii_uppercase()),
                "service": pick_str(&["service", "logger", "app", "component"]),
                "method": pick_str(&["method", "http_method"]),
                "path": pick_str(&["path", "url", "uri"]),
                "status": pick_i64(&["status", "status_code", "code"]),
                "bytes": pick_i64(&["bytes", "size", "body_bytes_sent"]),
                "latency_ms": pick_f64(&["latency_ms", "duration_ms", "elapsed_ms", "rt"]),
                "ip": pick_str(&["ip", "remote_addr", "client_ip"]),
                "msg": pick_str(&["msg", "message", "err", "error"]),
            });
        }
    }

    if let Ok(re_access) = regex_cached(
        r#"^(\S+)\s+\S+\s+\S+\s+\[([^\]]+)\]\s+"([A-Z]+)\s+([^\s"]+)(?:\s+[^"]*)?"\s+(\d{3})\s+(\d+|-)(.*)$"#,
    ) {
        if let Some(caps) = re_access.captures(trimmed) {
            let status = caps.get(5).and_then(|m| m.as_str().parse::<i64>().ok());
            let bytes = caps.get(6).and_then(|m| m.as_str().parse::<i64>().ok());
            let tail = caps.get(7).map(|m| m.as_str()).unwrap_or("");
            let latency_ms = regex_cached(r"(?:rt|duration_ms|latency_ms)=([0-9]+(?:\.[0-9]+)?)")
                .ok()
                .and_then(|r| r.captures(tail))
                .and_then(|c| c.get(1)?.as_str().parse::<f64>().ok())
                .or_else(|| {
                    regex_cached(r"\b([0-9]+(?:\.[0-9]+)?)\s*ms\b")
                        .ok()
                        .and_then(|r| r.captures(tail))
                        .and_then(|c| c.get(1)?.as_str().parse::<f64>().ok())
                });
            let level = match status {
                Some(s) if s >= 500 => Some("ERROR"),
                Some(s) if s >= 400 => Some("WARN"),
                Some(_) => Some("INFO"),
                None => None,
            };
            return json!({
                "format": "access",
                "ts": caps.get(2).map(|m| m.as_str()),
                "level": level,
                "method": caps.get(3).map(|m| m.as_str()),
                "path": caps.get(4).map(|m| m.as_str()),
                "status": status,
                "bytes": bytes,
                "latency_ms": latency_ms,
                "ip": caps.get(1).map(|m| m.as_str()),
                "service": Value::Null,
                "msg": if tail.trim().is_empty() { Value::Null } else { Value::String(tail.trim().to_string()) },
            });
        }
    }

    if let Ok(re_syslog) = regex_cached(
        r"^([A-Z][a-z]{2}\s+\d{1,2}\s+\d{2}:\d{2}:\d{2})\s+\S+\s+([A-Za-z0-9._-]+?)(?:\[\d+\])?:\s+(.*)$",
    ) {
        if let Some(caps) = re_syslog.captures(trimmed) {
            let msg = caps.get(3).map(|m| m.as_str()).unwrap_or("");
            let up = msg.to_ascii_uppercase();
            let lvl = if up.contains("ERROR") || up.contains("FATAL") {
                Some("ERROR")
            } else if up.contains("WARN") {
                Some("WARN")
            } else {
                Some("INFO")
            };
            return json!({
                "format": "syslog",
                "ts": caps.get(1).map(|m| m.as_str()),
                "level": lvl,
                "service": caps.get(2).map(|m| m.as_str()),
                "method": Value::Null,
                "path": Value::Null,
                "status": Value::Null,
                "bytes": Value::Null,
                "latency_ms": Value::Null,
                "ip": Value::Null,
                "msg": msg,
            });
        }
    }

    if let Ok(re_monolog) = regex_cached(
        r"^\[(\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}[^\]]*)\]\s+([A-Za-z0-9_.-]+)\.(TRACE|DEBUG|INFO|NOTICE|WARNING|WARN|ERROR|CRITICAL|ALERT|EMERGENCY):\s+(.*)$",
    ) {
        if let Some(caps) = re_monolog.captures(trimmed) {
            let raw_lvl = &caps[3];
            let lvl = if raw_lvl == "WARNING" {
                "WARN"
            } else {
                raw_lvl
            };
            return json!({
                "format": "monolog",
                "ts": &caps[1],
                "level": lvl,
                "service": &caps[2],
                "method": Value::Null,
                "path": Value::Null,
                "status": Value::Null,
                "bytes": Value::Null,
                "latency_ms": Value::Null,
                "ip": Value::Null,
                "msg": &caps[4],
            });
        }
    }

    if let Ok(re_kv) = regex_cached(r#"([A-Za-z_][A-Za-z0-9_.-]*)=(?:"((?:[^"\\]|\\.)*)"|(\S+))"#) {
        let caps_list: Vec<_> = re_kv.captures_iter(trimmed).collect();
        if caps_list.len() >= 2 && !trimmed.starts_with('{') {
            let mut map: HashMap<String, String> = HashMap::new();
            for c in caps_list {
                let k = c[1].to_ascii_lowercase();
                let v = c
                    .get(2)
                    .or_else(|| c.get(3))
                    .map(|m| m.as_str().to_string())
                    .unwrap_or_default();
                map.insert(k, v);
            }
            if map.keys().any(|k| {
                matches!(
                    k.as_str(),
                    "level"
                        | "lvl"
                        | "severity"
                        | "ts"
                        | "time"
                        | "timestamp"
                        | "msg"
                        | "message"
                        | "err"
                        | "error"
                )
            }) {
                let pick = |keys: &[&str]| -> Option<String> {
                    keys.iter().find_map(|k| map.get(*k).cloned())
                };
                let status =
                    pick(&["status", "status_code", "code"]).and_then(|s| s.parse::<i64>().ok());
                let bytes = pick(&["bytes", "size"]).and_then(|s| s.parse::<i64>().ok());
                let latency_ms = pick(&["latency_ms", "duration_ms", "elapsed_ms", "rt"])
                    .and_then(|s| s.trim_end_matches("ms").parse::<f64>().ok());
                return json!({
                    "format": "logfmt",
                    "ts": pick(&["ts", "time", "timestamp"]),
                    "level": pick(&["level", "lvl", "severity"]).map(|s| s.to_ascii_uppercase()),
                    "service": pick(&["service", "logger", "app", "component"]),
                    "method": pick(&["method", "http_method"]),
                    "path": pick(&["path", "url", "uri"]),
                    "status": status,
                    "bytes": bytes,
                    "latency_ms": latency_ms,
                    "ip": pick(&["ip", "remote_addr", "client_ip"]),
                    "msg": pick(&["msg", "message", "error", "err"]),
                });
            }
        }
    }

    let ts =
        regex_cached(r"^(\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:?\d{2})?)")
            .ok()
            .and_then(|r| r.find(trimmed))
            .map(|m| m.as_str().to_string());
    let level = regex_cached(r"\b(TRACE|DEBUG|INFO|WARN|WARNING|ERROR|FATAL|PANIC)\b")
        .ok()
        .and_then(|r| r.find(trimmed))
        .map(|m| {
            let s = m.as_str();
            if s == "WARNING" {
                "WARN".to_string()
            } else {
                s.to_string()
            }
        });
    let latency_ms = regex_cached(r"\b(?:latency_ms|duration_ms|elapsed)=([0-9]+(?:\.[0-9]+)?)\b|\b([0-9]+(?:\.[0-9]+)?)\s*ms\b")
        .ok()
        .and_then(|r| r.captures(trimmed))
        .and_then(|c| c.get(1).or_else(|| c.get(2))?.as_str().parse::<f64>().ok());
    json!({
        "format": "text",
        "ts": ts,
        "level": level,
        "service": Value::Null,
        "method": Value::Null,
        "path": Value::Null,
        "status": Value::Null,
        "bytes": Value::Null,
        "latency_ms": latency_ms,
        "ip": Value::Null,
        "msg": trimmed,
    })
}

const SECRET_RULES: &[(&str, &str)] = &[
    ("aws_access_key", r"\bAKIA[0-9A-Z]{16}\b"),
    (
        "github_token",
        r"\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{30,}|\bgithub_pat_[A-Za-z0-9_]{20,}",
    ),
    (
        "api_secret_key",
        r"\bsk-(?:live|test|proj|ant-api03-)[A-Za-z0-9_-]{16,}|\bsk-[A-Za-z0-9]{32,}\b",
    ),
    ("slack_token", r"\bxox[baprs]-[A-Za-z0-9-]{10,}\b"),
    ("google_api_key", r"\bAIza[0-9A-Za-z_-]{35}\b"),
    (
        "private_key",
        r"-----BEGIN (?:RSA |EC |DSA |OPENSSH |PGP )?PRIVATE KEY-----",
    ),
    (
        "jwt",
        r"\beyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\b",
    ),
];

fn mask_secret_preview(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    if chars.len() <= 8 {
        return "****".to_string();
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}****{tail}")
}

/// Scan a file or repository directory for common secret/key patterns without exposing raw secret values.
pub fn scan_secrets(path: impl AsRef<Path>) -> Result<Vec<Value>> {
    let p = path.as_ref();
    let files: Vec<PathBuf> = if p.is_file() {
        vec![p.to_path_buf()]
    } else if p.is_dir() {
        walk_repo(p, &[])
    } else {
        bail!("path not found: {}", p.display());
    };

    let compiled: Vec<(&str, Regex)> = SECRET_RULES
        .iter()
        .filter_map(|(kind, pat)| regex_cached(pat).ok().map(|re| (*kind, re)))
        .collect();

    let mut findings: Vec<(String, usize, String, String)> = files
        .par_iter()
        .flat_map(|fp| {
            let Ok(txt) = fs::read_to_string(fp) else {
                return Vec::new();
            };
            LOCAL_READ_BYTES.fetch_add(txt.len() as u64, Ordering::Relaxed);
            LOCAL_READ_FILES.fetch_add(1, Ordering::Relaxed);
            let f_str = fp.to_string_lossy().into_owned();
            let mut local = Vec::new();
            for (idx, line) in txt.lines().enumerate() {
                for (kind, re) in &compiled {
                    for m in re.find_iter(line) {
                        local.push((
                            f_str.clone(),
                            idx + 1,
                            (*kind).to_string(),
                            mask_secret_preview(m.as_str()),
                        ));
                    }
                }
            }
            local
        })
        .collect();

    findings.sort();
    Ok(findings
        .into_iter()
        .map(|(file, line, kind, masked)| {
            json!({
                "file": file,
                "line": line,
                "kind": kind,
                "masked": masked,
            })
        })
        .collect())
}

/// Mask API keys, tokens, Bearer headers, and PEM private keys before sharing logs/text with an LLM.
pub fn redact_secrets(text: &str) -> String {
    let mut out = text.to_string();
    if let Ok(re_pem) = regex_cached(
        r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----.*?-----END [A-Z0-9 ]*PRIVATE KEY-----",
    ) {
        out = re_pem
            .replace_all(&out, "[REDACTED_PRIVATE_KEY]")
            .into_owned();
    }
    if let Ok(re_bearer) = regex_cached(r"(?i)\bBearer\s+[A-Za-z0-9._~+/-]{12,}=*") {
        out = re_bearer
            .replace_all(&out, "Bearer [REDACTED_TOKEN]")
            .into_owned();
    }
    for (kind, pat) in SECRET_RULES {
        if let Ok(re) = regex_cached(pat) {
            let tag = format!("[REDACTED_{}]", kind.to_ascii_uppercase());
            out = re.replace_all(&out, tag.as_str()).into_owned();
        }
    }
    out
}

/// Mask secrets plus common PII (emails, SSNs, credit-card-like digit sequences).
pub fn redact_pii(text: &str) -> String {
    let mut out = redact_secrets(text);
    if let Ok(re_email) = regex_cached(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b") {
        out = re_email.replace_all(&out, "[REDACTED_EMAIL]").into_owned();
    }
    if let Ok(re_ssn) = regex_cached(r"\b\d{3}-\d{2}-\d{4}\b") {
        out = re_ssn.replace_all(&out, "[REDACTED_SSN]").into_owned();
    }
    if let Ok(re_card) = regex_cached(r"\b(?:\d[ -]?){13,18}\d\b") {
        out = re_card.replace_all(&out, "[REDACTED_CARD]").into_owned();
    }
    out
}

/// Resolve host to sorted deduplicated IP address strings.
pub fn dns_lookup(host: &str) -> Result<Vec<String>> {
    if is_no_net() {
        bail!("blocked by --no-net: dns_lookup({host})");
    }
    use std::net::ToSocketAddrs;
    let target = if host.contains(':') {
        host.to_string()
    } else {
        format!("{host}:80")
    };
    let mut set = BTreeSet::new();
    for addr in target
        .to_socket_addrs()
        .with_context(|| format!("DNS resolution failed for `{host}`"))?
    {
        set.insert(addr.ip().to_string());
    }
    Ok(set.into_iter().collect())
}

/// Test whether a TCP port accepts connections within `timeout_ms`.
pub fn port_open(host: &str, port: u16, timeout_ms: u64) -> Result<bool> {
    if is_no_net() {
        bail!("blocked by --no-net: port_open({host}:{port})");
    }
    use std::net::{TcpStream, ToSocketAddrs};
    let target = format!("{host}:{port}");
    let timeout = Duration::from_millis(timeout_ms.max(1));
    let Ok(addrs) = target.to_socket_addrs() else {
        return Ok(false);
    };
    for addr in addrs {
        if TcpStream::connect_timeout(&addr, timeout).is_ok() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Run a concurrent HTTP GET load benchmark and return latency percentiles (`p50_ms`, `p95_ms`, `p99_ms`) and status counts.
pub fn http_bench(url: &str, requests: usize, concurrency: usize) -> Result<Value> {
    if is_no_net() {
        bail!("blocked by --no-net: http_bench({url})");
    }
    let total_reqs = requests.max(1);
    let workers = concurrency.clamp(1, total_reqs).min(128);
    __boiler_init_tls();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("failed to build Tokio runtime")?;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .context("failed to build HTTP client")?;
    let next_idx = Arc::new(AtomicU64::new(0));
    let wall_start = Instant::now();

    let per_worker = rt.block_on(async {
        let mut handles = Vec::with_capacity(workers);
        for _ in 0..workers {
            let c = client.clone();
            let idx = next_idx.clone();
            let u = url.to_string();
            handles.push(tokio::spawn(async move {
                let mut lats: Vec<f64> = Vec::new();
                let mut statuses: HashMap<u16, usize> = HashMap::new();
                let mut errs = 0usize;
                loop {
                    let cur = idx.fetch_add(1, Ordering::Relaxed) as usize;
                    if cur >= total_reqs {
                        break;
                    }
                    let t0 = Instant::now();
                    match c.get(&u).send().await {
                        Ok(resp) => {
                            let code = resp.status().as_u16();
                            let _ = resp.bytes().await;
                            lats.push(t0.elapsed().as_secs_f64() * 1000.0);
                            *statuses.entry(code).or_insert(0) += 1;
                        }
                        Err(_) => {
                            lats.push(t0.elapsed().as_secs_f64() * 1000.0);
                            errs += 1;
                        }
                    }
                }
                (lats, statuses, errs)
            }));
        }
        let mut all_lats = Vec::with_capacity(total_reqs);
        let mut status_counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut errors = 0usize;
        for h in handles {
            if let Ok((lats, st, er)) = h.await {
                all_lats.extend(lats);
                for (code, cnt) in st {
                    *status_counts.entry(code.to_string()).or_insert(0) += cnt;
                }
                errors += er;
            }
        }
        (all_lats, status_counts, errors)
    });

    let total_ms = wall_start.elapsed().as_secs_f64() * 1000.0;
    let (mut lats, status_counts, errors) = per_worker;
    lats.sort_by(f64::total_cmp);
    let ok_count = total_reqs.saturating_sub(errors);
    let min_ms = lats.first().copied().unwrap_or(0.0);
    let max_ms = lats.last().copied().unwrap_or(0.0);
    let mean_ms = if lats.is_empty() {
        0.0
    } else {
        lats.iter().sum::<f64>() / lats.len() as f64
    };
    let r2 = |x: f64| (x * 100.0).round() / 100.0;
    let rps = if total_ms > 0.0 {
        (total_reqs as f64) / (total_ms / 1000.0)
    } else {
        0.0
    };

    Ok(json!({
        "url": url,
        "requests": total_reqs,
        "concurrency": workers,
        "ok": ok_count,
        "errors": errors,
        "status_counts": status_counts,
        "total_ms": r2(total_ms),
        "rps": r2(rps),
        "min_ms": r2(min_ms),
        "mean_ms": r2(mean_ms),
        "p50_ms": r2(percentile(&lats, 50.0)),
        "p95_ms": r2(percentile(&lats, 95.0)),
        "p99_ms": r2(percentile(&lats, 99.0)),
        "max_ms": r2(max_ms),
    }))
}

/// Compute lowercase hex MD5 digest of `data` (e.g. S3 ETag / legacy checksum verification).
pub fn md5_hex(data: impl AsRef<[u8]>) -> String {
    use md5::Digest as _;
    hex::encode(md5::Md5::digest(data.as_ref()))
}

/// Compute CRC32 checksum of `data`.
pub fn crc32_u32(data: impl AsRef<[u8]>) -> u32 {
    crc32fast::hash(data.as_ref())
}

/// Percent-encode a string using RFC 3986 unreserved characters (`A-Za-z0-9-._~`).
pub fn url_encode(s: &str) -> String {
    const RFC3986_UNRESERVED: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'.')
        .remove(b'_')
        .remove(b'~');
    percent_encoding::utf8_percent_encode(s, RFC3986_UNRESERVED).to_string()
}

/// Decode a percent-encoded UTF-8 string.
pub fn url_decode(s: &str) -> Result<String> {
    let decoded = percent_encoding::percent_decode_str(s)
        .decode_utf8()
        .context("percent-decoded bytes are not valid UTF-8")?;
    Ok(decoded.into_owned())
}

static FANCY_REGEX_CACHE: OnceLock<Mutex<AHashMap<String, fancy_regex::Regex>>> = OnceLock::new();

/// Compile (and cache process-wide in warm workers) a `fancy-regex` supporting lookahead, lookbehind, and backreferences.
pub fn fancy_regex_cached(pattern: &str) -> Result<fancy_regex::Regex> {
    let cache = FANCY_REGEX_CACHE.get_or_init(|| Mutex::new(AHashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(re) = guard.get(pattern) {
            return Ok(re.clone());
        }
    }
    let compiled = fancy_regex::Regex::new(pattern)
        .with_context(|| format!("invalid fancy_regex_cached pattern: {pattern}"))?;
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 1024 {
            guard.clear();
        }
        guard.insert(pattern.to_string(), compiled.clone());
    }
    Ok(compiled)
}

/// Evaluate an RFC 9535 JSONPath expression (e.g. `"$.items[*].name"`) against `val`.
pub fn json_path(val: &Value, expr: &str) -> Result<Vec<Value>> {
    let path = serde_json_path::JsonPath::parse(expr)
        .with_context(|| format!("invalid JSONPath `{expr}`"))?;
    Ok(path.query(val).all().into_iter().cloned().collect())
}

/// Compute an RFC 6902 JSON Patch (`Value::Array`) transforming `left` into `right`.
pub fn json_patch_diff(left: &Value, right: &Value) -> Value {
    serde_json::to_value(json_patch::diff(left, right)).unwrap_or_else(|_| Value::Array(Vec::new()))
}

/// Apply an RFC 6902 JSON Patch (`Value::Array`) to `doc` without mutating the input.
pub fn json_patch_apply(doc: &Value, patch: &Value) -> Result<Value> {
    let mut out = doc.clone();
    let parsed: json_patch::Patch =
        serde_json::from_value(patch.clone()).context("invalid RFC 6902 JSON Patch")?;
    json_patch::patch(&mut out, &parsed).context("failed to apply JSON Patch")?;
    Ok(out)
}

/// Validate `instance` against a JSON Schema (Draft 4..2020-12); returns empty `Vec` when valid.
pub fn json_schema_validate(schema: &Value, instance: &Value) -> Result<Vec<String>> {
    let validator =
        jsonschema::validator_for(schema).map_err(|e| anyhow!("invalid JSON Schema: {e}"))?;
    Ok(validator
        .iter_errors(instance)
        .map(|e| {
            let path = e.instance_path().to_string();
            if path.is_empty() {
                e.to_string()
            } else {
                format!("{path}: {e}")
            }
        })
        .collect())
}

/// Compress `bytes` using Brotli (quality 6, window 22).
pub fn brotli_compress(bytes: impl AsRef<[u8]>) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut encoder = brotli::CompressorWriter::new(&mut out, 4096, 6, 22);
        encoder.write_all(bytes.as_ref())?;
        encoder.flush()?;
    }
    Ok(out)
}

/// Decompress Brotli-encoded `bytes`.
pub fn brotli_decompress(bytes: impl AsRef<[u8]>) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut decoder = brotli::Decompressor::new(bytes.as_ref(), 4096);
    decoder
        .read_to_end(&mut out)
        .context("failed to decompress Brotli stream")?;
    Ok(out)
}

/// Normalize to NFD and strip Unicode combining diacritics (e.g. `"café"` -> `"cafe"`).
pub fn strip_accents(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization as _;
    s.nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .collect()
}

/// Split `s` into extended Unicode grapheme clusters.
pub fn graphemes(s: &str) -> Vec<String> {
    use unicode_segmentation::UnicodeSegmentation as _;
    s.graphemes(true).map(str::to_string).collect()
}

/// Parse the first X.509 PEM certificate in `pem_str` and inspect subject, issuer, serial, and expiry.
pub fn x509_inspect_pem(pem_str: &str) -> Result<Value> {
    use x509_cert::der::DecodePem as _;
    let cert = x509_cert::Certificate::from_pem(pem_str.as_bytes())
        .map_err(|e| anyhow!("failed to parse X.509 PEM certificate: {e}"))?;
    let tbs = cert.tbs_certificate();
    let nb_unix = tbs.validity().not_before.to_unix_duration().as_secs() as i64;
    let na_unix = tbs.validity().not_after.to_unix_duration().as_secs() as i64;
    let nb_dt = chrono::DateTime::from_timestamp(nb_unix, 0)
        .map(|d| d.to_rfc3339())
        .unwrap_or_default();
    let na_dt = chrono::DateTime::from_timestamp(na_unix, 0)
        .map(|d| d.to_rfc3339())
        .unwrap_or_default();
    let now_unix = Utc::now().timestamp();
    let expired = now_unix > na_unix;
    let days_remaining = (na_unix - now_unix) / 86_400;
    Ok(json!({
        "subject": tbs.subject().to_string(),
        "issuer": tbs.issuer().to_string(),
        "serial": hex_encode(tbs.serial_number().as_bytes()),
        "not_before_unix": nb_unix,
        "not_after_unix": na_unix,
        "not_before": nb_dt,
        "not_after": na_dt,
        "expired": expired,
        "days_remaining": days_remaining,
    }))
}

/// The first `max` characters of `s`, with `...` at the end when something was cut.
pub fn clip(s: &str, max: usize) -> String {
    let mut out: String = s.chars().take(max).collect();
    if s.chars().count() > max {
        out.push_str("...");
    }
    out
}

/// Replace exactly one occurrence of the literal text `from` in `text` (no regex, no escaping).
/// Errors and names the count when `from` occurs zero times or more than once.
pub fn replace_once(text: &mut String, from: &str, to: &str) -> Result<()> {
    if from.is_empty() {
        bail!("replace_once: the text to find is empty");
    }
    let n = text.matches(from).count();
    if n != 1 {
        bail!(
            "replace_once: found {n} matches, expected exactly 1, for {:?}",
            clip(from, 80)
        );
    }
    *text = text.replacen(from, to, 1);
    Ok(())
}

/// Apply literal `(from, to)` edits to a file, each of which must match exactly once. Nothing is
/// written unless every edit applies; the error names the failed edit and its match count.
pub fn edit_file(path: impl AsRef<Path>, edits: &[(&str, &str)]) -> Result<()> {
    let p = path.as_ref();
    let mut text = read(p)?;
    for (i, (from, to)) in edits.iter().enumerate() {
        replace_once(&mut text, from, to).with_context(|| {
            format!(
                "edit_file: edit {} of {} in {}",
                i + 1,
                edits.len(),
                p.display()
            )
        })?;
    }
    write(p, text)
}

/// Append bytes or a string to a file, creating it and its parent directories if needed.
pub fn append(path: impl AsRef<Path>, data: impl AsRef<[u8]>) -> Result<()> {
    let p = path.as_ref();
    let bytes = data.as_ref();
    if check_write_allowed("append", p)? {
        println!("[dry-run] append {} bytes to {}", bytes.len(), p.display());
        return Ok(());
    }
    ensure_parent(p)?;
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(p)
        .and_then(|mut f| f.write_all(bytes))
        .with_context(|| format!("failed to append to {}", p.display()))
}

/// Run `cmd` in a shell with `pipefail`, so a failing part of a pipeline fails the command.
fn pipefail_output(cmd: &str) -> Result<std::process::Output> {
    static HAS_BASH: OnceLock<bool> = OnceLock::new();
    let has_bash = *HAS_BASH.get_or_init(|| {
        command("bash")
            .args(["-c", "exit 0"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    });
    let mut c = if has_bash {
        let mut c = command("bash");
        c.args(["-o", "pipefail", "-c", cmd]);
        c
    } else {
        let mut c = command("sh");
        c.arg("-c").arg(format!("set -o pipefail; {cmd}"));
        c
    };
    c.output()
        .with_context(|| format!("failed to run shell command: {cmd}"))
}

/// Last `n` non-empty lines of stdout followed by stderr, without ANSI escapes.
fn output_tail(out: &std::process::Output, n: usize) -> String {
    let mut all = String::from_utf8_lossy(&out.stdout).into_owned();
    let err = String::from_utf8_lossy(&out.stderr);
    if !err.trim().is_empty() {
        if !all.is_empty() && !all.ends_with('\n') {
            all.push('\n');
        }
        all.push_str(&err);
    }
    let clean = strip_ansi_bytes_for_compact(&all);
    let lines: Vec<&str> = clean
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// Like `sh`, but with `pipefail`: `a | tail -2` fails when `a` fails. The error carries the exit
/// status and the last 20 output lines (stdout and stderr).
pub fn sh_strict(cmd: &str) -> Result<String> {
    if is_read_only() || is_dry_run() {
        bail!("blocked by safety mode: sh_strict({cmd})");
    }
    let out = pipefail_output(cmd)?;
    if !out.status.success() {
        bail!(
            "command `{cmd}` exited with {}:\n{}",
            out.status,
            output_tail(&out, 20)
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

/// Run every shell command (with `pipefail`) and print one line per command: `ok` or `FAIL`, the
/// exit code, the time, then the last output lines (2 on success, 15 on failure). All commands
/// run; the result is an error that names the failed ones, so `checks(&[..])?` stops the script
/// before a later step such as a commit.
pub fn checks(cmds: &[&str]) -> Result<()> {
    if is_read_only() || is_dry_run() {
        bail!("blocked by safety mode: checks");
    }
    let mut failed = Vec::new();
    for cmd in cmds {
        let start = Instant::now();
        let out = pipefail_output(cmd)?;
        let ok = out.status.success();
        let code = out
            .status
            .code()
            .map(|c| c.to_string())
            .unwrap_or_else(|| "signal".to_string());
        println!(
            "{} exit={code} {:.1}s  {cmd}",
            if ok { "ok  " } else { "FAIL" },
            start.elapsed().as_secs_f64()
        );
        for line in output_tail(&out, if ok { 2 } else { 15 }).lines() {
            println!("     {line}");
        }
        if !ok {
            failed.push(*cmd);
        }
    }
    if !failed.is_empty() {
        bail!(
            "{} of {} checks failed: {}",
            failed.len(),
            cmds.len(),
            failed.join(" | ")
        );
    }
    Ok(())
}

/// A file that `mutate` changed. The journal in `.boiler_cache/mutate` holds the original text and
/// is locked while this process lives, so boiler can restore the file after a timeout kill.
struct Mutation {
    path: PathBuf,
    original: String,
    journal_path: PathBuf,
    _journal: fs::File,
}

impl Mutation {
    fn start(path: &Path, original: String, mutant: &str) -> Result<Self> {
        let abs = std::path::absolute(path)?;
        let key = fnv1a_hex(&abs.to_string_lossy());
        let journal_path =
            std::path::absolute(Path::new(".boiler_cache/mutate").join(format!("{key}.json")))?;
        ensure_parent(&journal_path)?;
        let mut journal = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&journal_path)
            .with_context(|| format!("failed to open {}", journal_path.display()))?;
        if journal.try_lock().is_err() {
            bail!("mutate: another run changes {} now", path.display());
        }
        let mut left = String::new();
        journal.read_to_string(&mut left)?;
        let saved = serde_json::from_str::<Value>(&left).unwrap_or_default();
        // A journal of a stopped run is no problem once the file has its original text again.
        if !left.is_empty() && saved["original"].as_str() != Some(original.as_str()) {
            bail!(
                "mutate: a stopped run left {} changed. Its original text is in {}: restore the file if needed, then delete that file",
                path.display(),
                journal_path.display()
            );
        }
        journal.set_len(0)?;
        io::Seek::rewind(&mut journal)?;
        let entry = json!({"path": abs, "original": original, "mutant": mutant});
        journal.write_all(entry.to_string().as_bytes())?;
        let guard = Self {
            path: abs,
            original,
            journal_path,
            _journal: journal,
        };
        write(path, mutant)?;
        Ok(guard)
    }
}

impl Drop for Mutation {
    fn drop(&mut self) {
        match fs::write(&self.path, &self.original) {
            Ok(()) => {
                let _ = fs::remove_file(&self.journal_path);
            }
            Err(e) => eprintln!(
                "mutate: cannot restore {}: {e}. The original text is in {}",
                self.path.display(),
                self.journal_path.display()
            ),
        }
    }
}

/// The only place in `text` that is `from` with other white space, such as a line that a formatter
/// split. `None` when `from` itself occurs, or when there is no such place or more than one.
fn loose_match(text: &str, from: &str) -> Option<std::ops::Range<usize>> {
    if text.contains(from) || from.trim().is_empty() {
        return None;
    }
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut pattern = String::new();
    let mut last: Option<char> = None;
    let mut space = false;
    for c in from.trim().chars() {
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if let Some(l) = last {
            pattern.push_str(match (is_word(l) && is_word(c), space) {
                (true, true) => r"\s+",
                (true, false) => "",
                // A formatter adds a comma after the last argument.
                (false, _) if matches!(c, ')' | ']' | '}') && l != ',' => r"\s*(?:,\s*)?",
                (false, _) => r"\s*",
            });
        }
        pattern.push_str(&regex::escape(c.encode_utf8(&mut [0; 4])));
        last = Some(c);
        space = false;
    }
    let re = Regex::new(&pattern).ok()?;
    let mut found = re.find_iter(text);
    let one = found.next()?.range();
    found.next().is_none().then_some(one)
}

/// Show that a test command notices a change. For each `(path, from, to)` edit: apply it alone
/// (`from` must match exactly once; when it does not occur, differences in white space and the
/// trailing comma of a formatter are ignored), run `cmd` with `pipefail`, and restore the file. Prints
/// `caught` when the command fails, with the reason, and `MISSED` with the last output lines when it
/// still passes. Errors when an edit was missed. The command must pass before any edit. The file is
/// also restored after a panic or a timeout of the run.
pub fn mutate(cmd: &str, edits: &[(&str, &str, &str)]) -> Result<()> {
    if is_read_only() || is_dry_run() {
        bail!("blocked by safety mode: mutate");
    }
    let mut planned = Vec::new();
    for (i, (path, from, to)) in edits.iter().enumerate() {
        let original = read(path)?;
        let mut mutant = original.clone();
        let found = match loose_match(&original, from) {
            Some(range) => {
                println!(
                    "note: edit {} matches with other white space: {:?}",
                    i + 1,
                    clip(&original[range.clone()], 80)
                );
                mutant.replace_range(range, to.trim());
                Ok(())
            }
            None => replace_once(&mut mutant, from, to),
        };
        found.with_context(|| format!("mutate: edit {} of {} in {path}", i + 1, edits.len()))?;
        planned.push((path, from, to, original, mutant));
    }
    let out = pipefail_output(cmd)?;
    if !out.status.success() {
        bail!(
            "mutate: `{cmd}` fails before any edit ({}):\n{}",
            out.status,
            output_tail(&out, 15)
        );
    }
    let mut missed = Vec::new();
    for (i, (path, from, to, original, mutant)) in planned.into_iter().enumerate() {
        let start = Instant::now();
        let guard = Mutation::start(Path::new(path), original, &mutant)?;
        let out = pipefail_output(cmd);
        drop(guard);
        let out = out?;
        let caught = !out.status.success();
        let line = format!(
            "{} {:.1}s  {}. {path}: {:?} -> {:?}",
            if caught { "caught" } else { "MISSED" },
            start.elapsed().as_secs_f64(),
            i + 1,
            clip(from, 60),
            clip(to, 60)
        );
        if caught {
            // Tells a failed test from code that does not compile.
            let tail = output_tail(&out, 20);
            let speaks = |l: &&str| {
                let l = l.to_lowercase();
                ["error", "fail", "exception"].iter().any(|w| l.contains(w))
            };
            match tail.lines().rfind(speaks).or(tail.lines().last()) {
                Some(why) => println!("{line} ({})", clip(why.trim(), 100)),
                None => println!("{line}"),
            }
        } else {
            // Can show why, for example that no test ran.
            println!("{line}");
            for l in output_tail(&out, 3).lines() {
                println!("     {l}");
            }
            missed.push((i + 1).to_string());
        }
    }
    if !missed.is_empty() {
        bail!(
            "mutate: {} of {} edits missed: {}",
            missed.len(),
            edits.len(),
            missed.join(", ")
        );
    }
    Ok(())
}

/// Run git in `dir` (the current directory when empty) and return stdout.
fn git_in(dir: &Path, args: &[&str]) -> Result<String> {
    let mut c = git_command();
    if !dir.as_os_str().is_empty() {
        c.arg("-C").arg(dir);
    }
    let out = c.args(args).output().context("failed to spawn git")?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!("git {} failed: {}", args.join(" "), stderr.trim());
    }
    let s = String::from_utf8_lossy(&out.stdout).into_owned();
    __boiler_record_read(s.len());
    Ok(s)
}

/// The folder of `path` that exists on disk (a deleted folder is skipped) and the rest of the path
/// with `/`, for git commands that run in that folder.
fn git_dir_and_name(path: &Path) -> Result<(PathBuf, String)> {
    let mut dir = path.parent().unwrap_or(Path::new(""));
    while !dir.as_os_str().is_empty() && !dir.is_dir() {
        dir = dir.parent().unwrap_or(Path::new(""));
    }
    let name = path.strip_prefix(dir).unwrap_or(path).to_string_lossy();
    if name.is_empty() || path.file_name().is_none() {
        bail!("`{}` has no file name", path.display());
    }
    let name = if cfg!(windows) {
        name.replace('\\', "/")
    } else {
        name.into_owned()
    };
    Ok((dir.to_path_buf(), name))
}

/// Run git in `dir` with `input` on stdin and return stdout, which must be UTF-8.
fn git_text(dir: &Path, args: &[&str], input: Option<&str>) -> Result<String> {
    let mut c = git_command();
    if !dir.as_os_str().is_empty() {
        c.arg("-C").arg(dir);
    }
    c.args(args)
        .stdin(match input {
            Some(_) => std::process::Stdio::piped(),
            None => std::process::Stdio::null(),
        })
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = c.spawn().context("failed to spawn git")?;
    if let (Some(mut pipe), Some(text)) = (child.stdin.take(), input) {
        // git reads all of stdin before it prints, so this cannot block. A git that stopped
        // early reports why below.
        let _ = pipe.write_all(text.as_bytes());
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!("git {} failed: {}", args.join(" "), stderr.trim());
    }
    __boiler_record_read(out.stdout.len());
    String::from_utf8(out.stdout).map_err(|_| anyhow!("git {}: not UTF-8 text", args.join(" ")))
}

/// The text of `path` at a git version such as `HEAD`, `main` or a commit; an empty `rev` is the
/// staged version. Works in a `--read-only` run, and for a file that is gone from the disk.
pub fn git_show(rev: &str, path: impl AsRef<Path>) -> Result<String> {
    let rev = rev.trim();
    let (dir, name) = git_dir_and_name(path.as_ref()).context("git_show")?;
    if rev.starts_with('-') {
        bail!("git_show: `{rev}` is not a git version");
    }
    git_text(
        &dir,
        &["cat-file", "blob", &format!("{rev}:./{name}")],
        None,
    )
    .with_context(|| format!("git_show: no text at `{rev}:{}`", path.as_ref().display()))
}

/// Stage `text` as the content of `path` and leave the file on disk as it is. `text` goes into
/// the index byte for byte, without line end conversion. The file mode is kept.
pub fn stage_text(path: impl AsRef<Path>, text: &str) -> Result<()> {
    let p = path.as_ref();
    if is_read_only() || is_dry_run() {
        bail!("blocked by safety mode: stage_text({})", p.display());
    }
    let (dir, name) = git_dir_and_name(p).context("stage_text")?;
    let spec = format!(":(literal){name}");
    let entry = git_text(&dir, &["ls-files", "-s", "--", &spec], None)?;
    let mode = match entry.lines().collect::<Vec<_>>()[..] {
        [] => "100644",
        [one] if one.starts_with("100") => one.split(' ').next().unwrap_or("100644"),
        [_] => bail!("stage_text: {} is not a regular file in git", p.display()),
        _ => bail!("stage_text: {} has a merge conflict", p.display()),
    };
    let hash = git_text(&dir, &["hash-object", "-w", "--stdin"], Some(text))?;
    // --cacheinfo takes the path from the top of the repository.
    let prefix = git_text(&dir, &["rev-parse", "--show-prefix"], None)?;
    let full = format!("{}{name}", prefix.trim_end_matches(['\r', '\n']));
    let info = format!("{mode},{},{full}", hash.trim());
    git_text(&dir, &["update-index", "--add", "--cacheinfo", &info], None)?;
    Ok(())
}

/// Stage only the changes of `path` that have an added or removed line matching the regex
/// `pattern` (an empty one takes all), and leave the file on disk as it is. A change is a group
/// of touching lines, as in `git diff -U0`. Returns how many changes it staged and how many are
/// left. Errors when none matches. `git add -p` without a terminal.
pub fn stage_hunks(path: impl AsRef<Path>, pattern: &str) -> Result<(usize, usize)> {
    let p = path.as_ref();
    if is_read_only() || is_dry_run() {
        bail!("blocked by safety mode: stage_hunks({})", p.display());
    }
    let re = regex_cached(pattern)?;
    let (dir, name) = git_dir_and_name(p).context("stage_hunks")?;
    let staged = git_show("", p).with_context(|| {
        format!(
            "stage_hunks: {} is not in the index; use `git add` or stage_text for a new file",
            p.display()
        )
    })?;
    let spec = format!(":(literal){name}");
    let diff = git_text(
        &dir,
        &[
            "diff",
            "-U0",
            "--inter-hunk-context=0",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--",
            &spec,
        ],
        None,
    )?;
    let head = regex_cached(r"^@@ -(\d+)(?:,(\d+))? \+\d+(?:,\d+)? @@")?;
    // (first old line, number of old lines, new text, picked)
    let mut hunks: Vec<(usize, usize, String, bool)> = Vec::new();
    let mut last_added = false;
    for line in diff.split_inclusive('\n') {
        if let Some(c) = head.captures(line) {
            let count = c.get(2).map_or(Ok(1), |m| m.as_str().parse())?;
            let at: usize = c[1].parse()?;
            // `-5,0` inserts after line 5, `-5,2` replaces from line 5 on.
            let start = if count == 0 { at } else { at - 1 };
            hunks.push((start, count, String::new(), false));
            continue;
        }
        let Some(hunk) = hunks.last_mut() else {
            continue;
        };
        match line.as_bytes().first() {
            // "\ No newline at end of file" is about the line before it.
            Some(b'\\') if last_added => {
                hunk.2.pop();
            }
            Some(sign @ (b'+' | b'-')) => {
                last_added = *sign == b'+';
                if last_added {
                    hunk.2.push_str(&line[1..]);
                }
                hunk.3 |= re.is_match(line[1..].trim_end_matches(['\r', '\n']));
            }
            _ => {}
        }
    }
    let picked = hunks.iter().filter(|h| h.3).count();
    if hunks.is_empty() {
        bail!("stage_hunks: {} has no unstaged text change", p.display());
    }
    if picked == 0 {
        bail!(
            "stage_hunks: none of the {} changes in {} has a line that matches `{pattern}`",
            hunks.len(),
            p.display()
        );
    }
    let old: Vec<&str> = staged.split_inclusive('\n').collect();
    let (mut text, mut at) = (String::new(), 0);
    for (start, count, new, _) in hunks.iter().filter(|h| h.3) {
        text.extend(old[at..*start].iter().copied());
        text.push_str(new);
        at = start + count;
    }
    text.extend(old[at..].iter().copied());
    stage_text(p, &text)?;
    Ok((picked, hunks.len() - picked))
}

/// Line ranges `(first, last)`, 1-based and inclusive, that the working copy of `path` adds or
/// changes against `base` (default `HEAD`), from `git diff -U0`. An untracked file is one range
/// over all its lines.
pub fn changed_lines(path: impl AsRef<Path>, base: Option<&str>) -> Result<Vec<(usize, usize)>> {
    let p = path.as_ref();
    let dir = p.parent().unwrap_or(Path::new(""));
    let name = p
        .file_name()
        .with_context(|| format!("changed_lines: `{}` has no file name", p.display()))?
        .to_string_lossy()
        .into_owned();
    let status = git_in(dir, &["status", "--porcelain=v1", "--", &name])?;
    if status.starts_with("??") {
        let n = fs::read_to_string(p)
            .map(|s| s.lines().count())
            .unwrap_or(0);
        return Ok(if n > 0 { vec![(1, n)] } else { Vec::new() });
    }
    let base = base
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("HEAD");
    let diff = git_in(
        dir,
        &[
            "diff",
            "-U0",
            "--no-color",
            "--no-ext-diff",
            base,
            "--",
            &name,
        ],
    )?;
    let re = regex_cached(r"(?m)^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@")?;
    Ok(re
        .captures_iter(&diff)
        .filter_map(|c| {
            let start: usize = c[1].parse().ok()?;
            let len: usize = match c.get(2) {
                Some(m) => m.as_str().parse().ok()?,
                None => 1,
            };
            (len > 0).then(|| (start, start + len - 1))
        })
        .collect())
}

/// `file:line` at the start of a finding; the file can begin with a Windows drive (`D:\`).
const FINDING_RE: &str = r"^\s*((?:[A-Za-z]:[\\/])?[^\s:][^:]*):(\d+)\b";

/// Keep the lines of a `file:line...` listing (ESLint `-f unix`, PHPStan `--error-format=raw`,
/// rustc short, grep -n) whose line is one that `changed_lines(file, base)` reports. Lines
/// without a `file:line` prefix are dropped.
pub fn only_changed_lines(findings: &str, base: Option<&str>) -> Result<Vec<String>> {
    let re = regex_cached(FINDING_RE)?;
    let mut cache: HashMap<String, Vec<(usize, usize)>> = HashMap::new();
    let mut kept = Vec::new();
    for line in findings.lines() {
        let Some(c) = re.captures(line) else {
            continue;
        };
        let Ok(n) = c[2].parse::<usize>() else {
            continue;
        };
        let file = c[1].trim().to_string();
        if !cache.contains_key(&file) {
            let ranges = changed_lines(&file, base)?;
            cache.insert(file.clone(), ranges);
        }
        if cache[&file].iter().any(|(a, b)| (*a..=*b).contains(&n)) {
            kept.push(line.to_string());
        }
    }
    Ok(kept)
}

/// Findings of a linter that `path` has now and did not have at `base` (default `HEAD`). `cmd`
/// reads the text of the file from stdin, and `{file}` in it stands for the path, so the linter
/// keeps its config and its import resolution. It runs twice, once per version. Lines are
/// compared without their numbers, because an edit moves the findings below it; when a finding
/// occurs more often than before, the last ones are returned.
pub fn new_findings(path: impl AsRef<Path>, base: Option<&str>, cmd: &str) -> Result<Vec<String>> {
    if is_read_only() || is_dry_run() {
        bail!("blocked by safety mode: new_findings({cmd})");
    }
    let p = path.as_ref();
    let dir = p.parent().unwrap_or(Path::new(""));
    let name = p
        .file_name()
        .with_context(|| format!("new_findings: `{}` has no file name", p.display()))?
        .to_string_lossy();
    let base = base
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("HEAD");
    git_in(
        dir,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{base}^{{commit}}"),
        ],
    )
    .with_context(|| format!("new_findings: unknown git version `{base}`"))?;
    let cmd = cmd.replace("{file}", &shell_quote(&p.to_string_lossy()));
    let lint = |text: String| -> Result<Vec<String>> {
        with_temp_file(".txt", text, |input| {
            let out = command("sh")
                .args(["-c", &cmd])
                .stdin(fs::File::open(input)?)
                .output()
                .with_context(|| format!("failed to run `{cmd}`"))?;
            let stdout = String::from_utf8_lossy(&out.stdout);
            // A linter exits 1 when it finds something, so only a failure without output counts.
            if !out.status.success() && stdout.trim().is_empty() {
                bail!(
                    "`{cmd}` exited with {}:\n{}",
                    out.status,
                    output_tail(&out, 15)
                );
            }
            Ok(stdout.lines().map(|l| l.trim_end().to_string()).collect())
        })
    };
    // A file that `base` does not have had no findings.
    let before = match git_in(dir, &["show", &format!("{base}:./{name}")]) {
        Ok(text) => lint(text)?,
        Err(_) => Vec::new(),
    };
    let digits = regex_cached(r"\d+")?;
    let key = |line: &str| digits.replace_all(line.trim(), "#").into_owned();
    let mut known: HashMap<String, usize> = HashMap::new();
    for line in &before {
        *known.entry(key(line)).or_default() += 1;
    }
    let mut fresh = lint(read(p)?)?;
    fresh.retain(|line| {
        let seen = known.entry(key(line)).or_default();
        let is_new = *seen == 0 && !line.trim().is_empty();
        *seen = seen.saturating_sub(1);
        is_new
    });
    Ok(fresh)
}

/// Every item of a text that holds one or more JSON values back to back, as `glab api --paginate`
/// or `cat a.json b.json` write. Top-level arrays are flattened, so `[1,2][3]` gives 3 items. A
/// top-level string that holds a JSON object or array, as some tools print it, is unwrapped.
pub fn json_stream_str(text: &str) -> Result<Vec<Value>> {
    let mut items = Vec::new();
    for v in serde_json::Deserializer::from_str(text).into_iter::<Value>() {
        match unwrap_json_string(v.context("failed to parse JSON")?) {
            Value::Array(a) => items.extend(a),
            other => items.push(other),
        }
    }
    Ok(items)
}

/// The object or array inside of a JSON string (`"{\"a\":1}"`, also wrapped more than once). Every
/// other value stays as it is.
fn unwrap_json_string(v: Value) -> Value {
    let mut inner = v.clone();
    while let Value::String(s) = &inner {
        match serde_json::from_str(s) {
            Ok(next) => inner = next,
            Err(_) => return v,
        }
    }
    match inner {
        Value::Object(_) | Value::Array(_) => inner,
        _ => v,
    }
}

/// `json_stream_str` on a file.
pub fn json_stream_file(path: impl AsRef<Path>) -> Result<Vec<Value>> {
    json_stream_str(&read(path)?)
}

/// Rows below the dotted `path` of each item. Arrays on the way are flattened, and a row inherits
/// the scalar fields of its parents (strings up to 512 bytes) unless it has the key itself.
fn json_rows_at(items: Vec<Value>, path: &str) -> Vec<serde_json::Map<String, Value>> {
    type Map = serde_json::Map<String, Value>;
    let mut nodes: Vec<(Map, Value)> = items.into_iter().map(|v| (Map::new(), v)).collect();
    for seg in path.split('.').map(str::trim).filter(|s| !s.is_empty()) {
        let mut next = Vec::new();
        for (mut inherited, node) in nodes {
            let Value::Object(mut obj) = node else {
                continue;
            };
            let Some(child) = obj.remove(seg) else {
                continue;
            };
            for (k, v) in obj {
                let scalar = match &v {
                    Value::Array(_) | Value::Object(_) => false,
                    Value::String(s) => s.len() <= 512,
                    _ => true,
                };
                if scalar {
                    inherited.insert(k, v);
                }
            }
            match child {
                Value::Array(arr) => next.extend(arr.into_iter().map(|el| (inherited.clone(), el))),
                other => next.push((inherited, other)),
            }
        }
        nodes = next;
    }
    nodes
        .into_iter()
        .map(|(mut row, node)| {
            match node {
                Value::Object(obj) => row.extend(obj),
                other => {
                    row.insert("value".to_string(), other);
                }
            }
            row
        })
        .collect()
}

fn json_child<'a>(cur: &'a mut Value, part: &str, path: &str) -> Result<&'a mut Value> {
    if cur.is_null() {
        *cur = json!({});
    }
    match cur {
        Value::Object(map) => Ok(map.entry(part.to_string()).or_insert(Value::Null)),
        Value::Array(arr) => {
            let len = arr.len();
            let i: usize = part
                .parse()
                .with_context(|| format!("json_set: `{part}` is not an array index in `{path}`"))?;
            arr.get_mut(i).with_context(|| {
                format!("json_set: index {i} is out of range (len {len}) in `{path}`")
            })
        }
        _ => {
            bail!("json_set: `{part}` in `{path}` is below a value that is not an object or array")
        }
    }
}

/// Set the value at a dotted path (`"hooks.Stop"`, `"items.0.name"`), creating missing objects.
/// A number indexes an existing array element. Errors when the path runs through a scalar.
pub fn json_set(v: &mut Value, path: &str, value: impl Into<Value>) -> Result<()> {
    let parts: Vec<&str> = path.split('.').filter(|s| !s.is_empty()).collect();
    let (last, parents) = parts.split_last().context("json_set: empty path")?;
    let mut cur = v;
    for part in parents {
        cur = json_child(cur, part, path)?;
    }
    *json_child(cur, last, path)? = value.into();
    Ok(())
}

/// Whether an edited value still equals its original.
fn same_json(new: &Value, old: &OrderedJson) -> bool {
    match (new, old) {
        (Value::Array(a), OrderedJson::Arr(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same_json(x, y))
        }
        (Value::Object(a), OrderedJson::Obj(b)) => {
            a.len() == b.len()
                && b.iter()
                    .all(|(k, y)| a.get(k).is_some_and(|x| same_json(x, y)))
        }
        (_, OrderedJson::Leaf(b)) => new == b,
        _ => false,
    }
}

/// Give the objects of `new` the key order they have in `old`. New keys go to the end, or to
/// their sorted place when the original keys were sorted. `Value` itself iterates sorted.
fn with_key_order(new: Value, old: Option<&OrderedJson>) -> OrderedJson {
    match (new, old) {
        (Value::Object(mut map), Some(OrderedJson::Obj(pairs))) => {
            let mut out = Vec::with_capacity(map.len());
            if pairs.len() > 1 && pairs.windows(2).all(|w| w[0].0 < w[1].0) {
                let by_key: HashMap<&str, &OrderedJson> =
                    pairs.iter().map(|(k, o)| (k.as_str(), o)).collect();
                for (k, v) in map {
                    let o = by_key.get(k.as_str()).copied();
                    out.push((k, with_key_order(v, o)));
                }
            } else {
                for (k, o) in pairs {
                    if let Some(v) = map.remove(k) {
                        out.push((k.clone(), with_key_order(v, Some(o))));
                    }
                }
                out.extend(map.into_iter().map(|(k, v)| (k, with_key_order(v, None))));
            }
            OrderedJson::Obj(out)
        }
        (Value::Object(map), _) => OrderedJson::Obj(
            map.into_iter()
                .map(|(k, v)| (k, with_key_order(v, None)))
                .collect(),
        ),
        (Value::Array(items), Some(OrderedJson::Arr(olds))) => {
            let same_len = items.len() == olds.len();
            let mut cur = 0usize;
            let mut out = Vec::with_capacity(items.len());
            for (i, item) in items.into_iter().enumerate() {
                // ponytail: an element that moved is looked for among the next 64 originals, so a
                // long array stays linear. Past that it takes the key order of a neighbor.
                let found = if same_len {
                    Some(i)
                } else {
                    let ahead = olds[cur..].iter().take(64);
                    ahead
                        .clone()
                        .position(|o| same_json(&item, o))
                        .map(|d| cur + d)
                };
                if let Some(at) = found {
                    cur = at + 1;
                }
                let like = found.unwrap_or(cur).min(olds.len().saturating_sub(1));
                out.push(with_key_order(item, olds.get(like)));
            }
            OrderedJson::Arr(out)
        }
        (Value::Array(items), _) => {
            OrderedJson::Arr(items.into_iter().map(|v| with_key_order(v, None)).collect())
        }
        (leaf, _) => OrderedJson::Leaf(leaf),
    }
}

/// Read a JSON file, change it with `f`, and write it back pretty-printed with the key order,
/// the indentation and the final newline of the original. New keys go to the end of their object,
/// or to their sorted place when its keys were sorted. Nothing is written when `f` changes
/// nothing.
pub fn json_edit(path: impl AsRef<Path>, f: impl FnOnce(&mut Value) -> Result<()>) -> Result<()> {
    let p = path.as_ref();
    let text = read(p)?;
    let parse = || format!("failed to parse JSON in {}", p.display());
    let mut v: Value = serde_json::from_str(&text).with_context(parse)?;
    let old: OrderedJson = serde_json::from_str(&text).with_context(parse)?;
    f(&mut v)?;
    if same_json(&v, &old) {
        return Ok(());
    }
    let indent = regex_cached(r"\n([ \t]+)\S")?
        .captures(&text)
        .map_or("  ".to_string(), |c| c[1].to_string());
    let mut out = Vec::with_capacity(text.len());
    let style = serde_json::ser::PrettyFormatter::with_indent(indent.as_bytes());
    with_key_order(v, Some(&old))
        .serialize(&mut serde_json::Serializer::with_formatter(&mut out, style))?;
    if text.ends_with('\n') {
        out.push(b'\n');
    }
    write(p, out)
}

/// Replace every git conflict block of a file with `pick(ours, theirs)` and return the number of
/// blocks. `ours` and `theirs` are the texts between the markers, with their line ends; the base
/// part of a diff3 block is dropped. Nothing is written when the file has no conflict.
pub fn resolve_conflicts(
    path: impl AsRef<Path>,
    mut pick: impl FnMut(&str, &str) -> String,
) -> Result<usize> {
    let p = path.as_ref();
    let text = read(p)?;
    let mut out = String::with_capacity(text.len());
    let (mut ours, mut theirs) = (String::new(), String::new());
    // 0 = outside a block, 1 = ours, 2 = base (diff3), 3 = theirs
    let mut state = 0u8;
    let mut count = 0usize;
    for line in text.split_inclusive('\n') {
        match state {
            0 if line.starts_with("<<<<<<<") => state = 1,
            0 => out.push_str(line),
            1 if line.starts_with("|||||||") => state = 2,
            1 | 2 if line.trim_end() == "=======" => state = 3,
            1 => ours.push_str(line),
            2 => {}
            _ if line.starts_with(">>>>>>>") => {
                out.push_str(&pick(&ours, &theirs));
                ours.clear();
                theirs.clear();
                state = 0;
                count += 1;
            }
            _ => theirs.push_str(line),
        }
    }
    if state != 0 {
        bail!(
            "resolve_conflicts: conflict block without an end marker in {}",
            p.display()
        );
    }
    if count > 0 {
        write(p, out)?;
    }
    Ok(count)
}

/// Write `content` to a new private file (mode 0600) in the temp directory, call `f` with its
/// path, and delete the file when `f` returns, fails or panics. `suffix` ends the file name, for
/// example `".mjs"`. Use it for a script or input that holds a secret.
pub fn with_temp_file<T>(
    suffix: &str,
    content: impl AsRef<[u8]>,
    f: impl FnOnce(&Path) -> Result<T>,
) -> Result<T> {
    if is_read_only() || is_dry_run() {
        bail!("blocked by safety mode: with_temp_file");
    }
    struct Guard(PathBuf);
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    let guard = Guard(env::temp_dir().join(format!("boiler_{}{suffix}", Uuid::new_v4().simple())));
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(&guard.0)
        .and_then(|mut file| file.write_all(content.as_ref()))
        .with_context(|| format!("failed to write temp file {}", guard.0.display()))?;
    f(&guard.0)
}

/// Rows for `git:blame [git blame options] [version] [-- paths]`: one per line of every text file
/// that git tracks, with the commit that wrote the line. Without a version it reads the files on
/// disk, and a line that is not committed has a hash of only zeros.
fn git_blame_rows(dir: &Path, words: &[String]) -> Result<Vec<Vec<rusqlite::types::Value>>> {
    use rusqlite::types::Value as Sql;
    let split = words.iter().position(|w| w == "--");
    let (before, mut paths) = match split {
        Some(at) => (&words[..at], words[at + 1..].to_vec()),
        None => (words, Vec::new()),
    };
    let (mut opts, mut revs) = (Vec::new(), Vec::new());
    for w in before {
        if w.starts_with('-') {
            opts.push(w.as_str());
        } else if split.is_none() && dir.join(w).exists() {
            paths.push(w.clone());
        } else {
            revs.push(w.as_str());
        }
    }
    // The files of the version at the end of a range; `a..` ends at HEAD.
    let tree = revs.iter().find(|r| !r.starts_with('^')).map(|r| {
        let end = r.rsplit("..").next().unwrap_or(r);
        if end.is_empty() {
            "HEAD"
        } else {
            end
        }
    });
    if let Some(rev) = tree {
        git_in(
            dir,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{rev}^{{commit}}"),
            ],
        )
        .with_context(|| format!("git:blame: `{rev}` is not a git version or a path"))?;
    }
    // `git grep` with an empty pattern lists the files that are not empty and not binary.
    let mut c = git_command();
    if !dir.as_os_str().is_empty() {
        c.arg("-C").arg(dir);
    }
    c.args([
        "-c",
        "grep.fullName=false",
        "grep",
        "-lIz",
        "--no-color",
        "-e",
        "",
    ]);
    let out = c
        .args(tree)
        .arg("--")
        .args(&paths)
        .output()
        .context("failed to spawn git")?;
    // Exit code 1 means no file.
    if !out.status.success() && out.status.code() != Some(1) {
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!("git:blame: {}", stderr.trim());
    }
    let listed = String::from_utf8_lossy(&out.stdout).into_owned();
    let prefix = tree.map(|r| format!("{r}:")).unwrap_or_default();
    let files: Vec<&str> = listed
        .split('\0')
        .filter(|f| !f.is_empty())
        .map(|f| f.strip_prefix(prefix.as_str()).unwrap_or(f))
        .collect();
    let blocks = files
        .par_iter()
        .map(|file| {
            let mut args = vec!["blame"];
            args.extend(&opts);
            args.push("--line-porcelain");
            args.extend(&revs);
            args.extend(["--", file]);
            let out = git_in(dir, &args)?;
            Ok(parse_blame(&out)
                .into_iter()
                .map(|b| {
                    vec![
                        Sql::Text(file.to_string()),
                        Sql::Integer(b.line as i64),
                        Sql::Text(b.hash.to_string()),
                        Sql::Text(b.date),
                        Sql::Text(b.author.to_string()),
                        Sql::Text(b.text.to_string()),
                    ]
                })
                .collect::<Vec<_>>())
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(blocks.into_iter().flatten().collect())
}

/// Rows for the `git:` SQL source. `spec` is `log` (one row per commit, the default) or `files`
/// (one row per commit and path), then optional `git log` arguments such as
/// `--since=2026-01-01 main..HEAD -- src`, or `blame` (see `git_blame_rows`). Author names and
/// emails follow `.mailmap`.
fn git_diff_rows(dir: &Path, extra: &[String]) -> Result<Vec<Vec<rusqlite::types::Value>>> {
    use rusqlite::types::Value as Sql;
    if let Some(bad) = extra.iter().find(|a| a.starts_with("--output")) {
        bail!("git: `{bad}` is not allowed in a SQL source");
    }
    let mut args = vec!["diff", "--no-color", "--unified=0"];
    args.extend(extra.iter().map(String::as_str));
    let out = git_in(dir, &args)?;
    let re_hunk = regex_cached(r"^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@")?;
    let mut rows = Vec::new();
    let mut path = String::new();
    let mut status = "modified";
    let mut old_ln = 0i64;
    let mut new_ln = 0i64;

    for raw in out.lines() {
        if let Some(rest) = raw.strip_prefix("diff --git ") {
            status = "modified";
            path = rest
                .split_whitespace()
                .last()
                .unwrap_or("")
                .strip_prefix("b/")
                .unwrap_or("")
                .to_string();
        } else if raw == "--- /dev/null" {
            status = "added";
        } else if raw == "+++ /dev/null" {
            status = "deleted";
        } else if let Some(p) = raw.strip_prefix("+++ b/") {
            path = p.to_string();
        } else if let Some(c) = re_hunk.captures(raw) {
            old_ln = c[1].parse().unwrap_or(0);
            new_ln = c[2].parse().unwrap_or(0);
        } else if raw.starts_with('+') && !raw.starts_with("+++") {
            rows.push(vec![
                Sql::Text(path.clone()),
                Sql::Text(status.to_string()),
                Sql::Null,
                Sql::Integer(new_ln),
                Sql::Text("add".to_string()),
                Sql::Text(raw[1..].to_string()),
            ]);
            new_ln += 1;
        } else if raw.starts_with('-') && !raw.starts_with("---") {
            rows.push(vec![
                Sql::Text(path.clone()),
                Sql::Text(status.to_string()),
                Sql::Integer(old_ln),
                Sql::Null,
                Sql::Text("del".to_string()),
                Sql::Text(raw[1..].to_string()),
            ]);
            old_ln += 1;
        }
    }
    Ok(rows)
}

/// Rows for `git:show <version>:<path> ...`: one per line of each file, as `lines:` gives them
/// for the files on disk.
fn git_show_rows(dir: &Path, files: &[String]) -> Result<Vec<Vec<rusqlite::types::Value>>> {
    use rusqlite::types::Value as Sql;
    if files.is_empty() {
        bail!("git:show needs `<version>:<path>`, for example git:show main:src/app.js");
    }
    let mut rows = Vec::new();
    for spec in files {
        let (rev, path) = spec
            .split_once(':')
            .ok_or_else(|| anyhow!("git:show: `{spec}` is not `<version>:<path>`"))?;
        let text = git_show(rev, dir.join(path))?;
        rows.extend(text.lines().enumerate().map(|(i, line)| {
            vec![
                Sql::Text(rev.to_string()),
                Sql::Text(path.to_string()),
                Sql::Integer(i as i64 + 1),
                Sql::Text(line.to_string()),
            ]
        }));
    }
    Ok(rows)
}

fn git_source_rows(
    dir: &Path,
    spec: &str,
) -> Result<(Vec<&'static str>, Vec<Vec<rusqlite::types::Value>>)> {
    use rusqlite::types::Value as Sql;
    let spec = spec.trim();
    // `git:show:main:a.js` is the same as `git:show main:a.js`.
    let spec = match spec.strip_prefix("show:") {
        Some(files) => format!("show {files}"),
        None => spec.to_string(),
    };
    let words = shell_words::split(&spec).context("git: cannot split the arguments")?;
    if words.first().is_some_and(|w| w == "show") {
        let cols = vec!["rev", "path", "line_no", "line"];
        return Ok((cols, git_show_rows(dir, &words[1..])?));
    }
    if words.first().is_some_and(|w| w == "blame") {
        let cols = vec!["path", "line_no", "hash", "date", "author", "line"];
        return Ok((cols, git_blame_rows(dir, &words[1..])?));
    }
    if words.first().is_some_and(|w| w == "diff") {
        let cols = vec!["path", "status", "old_line", "new_line", "kind", "line"];
        return Ok((cols, git_diff_rows(dir, &words[1..])?));
    }
    let (per_file, extra) = match words.first().map(String::as_str) {
        Some("files") => (true, &words[1..]),
        Some("log") => (false, &words[1..]),
        _ => (false, &words[..]),
    };
    if let Some(bad) = extra.iter().find(|a| a.starts_with("--output")) {
        bail!("git: `{bad}` is not allowed in a SQL source");
    }
    let mut args = vec![
        "log",
        "--use-mailmap",
        "--numstat",
        "--no-color",
        "--format=%x1e%H%x1f%aI%x1f%aN%x1f%aE%x1f%P%x1f%s",
    ];
    args.extend(extra.iter().map(String::as_str));
    let out = git_in(dir, &args)?;
    let text = |s: &str| Sql::Text(s.to_string());
    let mut rows = Vec::new();
    for rec in out.split('\x1e').filter(|r| !r.trim().is_empty()) {
        let mut lines = rec.lines();
        let head: Vec<&str> = lines.next().unwrap_or("").split('\x1f').collect();
        if head.len() < 6 {
            continue;
        }
        let (mut files, mut ins, mut del) = (0i64, 0i64, 0i64);
        for l in lines {
            let mut cols = l.splitn(3, '\t');
            let (Some(a), Some(d), Some(path)) = (cols.next(), cols.next(), cols.next()) else {
                continue;
            };
            let (a, d) = (a.parse().unwrap_or(0i64), d.parse().unwrap_or(0i64));
            files += 1;
            ins += a;
            del += d;
            if per_file {
                rows.push(vec![
                    text(head[0]),
                    text(head[1]),
                    text(head[2]),
                    text(path),
                    Sql::Integer(a),
                    Sql::Integer(d),
                ]);
            }
        }
        if !per_file {
            let merge = head[4].split_whitespace().count() > 1;
            rows.push(vec![
                text(head[0]),
                text(head[1]),
                text(head[2]),
                text(head[3]),
                text(head[5]),
                Sql::Integer(merge as i64),
                Sql::Integer(files),
                Sql::Integer(ins),
                Sql::Integer(del),
            ]);
        }
    }
    let cols = if per_file {
        vec!["hash", "date", "author", "path", "insertions", "deletions"]
    } else {
        vec![
            "hash",
            "date",
            "author",
            "email",
            "subject",
            "merge",
            "files",
            "insertions",
            "deletions",
        ]
    };
    Ok((cols, rows))
}

fn mem_sql_load_git(table: &str, spec: &str) -> Result<usize> {
    validate_sql_ident(table)?;
    let (cols, rows) = git_source_rows(Path::new(""), spec)?;
    bulk_insert_sqlite_rows(table, &cols, &rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_dir(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("boiler_prelude_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_edit_file_replace_once_and_append() {
        let dir = test_dir("edit");
        let f = dir.join("a.txt");
        fs::write(&f, "one two two\n").unwrap();
        edit_file(&f, &[("one", "1")]).unwrap();
        let err = format!(
            "{:#}",
            edit_file(&f, &[("1", "x"), ("two", "2")]).unwrap_err()
        );
        assert!(
            err.contains("edit 2 of 2") && err.contains("found 2 matches"),
            "{err}"
        );
        // A failed edit writes nothing, also not the edits before it.
        assert_eq!(fs::read_to_string(&f).unwrap(), "1 two two\n");
        let err = format!("{:#}", edit_file(&f, &[("three", "3")]).unwrap_err());
        assert!(err.contains("found 0 matches"), "{err}");
        append(&f, "more\n").unwrap();
        append(dir.join("sub/new.txt"), "x").unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "1 two two\nmore\n");
        assert_eq!(fs::read_to_string(dir.join("sub/new.txt")).unwrap(), "x");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_sh_strict_and_checks_see_a_failure_behind_a_pipe() {
        assert!(sh("false | tail -1").is_ok());
        let err = format!(
            "{:#}",
            sh_strict("(echo boom; exit 3) | tail -1").unwrap_err()
        );
        assert!(err.contains("boom"), "{err}");
        assert_eq!(sh_strict("echo hi | tail -1").unwrap(), "hi");
        assert!(checks(&["true", "echo fine | tail -1"]).is_ok());
        let err = format!(
            "{:#}",
            checks(&["true", "false | tail -1", "exit 2"]).unwrap_err()
        );
        assert!(
            err.contains("2 of 3 checks failed: false | tail -1 | exit 2"),
            "{err}"
        );
    }

    #[test]
    fn test_sh_and_cmd_errors_keep_the_output() {
        let err = format!(
            "{:#}",
            sh("printf 'found-%s' a; printf 'why-%s' b >&2; exit 4").unwrap_err()
        );
        assert!(err.contains("found-a") && err.contains("why-b"), "{err}");
        let err = format!(
            "{:#}",
            cmd("sh", &["-c", "printf 'found-%s' c; exit 4"]).unwrap_err()
        );
        assert!(err.contains("found-c"), "{err}");
    }

    #[test]
    fn test_loose_match_ignores_white_space_only() {
        let text = "fn a() {\n    call(\n        one,\n        two,\n    );\n    let x = 1;\n}\n";
        let at = |from: &str| loose_match(text, from).map(|r| &text[r]);
        assert_eq!(
            at("call(one, two)"),
            Some("call(\n        one,\n        two,\n    )")
        );
        assert_eq!(at("  let  x=1;\n"), Some("let x = 1;"));
        // The exact text has its own way, and other text is no match.
        assert_eq!(at("let x = 1;"), None);
        assert_eq!(at("letx = 1;"), None);
        assert_eq!(at("call(one two)"), None);
        assert_eq!(at("call(on, two)"), None);
        assert_eq!(at(" \n"), None);
        // Two places are not clear.
        assert_eq!(loose_match("f( a );\nf(  a );", "f(a);"), None);
    }

    #[test]
    fn test_mutate_finds_a_line_that_a_formatter_split() {
        let dir = test_dir("mutate_loose");
        let f = dir.join("a.txt");
        let text = "sum(\n    one,\n    two,\n)\n";
        fs::write(&f, text).unwrap();
        let p = f.to_str().unwrap().to_string();
        let has_one = format!("grep -q one {}", shell_quote(&p));
        mutate(&has_one, &[(&p, "sum(one, two)", "sum(two)")]).unwrap();
        assert!(mutate(&has_one, &[(&p, "sum(one, two)", "sum(one)")]).is_err());
        assert_eq!(fs::read_to_string(&f).unwrap(), text);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_xlsx_write_values_keeps_cell_types() {
        let dir = test_dir("xlsx_cells");
        let f = dir.join("a.xlsx");
        let rows = [
            json!(["name", 1, 2.5, true, null, "007"]),
            json!([9007199254740993i64, [1], {"a": 1}, -3]),
        ];
        xlsx_write_values(&f, "S", &rows).unwrap();
        use calamine::{Data, Reader};
        let mut wb = calamine::open_workbook_auto(&f).unwrap();
        let range = wb.worksheet_range("S").unwrap();
        let cell = |r, c| range.get_value((r, c)).cloned().unwrap_or(Data::Empty);
        assert_eq!(cell(0, 0), Data::String("name".into()));
        assert_eq!(cell(0, 1), Data::Float(1.0));
        assert_eq!(cell(0, 2), Data::Float(2.5));
        assert_eq!(cell(0, 3), Data::Bool(true));
        assert_eq!(cell(0, 4), Data::Empty);
        assert_eq!(cell(0, 5), Data::String("007".into()));
        assert_eq!(cell(1, 0), Data::String("9007199254740993".into()));
        assert_eq!(cell(1, 1), Data::String("[1]".into()));
        assert_eq!(cell(1, 2), Data::String("{\"a\":1}".into()));
        assert_eq!(cell(1, 3), Data::Float(-3.0));
        // Other kinds of rows.
        xlsx_write_values(&f, "S", &[vec!["a", "b"]]).unwrap();
        xlsx_write_values(&f, "S", &[[1.5, 2.0], [3.0, 4.0]]).unwrap();
        xlsx_write_values(&f, "S", &vec![vec![Some(1u32), None]]).unwrap();
        xlsx_write_values(&f, "S", &vec![vec!["x".to_string()]]).unwrap();
        assert_eq!(xlsx_rows(&f, "S").unwrap(), [["x"]]);
        let err = xlsx_write_values(&f, "S", &[json!({"a": 1})]).unwrap_err();
        assert!(err.to_string().contains("JSON array"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_sh_takes_every_kind_of_text() {
        let cmd = String::from("echo a; echo b");
        assert_eq!(sh(&cmd).unwrap(), "a\nb");
        assert_eq!(sh(format!("echo {}", 1)).unwrap(), "1");
        assert_eq!(sh_lines(&cmd).unwrap(), ["a", "b"]);
        assert_eq!(sh_lines(cmd).unwrap(), ["a", "b"]);
    }

    #[test]
    fn test_mutate_reports_missed_edits_and_restores() {
        let dir = test_dir("mutate");
        let f = dir.join("a.txt");
        let (p, text) = (f.to_str().unwrap().to_string(), "one two\n");
        fs::write(&f, text).unwrap();
        let p = p.as_str();
        let has_one = format!("grep -q one {}", shell_quote(p));
        mutate(&has_one, &[(p, "one", "1")]).unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), text);
        // `two` is not covered by the command, so that edit is missed.
        let err = format!(
            "{:#}",
            mutate(&has_one, &[(p, "one", "1"), (p, "two", "2")]).unwrap_err()
        );
        assert!(err.contains("1 of 2 edits missed: 2"), "{err}");
        assert_eq!(fs::read_to_string(&f).unwrap(), text);
        // A command that fails without any edit proves nothing.
        let err = format!("{:#}", mutate("exit 3", &[(p, "one", "1")]).unwrap_err());
        assert!(err.contains("before any edit"), "{err}");
        // Every edit is tested before the command runs.
        let ran = dir.join("ran");
        let touch = format!("touch {}", shell_quote(ran.to_str().unwrap()));
        let err = format!("{:#}", mutate(&touch, &[(p, "none", "1")]).unwrap_err());
        assert!(
            err.contains("edit 1 of 1") && err.contains("found 0 matches") && !ran.exists(),
            "{err}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_json_stream_rows_set_and_edit() {
        let items = json_stream_str("[{\"a\":1},{\"a\":2}][{\"a\":3}]\n{\"a\":4}").unwrap();
        assert_eq!(items.len(), 4);
        let lint = json!([
            {"filePath": "a.js", "source": "x".repeat(600), "messages": [{"ruleId": "semi", "line": 3}, {"ruleId": "eqeqeq", "line": 9}]},
            {"filePath": "b.js", "messages": []}
        ]);
        let rows = json_rows_at(json_stream_str(&lint.to_string()).unwrap(), "messages");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1]["filePath"], "a.js");
        assert_eq!(rows[1]["ruleId"], "eqeqeq");
        assert!(!rows[0].contains_key("source"));
        let nested = json!({"results": [{"name": "r1", "scores": {"documents": [1, 2]}}]});
        let rows = json_rows_at(vec![nested], "results.scores.documents");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1]["value"], 2);
        assert_eq!(rows[1]["name"], "r1");

        let dir = test_dir("json");
        let f = dir.join("s.json");
        fs::write(&f, "{\"hooks\":{\"Stop\":[1]}}").unwrap();
        json_edit(&f, |v| {
            json_set(v, "hooks.Stop.0", 2)?;
            json_set(v, "a.b.c", "new")
        })
        .unwrap();
        let v = json_file(&f).unwrap();
        assert_eq!(v, json!({"a": {"b": {"c": "new"}}, "hooks": {"Stop": [2]}}));
        let mut v = json!({"n": 1});
        assert!(json_set(&mut v, "n.x", 1).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_json_edit_changes_only_the_edited_lines() {
        let dir = test_dir("json_order");
        let f = dir.join("composer.json");
        let edit = |text: &str, change: &dyn Fn(&mut Value) -> Result<()>| {
            fs::write(&f, text).unwrap();
            json_edit(&f, change).unwrap();
            fs::read_to_string(&f).unwrap()
        };
        // Unsorted keys, 4 spaces and the final newline stay; a new key goes to the end.
        let text = "{\n    \"name\": \"x\",\n    \"autoload\": {\n        \"psr-4\": 1,\n        \"files\": 2\n    },\n    \"extra\": null\n}\n";
        let got = edit(text, &|v| {
            json_set(v, "autoload.files", 3)?;
            json_set(v, "autoload.classmap", 4)
        });
        let want = text.replace("\"files\": 2", "\"files\": 3,\n        \"classmap\": 4");
        assert_eq!(got, want);
        // Sorted keys stay sorted, also with a new one; no final newline is added.
        let got = edit("{\n\t\"a\": 1,\n\t\"c\": 3\n}", &|v| json_set(v, "b", 2));
        assert_eq!(got, "{\n\t\"a\": 1,\n\t\"b\": 2,\n\t\"c\": 3\n}");
        // Array elements keep their own order when one before them is removed or added.
        let list = "[\n  {\n    \"z\": 1,\n    \"a\": 1\n  },\n  {\n    \"a\": 2,\n    \"z\": 2\n  },\n  {\n    \"z\": 3,\n    \"b\": 3,\n    \"a\": 3\n  }\n]\n";
        let got = edit(list, &|v| {
            v.as_array_mut().unwrap().remove(0);
            Ok(())
        });
        assert_eq!(got, format!("[\n{}", list.split_once("},\n").unwrap().1));
        let got = edit(list, &|v| {
            v.as_array_mut().unwrap().insert(0, json!({"a": 0, "z": 0}));
            Ok(())
        });
        assert!(got.ends_with(list.strip_prefix("[\n").unwrap()), "{got}");
        assert!(
            got.starts_with("[\n  {\n    \"z\": 0,\n    \"a\": 0\n  },\n"),
            "{got}"
        );
        // An edit that changes nothing leaves even odd formatting alone.
        let odd = "{ \"b\":[1,2],   \"a\":1 }";
        assert_eq!(edit(odd, &|v| json_set(v, "a", 1)), odd);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_resolve_conflicts_and_with_temp_file() {
        let dir = test_dir("conflict");
        let f = dir.join("c.txt");
        let text = "top\n<<<<<<< HEAD\nours 1\n||||||| base\nold\n=======\ntheirs 1\n>>>>>>> branch\nmid\n<<<<<<< HEAD\n=======\ntheirs 2\n>>>>>>> branch\nend\n";
        fs::write(&f, text).unwrap();
        let n = resolve_conflicts(&f, |ours, theirs| format!("{ours}{theirs}")).unwrap();
        assert_eq!(n, 2);
        assert_eq!(
            fs::read_to_string(&f).unwrap(),
            "top\nours 1\ntheirs 1\nmid\ntheirs 2\nend\n"
        );
        assert_eq!(resolve_conflicts(&f, |o, _| o.to_string()).unwrap(), 0);
        fs::write(&f, "<<<<<<< HEAD\nours\n").unwrap();
        assert!(resolve_conflicts(&f, |o, _| o.to_string()).is_err());

        let mut seen = PathBuf::new();
        let out = with_temp_file(".txt", "secret", |p| {
            seen = p.to_path_buf();
            read(p)
        })
        .unwrap();
        assert_eq!(out, "secret");
        assert!(!seen.exists() && seen.to_string_lossy().ends_with(".txt"));
        let failed: Result<()> = with_temp_file("", "x", |p| {
            seen = p.to_path_buf();
            bail!("no")
        });
        assert!(failed.is_err() && !seen.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_changed_lines_filter_and_git_source() {
        let dir = test_dir("git");
        let git = |args: &[&str]| {
            let mut full = vec![
                "-c",
                "user.name=Ann",
                "-c",
                "user.email=ann@example.com",
                "-c",
                "commit.gpgsign=false",
            ];
            full.extend(args);
            git_in(&dir, &full).unwrap()
        };
        git(&["init", "-q"]);
        let f = dir.join("a.txt");
        fs::write(&f, "l1\nl2\nl3\nl4\n").unwrap();
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "first commit"]);
        fs::write(&f, "l1\nchanged\nl3\nl4\nnew 5\nnew 6\n").unwrap();
        assert_eq!(changed_lines(&f, None).unwrap(), vec![(2, 2), (5, 6)]);
        let shown = f.display();
        let findings = format!(
            "{shown}:1:1: old line\n{shown}:2:1: mine\nsummary: 2 problems\n{shown}:6: mine too\n"
        );
        let kept = only_changed_lines(&findings, None).unwrap();
        assert_eq!(kept.len(), 2, "{kept:?}");
        assert!(kept[0].ends_with("mine") && kept[1].ends_with("mine too"));
        let re = regex_cached(FINDING_RE).unwrap();
        let c = re.captures(r"D:\a b\c.ts:12:3: unused").unwrap();
        assert_eq!((&c[1], &c[2]), (r"D:\a b\c.ts", "12"));
        // A finding that only moved is not new, a second one of the same kind is.
        let lint = "grep -H -n -E --label={file} 'l3|new'";
        assert_eq!(
            new_findings(&f, None, lint).unwrap(),
            vec![format!("{shown}:5:new 5"), format!("{shown}:6:new 6")]
        );
        assert!(new_findings(&f, Some("nope"), lint).is_err());
        let err = new_findings(&f, None, "no-such-linter {file}").unwrap_err();
        assert!(format!("{err:#}").contains("no-such-linter"), "{err:#}");
        let fresh = dir.join("fresh.txt");
        fs::write(&fresh, "a\nb\n").unwrap();
        assert_eq!(new_findings(&fresh, None, "grep -n b").unwrap(), ["2:b"]);
        assert_eq!(changed_lines(&fresh, None).unwrap(), vec![(1, 2)]);

        git(&["add", "."]);
        git(&["commit", "-q", "-m", "second commit"]);
        let (cols, rows) = git_source_rows(&dir, "").unwrap();
        assert_eq!(cols[2], "author");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0][2], rusqlite::types::Value::Text("Ann".into()));
        assert_eq!(rows[0][6], rusqlite::types::Value::Integer(2));
        let (cols, rows) = git_source_rows(&dir, "files -n 1").unwrap();
        assert_eq!(cols[3], "path");
        assert_eq!(rows.len(), 2);
        assert!(git_source_rows(&dir, "log --output=x").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    /// A git repository in a temp dir and a function that runs git in it.
    fn test_repo(name: &str) -> (PathBuf, impl Fn(&[&str]) -> String) {
        let dir = test_dir(name);
        let at = dir.clone();
        let git = move |args: &[&str]| {
            let mut full = vec!["-c", "user.name=Ann", "-c", "user.email=ann@example.com"];
            full.extend(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"]);
            full.extend(args);
            git_in(&at, &full).unwrap()
        };
        git(&["init", "-q"]);
        git(&["config", "core.autocrlf", "false"]);
        (dir, git)
    }

    #[test]
    fn test_git_show_reads_a_version_or_the_index() {
        let (dir, git) = test_repo("git_show");
        let f = dir.join("sub/a.txt");
        write(&f, "one\n").unwrap();
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "first"]);
        write(&f, "two\n").unwrap();
        git(&["add", "."]);
        write(&f, "three\n").unwrap();
        assert_eq!(git_show("HEAD", &f).unwrap(), "one\n");
        assert_eq!(git_show("", &f).unwrap(), "two\n");
        // The file and its folder can be gone from the disk.
        fs::remove_dir_all(dir.join("sub")).unwrap();
        assert_eq!(git_show("HEAD", &f).unwrap(), "one\n");
        assert!(git_show("nope", &f).is_err());
        assert!(git_show("--help", &f).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_stage_hunks_and_stage_text_leave_the_file_alone() {
        let (dir, git) = test_repo("stage");
        let f = dir.join("sub/a.txt");
        write(&f, "l1\nl2\nl3\nl4\nsame\nl5").unwrap();
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "first"]);
        // Pure insertions at the start and in the middle, a change, and a new last line.
        let work = "new top\nl1\nl2\nnew mid\nl3\nCHANGED\nsame\nl5\nnew end\n";
        write(&f, work).unwrap();
        assert_eq!(stage_hunks(&f, "^new mid$").unwrap(), (1, 3));
        assert_eq!(
            git_show("", &f).unwrap(),
            "l1\nl2\nnew mid\nl3\nl4\nsame\nl5"
        );
        // A removed line selects its hunk too.
        assert_eq!(stage_hunks(&f, "^l4$").unwrap(), (1, 2));
        assert_eq!(
            git_show("", &f).unwrap(),
            "l1\nl2\nnew mid\nl3\nCHANGED\nsame\nl5"
        );
        let err = format!("{:#}", stage_hunks(&f, "absent").unwrap_err());
        assert!(err.contains("none of the 2 changes"), "{err}");
        // All the parts together are the file on disk.
        assert_eq!(stage_hunks(&f, "").unwrap(), (2, 0));
        assert_eq!(git_show("", &f).unwrap(), work);
        assert_eq!(git(&["diff", "--name-only"]), "");
        assert!(stage_hunks(&f, "").is_err(), "nothing is left to stage");
        // A new last line without a line break.
        let work = format!("{work}no break");
        write(&f, &work).unwrap();
        assert_eq!(stage_hunks(&f, "no break").unwrap(), (1, 0));
        assert_eq!(git_show("", &f).unwrap(), work);

        // A prepared text: staged byte for byte, mode kept, file on disk unchanged.
        stage_text(&f, "only staged\r\n").unwrap();
        assert_eq!(git_show("", &f).unwrap(), "only staged\r\n");
        assert_eq!(read(&f).unwrap(), work);
        assert!(git(&["ls-files", "-s"]).starts_with("100644 "));
        // Also for a file that git does not have yet. stage_hunks cannot compare that one.
        let fresh = dir.join("fresh.txt");
        write(&fresh, "a\nb\n").unwrap();
        let err = format!("{:#}", stage_hunks(&fresh, "a").unwrap_err());
        assert!(err.contains("not in the index"), "{err}");
        stage_text(&fresh, "a\n").unwrap();
        assert_eq!(stage_hunks(&fresh, "b").unwrap(), (1, 0));

        TEST_SAFETY_OVERRIDE.with(|c| *c.borrow_mut() = Some((true, false, false)));
        assert!(stage_text(&f, "x").is_err() && stage_hunks(&f, "").is_err());
        TEST_SAFETY_OVERRIDE.with(|c| *c.borrow_mut() = None);
        assert_eq!(git_show("", &f).unwrap(), "only staged\r\n");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_git_blame_source() {
        use rusqlite::types::Value as Sql;
        let (dir, git) = test_repo("blame");
        write(dir.join("a.txt"), "l1\nauthor x\n").unwrap();
        write(dir.join("sub/b.txt"), "b1\n").unwrap();
        write(dir.join("pic.bin"), b"\x00\x01\n").unwrap();
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "first"]);
        let first = git(&["rev-parse", "HEAD"]).trim().to_string();
        write(dir.join("a.txt"), "l1\nauthor x\nl3\n").unwrap();
        let date = "--date=2026-01-02T03:04:05+05:30";
        git(&["commit", "-q", "-a", "-m", "second", date]);
        let text = |s: &str| Sql::Text(s.to_string());

        let (cols, rows) = git_source_rows(&dir, "blame").unwrap();
        assert_eq!(cols, ["path", "line_no", "hash", "date", "author", "line"]);
        assert_eq!(rows.len(), 4, "the binary file is left out: {rows:?}");
        assert_eq!(rows[1][0], text("a.txt"));
        assert_eq!(rows[1][1], Sql::Integer(2));
        assert_eq!(rows[1][2], text(&first));
        assert_eq!(rows[1][4], text("Ann"));
        assert_eq!(rows[1][5], text("author x"));
        assert_ne!(rows[2][2], text(&first));
        // The date has the form of git:log, so the two tables can be compared.
        let (_, log) = git_source_rows(&dir, "log").unwrap();
        assert_eq!(rows[2][3], log[0][1]);

        // Path, version, and both.
        let count = |spec: &str| git_source_rows(&dir, spec).map(|(_, r)| r.len());
        assert_eq!(count("blame -- sub").unwrap(), 1);
        assert_eq!(count("blame HEAD~1").unwrap(), 3);
        assert_eq!(count("blame -w HEAD~1 -- a.txt").unwrap(), 2);
        assert_eq!(count("blame HEAD~1..HEAD -- a.txt").unwrap(), 3);
        assert!(count("blame nope").is_err());
        assert_eq!(count("blame -- absent").unwrap(), 0);
        assert_eq!(
            derive_sql_table_name(Path::new("git:blame -- src")),
            "git_blame"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_json_inside_a_json_string_is_unwrapped() {
        let inner = json!([{"a": 1}, {"a": 2}]).to_string();
        let once = Value::String(inner).to_string();
        let twice = Value::String(once.clone()).to_string();
        assert_eq!(json_stream_str(&once).unwrap().len(), 2);
        assert_eq!(json_stream_str(&twice).unwrap()[1]["a"], 2);
        // Other strings, and strings inside of an array, stay as they are.
        assert_eq!(
            json_stream_str("\"plain\" \"7\"").unwrap(),
            [json!("plain"), json!("7")]
        );
        assert_eq!(json_stream_str("[\"[1,2]\"]").unwrap(), [json!("[1,2]")]);

        let dir = test_dir("json_wrapped");
        let f = dir.join("raw.json");
        write(&f, &once).unwrap();
        assert_eq!(mem_sql_load_file("wrapped_json_t", &f).unwrap(), 2);
        let info = inspect_single_file(&f).to_string();
        assert!(info.contains("\"a\""), "{info}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_inspect_profile_and_sample_cap() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
        let long = "x".repeat(60);
        let mut rows = vec![s(&["id", "status", "dur", "note"])];
        for i in 0..20 {
            let status = if i < 15 { "pass" } else { "fail" };
            let dur = ["1", "2.5", "n/a", ""][i % 4];
            rows.push(s(&[
                &i.to_string(),
                status,
                dur,
                if i == 0 { &long } else { "" },
            ]));
        }
        let p = tabular_profile(&rows, true).unwrap();
        assert_eq!(
            (p["rows"].clone(), p["whole_file"].clone()),
            (json!(20), json!(true))
        );
        let c = &p["columns"];
        // Many distinct: min and max, no value list.
        assert_eq!(c["id"]["distinct"], 20);
        assert_eq!(
            (c["id"]["min"].clone(), c["id"]["max"].clone()),
            (json!(0), json!(19))
        );
        assert!(c["id"].get("values").is_none());
        // Few distinct: each value with its count, most frequent first.
        assert_eq!(c["status"]["values"], json!([["pass", 15], ["fail", 5]]));
        // Mixed types as typeof() gives them after a load; an empty CSV cell loads as NULL.
        assert_eq!(
            c["dur"]["types"],
            json!({"integer": 5, "real": 5, "text": 5})
        );
        assert_eq!(c["dur"]["null_or_empty"], 5);
        assert_eq!(c["dur"]["values"], json!([[1, 5], [2.5, 5], ["n/a", 5]]));
        // Long values are cut visibly.
        assert_eq!(c["note"]["null_or_empty"], 19);
        let cut = format!("{}...[+20 chars]", "x".repeat(40));
        assert_eq!(c["note"]["values"], json!([[cut, 1]]));

        // Column cap.
        let wide: Vec<String> = (0..45).map(|i| format!("c{i}")).collect();
        let p = tabular_profile(&[wide.clone(), wide], true).unwrap();
        assert_eq!(p["columns"].as_object().unwrap().len(), 40);
        assert_eq!(p["columns_left_out"], 5);

        // JSON objects: a missing key and null count as null, "" as empty, nested as one text value.
        let objs = [
            json!({"a": 1, "b": "", "n": {"k": [1, 2]}}),
            json!({"a": 2.0, "b": null}),
            json!({"a": true}),
        ];
        let maps: Vec<_> = objs.iter().map(|v| v.as_object().unwrap()).collect();
        let p = objects_profile(&maps, false);
        assert_eq!(p["whole_file"], false);
        let c = &p["columns"];
        assert_eq!(c["a"]["types"], json!({"integer": 2, "real": 1}));
        assert_eq!(c["a"]["values"], json!([[1, 2], [2, 1]]));
        assert_eq!(c["b"]["null_or_empty"], 3);
        assert_eq!(c["n"]["types"], json!({"text": 1}));
        assert_eq!(c["n"]["values"], json!([["{\"k\":[1,2]}", 1]]));

        // Sample cap: long strings and long nested values cut with the dropped count.
        let row =
            cap_sample(json!({"t": "y".repeat(250), "n": {"z": "w".repeat(300)}, "s": {"k": 1}}));
        assert_eq!(row["t"], format!("{}...[+50 chars]", "y".repeat(200)));
        assert!(row["n"].as_str().unwrap().ends_with("...[+108 chars]"));
        assert_eq!(row["s"], json!({"k": 1}));

        // Written file info: small text whole, large text cut at a char boundary, SVG without preview.
        let dir =
            std::env::temp_dir().join(format!("boiler_prelude_written_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        write(dir.join("small.json"), "{\"a\":1}\n").unwrap();
        let info = mem_written_info(dir.join("small.json"));
        assert_eq!(info["bytes"], 8);
        assert_eq!(info["preview"], "{\"a\":1}\n");
        write(dir.join("big.csv"), format!("a{}", "é".repeat(1000))).unwrap();
        let info = mem_written_info(dir.join("big.csv"));
        assert_eq!(info["bytes"], 2001);
        let pre = info["preview"].as_str().unwrap();
        assert!(pre.ends_with("...[first 999 of 2001 bytes]"), "{pre}");
        write(dir.join("c.svg"), "<svg/>").unwrap();
        let info = mem_written_info(dir.join("c.svg"));
        assert!(info.get("preview").is_none() && info["bytes"] == 6);
        // CSV sample lines are cut at 400 chars.
        write(
            dir.join("wide.csv"),
            format!("a,b\n1,{}\n2,short\n", "z".repeat(450)),
        )
        .unwrap();
        let info = inspect_single_file(&dir.join("wide.csv"));
        assert_eq!(
            info["sample_lines"],
            json!([format!("1,{}...[+52 chars]", "z".repeat(398)), "2,short"])
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_sql_load_sources_listed() {
        // Every prefix `mem_sql_load_file` strips and every extension `load_file_with_opts`
        // matches must be named by the unsupported-source error.
        // A Windows checkout has `\r\n`, and the function ends are found by `\n}\n`.
        let src = include_str!("lib.rs").replace("\r\n", "\n");
        let listed: Vec<&str> = SQL_LOAD_SOURCES.split(", ").collect();
        let load_file = src.split("pub fn mem_sql_load_file(").nth(1).unwrap();
        let load_file = load_file.split("\n}\n").next().unwrap();
        let prefix_re = Regex::new(r#"strip_prefix\("([a-z]+:)"\)"#).unwrap();
        let prefixes: Vec<&str> = prefix_re
            .captures_iter(load_file)
            .map(|c| c.get(1).unwrap().as_str())
            .collect();
        assert!(prefixes.len() >= 7, "{prefixes:?}");
        let opts = src.split("fn load_file_with_opts(").nth(1).unwrap();
        let opts = opts.split("other => bail!").next().unwrap();
        let arm_re = Regex::new(r#"(?m)^\s+"[a-z]+"(?:\s*\|\s*"[a-z]+")*\s*=>"#).unwrap();
        let ext_re = Regex::new(r#""([a-z]+)""#).unwrap();
        let exts: Vec<&str> = arm_re
            .find_iter(opts)
            .flat_map(|m| ext_re.captures_iter(m.as_str()))
            .map(|c| c.get(1).unwrap().as_str())
            .collect();
        assert!(exts.len() >= 8, "{exts:?}");
        for s in prefixes.iter().chain(&exts) {
            assert!(listed.contains(s), "`{s}` missing from SQL_LOAD_SOURCES");
        }
        let err = format!(
            "{:#}",
            mem_sql_load_file("t_unsupported", "archive.bin").unwrap_err()
        );
        assert!(err.contains(SQL_LOAD_SOURCES), "{err}");
    }

    #[test]
    fn test_jsonl_file_parallel_with_line_numbers() {
        let dir = std::env::temp_dir().join(format!("boiler_prelude_jsonl_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let ok = dir.join("ok.jsonl");
        let rows: String = (0..2000).map(|i| format!("{{\"i\":{i}}}\n")).collect();
        write(&ok, format!("{rows}\n  \n{{\"i\":-1}}\r\n")).unwrap();
        let vals = jsonl_file(&ok).unwrap();
        assert_eq!(vals.len(), 2001);
        assert_eq!(vals[1999].i64_at("i"), 1999);
        assert_eq!(vals[2000].i64_at("i"), -1);

        let bad = dir.join("bad.jsonl");
        write(&bad, "{\"a\":1}\n\n{\"a\":2}\n{oops\n[not closed\n").unwrap();
        let place = "bad.jsonl:4: invalid JSON line: key must be a string at column 2";
        let err = format!("{:#}", jsonl_file(&bad).unwrap_err());
        assert!(err.ends_with(place), "{err}");
        assert!(jsonl_file(dir.join("missing.jsonl")).is_err());
        // The SQL loader names the same place, and it wants objects.
        let load_err = |path: &Path| {
            let err = mem_sql_load_jsonl("t_bad_jsonl", path).unwrap_err();
            format!("{err:#}")
        };
        let err = load_err(&bad);
        assert!(err.ends_with(place), "{err}");
        write(&bad, "{\"a\":1}\n\n[1]\n2\n").unwrap();
        let err = load_err(&bad);
        assert!(
            err.ends_with("bad.jsonl:3: expected a JSON object in each line"),
            "{err}"
        );
        // A byte order mark at the start is no error.
        write(&bad, "\u{feff}{\"a\":1}\n{\"a\":2}\n").unwrap();
        assert_eq!(jsonl_file(&bad).unwrap()[0].i64_at("a"), 1);
        assert_eq!(mem_sql_load_jsonl("t_bad_jsonl", &bad).unwrap(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_mean_std_and_percentiles() {
        let xs = [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0];
        assert_eq!(mean_std(&xs, 0), (5.0, 2.0));
        let (m, s) = mean_std(&xs, 1);
        assert_eq!(m, 5.0);
        assert!((s - (32.0f64 / 7.0).sqrt()).abs() < 1e-12);
        assert!(mean_std(&[], 0).0.is_nan());
        assert!(mean_std(&[3.0], 1).1.is_nan());

        // unsorted input; numpy: np.percentile(range(1, 21), [0, 50, 95, 100]) == [1, 10.5, 19.05, 20]
        let ys: Vec<f64> = (1..=20).rev().map(f64::from).collect();
        assert_eq!(percentile(&ys, 0.0), 1.0);
        assert_eq!(percentile(&ys, 50.0), 10.5);
        assert!((percentile(&ys, 95.0) - 19.05).abs() < 1e-12);
        assert_eq!(percentile(&ys, 100.0), 20.0);
        // nearest rank: element ceil(p/100 * n), 1-based
        assert_eq!(percentile_nearest(&ys, 0.0), 1.0);
        assert_eq!(percentile_nearest(&ys, 50.0), 10.0);
        assert_eq!(percentile_nearest(&ys, 95.0), 19.0);
        assert_eq!(percentile_nearest(&ys, 95.1), 20.0);
        assert_eq!(percentile_nearest(&ys, 100.0), 20.0);
        assert!(percentile(&[], 50.0).is_nan() && percentile_nearest(&[], 50.0).is_nan());
    }

    #[test]
    fn test_toml_set_keeps_comments() {
        let src = "# CRITICAL DO NOT STRIP INLINE COMMENTS (audit ref #001)\n[service]\nname = \"svc-001\"\nregion = \"us-east\"\n\n[database]\npool_size = 9 # ops note: keep tuned for shard #1\n\n# tls block\n[tls]\nlegacy_tls = true # deprecated in v4\ncipher = \"x\"   #   spaced\n";
        let mut doc: toml_edit::DocumentMut = src.parse().unwrap();
        toml_set(&mut doc, "database.pool_size", 32, None).unwrap();
        toml_set(&mut doc, "tls.legacy_tls", false, None).unwrap();
        toml_set(&mut doc, "tls.cipher", "y", None).unwrap();
        toml_set(&mut doc, "tls.min_tls_version", "1.3", Some("legacy_tls")).unwrap();
        toml_set(&mut doc, "database.max_idle", 4, None).unwrap();
        toml_set(&mut doc, "service.tier", "gold", Some("no_such_key")).unwrap();
        toml_set(&mut doc, "top", true, None).unwrap();
        assert_eq!(
            doc.to_string(),
            // a root key lands above the first header's leading comment, which stays with `[service]`
            "top = true\n# CRITICAL DO NOT STRIP INLINE COMMENTS (audit ref #001)\n[service]\nname = \"svc-001\"\nregion = \"us-east\"\ntier = \"gold\"\n\n[database]\npool_size = 32 # ops note: keep tuned for shard #1\nmax_idle = 4\n\n# tls block\n[tls]\nlegacy_tls = false # deprecated in v4\nmin_tls_version = \"1.3\"\ncipher = \"y\"   #   spaced\n"
        );
        assert!(toml_set(&mut doc, "nope.key", 1, None).is_err());
        assert!(toml_set(&mut doc, "tls", 1, None).is_err());
    }

    #[test]
    fn test_val_ext() {
        let v = json!({
            "name": "ada",
            "count": 42,
            "ratio": 3.5,
            "ok": true,
            "tags": ["api", "auth:sanctum"]
        });
        assert_eq!(v.str_at("name"), "ada");
        assert_eq!(v.str_at("missing"), "");
        assert_eq!(v.i64_at("count"), 42);
        assert!((v.f64_at("ratio") - 3.5).abs() < 1e-9);
        assert!(v.bool_at("ok"));
        assert!(!v.bool_at("missing"));
        assert_eq!(v.arr_at("tags").len(), 2);
        assert!(v.has_str_in("tags", |s| s.starts_with("auth:")));
        assert_eq!(v["name"].as_str_or("fallback"), "ada");
        assert_eq!(v["missing"].as_str_or("fallback"), "fallback");
    }

    #[test]
    fn test_csv_rows_and_records() {
        let raw = "name,note,score\n\"Ada, Lovelace\",\"says \"\"hi\"\"\",100\nBob,ok,85\n";
        let rows = csv_rows(raw);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1], vec!["Ada, Lovelace", "says \"hi\"", "100"]);

        let recs = csv_records(raw);
        assert_eq!(recs.len(), 2);
        assert_eq!(
            recs[0].get("name").map(String::as_str),
            Some("Ada, Lovelace")
        );
        assert_eq!(recs[0].get("note").map(String::as_str), Some("says \"hi\""));
        assert_eq!(recs[1].get("score").map(String::as_str), Some("85"));
    }

    #[test]
    fn test_crypto_b64_gzip_uuid() {
        assert_eq!(
            sha256_hex("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let enc = b64_encode(b"boiler");
        assert_eq!(enc, "Ym9pbGVy");
        assert_eq!(b64_decode(&enc).unwrap(), b"boiler");

        let gz = gzip_compress(b"hello boiler hello boiler").unwrap();
        assert_eq!(gzip_decompress(&gz).unwrap(), b"hello boiler hello boiler");

        let u = uuid_v4();
        assert_eq!(u.len(), 36);
        assert_eq!(u.chars().filter(|&c| c == '-').count(), 4);
    }

    #[test]
    fn test_toml_and_top_n() {
        let parsed = toml_str("[pkg]\nname = \"boiler\"\nver = 1\n").unwrap();
        assert_eq!(parsed["pkg"]["name"].as_str(), Some("boiler"));
        assert_eq!(parsed["pkg"]["ver"].as_integer(), Some(1));

        let mut map = HashMap::new();
        map.insert("b".to_string(), 2);
        map.insert("a".to_string(), 2);
        map.insert("c".to_string(), 5);
        assert_eq!(
            top_n(map, 2),
            vec![("c".to_string(), 5), ("a".to_string(), 2)]
        );
    }

    #[test]
    fn test_run_async() {
        run_async(async {
            tokio::time::sleep(Duration::from_millis(5)).await;
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn test_file_io_walk_and_grep() {
        let dir = std::env::temp_dir().join(format!("boiler_prelude_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();

        let f_json = dir.join("cfg.json");
        write(&f_json, br#"{"ok":true,"n":7}"#).unwrap();
        assert_eq!(read(&f_json).unwrap(), r#"{"ok":true,"n":7}"#);
        assert_eq!(read_bytes(&f_json).unwrap(), br#"{"ok":true,"n":7}"#);
        assert_eq!(json_file(&f_json).unwrap().i64_at("n"), 7);

        let f_toml = dir.join("cfg.toml");
        write(&f_toml, "title = \"boiler\"\n").unwrap();
        assert_eq!(
            toml_file(&f_toml).unwrap()["title"].as_str(),
            Some("boiler")
        );

        let f_php = dir.join("sub/a.php");
        let f_blade = dir.join("sub/b.blade.php");
        let f_ts = dir.join("sub/c.ts");
        write_lines(
            &f_php,
            &[
                "<?php".into(),
                "echo __('hello');".into(),
                "return 1;".into(),
            ],
        )
        .unwrap();
        write(&f_blade, "<h1>{{ __('world') }}</h1>\n").unwrap();
        write(&f_ts, "export const x = 1;\n").unwrap();

        let php_files = walk_files(&dir, &[".php"]);
        assert_eq!(php_files.len(), 2); // a.php and b.blade.php both end with .php
        let blade_only = walk_files(&dir, &[".blade.php"]);
        assert_eq!(blade_only.len(), 1);
        let ts_only = walk_files(&dir, &["ts"]);
        assert_eq!(ts_only.len(), 1);
        let all_files = walk_files(&dir, &[]);
        assert_eq!(all_files.len(), 5);

        let hits = grep(r"__\('([^']+)'\)", &f_php).unwrap();
        assert_eq!(hits, vec![(2usize, "echo __('hello');".to_string())]);
        assert!(grep("[invalid", &f_php).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_sh_and_sh_lines() {
        let out = sh("printf 'one\\ntwo\\n'").unwrap();
        assert_eq!(out, "one\ntwo");
        let lines = sh_lines("printf 'a\\nb\\n'").unwrap();
        assert_eq!(lines, vec!["a", "b"]);
        assert!(sh("exit 7").is_err());
    }

    #[test]
    fn test_csv_edge_cases_and_fnv1a() {
        assert!(csv_rows("").is_empty());
        assert!(csv_records("").is_empty());

        let crlf = "a,b\r\n\"line1\r\nline2\",x\r\n1\r\n";
        let rows = csv_rows(crlf);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1], vec!["line1\r\nline2", "x"]);
        assert_eq!(rows[2], vec!["1"]);

        let recs = csv_records(crlf);
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[1].get("a").map(String::as_str), Some("1"));
        assert_eq!(recs[1].get("b").map(String::as_str), Some(""));

        assert_eq!(fnv1a_hex(""), "cbf29ce484222325");
        assert_eq!(fnv1a_hex("boiler"), fnv1a_hex("boiler"));
        assert_ne!(fnv1a_hex("boiler"), fnv1a_hex("python"));
    }

    #[test]
    fn test_csv_finds_the_separator() {
        // The text, and its row 1 (the first below the header).
        let long = format!("id;note\n{}", "1;\"x; y\n, z\"\n".repeat(9000));
        for (text, row) in [
            ("id;name\n1;a\n2;b\n", vec!["1", "a"]),
            ("\u{feff}id;name\r\n1;a\r\n", vec!["1", "a"]),
            ("id\tname\n1\ta, b\n2\tc, d\n", vec!["1", "a, b"]),
            ("id|name\n1|a\n", vec!["1", "a"]),
            // Two separators fit: the one with more fields.
            ("a;b|c|d\n1;2|3|4\n", vec!["1;2", "3", "4"]),
            // A decimal comma, a comma in the header, a separator in quotes, and one at the end.
            (
                "day;sum\n1.2.;1.234,56\n2.2.;3,50\n",
                vec!["1.2.", "1.234,56"],
            ),
            ("day;sum, net\n1.2.;3,50\n", vec!["1.2.", "3,50"]),
            ("Name, first;City\nLee, Ann;Ulm\n", vec!["Lee, Ann", "Ulm"]),
            ("a;b\n\"x;y\";2\n", vec!["x;y", "2"]),
            ("a;b\n1;2;\n\n3;4;\n", vec!["1", "2", ""]),
            // Longer than the part that decides, which then ends in the middle of a row.
            (&long, vec!["1", "x; y\n, z"]),
            // These stay with the comma: other separators are only in the text, or in one line.
            ("id,box(x;y;w)\n1,0;0;5\n2,1;1;6\n", vec!["1", "0;0;5"]),
            ("a,b\n1,x;y\n", vec!["1", "x;y"]),
            ("a;b,c;d\n1;2,3;4\n", vec!["1;2", "3;4"]),
            ("a,b,c\n1;2\n3\n4;5\n", vec!["1;2"]),
            (
                "note (short; plain)\nhello\ngood; bad\nend\n",
                vec!["hello"],
            ),
        ] {
            assert_eq!(csv_rows(text)[1], row, "{}", clip(text, 80));
        }
        assert_eq!(csv_rows("\u{feff}id;name\n1;a\n")[0], ["id", "name"]);
        assert!(csv_rows(&long).iter().all(|r| r.len() == 2));
        // A script that parses a file line by line gets the same as before.
        assert_eq!(csv_rows("1;2;3"), [["1;2;3"]]);
        assert_eq!(csv_records("\u{feff}id;n\n7;a\n")[0]["id"], "7");
    }

    #[test]
    fn test_csv_keeps_the_values_of_long_rows() {
        let recs = csv_records("a,b\n1,2\n\n4,5,6,7\n");
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[0]["_extra"], "");
        assert_eq!(
            ["a", "b", "_extra"].map(|k| &*recs[1][k]),
            ["4", "5", "6,7"]
        );
        // A separator at the end of each line loses nothing, and a name is not used twice.
        assert!(!csv_records("a,b\n1,2,\n3,4,\n")[0].contains_key("_extra"));
        assert_eq!(csv_records("_extra;b\n1;2;3\n")[0]["_extra_"], "3");

        let dir = std::env::temp_dir().join(format!("boiler_prelude_csv_{}", std::process::id()));
        let load = |name: &str, text: &str| {
            let path = dir.join(name);
            write(&path, text).unwrap();
            let table = name.replace('.', "_");
            let info = mem_sql_load_cached(&table, &path, None).unwrap();
            (
                info,
                mem_sql_query(&format!("SELECT * FROM {table}")).unwrap(),
            )
        };
        for (name, sep) in [("long.csv", ','), ("long.tsv", '\t'), ("semi.csv", ';')] {
            let text = "id,note\n\n1,plain\n2,hello, world\n".replace(',', &sep.to_string());
            let (info, rows) = load(name, &text);
            assert_eq!(info["columns"], json!(["id", "note", "_extra"]), "{name}");
            let want = json!([{"id": 1, "note": "plain", "_extra": null},
                {"id": 2, "note": "hello", "_extra": " world"}]);
            assert_eq!(json!(rows), want, "{name}");
            let note = info.str_at("note");
            assert!(note.starts_with("1 of 2 rows have more values"), "{note}");
            assert!(note.contains("the first is data row 2."), "{note}");
        }
        let text = "id,note\n1,\"a, b\"\n2,\"1, 2 or 3\"\n3\n4,\"1,5\"\n";
        let (info, _) = load("fine.csv", text);
        assert!(info.get("note").is_none(), "{info}");

        // Numbers with a comma: the note names the column, and its SQL gives the right sum.
        let text = "day;price;n;note\n1.2.26;1.234,56 €;1;a, b\n2.2.26;3,50 €;2;5\n3.2.26;-;3;c\n";
        let (info, _) = load("money.csv", text);
        let note = info.str_at("note");
        assert!(note.contains("before the comma: `price`. "), "{note}");
        let sum = |sql: &str| {
            let rows = mem_sql_query(&format!("SELECT {sql} AS s FROM money_csv")).unwrap();
            rows[0].f64_at("s")
        };
        let sql = note.split("decimal comma use ").nth(1).unwrap();
        assert_eq!(sum(sql.split(", else").next().unwrap()), 1238.06);
        assert_ne!(sum("SUM(price)"), 1238.06);
        let (_, _) = load("money.csv", "price,n\n\"1,234.5\",1\n\"10\",2\n");
        assert_eq!(sum("SUM(REPLACE(price, ',', ''))"), 1244.5);

        // Inspect reads the header the same way.
        let path = dir.join("look.csv");
        write(&path, b"\xef\xbb\xbfid;\"full; name\"\n1;a\n2;b;c\n").unwrap();
        let info = mem_inspect_path(&path).unwrap();
        assert_eq!(info["columns"], json!(["id", "full; name", "_extra"]));
        assert_eq!(info["sample_lines"], json!(["1;a", "2;b;c"]));
        assert!(info.str_at("note").contains("row 2"), "{info}");
        write(&path, b"name,ort\nM\xfcller,K\xf6ln\n").unwrap();
        let info = mem_inspect_path(&path).unwrap();
        assert_eq!(info["sample_lines"], json!(["Müller,Köln"]));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_yaml_html_and_sqlite_helpers() {
        let dir =
            std::env::temp_dir().join(format!("boiler_prelude_webdev_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let yml_path = dir.join("config.yml");
        write(&yml_path, "service: boiler\nports:\n  - 8080\n  - 8443\n").unwrap();
        let yval = yaml_file(&yml_path).unwrap();
        assert_eq!(yval["service"].as_str(), Some("boiler"));
        let jval = yaml_to_json(&read(&yml_path).unwrap()).unwrap();
        assert_eq!(jval.str_at("service"), "boiler");
        assert_eq!(jval.arr_at("ports").len(), 2);

        let html = "<html><body><h1>Title</h1><a href=\"/docs\"> Docs </a><a href=\"/api\">API</a></body></html>";
        assert_eq!(html_select(html, "h1").unwrap(), vec!["Title"]);
        assert_eq!(html_select(html, "a").unwrap(), vec!["Docs", "API"]);
        assert_eq!(
            html_select_attr(html, "a", "href").unwrap(),
            vec!["/docs", "/api"]
        );
        assert!(html_select(html, "div[[[").is_err());

        let conn = sqlite_memory().unwrap();
        conn.execute(
            "CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO items (name) VALUES (?1)", ["alpha"])
            .unwrap();
        let got: String = conn
            .query_row("SELECT name FROM items WHERE id = 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(got, "alpha");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_walk_repo_mmap_zip_tar_zstd_and_dotenv() {
        let dir = std::env::temp_dir().join(format!("boiler_prelude_repo_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::create_dir_all(dir.join("src")).unwrap();
        write(dir.join(".gitignore"), "*.log\n").unwrap();
        write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
        write(dir.join("debug.log"), "secret_noise\n").unwrap();
        write(
            dir.join(".env"),
            "# comment\nAPP_ENV=production\nAPP_KEY=\"secret_123\"\n",
        )
        .unwrap();

        let tracked = walk_repo(&dir, &[".rs"]);
        assert_eq!(tracked.len(), 1);
        assert!(tracked[0].ends_with("src/main.rs"));
        let all_tracked = walk_repo(&dir, &[]);
        assert!(all_tracked.iter().all(|p| !p.ends_with("debug.log")));

        let mmap = mmap_file(dir.join("src/main.rs")).unwrap();
        assert_eq!(&mmap[..], b"fn main() {}\n");

        let dotenv = dotenv_file(dir.join(".env")).unwrap();
        assert_eq!(
            dotenv.get("APP_ENV").map(String::as_str),
            Some("production")
        );
        assert_eq!(
            dotenv.get("APP_KEY").map(String::as_str),
            Some("secret_123")
        );

        let zip_path = dir.join("bundle.zip");
        {
            let f = fs::File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("hello.txt", opts).unwrap();
            zw.write_all(b"zip_payload").unwrap();
            zw.finish().unwrap();
        }
        assert_eq!(zip_list(&zip_path).unwrap(), vec!["hello.txt"]);
        assert_eq!(
            zip_read_entry(&zip_path, "hello.txt").unwrap(),
            b"zip_payload"
        );

        let z_comp = zstd_compress(b"repeat repeat repeat boiler").unwrap();
        assert_eq!(
            zstd_decompress(&z_comp).unwrap(),
            b"repeat repeat repeat boiler"
        );

        let tar_path = dir.join("archive.tar");
        {
            let f = fs::File::create(&tar_path).unwrap();
            let mut tb = tar::Builder::new(f);
            tb.append_path_with_name(dir.join("src/main.rs"), "main.rs")
                .unwrap();
            tb.finish().unwrap();
        }
        let tf = fs::File::open(&tar_path).unwrap();
        let mut ta = tar::Archive::new(tf);
        let tar_entries: Vec<String> = ta
            .entries()
            .unwrap()
            .map(|e| e.unwrap().path().unwrap().display().to_string())
            .collect();
        assert_eq!(tar_entries, vec!["main.rs"]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_diff_crypto_rand_and_dev_crates() {
        let diff = diff_text("line1\nold\nline3\n", "line1\nnew\nline3\n");
        assert!(diff.contains("-old"));
        assert!(diff.contains("+new"));

        assert_eq!(blake3_hex(b"").len(), 64);
        assert_eq!(
            hmac_sha256_hex(b"key", b"The quick brown fox jumps over the lazy dog").unwrap(),
            "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"
        );
        assert_eq!(hex_encode(b"\xde\xad\xbe\xef"), "deadbeef");
        assert_eq!(hex_decode("deadbeef").unwrap(), b"\xde\xad\xbe\xef");

        let r = rand_range(10, 20);
        assert!((10..20).contains(&r));
        assert_eq!(rand_range(5, 5), 5);
        let f = rand_f64();
        assert!((0.0..1.0).contains(&f));

        __boiler_init_tls();
        assert!(reqwest::Client::builder().build().is_ok());
        assert!(reqwest::blocking::Client::builder().build().is_ok());

        let uniq: String = ["a", "b", "a", "c"].into_iter().unique().join(",");
        assert_eq!(uniq, "a,b,c");

        let mut amap: AHashMap<&str, i32> = AHashMap::new();
        amap.insert("k", 7);
        assert_eq!(amap.get("k"), Some(&7));

        let v = semver::Version::parse("1.2.3").unwrap();
        let req = semver::VersionReq::parse(">=1.0.0").unwrap();
        assert!(req.matches(&v));

        let mut xr = quick_xml::Reader::from_str("<root id=\"1\">ok</root>");
        let ev = xr.read_event().unwrap();
        assert!(matches!(ev, quick_xml::events::Event::Start(_)));

        let mut cr = csv::Reader::from_reader("a,b\n1,2\n".as_bytes());
        let rows: Vec<csv::StringRecord> = cr.records().map(|r| r.unwrap()).collect();
        assert_eq!(rows.len(), 1);
        assert_eq!(&rows[0][1], "2");

        let glob = globset::Glob::new("**/*.rs").unwrap().compile_matcher();
        assert!(glob.is_match("src/lib.rs"));
    }

    #[test]
    fn test_office_pdf_images_and_text_helpers() {
        let dir =
            std::env::temp_dir().join(format!("boiler_prelude_office_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // 1. Excel write + read
        let xlsx_path = dir.join("report.xlsx");
        let rows = vec![
            vec!["Name".to_string(), "Score".to_string()],
            vec!["Ada".to_string(), "99".to_string()],
        ];
        xlsx_write(&xlsx_path, "Scores", &rows).unwrap();
        assert_eq!(xlsx_sheets(&xlsx_path).unwrap(), vec!["Scores"]);
        assert_eq!(xlsx_rows(&xlsx_path, "Scores").unwrap(), rows);
        assert_eq!(xlsx_rows(&xlsx_path, "").unwrap(), rows);

        // 2. Word .docx extraction via zip + quick_xml
        let docx_path = dir.join("note.docx");
        {
            let f = fs::File::create(&docx_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("word/document.xml", opts).unwrap();
            zw.write_all(
                br#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Hello &amp; Welcome</w:t></w:r></w:p><w:p><w:r><w:t>Boiler</w:t></w:r><w:r><w:tab/><w:t>DOCX</w:t></w:r></w:p></w:body></w:document>"#,
            )
            .unwrap();
            zw.finish().unwrap();
        }
        assert_eq!(
            docx_text(&docx_path).unwrap(),
            "Hello & Welcome\nBoiler\tDOCX"
        );

        // 3. Images (PNG info, resize, convert to JPEG & WebP)
        let png_path = dir.join("sample.png");
        let resized_path = dir.join("sub/resized.png");
        let webp_path = dir.join("sub/out.webp");
        let jpg_path = dir.join("sub/out.jpg");
        let img = image::RgbaImage::from_pixel(16, 8, image::Rgba([217, 68, 26, 255]));
        img.save(&png_path).unwrap();
        let (w, h, fmt) = img_info(&png_path).unwrap();
        assert_eq!((w, h, fmt.as_str()), (16, 8, "png"));
        img_resize(&png_path, &resized_path, 8, 4).unwrap();
        assert_eq!(img_info(&resized_path).unwrap().0, 8);
        img_convert(&png_path, &webp_path).unwrap();
        assert_eq!(img_info(&webp_path).unwrap(), (16, 8, "webp".to_string()));
        img_convert(&png_path, &jpg_path).unwrap();
        assert_eq!(img_info(&jpg_path).unwrap(), (16, 8, "jpeg".to_string()));

        // 4. PDF build + pdf_pages + pdf_text
        let pdf_path = dir.join("sample.pdf");
        {
            use lopdf::content::{Content, Operation};
            use lopdf::{dictionary, Document, Object, Stream};
            let mut doc = Document::with_version("1.5");
            let pages_id = doc.new_object_id();
            let font_id = doc.add_object(dictionary! {
                "Type" => "Font",
                "Subtype" => "Type1",
                "BaseFont" => "Helvetica",
            });
            let resources_id = doc.add_object(dictionary! {
                "Font" => dictionary! { "F1" => font_id },
            });
            let content = Content {
                operations: vec![
                    Operation::new("BT", vec![]),
                    Operation::new("Tf", vec!["F1".into(), 12.into()]),
                    Operation::new("Td", vec![20.into(), 700.into()]),
                    Operation::new("Tj", vec![Object::string_literal("Hello Boiler PDF")]),
                    Operation::new("ET", vec![]),
                ],
            };
            let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "Contents" => content_id,
                "Resources" => resources_id,
            });
            doc.objects.insert(
                pages_id,
                Object::Dictionary(dictionary! {
                    "Type" => "Pages",
                    "Kids" => vec![page_id.into()],
                    "Count" => 1,
                }),
            );
            let catalog_id = doc.add_object(dictionary! {
                "Type" => "Catalog",
                "Pages" => pages_id,
            });
            doc.trailer.set("Root", catalog_id);
            doc.save(&pdf_path).unwrap();
        }
        assert_eq!(pdf_pages(&pdf_path).unwrap(), 1);
        assert!(pdf_text(&pdf_path).unwrap().contains("Hello Boiler PDF"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_md_fuzzy_qr_cron_jwt_and_table() {
        let html = md_to_html("# Hi\n\n| A | B |\n| - | - |\n| 1 | ~~2~~ |\n");
        assert!(html.contains("<h1>Hi</h1>"));
        assert!(html.contains("<table>"));
        assert!(html.contains("<del>2</del>"));

        assert!((fuzzy_score("boiler", "boiler") - 1.0).abs() < 1e-9);
        assert!(fuzzy_score("boiler", "bolier") > 0.85);
        assert!(fuzzy_score("boiler", "12345") < 0.1);
        assert!(fuzzy_score("boiler", "bolier") > fuzzy_score("boiler", "postgres"));

        let svg = qr_svg("https://boiler.sh").unwrap();
        assert!(svg.contains("<svg"));
        let txt_qr = qr_text("boiler").unwrap();
        assert!(!txt_qr.trim().is_empty());

        let next5 = cron_next("*/15 * * * *", 3).unwrap();
        assert_eq!(next5.len(), 3);
        assert!(next5[0] < next5[1] && next5[1] < next5[2]);
        let next6 = cron_next("0 0 * * * *", 2).unwrap();
        assert_eq!(next6.len(), 2);
        assert!(cron_next("not a cron", 1).is_err());

        let hdr = B64_URL_NP.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
        let pay = B64_URL_NP.encode(br#"{"sub":"ada","admin":true}"#);
        let tok = format!("{hdr}.{pay}.sig");
        let (jh, jp) = jwt_decode(&tok).unwrap();
        assert_eq!(jh.str_at("alg"), "HS256");
        assert_eq!(jp.str_at("sub"), "ada");
        assert!(jp.bool_at("admin"));
        assert!(jwt_decode("bad.token").is_err());

        let tbl = format_table(&["Name", "Ms"], &[vec!["boiler".into(), "12.8".into()]]);
        assert!(tbl.contains("| Name   | Ms   |"));
        assert!(tbl.contains("| ------ | ---- |"));
        assert!(tbl.contains("| boiler | 12.8 |"));
    }

    #[test]
    fn test_json5_rel_path_shell_words_and_humantime() {
        let dir = std::env::temp_dir().join(format!("boiler_prelude_json5_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let ts_cfg = r#"
        {
          // single-line comment
          compilerOptions: {
            strict: true, /* block comment */
            target: "ES2022",
          },
        }
        "#;
        let parsed = json5_str(ts_cfg).unwrap();
        assert!(parsed["compilerOptions"].bool_at("strict"));
        assert_eq!(parsed["compilerOptions"].str_at("target"), "ES2022");

        let cfg_path = dir.join("tsconfig.json");
        write(&cfg_path, ts_cfg).unwrap();
        assert_eq!(
            json5_file(&cfg_path).unwrap()["compilerOptions"].str_at("target"),
            "ES2022"
        );

        assert_eq!(
            rel_path("/a/b/c/file.rs", "/a/b"),
            PathBuf::from("c/file.rs")
        );

        let quoted = shell_quote("hello world's");
        let split = shell_words::split(&format!("echo {quoted}")).unwrap();
        assert_eq!(split, vec!["echo", "hello world's"]);

        let dur = humantime::parse_duration("2m 30s").unwrap();
        assert_eq!(dur, Duration::from_secs(150));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_nine_extra_crates_and_helpers() {
        let dir =
            std::env::temp_dir().join(format!("boiler_prelude_extra9_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // encoding_rs + read_text_auto (UTF-8, Windows-1252, UTF-16LE BOM)
        assert_eq!(decode_bytes(&[0xE9], "windows-1252").unwrap(), "é");
        let win_path = dir.join("win1252.txt");
        fs::write(&win_path, b"caf\xE9").unwrap();
        assert_eq!(read_text_auto(&win_path).unwrap(), "café");

        let utf16_path = dir.join("utf16.txt");
        fs::write(&utf16_path, [0xFF, 0xFE, b'b', 0x00, b'l', 0x00]).unwrap();
        assert_eq!(read_text_auto(&utf16_path).unwrap(), "bl");

        // aho-corasick + memchr
        let counts = multi_match_counts("ERR WARN ERR INFO", &["ERR", "WARN"]).unwrap();
        assert_eq!(counts.get("ERR"), Some(&2));
        assert_eq!(counts.get("WARN"), Some(&1));
        assert_eq!(memchr::memmem::find(b"hello boiler", b"boiler"), Some(6));

        // ipnet
        assert!(ip_in_cidr("10.42.0.5", "10.0.0.0/8").unwrap());
        assert!(!ip_in_cidr("192.168.1.1", "10.0.0.0/8").unwrap());
        assert!(ip_in_cidr("2001:db8::1", "2001:db8::/32").unwrap());

        // minijinja
        let rendered = render_template(
            "hi {{ name }}:{% for i in items %}{{ i }}{% endfor %}",
            &json!({"name": "Boiler", "items": [1, 2]}),
        )
        .unwrap();
        assert_eq!(rendered, "hi Boiler:12");

        // toml_edit preserves comments
        let mut doc = "# header comment\n[package]\nversion = \"0.1.0\"\n"
            .parse::<toml_edit::DocumentMut>()
            .unwrap();
        doc["package"]["version"] = toml_edit::value("0.2.0");
        let edited = doc.to_string();
        assert!(edited.contains("# header comment"));
        assert!(edited.contains("version = \"0.2.0\""));

        // rust_decimal exact math
        assert_eq!(
            dec("0.1").unwrap() + dec("0.2").unwrap(),
            dec("0.3").unwrap()
        );

        // roxmltree
        let items = xml_texts(
            "<root><item>a</item><other>x</other><item>b</item></root>",
            "item",
        )
        .unwrap();
        assert_eq!(items, vec!["a", "b"]);

        // chrono-tz
        let tz = parse_tz("Europe/Berlin").unwrap();
        let utc_dt = chrono::DateTime::parse_from_rfc3339("2026-07-01T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(
            utc_dt.with_timezone(&tz).format("%H:%M").to_string(),
            "14:00"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_mcp_bridge_helpers_roundtrip() {
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();

        let handle = std::thread::spawn(move || {
            for _ in 0..6 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut req_line = String::new();
                reader.read_line(&mut req_line).unwrap();
                let path = req_line.split_whitespace().nth(1).unwrap_or("").to_string();
                let mut content_len = 0usize;
                let mut auth = String::new();
                loop {
                    let mut hdr = String::new();
                    reader.read_line(&mut hdr).unwrap();
                    if hdr == "\r\n" || hdr.is_empty() {
                        break;
                    }
                    let lower = hdr.to_ascii_lowercase();
                    if let Some(v) = lower.strip_prefix("content-length:") {
                        content_len = v.trim().parse().unwrap_or(0);
                    } else if lower.starts_with("authorization:") {
                        auth = hdr
                            .split_once(':')
                            .map(|(_, v)| v.trim().to_string())
                            .unwrap_or_default();
                    }
                }
                let mut body = vec![0u8; content_len];
                if content_len > 0 {
                    reader.read_exact(&mut body).unwrap();
                }
                let body_val: Value = serde_json::from_slice(&body).unwrap_or(json!({}));

                let resp_val = if auth != "Bearer test-tok" {
                    json!({ "ok": false, "error": "unauthorized" })
                } else {
                    match path.as_str() {
                        "/servers" => json!({ "ok": true, "result": ["mock", "http_api"] }),
                        "/tools" => json!({
                            "ok": true,
                            "result": [{ "server": "mock", "name": "echo_json", "description": "Echo" }]
                        }),
                        "/call" => match body_val.str_at("tool") {
                            "echo_json" => json!({
                                "ok": true,
                                "result": {
                                    "content": [{ "type": "text", "text": "{\"n\":42,\"ok\":true}" }],
                                    "isError": false
                                }
                            }),
                            "plain" => json!({
                                "ok": true,
                                "result": {
                                    "content": [{ "type": "text", "text": "hello plain" }],
                                    "isError": false
                                }
                            }),
                            _ => json!({
                                "ok": true,
                                "result": {
                                    "content": [{ "type": "text", "text": "boom" }],
                                    "isError": true
                                }
                            }),
                        },
                        _ => json!({ "ok": false, "error": "not found" }),
                    }
                };
                let resp_bytes = resp_val.to_string();
                let http_resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    resp_bytes.len(),
                    resp_bytes
                );
                stream.write_all(http_resp.as_bytes()).unwrap();
            }
        });

        std::env::set_var("BOILER_BRIDGE_URL", format!("http://127.0.0.1:{port}"));
        std::env::set_var("BOILER_BRIDGE_TOKEN", "test-tok");

        assert_eq!(mcp_servers().unwrap(), vec!["mock", "http_api"]);
        let tools = mcp_tools("mock", Some("echo")).unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].str_at("name"), "echo_json");

        let parsed = mcp_call("mock", "echo_json", &json!({})).unwrap();
        assert_eq!(parsed.i64_at("n"), 42);
        assert!(parsed.bool_at("ok"));

        assert_eq!(
            mcp_call_text("mock", "plain", &json!({})).unwrap(),
            "hello plain"
        );
        assert_eq!(
            mcp_call("mock", "plain", &json!({}))
                .unwrap()
                .str_at("text"),
            "hello plain"
        );
        assert!(mcp_call("mock", "fail", &json!({})).is_err());

        std::env::remove_var("BOILER_BRIDGE_URL");
        std::env::remove_var("BOILER_BRIDGE_TOKEN");
        handle.join().unwrap();
    }

    #[test]
    fn test_ergonomics_charts_mem_and_py() {
        // Test re-exports & Python-grade std helpers
        let check_anyhow = || -> anyhow::Result<()> {
            ensure!(true, "ensure works");
            Ok(())
        };
        check_anyhow().unwrap();
        let _dq: VecDeque<i32> = VecDeque::new();
        let _arc = Arc::new(Mutex::new(1usize));
        assert_eq!(cmd("echo", &["hello-boiler"]).unwrap(), "hello-boiler");
        let (rc, out, _err) = cmd_status("sh", &["-c", "printf 'abc'"]).unwrap();
        assert_eq!(rc, 0);
        assert_eq!(out, "abc");
        let compacted = cmd_compact(
            "sh",
            &[
                "-c",
                "printf '\\033[33mCompiling demo\\nLine 1\\nLine 1\\nLine 1\\nLine 1\\n\\033[0mDone\\n'",
            ],
        )
        .unwrap();
        assert!(!compacted.contains("Compiling demo"));
        assert!(!compacted.contains('\x1b'));
        assert!(compacted.contains("[... repeated 3 more times]"));
        assert!(compacted.contains("Done"));

        let counts = counter(["a", "b", "a", "c", "a", "b"]);
        assert_eq!(counts.get("a"), Some(&3));
        assert_eq!(counts.get("b"), Some(&2));

        let bar = svg_bar_chart(
            "Latency & Stuff <ms>",
            &[("python3", 53.4), ("boiler", 16.6)],
        );
        assert!(bar.contains("<svg "));
        assert!(bar.contains("Latency &amp; Stuff &lt;ms&gt;"));
        assert!(bar.contains("16.60"));

        let line = svg_line_chart(
            "Trend",
            &[("s1", &[(0.0, 1.0), (1.0, 5.0)]), ("s2", &[(0.5, 3.0)])],
        );
        assert!(line.contains("<polyline"));
        assert!(line.contains("<circle"));

        let dir =
            std::env::temp_dir().join(format!("boiler_prelude_p8_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();

        write_json(dir.join("a.json"), &json!({"x": 1})).unwrap();
        write(dir.join("sub/b.json"), b"{}\n").unwrap();
        let glob_pat = format!("{}/**/*.json", dir.display());
        let found = glob_files(&glob_pat).unwrap();
        assert_eq!(found.len(), 2);
        let lines = read_lines(dir.join("a.json")).unwrap();
        assert!(lines.len() >= 3);

        // Session store: file/WAL mode
        let sess_dir = dir.join("sess");
        TEST_SESSION_DIR_OVERRIDE.with(|c| *c.borrow_mut() = Some(sess_dir.clone()));
        TEST_WORKER_MODE_OVERRIDE.with(|c| c.set(Some(false)));

        mem_set("cfg.v1", &json!({"n": 42})).unwrap();
        assert_eq!(mem_get("cfg.v1").unwrap().i64_at("n"), 42);
        mem_bytes_set("blob1", b"hello-mmap").unwrap();
        let mm = mem_mmap("blob1").unwrap();
        assert_eq!(&mm[..], b"hello-mmap");
        assert!(mem_keys().unwrap().contains(&"cfg.v1".to_string()));
        assert!(mem_rm("blob1").unwrap());
        assert!(!mem_rm("blob1").unwrap());

        let csv_path = dir.join("items.csv");
        write(&csv_path, b"name,qty\napple,10\nbanana,20\n").unwrap();
        assert_eq!(mem_sql_load_csv("items", &csv_path).unwrap(), 2);
        let rows = mem_sql_query("SELECT name, qty FROM items ORDER BY name").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].str_at("name"), "apple");
        assert_eq!(rows[1].i64_at("qty"), 20);

        let stats_csv = dir.join("latencies.csv");
        write(
            &stats_csv,
            b"route,ms,code\n/a,10,007\n/b,20,\n/c,30,abc\n/d,40,42\n",
        )
        .unwrap();
        assert_eq!(mem_sql_load_csv("lat", &stats_csv).unwrap(), 4);
        let stat_rows = mem_sql_query(
            "SELECT percentile(ms, 95) AS p95, percentile(ms, 0.95) AS p95_frac, \
             percentile_nearest(ms, 95) AS p95_near, median(ms) AS med, \
             ROUND(stddev(ms), 6) AS sd1, ROUND(stddev_pop(ms), 6) AS sd0, \
             COUNT(*) AS gt15 FROM lat WHERE ms > 15 AND code REGEXP '^[a-z0-9]+$'",
        )
        .unwrap();
        assert!((stat_rows[0].f64_at("p95") - stat_rows[0].f64_at("p95_frac")).abs() < 1e-9);
        assert!((stat_rows[0].f64_at("p95_near") - 40.0).abs() < 1e-9);
        assert!((stat_rows[0].f64_at("med") - 35.0).abs() < 1e-9);
        assert_eq!(stat_rows[0].i64_at("gt15"), 2);

        let null_sha = mem_sql_query(
            "SELECT sha256(NULL) AS s_null, sha256('abc') AS s_abc, \
             regexp('^007$', code) AS keep_z FROM lat ORDER BY rowid LIMIT 1",
        )
        .unwrap();
        assert!(null_sha[0]["s_null"].is_null());
        assert_eq!(null_sha[0].str_at("s_abc"), sha256_hex(b"abc"));
        assert_eq!(null_sha[0].i64_at("keep_z"), 1);

        let xlsx_path = dir.join("book.xlsx");
        xlsx_write(
            &xlsx_path,
            "Summary",
            &[
                vec!["item".to_string(), "qty".to_string()],
                vec!["widget".to_string(), "15".to_string()],
                vec!["gadget".to_string(), "25".to_string()],
            ],
        )
        .unwrap();
        assert_eq!(mem_sql_load_xlsx("xsum", &xlsx_path, None).unwrap(), 2);
        let xrows = mem_sql_query("SELECT SUM(qty) AS s FROM xsum").unwrap();
        assert_eq!(xrows[0].i64_at("s"), 40);

        let tsv_path = dir.join("data.tsv");
        write(&tsv_path, b"k\tv\nalpha\t5\nbeta\t15\n").unwrap();
        assert_eq!(mem_sql_load_file("tsv_t", &tsv_path).unwrap(), 2);
        assert_eq!(
            mem_sql_load_file("xlsx_at", format!("{}@Summary", xlsx_path.display())).unwrap(),
            2
        );
        let arr_json = dir.join("arr.json");
        write(
            &arr_json,
            b"[{\"id\":1,\"name\":\"a\"},{\"id\":2,\"name\":\"b\"}]",
        )
        .unwrap();
        assert_eq!(mem_sql_load_file("arr_t", &arr_json).unwrap(), 2);
        assert!(mem_sql_list_tables()
            .unwrap()
            .iter()
            .any(|t| t.str_at("table") == "arr_t"));

        let exp_jsonl = dir.join("out.jsonl");
        let exp_csv = dir.join("out.csv");
        let exp_json = dir.join("out.json");
        assert_eq!(
            mem_sql_write_query("SELECT item, qty FROM xsum ORDER BY qty", &exp_jsonl).unwrap(),
            2
        );
        assert_eq!(jsonl_file(&exp_jsonl).unwrap().len(), 2);
        assert_eq!(
            mem_sql_write_query("SELECT item, qty FROM xsum ORDER BY qty", &exp_csv).unwrap(),
            2
        );
        assert_eq!(csv_rows(&read(&exp_csv).unwrap()).len(), 3);
        assert_eq!(
            mem_sql_write_query("SELECT item, qty FROM xsum ORDER BY qty", &exp_json).unwrap(),
            2
        );
        assert_eq!(json_file(&exp_json).unwrap().as_array().unwrap().len(), 2);

        let web_dir = dir.join("site");
        let pages_dir = web_dir.join("pages");
        let assets_dir = web_dir.join("assets");
        fs::create_dir_all(&pages_dir).unwrap();
        fs::create_dir_all(&assets_dir).unwrap();
        write(
            pages_dir.join("p1.html"),
            b"<html><head><title>Home</title><meta name=\"description\" content=\"ok\"></head><body><a href=\"/about\">About</a><a href=\"/contact\">Contact</a><img src=\"a.png\" alt=\"pic\"></body></html>",
        )
        .unwrap();
        write(
            pages_dir.join("p2.html"),
            b"<html><head><title>Home</title></head><body><a href=\"/about\">A</a><img src=\"b.png\"></body></html>",
        )
        .unwrap();
        let img = image::RgbImage::new(16, 12);
        img.save(assets_dir.join("hero.png")).unwrap();
        write(assets_dir.join("app.js"), b"console.log('boiler');\n").unwrap();

        assert_eq!(
            derive_sql_table_name(Path::new("text:dist/pages/*.html")),
            "pages"
        );
        assert_eq!(derive_sql_table_name(Path::new("fs:dist/assets")), "assets");

        assert_eq!(
            mem_sql_load_file("site_assets", format!("fs:{}", assets_dir.display())).unwrap(),
            2
        );
        let a_rows = mem_sql_query(
            "SELECT name, ext, raw_bytes, gzip_bytes, img_width, img_height FROM site_assets ORDER BY name",
        )
        .unwrap();
        assert_eq!(a_rows.len(), 2);
        assert_eq!(a_rows[0].str_at("name"), "app.js");
        assert!(a_rows[0]["img_width"].is_null());
        assert_eq!(a_rows[1].str_at("name"), "hero.png");
        assert_eq!(a_rows[1].i64_at("img_width"), 16);
        assert_eq!(a_rows[1].i64_at("img_height"), 12);
        assert!(a_rows[1].i64_at("gzip_bytes") > 0);

        // `lines:` gives one row per line, keeps blank lines and indentation, and skips binary files.
        write(
            assets_dir.join("util.js"),
            b"// TODO one\n\n  let a; // TODO two\n",
        )
        .unwrap();
        let spec = format!("lines:{}", assets_dir.display());
        assert_eq!(derive_sql_table_name(Path::new(&spec)), "assets");
        assert_eq!(mem_sql_load_file("code_lines", &spec).unwrap(), 4);
        let todo = mem_sql_query(
            "SELECT path, line_no, line FROM code_lines WHERE line REGEXP 'TODO' ORDER BY line_no",
        )
        .unwrap();
        assert_eq!(todo.len(), 2);
        assert!(todo[1].str_at("path").ends_with("util.js"));
        assert_eq!(todo[1].i64_at("line_no"), 3);
        assert_eq!(todo[1].str_at("line"), "  let a; // TODO two");
        let kept = mem_sql_load_cached_opts("code_todo", &spec, None, Some("TODO"), &[]).unwrap();
        assert_eq!(kept["rows"], 2);
        assert_eq!(kept["columns"], json!(["path", "line_no", "line"]));

        let glob_pages = format!("text:{}/*.html", pages_dir.display());
        assert_eq!(mem_sql_load_file("site_pages", &glob_pages).unwrap(), 2);
        let p_rows = mem_sql_query(
            "SELECT COUNT(*) AS n, \
             SUM(CASE WHEN html_count(content, 'meta[name=\"description\"]') = 0 THEN 1 ELSE 0 END) AS missing_meta, \
             SUM(html_count(content, 'img:not([alt])')) AS missing_alt \
             FROM site_pages",
        )
        .unwrap();
        assert_eq!(p_rows[0].i64_at("n"), 2);
        assert_eq!(p_rows[0].i64_at("missing_meta"), 1);
        assert_eq!(p_rows[0].i64_at("missing_alt"), 1);

        let dup_titles = mem_sql_query(
            "SELECT html_select(content, 'title') AS title, html_attr(content, 'a', 'href') AS first_href, \
             json_group_array(name) AS pages FROM site_pages GROUP BY 1 HAVING COUNT(*) > 1",
        )
        .unwrap();
        assert_eq!(dup_titles[0].str_at("title"), "Home");
        assert_eq!(dup_titles[0].str_at("first_href"), "/about");

        let all_links = mem_sql_query(
            "SELECT DISTINCT j.value AS href FROM site_pages, json_each(html_attr_all(content, 'a[href]', 'href')) j ORDER BY 1",
        )
        .unwrap();
        assert_eq!(all_links.len(), 2);
        assert_eq!(all_links[0].str_at("href"), "/about");
        assert_eq!(all_links[1].str_at("href"), "/contact");

        let jsonl_path = dir.join("events.jsonl");
        write(
            &jsonl_path,
            b"{\"id\":1,\"ok\":true,\"svc\":\"checkout\"}\n{\"id\":2,\"tag\":\"x\",\"svc\":\"search\"}\n{\"id\":3,\"svc\":\"checkout\"}\n",
        )
        .unwrap();
        assert_eq!(mem_sql_load_jsonl("events", &jsonl_path).unwrap(), 3);
        let erows = mem_sql_query("SELECT id, ok, tag FROM events ORDER BY id").unwrap();
        assert_eq!(erows[0].i64_at("ok"), 1);
        assert_eq!(erows[1].str_at("tag"), "x");

        let filtered = mem_sql_load_cached_opts(
            "events_co",
            &jsonl_path,
            None,
            Some("checkout"),
            &["id".to_string()],
        )
        .unwrap();
        assert!(filtered["rows"] == 2 && filtered["cached"] == false);

        let chart_svg = dir.join("svc_counts.svg");
        let svg_rows = mem_sql_write_query_opts(
            "SELECT svc, COUNT(*) AS n FROM events GROUP BY svc ORDER BY n DESC",
            &chart_svg,
            Some("Events by Service"),
        )
        .unwrap();
        assert_eq!(svg_rows, 2);
        let svg_txt = read(&chart_svg).unwrap();
        assert!(svg_txt.contains("<svg ") && svg_txt.contains("Events by Service"));

        let q = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(k, s)| (k.to_string(), s.to_string()))
                .collect()
        };
        let qmap = q(&[
            ("all_svcs", "SELECT DISTINCT svc FROM events ORDER BY svc"),
            (
                "co_rows",
                "SELECT id, svc FROM events WHERE svc='checkout' ORDER BY id",
            ),
        ]);
        let report_json = dir.join("report.json");
        let mq: Value =
            serde_json::from_str(&mem_sql_run_queries(&qmap, true, Some(&report_json), 1).unwrap())
                .unwrap();
        assert_eq!(mq["counts"]["all_svcs"], 2);
        assert_eq!(mq["counts"]["co_rows"], 2);
        let rep = json_file(&report_json).unwrap();
        assert_eq!(rep["all_svcs"], json!(["checkout", "search"]));
        assert_eq!(rep["co_rows"][0]["id"], 1);

        // 1 row x 1 col of JSON object/array text is emitted parsed; any JSON text is parsed when
        // the SQL calls a JSON function; other scalar text stays an array.
        let jmap = q(&[
            ("by_svc", "SELECT json_group_object(svc, n) FROM (SELECT svc, COUNT(*) AS n FROM events GROUP BY svc)"),
            ("one_text", "SELECT svc FROM events WHERE id = 1"),
            ("num_text", "SELECT '123'"),
            ("num", "SELECT 671.6"),
            ("json_num", "SELECT JSON(round(671.62, 1))"),
            ("json_str", "SELECT json_quote(svc) FROM events WHERE id = 1"),
        ]);
        let jq: Value =
            serde_json::from_str(&mem_sql_run_queries(&jmap, true, None, 0).unwrap()).unwrap();
        assert_eq!(jq["results"]["by_svc"], json!({"checkout": 2, "search": 1}));
        assert_eq!(jq["results"]["one_text"], json!(["checkout"]));
        assert_eq!(jq["results"]["num_text"], json!(["123"]));
        assert_eq!(jq["results"]["num"], json!([671.6]));
        assert_eq!(jq["results"]["json_num"], json!(671.6));
        assert_eq!(jq["results"]["json_str"], json!("checkout"));
        assert!(jq.get("errors").is_none());
        // Query order, selected-column order and json_object key order are kept.
        let ordered = q(&[
            ("zeta", "SELECT json_object('b', 1, 'a', 2)"),
            ("alpha", "SELECT svc, id FROM events WHERE id = 1"),
        ]);
        assert_eq!(
            mem_sql_run_queries(&ordered, true, None, 0).unwrap(),
            r#"{"results":{"zeta":{"b":1,"a":2},"alpha":[{"svc":"checkout","id":1}]}}"#
        );

        // One bad query: the others still return, its error names the columns; `out` writes nothing.
        let bad = q(&[
            ("ok", "SELECT id FROM events ORDER BY id"),
            ("bad", "SELECT nope FROM events"),
        ]);
        // A query failing while stepping through rows fails alone too, named, with its statement.
        let rowtime = q(&[
            ("ok", "SELECT id FROM events ORDER BY id"),
            ("rowtime", "SELECT json_extract(tag, '$.x') FROM events"),
        ]);
        let rt: Value =
            serde_json::from_str(&mem_sql_run_queries(&rowtime, true, None, 0).unwrap()).unwrap();
        assert_eq!(rt["results"]["ok"], json!([1, 2, 3]));
        assert_eq!(
            rt["errors"]["rowtime"],
            "query `rowtime` failed: malformed JSON\nsql: SELECT json_extract(tag, '$.x') FROM events"
        );
        // Positional GROUP BY on an aggregate column gets one clause; long statements are cut.
        let agg = q(&[(
            "types",
            "SELECT count(*), svc FROM events GROUP BY 1 /* xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx */",
        )]);
        let agg_err = format!(
            "{:#}",
            mem_sql_run_queries(&agg, true, None, 0).unwrap_err()
        );
        assert!(
            agg_err.contains("query `types` failed: aggregate functions are not allowed in the GROUP BY clause (`GROUP BY n` means the n-th select column, which here is an aggregate)\nsql: SELECT count(*), svc FROM events GROUP BY 1 /* xxx")
                && agg_err.ends_with("...[+8 chars]"),
            "{agg_err}"
        );
        let range = format!(
            "{:#}",
            mem_sql_query("SELECT svc FROM events GROUP BY 1, 2").unwrap_err()
        );
        assert!(
            range.contains("mem_sql_query failed: 2nd GROUP BY term out of range")
                && range.contains("\nsql: SELECT svc FROM events GROUP BY 1, 2")
                && !range.contains("aggregate"),
            "{range}"
        );
        let partial: Value =
            serde_json::from_str(&mem_sql_run_queries(&bad, true, None, 2).unwrap()).unwrap();
        assert_eq!(partial["results"]["ok"], json!([1, 2]));
        assert_eq!(partial["truncated"], true);
        assert_eq!(partial["total_rows"]["ok"], 3);
        let bad_err = partial["errors"]["bad"].as_str().unwrap();
        assert!(
            bad_err.contains("no such column: nope")
                && bad_err.contains("events(id, ok, svc, tag)"),
            "{bad_err}"
        );
        let holes = dir.join("holes.json");
        let werr = format!(
            "{:#}",
            mem_sql_run_queries(&bad, true, Some(&holes), 0).unwrap_err()
        );
        assert!(
            werr.contains("not written: 1 of 2 queries failed"),
            "{werr}"
        );
        assert!(!holes.exists());
        let all_bad = q(&[("bad", "SELECT nope FROM events")]);
        assert!(mem_sql_run_queries(&all_bad, true, None, 0).is_err());

        // SQL errors carry the SQLite reason and the loaded tables with their columns.
        let err = format!("{}", mem_sql_query("SELECT nope FROM events").unwrap_err());
        assert!(
            err.contains("no such column: nope") && err.contains("events(id, ok, svc, tag)"),
            "{err}"
        );

        let inspected = mem_inspect_path(&dir).unwrap();
        assert!(inspected["total_files"].as_u64().unwrap() >= 6);
        assert!(inspected["by_ext"]["jsonl"].as_u64().unwrap() >= 1);

        // Session store: worker RAM mode + cached SQLite file loading + args/stdin overrides
        TEST_WORKER_MODE_OVERRIDE.with(|c| c.set(Some(true)));
        mem_set("ram_only", &json!({"fast": true})).unwrap();
        assert!(mem_get("ram_only").unwrap().bool_at("fast"));
        let load = || mem_sql_load_cached("ram_items", &csv_path, None).unwrap();
        let want =
            json!({"table": "ram_items", "rows": 2, "cached": false, "columns": ["name", "qty"]});
        assert_eq!(load(), want);
        let again = load();
        assert!(again["rows"] == 2 && again["cached"] == true, "{again}");
        write(&csv_path, b"name,qty\napple,10\nbanana,20\ncherry,30\n").unwrap();
        let third = load();
        assert!(third["rows"] == 3 && third["cached"] == false, "{third}");
        let rrows =
            mem_sql_query("SELECT COUNT(*) AS c, median(qty) AS med FROM ram_items").unwrap();
        assert_eq!(rrows[0].i64_at("c"), 3);
        assert!((rrows[0].f64_at("med") - 20.0).abs() < 1e-9);
        let mm2 = mem_mmap("ram_only").unwrap();
        assert!(!mm2.is_empty());
        mem_clear().unwrap();
        assert!(mem_get("ram_only").is_err());

        std::env::set_var("BOILER_WORKER_ARGS_JSON", "[\"one\",\"two\"]");
        assert_eq!(args(), vec!["one", "two"]);
        let stdin_file = dir.join("stdin.txt");
        write(&stdin_file, b"worker stdin body").unwrap();
        std::env::set_var("BOILER_WORKER_STDIN_FILE", &stdin_file);
        assert_eq!(read_stdin().unwrap(), "worker stdin body");

        TEST_WORKER_MODE_OVERRIDE.with(|c| c.set(None));
        TEST_SESSION_DIR_OVERRIDE.with(|c| *c.borrow_mut() = None);
        std::env::remove_var("BOILER_WORKER_ARGS_JSON");
        std::env::remove_var("BOILER_WORKER_STDIN_FILE");

        // Polyglot python3 helpers (offline packages=[])
        assert_eq!(py_run("print(2 + 40)", &[]).unwrap(), "42");
        let py_res = py_json(
            "import json, sys; d = json.load(sys.stdin); print(json.dumps({'sum': sum(d['vals'])}))",
            &[],
            &json!({"vals": [10, 20, 12]}),
        )
        .unwrap();
        assert_eq!(py_res.i64_at("sum"), 42);

        // Pre-monomorphized Phase 9 parallel + regex cache + zlib-rs helpers
        let gz = gzip_compress(b"hello zlib-rs benchmark payload repeated hello zlib-rs").unwrap();
        assert_eq!(
            gzip_decompress(&gz).unwrap(),
            b"hello zlib-rs benchmark payload repeated hello zlib-rs"
        );
        let re1 = regex_cached(r"item_\d+").unwrap();
        let re2 = regex_cached(r"item_\d+").unwrap();
        assert_eq!(re1.as_str(), re2.as_str());
        let p_files = vec![dir.join("a.json"), dir.join("sub/b.json")];
        assert_eq!(par_read_files(&p_files).len(), 2);
        assert_eq!(par_count_regex_matches(&p_files, r"\{").unwrap(), 2);
        let gz_audit = par_gzip_sizes(&p_files).unwrap();
        assert_eq!(gz_audit.len(), 2);
        assert!(gz_audit
            .iter()
            .all(|(_, r, g, h)| *r > 0 && *g > 0 && h.len() == 64));

        // Multi-sheet xlsx@*, env:, docx:, and pdf: SQL loaders
        let wb_path = dir.join("multi.xlsx");
        {
            let mut wb = rust_xlsxwriter::Workbook::new();
            let s1 = wb.add_worksheet();
            s1.set_name("US").unwrap();
            s1.write_string(0, 0, "region").unwrap();
            s1.write_string(0, 1, "sales").unwrap();
            s1.write_string(1, 0, "east").unwrap();
            s1.write_number(1, 1, 100.0).unwrap();

            let s2 = wb.add_worksheet();
            s2.set_name("EU").unwrap();
            s2.write_string(0, 0, "region").unwrap();
            s2.write_string(0, 1, "quarter").unwrap();
            s2.write_string(0, 2, "sales").unwrap();
            s2.write_string(1, 0, "de").unwrap();
            s2.write_string(1, 1, "Q1").unwrap();
            s2.write_number(1, 2, 250.0).unwrap();
            wb.save(&wb_path).unwrap();
        }
        let all_spec = format!("{}@*", wb_path.display());
        assert_eq!(mem_sql_load_file("wb_all", &all_spec).unwrap(), 2);
        let wb_agg =
            mem_sql_query("SELECT COUNT(*) AS n, SUM(sales) AS tot, MAX(_sheet) AS sh FROM wb_all")
                .unwrap();
        assert_eq!(wb_agg[0].i64_at("n"), 2);
        assert!((wb_agg[0].f64_at("tot") - 350.0).abs() < 1e-9);
        let eu_q = mem_sql_query("SELECT quarter FROM wb_all WHERE _sheet = 'EU'").unwrap();
        assert_eq!(eu_q[0].str_at("quarter"), "Q1");

        let env_dir = dir.join("envs");
        fs::create_dir_all(&env_dir).unwrap();
        write(env_dir.join("a.env"), b"PORT=8080\nMODE=prod\n").unwrap();
        write(env_dir.join("b.env"), b"PORT=8080\nEXTRA=1\n").unwrap();
        assert_eq!(
            mem_sql_load_file("envs", format!("env:{}", env_dir.display())).unwrap(),
            4
        );
        let missing = mem_sql_query(
            "SELECT key FROM envs WHERE name='a.env' AND key NOT IN (SELECT key FROM envs WHERE name='b.env')",
        )
        .unwrap();
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].str_at("key"), "MODE");

        // Minimal docx: loader via zip
        let docx_path = dir.join("note.docx");
        {
            use std::io::Write as _;
            let f = fs::File::create(&docx_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            zw.start_file(
                "word/document.xml",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zw.write_all(b"<w:document><w:body><w:p><w:r><w:t>Hello Docx</w:t></w:r></w:p></w:body></w:document>").unwrap();
            zw.finish().unwrap();
        }
        assert_eq!(
            mem_sql_load_file("docs_tbl", format!("docx:{}", docx_path.display())).unwrap(),
            1
        );
        let d_rows = mem_sql_query("SELECT name, content FROM docs_tbl").unwrap();
        assert_eq!(d_rows[0].str_at("name"), "note.docx");
        assert!(d_rows[0].str_at("content").contains("Hello Docx"));

        // Minimal pdf: loader via lopdf
        let pdf_path = dir.join("sample.pdf");
        {
            use lopdf::{
                content::{Content, Operation},
                dictionary, Object, Stream,
            };
            let mut doc = lopdf::Document::with_version("1.5");
            let pages_id = doc.new_object_id();
            let font_id = doc.add_object(dictionary! {
                "Type" => "Font",
                "Subtype" => "Type1",
                "BaseFont" => "Helvetica",
            });
            let resources_id = doc.add_object(dictionary! {
                "Font" => dictionary! { "F1" => font_id },
            });
            let content = Content {
                operations: vec![
                    Operation::new("BT", vec![]),
                    Operation::new("Tf", vec!["F1".into(), 12.into()]),
                    Operation::new("Td", vec![50.into(), 700.into()]),
                    Operation::new("Tj", vec![Object::string_literal("Budget 2026")]),
                    Operation::new("ET", vec![]),
                ],
            };
            let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
                "Contents" => content_id,
                "Resources" => resources_id,
            });
            doc.objects.insert(
                pages_id,
                Object::Dictionary(dictionary! {
                    "Type" => "Pages",
                    "Kids" => vec![page_id.into()],
                    "Count" => 1,
                }),
            );
            let catalog_id = doc.add_object(dictionary! {
                "Type" => "Catalog",
                "Pages" => pages_id,
            });
            doc.trailer.set("Root", catalog_id);
            doc.save(&pdf_path).unwrap();
        }
        assert_eq!(
            mem_sql_load_file("pdfs", format!("pdf:{}", pdf_path.display())).unwrap(),
            1
        );
        let p_rows = mem_sql_query("SELECT pages, content FROM pdfs").unwrap();
        assert_eq!(p_rows[0].i64_at("pages"), 1);
        assert!(p_rows[0].str_at("content").contains("Budget 2026"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_html_to_md_and_summarize_json() {
        let html = r#"<html><body><nav>Menu</nav><script>bad()</script><h1>Title</h1><p>Hello <a href="https://example.com">world</a> with <code>x = 1</code>.</p><ul><li>First</li><li>Second</li></ul><footer>Bye</footer></body></html>"#;
        let md = html_to_md(html);
        assert!(md.contains("# Title"), "{md}");
        assert!(md.contains("[world](https://example.com)"), "{md}");
        assert!(md.contains("`x = 1`"), "{md}");
        assert!(md.contains("- First"), "{md}");
        assert!(!md.contains("Menu"), "{md}");
        assert!(!md.contains("bad()"), "{md}");
        assert!(!md.contains("Bye"), "{md}");

        let schema = summarize_json(&json!({
            "name": "alice",
            "items": [{"id": 1, "ok": true}]
        }));
        assert_eq!(schema["name"], "string");
        assert_eq!(schema["items"]["_type"], "array");
        assert_eq!(schema["items"]["len"], 1);
        assert_eq!(schema["items"]["sample"]["id"], "number");
        assert_eq!(schema["items"]["sample"]["ok"], "bool");
    }

    #[test]
    fn test_code_symbols_imports_and_find_refs_skips_comments_and_strings() {
        let dir = std::env::temp_dir().join(format!("boiler_prelude_code_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let rs_file = dir.join("sample.rs");
        fs::write(
            &rs_file,
            "use std::fs;\n// target_fn in comment\npub fn target_fn(x: i32) -> i32 {\n    let s = \"target_fn in string\";\n    x + 1\n}\npub struct MyStruct {\n    a: i32,\n}\n",
        )
        .unwrap();
        let py_file = dir.join("helper.py");
        fs::write(
            &py_file,
            "from os import path\ndef compute(v):\n    return target_fn(v)\n",
        )
        .unwrap();
        let ts_file = dir.join("app.ts");
        fs::write(
            &ts_file,
            "import { x } from './x';\nexport function renderView() {\n  return 1;\n}\n",
        )
        .unwrap();

        let rs_syms = code_symbols(&rs_file).unwrap();
        assert_eq!(rs_syms.len(), 2);
        assert_eq!(rs_syms[0]["kind"], "fn");
        assert_eq!(rs_syms[0]["name"], "target_fn");
        assert_eq!(rs_syms[0]["end_line"], 6);
        assert_eq!(rs_syms[1]["kind"], "struct");
        assert_eq!(rs_syms[1]["name"], "MyStruct");

        let py_syms = code_symbols(&py_file).unwrap();
        assert_eq!(py_syms[0]["name"], "compute");
        let ts_syms = code_symbols(&ts_file).unwrap();
        assert_eq!(ts_syms[0]["name"], "renderView");
        assert_eq!(ts_syms[0]["visibility"], "export");

        assert_eq!(code_imports(&rs_file).unwrap(), vec!["use std::fs;"]);
        assert_eq!(code_imports(&py_file).unwrap(), vec!["from os import path"]);

        let refs = code_find_refs(&dir, "target_fn", &["rs", "py"]).unwrap();
        assert_eq!(refs.len(), 2, "expected only real code refs: {refs:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_git_log_and_status_in_repo() {
        let logs = git_log(2, None).unwrap();
        assert!(!logs.is_empty());
        assert!(logs[0].get("hash").and_then(|v| v.as_str()).is_some());
        let _ = git_status().unwrap();
    }

    #[test]
    fn test_safety_guards_and_telemetry_guard() {
        let dir =
            std::env::temp_dir().join(format!("boiler_prelude_safety_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("out.txt");
        let tel_file = dir.join("tel.json");

        TEST_SAFETY_OVERRIDE.with(|c| *c.borrow_mut() = Some((true, false, false)));
        assert!(write(&target, "hi").is_err());
        assert!(!target.exists());
        assert!(sh("echo hi").is_err());

        TEST_SAFETY_OVERRIDE.with(|c| *c.borrow_mut() = Some((false, false, true)));
        write(&target, "hello dry run\n").unwrap();
        assert!(!target.exists());

        TEST_SAFETY_OVERRIDE.with(|c| *c.borrow_mut() = Some((false, true, false)));
        assert!(fetch_md("https://example.com").is_err());

        TEST_SAFETY_OVERRIDE.with(|c| *c.borrow_mut() = None);
        TEST_TEL_OVERRIDE.with(|c| *c.borrow_mut() = Some(tel_file.to_string_lossy().into_owned()));
        {
            let _t = __BoilerTelemetryGuard::new();
            fs::write(&target, "12345").unwrap();
            let s = read(&target).unwrap();
            assert_eq!(s.len(), 5);
        }
        TEST_TEL_OVERRIDE.with(|c| *c.borrow_mut() = None);
        let tel_val: Value = json_file(&tel_file).unwrap();
        assert_eq!(tel_val["input_bytes"], 5);
        assert_eq!(tel_val["files_read"], 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_pptx_html_tables_logs_secrets_and_network_batteries() {
        let dir = std::env::temp_dir().join(format!("boiler_prelude_bat2_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // 1. PPTX extraction + pptx: SQL loader
        let pptx_path = dir.join("deck.pptx");
        {
            use zip::write::SimpleFileOptions;
            let file = fs::File::create(&pptx_path).unwrap();
            let mut z = zip::ZipWriter::new(file);
            let opts = SimpleFileOptions::default();
            z.start_file("ppt/slides/slide2.xml", opts).unwrap();
            z.write_all(br#"<p:sld><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Second Slide</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#).unwrap();
            z.start_file("ppt/slides/slide1.xml", opts).unwrap();
            z.write_all(br#"<p:sld><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>First &amp; Intro</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#).unwrap();
            z.finish().unwrap();
        }
        let slides = pptx_slides(&pptx_path).unwrap();
        assert_eq!(slides, vec!["First & Intro", "Second Slide"]);
        assert!(pptx_text(&pptx_path)
            .unwrap()
            .contains("--- Slide 2 ---\nSecond Slide"));

        // 2. HTML tables
        let tbls = html_tables(
            "<table><tr><th>Name</th><th>Val</th></tr><tr><td>A</td><td>10</td></tr></table>",
        );
        assert_eq!(tbls.len(), 1);
        assert_eq!(tbls[0][1], vec!["A", "10"]);

        // 3. Log parser + logs: SQL loader
        let access = parse_log_line(
            r#"127.0.0.1 - - [08/Dec/2026:10:00:00 +0000] "GET /api/v1 HTTP/1.1" 502 128 rt=42.5"#,
        );
        assert_eq!(access["format"], "access");
        assert_eq!(access["status"], 502);
        assert_eq!(access["latency_ms"], 42.5);
        assert_eq!(
            parse_log_line(r#"{"level":"warn","status":429,"msg":"rate"}"#)["level"],
            "WARN"
        );

        let log_file = dir.join("app.log");
        fs::write(&log_file, "127.0.0.1 - - [08/Dec/2026:10:00:00 +0000] \"GET /ok HTTP/1.1\" 200 10\n127.0.0.1 - - [08/Dec/2026:10:00:01 +0000] \"POST /err HTTP/1.1\" 500 5\n").unwrap();
        let sess_dir = dir.join("mem_sess");
        TEST_SESSION_DIR_OVERRIDE.with(|c| *c.borrow_mut() = Some(sess_dir.clone()));
        TEST_WORKER_MODE_OVERRIDE.with(|c| c.set(Some(false)));
        assert_eq!(
            mem_sql_load_file("weblogs", format!("logs:{}", log_file.display())).unwrap(),
            2
        );
        let q = mem_sql_query(
            "SELECT status, COUNT(*) AS n FROM weblogs GROUP BY status ORDER BY status",
        )
        .unwrap();
        assert_eq!(q[0]["status"], 200);
        assert_eq!(q[1]["status"], 500);
        assert_eq!(
            mem_sql_load_file("deck", format!("pptx:{}", pptx_path.display())).unwrap(),
            1
        );
        let deck_q = mem_sql_query("SELECT slides, content, notes FROM deck").unwrap();
        assert_eq!(deck_q[0]["slides"], 2);
        assert_eq!(deck_q[0]["notes"], "");

        // Speaker notes + presentation order: presented order is slide3.xml, slide1.xml, slide2.xml
        // (a reordered deck), and the notes part number differs from the slide number.
        let notes_path = dir.join("notes.pptx");
        {
            use zip::write::SimpleFileOptions;
            const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
            const RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#;
            const LAYOUT: &str = r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>"#;
            let slide = |t: &str| {
                format!(
                    r#"<p:sld {NS}><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>{t}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#
                )
            };
            let notes_rel = |n: u32| {
                format!(
                    r#"{RELS}{LAYOUT}<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide{n}.xml"/></Relationships>"#
                )
            };
            let ph = |id: u32, ty: &str, body: &str| {
                format!(
                    r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{ty}"/><p:cNvSpPr/><p:nvPr><p:ph type="{ty}"/></p:nvPr></p:nvSpPr><p:spPr/>{body}</p:sp>"#
                )
            };
            let notes = |paras: &[&str], num: u32| {
                let ps: String = paras
                    .iter()
                    .map(|t| format!("<a:p><a:r><a:t>{t}</a:t></a:r></a:p>"))
                    .collect();
                format!(
                    r#"<p:notes {NS}><p:cSld><p:spTree>{}{}{}</p:spTree></p:cSld></p:notes>"#,
                    ph(2, "sldImg", ""),
                    ph(3, "body", &format!("<p:txBody><a:bodyPr/>{ps}</p:txBody>")),
                    ph(
                        4,
                        "sldNum",
                        &format!(
                            r#"<p:txBody><a:bodyPr/><a:p><a:fld id="{{B1}}" type="slidenum"><a:t>{num}</a:t></a:fld></a:p></p:txBody>"#
                        )
                    ),
                )
            };
            let parts: Vec<(&str, String)> = vec![
                (
                    "ppt/presentation.xml",
                    format!(
                        r#"<p:presentation {NS}><p:sldIdLst><p:sldId id="256" r:id="rId9"/><p:sldId id="257" r:id="rId7"/><p:sldId id="258" r:id="rId8"/></p:sldIdLst></p:presentation>"#
                    ),
                ),
                (
                    "ppt/_rels/presentation.xml.rels",
                    format!(
                        r#"{RELS}<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/><Relationship Id="rId7" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/><Relationship Id="rId8" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="/ppt/slides/slide2.xml"/><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide3.xml"/></Relationships>"#
                    ),
                ),
                ("ppt/slides/slide1.xml", slide("Middle")),
                ("ppt/slides/slide2.xml", slide("Close")),
                ("ppt/slides/slide3.xml", slide("Intro")),
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    format!("{RELS}{LAYOUT}</Relationships>"),
                ),
                ("ppt/slides/_rels/slide2.xml.rels", notes_rel(1)),
                ("ppt/slides/_rels/slide3.xml.rels", notes_rel(2)),
                (
                    "ppt/notesSlides/notesSlide1.xml",
                    notes(&["First point", "Second point"], 3),
                ),
                (
                    "ppt/notesSlides/notesSlide2.xml",
                    notes(&["Say hello &amp; welcome"], 1),
                ),
            ];
            let mut z = zip::ZipWriter::new(fs::File::create(&notes_path).unwrap());
            for (name, body) in parts {
                z.start_file(name, SimpleFileOptions::default()).unwrap();
                z.write_all(body.as_bytes()).unwrap();
            }
            z.finish().unwrap();
        }
        assert_eq!(
            pptx_slides(&notes_path).unwrap(),
            vec!["Intro", "Middle", "Close"]
        );
        assert_eq!(
            pptx_notes(&notes_path).unwrap(),
            vec!["Say hello & welcome", "", "First point\nSecond point"]
        );
        assert_eq!(
            pptx_text(&notes_path).unwrap(),
            "--- Slide 1 ---\nIntro\n--- Slide 1 notes ---\nSay hello & welcome\n\n\
             --- Slide 2 ---\nMiddle\n\n\
             --- Slide 3 ---\nClose\n--- Slide 3 notes ---\nFirst point\nSecond point"
        );
        // A deck without notes parts gives one empty string per slide.
        assert_eq!(pptx_notes(&pptx_path).unwrap(), vec!["", ""]);
        mem_sql_load_file("notes_deck", format!("pptx:{}", notes_path.display())).unwrap();
        let nq = mem_sql_query("SELECT slides, content, notes FROM notes_deck").unwrap();
        assert_eq!(nq[0]["slides"], 3);
        assert_eq!(
            nq[0]["content"],
            "--- Slide 1 ---\nIntro\n\n--- Slide 2 ---\nMiddle\n\n--- Slide 3 ---\nClose"
        );
        assert_eq!(
            nq[0]["notes"],
            "--- Slide 1 notes ---\nSay hello & welcome\n\n--- Slide 3 notes ---\nFirst point\nSecond point"
        );

        // `mem_sql_run`: SQLite splits the batch, so `;` in a literal or comment stays put; the
        // last statement with a result set gives the rows, a batch without one gives `affected`.
        let batch = mem_sql_run(
            "CREATE TABLE semi(t TEXT); INSERT INTO semi VALUES ('a;b'); -- c;d\n\
             CREATE TEMP TABLE tt AS SELECT t || ';' AS t FROM semi; SELECT t FROM tt",
        )
        .unwrap();
        assert_eq!(batch, serde_json::json!({"rows": [{"t": "a;b;"}]}));
        let writes = mem_sql_run("INSERT INTO semi VALUES ('x'); DELETE FROM semi").unwrap();
        assert_eq!(writes, serde_json::json!({"affected": 3}));

        // A disk session re-attaches what was ATTACHed on an earlier connection, read-only kept.
        let ext = dir.join("ext;1.db");
        let c = rusqlite::Connection::open(&ext).unwrap();
        c.execute_batch("CREATE TABLE p(v INT); INSERT INTO p VALUES (7);")
            .unwrap();
        drop(c);
        let uri = format!(
            "file:{}?mode=ro",
            ext.display().to_string().replace('?', "%3f")
        );
        mem_sql_run(&format!("ATTACH '{}' AS ext", ext.display())).unwrap();
        mem_sql_run(&format!("ATTACH '{uri}' AS ro")).unwrap();
        assert_eq!(
            mem_sql_run("SELECT v FROM ext.p").unwrap(),
            serde_json::json!({"rows": [{"v": 7}]})
        );
        let ro_err = mem_sql_run("INSERT INTO ro.p VALUES (1)").unwrap_err();
        assert!(format!("{ro_err:#}").contains("readonly"), "{ro_err:#}");
        mem_sql_run("DETACH ext").unwrap();
        assert!(mem_sql_run("SELECT v FROM ext.p").is_err());
        fs::remove_file(&ext).unwrap();
        let miss = mem_sql_run("SELECT v FROM ro.p").unwrap_err();
        let miss = format!("{miss:#}");
        assert!(
            miss.contains("attached database `ro`") && miss.contains("ext;1.db"),
            "{miss}"
        );
        assert!(!ext.exists());
        assert!(!sess_dir.join("attached.json").exists());
        TEST_WORKER_MODE_OVERRIDE.with(|c| c.set(None));
        TEST_SESSION_DIR_OVERRIDE.with(|c| *c.borrow_mut() = None);

        // 4. Secrets & PII scrubber
        let leak_file = dir.join("cfg.txt");
        let fake_aws = format!("{}{}", "AKIA", "1234567890ABCDEF");
        let fake_gh = format!("{}{}", "ghp_", "AbCdEfGhIjKlMnOpQrStUvWxYz012345");
        fs::write(
            &leak_file,
            format!("aws={fake_aws}\ngh={fake_gh}\nemail=alice@example.com\n"),
        )
        .unwrap();
        let hits = scan_secrets(&leak_file).unwrap();
        assert_eq!(hits.len(), 2);
        assert!(!hits
            .iter()
            .any(|h| h["masked"].as_str().unwrap().contains(&fake_aws)));
        let red = redact_pii(&fs::read_to_string(&leak_file).unwrap());
        assert!(red.contains("[REDACTED_AWS_ACCESS_KEY]"));
        assert!(red.contains("[REDACTED_GITHUB_TOKEN]"));
        assert!(red.contains("[REDACTED_EMAIL]"));
        assert!(!red.contains("alice@example.com"));

        // 5. Network safety & port_open/http_bench
        TEST_SAFETY_OVERRIDE.with(|c| *c.borrow_mut() = Some((false, true, false)));
        assert!(port_open("127.0.0.1", 80, 10).is_err());
        assert!(http_bench("http://127.0.0.1:80/", 1, 1).is_err());
        TEST_SAFETY_OVERRIDE.with(|c| *c.borrow_mut() = None);

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(port_open("127.0.0.1", port, 500).unwrap());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_new_prelude_crates_and_helpers() {
        // 1. uuid_v7, md5_hex, crc32_u32, url_encode/decode
        let u7 = uuid_v7();
        assert_eq!(u7.len(), 36);
        assert_eq!(&u7[14..15], "7");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(crc32_u32(b"123456789"), 0xcbf4_3926);
        let enc = url_encode("hello world/a?b=1&~_.");
        assert_eq!(enc, "hello%20world%2Fa%3Fb%3D1%26~_.");
        assert_eq!(url_decode(&enc).unwrap(), "hello world/a?b=1&~_.");

        // 2. IndexMap / IndexSet insertion order
        let mut imap: IndexMap<&str, i32> = IndexMap::new();
        imap.insert("z", 1);
        imap.insert("a", 2);
        imap.insert("m", 3);
        let keys: Vec<&str> = imap.keys().copied().collect();
        assert_eq!(keys, vec!["z", "a", "m"]);
        let mut iset: IndexSet<&str> = IndexSet::new();
        iset.insert("second");
        iset.insert("first");
        assert_eq!(
            iset.iter().copied().collect::<Vec<_>>(),
            vec!["second", "first"]
        );

        // 3. fancy_regex lookahead & backreference
        let fre = fancy_regex_cached(r"(\w+)=\1(?=;)").unwrap();
        assert!(fre.is_match("foo=foo;").unwrap());
        assert!(!fre.is_match("foo=bar;").unwrap());

        // 4. json_path, json_patch_diff/apply, json_schema_validate
        let doc = json!({
            "items": [
                {"name": "alpha", "count": 2},
                {"name": "beta", "count": 5}
            ]
        });
        assert_eq!(
            json_path(&doc, "$.items[?@.count > 3].name").unwrap(),
            vec![json!("beta")]
        );
        let target = json!({
            "items": [
                {"name": "alpha", "count": 3},
                {"name": "beta", "count": 5}
            ]
        });
        let patch = json_patch_diff(&doc, &target);
        assert_eq!(json_patch_apply(&doc, &patch).unwrap(), target);

        let schema = json!({
            "type": "object",
            "properties": { "port": { "type": "integer", "minimum": 1 } },
            "required": ["port"]
        });
        assert!(json_schema_validate(&schema, &json!({"port": 8080}))
            .unwrap()
            .is_empty());
        assert!(!json_schema_validate(&schema, &json!({"port": 0}))
            .unwrap()
            .is_empty());

        // 5. brotli round-trip
        let sample = b"boiler brotli compression roundtrip payload repeated repeated repeated";
        let br = brotli_compress(sample).unwrap();
        assert_eq!(brotli_decompress(&br).unwrap(), sample);

        // 6. Unicode normalization & grapheme segmentation
        assert_eq!(strip_accents("Café naïve résumé"), "Cafe naive resume");
        assert_eq!(graphemes("a👨‍👩‍👧‍👦b"), vec!["a", "👨‍👩‍👧‍👦", "b"]);

        // 7. petgraph topological sort & cycle detection
        let mut g = petgraph::graph::DiGraph::<&str, ()>::new();
        let a = g.add_node("a");
        let b = g.add_node("b");
        g.add_edge(a, b, ());
        let order = petgraph::algo::toposort(&g, None).unwrap();
        assert_eq!(order, vec![a, b]);

        // 8. bstr & serde_urlencoded & pem
        use bstr::ByteSlice as _;
        assert_eq!(b"foo\xffbar\nbaz".lines().count(), 2);
        let qs = serde_urlencoded::to_string([("k", "v 1")]).unwrap();
        assert_eq!(qs, "k=v+1");
        let pem_txt = "-----BEGIN CERTIFICATE-----\n\
MIIDnDCCAoSgAwIBAgIJAKQzLo3paeO7MA0GCSqGSIb3DQEBCwUAMGQxFDASBgNV\n\
BAMMC2V4YW1wbGUuY29tMRQwEgYDVQQHDAtMb3MgQW5nZWxlczETMBEGA1UECAwK\n\
Q2FsaWZvcm5pYTEUMBIGA1UECgwLRXhhbXBsZSBJbmMxCzAJBgNVBAYTAlVTMB4X\n\
DTIyMDEwODE4NDA1N1oXDTIzMDEwODE4NDA1N1owZDEUMBIGA1UEAwwLZXhhbXBs\n\
ZS5jb20xFDASBgNVBAcMC0xvcyBBbmdlbGVzMRMwEQYDVQQIDApDYWxpZm9ybmlh\n\
MRQwEgYDVQQKDAtFeGFtcGxlIEluYzELMAkGA1UEBhMCVVMwggEiMA0GCSqGSIb3\n\
DQEBAQUAA4IBDwAwggEKAoIBAQC/Wff+cW3eR8c1ecqEbvqNMKs2EuDWpSQgSnLK\n\
jlDJ9FlRPfDXMzG+09ei2no2Jxnkce5qnYeCfRAk7URgWrm0jzuAjF4XO58+xAA9\n\
V/FxhIn1x6BCHEb71SekCrS6a52xalRdHs9uKlYzvYBZTrpK/ucfY+HTV8ZOmj/2\n\
uDdGqIXDc/NSeYfkwrSvf+TU6hZAXl4VKF3ZOII6oY4mNLr+hHp2HK+rsEAdP6A6\n\
B6nQl8uwx3FWzP42Ex2t8cEJwoI5cvCvIaNfNY54gwTAx4uVFznZH6v/0HqozU9p\n\
dGs9DrRYdGn5059PvcdhIA37J9r2lWIxHYsZG37vquL41vjrAgMBAAGjUTBPMAkG\n\
A1UdEwQCMAAwCwYDVR0PBAQDAgWgMB0GA1UdJQQWMBQGCCsGAQUFBwMBBggrBgEF\n\
BQcDAjAWBgNVHREEDzANggtleGFtcGxlLmNvbTANBgkqhkiG9w0BAQsFAAOCAQEA\n\
kqvA9M0WRVffA9Eb5h813vio3ceQ8JItVHWyvh9vNGOz3d3eywXIOAKMmzQRQUfY\n\
7WMbjCM9ppTKRmfoFbMnDQb1aa93isuCoo5QRSpX6DmN/p4v3uz79p8m8in+xhKQ\n\
1m6et1iwR9cbQxLsmsaVaVTn16xdsL+gq7V4IZXf8CVyxL0mH5FdRmj/nqiWTv6S\n\
I9tIFiEhCqq1P5XGi6TJAg59M8Dlnd/j5eJHTIlADjG0O1LLvAcuc3rq+dYj0mOU\n\
RX4MzusreyKRGdvr2IN2gYCDPOgOiqp3YKkOnXV8/pya1KSGrT51fEYTdUrjJ6dr\n\
430thqsUED++/t+K76IRMw==\n\
-----END CERTIFICATE-----\n";
        let parsed_pem = pem::parse(pem_txt).unwrap();
        assert_eq!(parsed_pem.tag(), "CERTIFICATE");
        let cert_info = x509_inspect_pem(pem_txt).unwrap();
        assert!(cert_info["subject"]
            .as_str()
            .unwrap()
            .contains("example.com"));
        assert_eq!(cert_info["expired"], true);
    }

    #[test]
    fn test_multilang_symbols_imports_and_read_symbol() {
        let dir = test_dir("multilang");
        let php = dir.join("InvoiceController.php");
        fs::write(
            &php,
            "<?php\nnamespace App\\Http\\Controllers;\nuse App\\Models\\Invoice;\nclass InvoiceController {\n    public function index() {\n        return Invoice::all();\n    }\n    private function helper() {}\n}\n",
        )
        .unwrap();
        let php_syms = code_symbols(&php).unwrap();
        assert!(php_syms
            .iter()
            .any(|s| s["kind"] == "class" && s["name"] == "InvoiceController"));
        assert!(php_syms.iter().any(|s| s["kind"] == "method"
            && s["name"] == "index"
            && s["parent"] == "InvoiceController"));
        assert_eq!(code_imports(&php).unwrap().len(), 1);
        let body = read_symbol(&php, "InvoiceController::index").unwrap();
        assert!(body.contains("Invoice::all()"), "{body}");

        let vue = dir.join("Card.vue");
        fs::write(
            &vue,
            "<template><div>{{ title }}</div></template>\n<script setup lang=\"ts\">\nimport {\n  ref,\n  computed,\n} from 'vue';\nexport function useCard() {\n  return ref(0);\n}\n</script>\n",
        )
        .unwrap();
        let vue_syms = code_symbols(&vue).unwrap();
        assert!(
            vue_syms
                .iter()
                .any(|s| s["name"] == "useCard" && s["line"] == 7),
            "{vue_syms:?}"
        );
        let vue_imps = code_imports_detailed(&vue).unwrap();
        assert_eq!(vue_imps.len(), 1, "{vue_imps:?}");
        assert_eq!(vue_imps[0].1, "vue");

        let java = dir.join("Service.java");
        fs::write(
            &java,
            "import java.util.List;\npublic class Service {\n    public String greet(String name) {\n        return \"hi \" + name;\n    }\n}\n",
        )
        .unwrap();
        let java_syms = code_symbols(&java).unwrap();
        assert!(java_syms
            .iter()
            .any(|s| s["kind"] == "class" && s["name"] == "Service"));
        assert!(java_syms
            .iter()
            .any(|s| s["kind"] == "method" && s["name"] == "greet" && s["parent"] == "Service"));

        let rb = dir.join("worker.rb");
        fs::write(
            &rb,
            "require 'json'\nclass Worker\n  def run(x)\n    x + 1\n  end\nend\n",
        )
        .unwrap();
        let rb_syms = code_symbols(&rb).unwrap();
        assert!(rb_syms
            .iter()
            .any(|s| s["kind"] == "class" && s["name"] == "Worker"));
        assert!(rb_syms
            .iter()
            .any(|s| s["kind"] == "method" && s["name"] == "run" && s["parent"] == "Worker"));
        assert_eq!(code_imports(&rb).unwrap(), vec!["require 'json'"]);

        let go = dir.join("main.go");
        fs::write(
            &go,
            "package main\nimport (\n  \"fmt\"\n  http \"net/http\"\n)\nfunc main() { fmt.Println(http.MethodGet) }\n",
        )
        .unwrap();
        let go_imps = code_imports_detailed(&go).unwrap();
        assert_eq!(go_imps.len(), 2);
        assert_eq!(go_imps[1].1, "net/http");

        // SQL loaders: symbols: and imports:
        let n_sym = mem_sql_load_file("t_syms", format!("symbols:{}", dir.display())).unwrap();
        assert!(n_sym >= 5);
        let q =
            mem_sql_query("SELECT COUNT(*) AS n FROM t_syms WHERE parent = 'InvoiceController'")
                .unwrap();
        assert_eq!(q[0]["n"], 2);
        let n_imp = mem_sql_load_file("t_imps", format!("imports:{}", dir.display())).unwrap();
        assert!(n_imp >= 4);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_yaml_toml_deps_schema_and_git_diff_loaders() {
        let dir = test_dir("dev_loaders");
        let yml = dir.join("items.yaml");
        fs::write(
            &yml,
            "items:\n  - id: 1\n    name: a\n  - id: 2\n    name: b\n",
        )
        .unwrap();
        let n_y = mem_sql_load_file("t_yaml", format!("{}@items", yml.display())).unwrap();
        assert_eq!(n_y, 2);

        let md_yml = dir.join("multi.yml");
        fs::write(&md_yml, "a: 1\n---\na: 2\n").unwrap();
        assert_eq!(mem_sql_load_file("t_myaml", &md_yml).unwrap(), 2);

        let tml = dir.join("cfg.toml");
        fs::write(&tml, "[[srv]]\nname = \"api\"\nport = 8080\n").unwrap();
        assert_eq!(
            mem_sql_load_file("t_toml", format!("{}@srv", tml.display())).unwrap(),
            1
        );

        // deps:
        fs::write(
            dir.join("package.json"),
            r#"{"dependencies":{"react":"^19.0.0"},"devDependencies":{"typescript":"^5.8.0"}}"#,
        )
        .unwrap();
        fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n[dependencies]\nserde = \"1.0\"\nanyhow = { version = \"1\" }\n",
        )
        .unwrap();
        fs::write(
            dir.join("composer.json"),
            r#"{"require":{"laravel/framework":"^12.0"}}"#,
        )
        .unwrap();
        fs::write(
            dir.join("go.mod"),
            "module example.com/app\nrequire (\n  github.com/gin-gonic/gin v1.10.0\n)\n",
        )
        .unwrap();
        fs::write(
            dir.join("pyproject.toml"),
            "[project]\ndependencies = [\"fastapi>=0.115\"]\n",
        )
        .unwrap();
        let n_deps = mem_sql_load_file("t_deps", format!("deps:{}", dir.display())).unwrap();
        assert!(n_deps >= 6, "deps={n_deps}");
        let ecos = mem_sql_query("SELECT DISTINCT ecosystem FROM t_deps ORDER BY 1").unwrap();
        assert_eq!(ecos.len(), 5, "{ecos:?}");

        // schema:
        fs::write(
            dir.join("init.sql"),
            "CREATE TABLE orders (\n  id INTEGER PRIMARY KEY,\n  user_id INTEGER NOT NULL REFERENCES users(id)\n);\nCREATE INDEX idx_orders_user ON orders (user_id);\n",
        )
        .unwrap();
        fs::write(
            dir.join("schema.prisma"),
            "model User {\n  id Int @id\n  email String? @unique\n  @@map(\"users\")\n}\n",
        )
        .unwrap();
        fs::write(
            dir.join("create_invoices.php"),
            "<?php\nSchema::create('invoices', function (Blueprint $table) {\n  $table->id();\n  $table->foreignId('team_id')->constrained('teams');\n  $table->softDeletes();\n});\n",
        )
        .unwrap();
        let n_sch = mem_sql_load_file("t_schema", format!("schema:{}", dir.display())).unwrap();
        assert!(n_sch >= 7, "schema={n_sch}");
        let fks = mem_sql_query("SELECT table_name, column_name, fk_table FROM t_schema WHERE fk_table != '' ORDER BY 1").unwrap();
        assert_eq!(fks.len(), 2, "{fks:?}");

        // repo_overview + mem_inspect_path repo card
        let ov = repo_overview(&dir).unwrap();
        let stack = ov["stack"].as_array().unwrap();
        assert!(stack.iter().any(|x| x == "laravel"));
        assert!(stack.iter().any(|x| x == "fastapi"));
        let ins = mem_inspect_path(&dir).unwrap();
        assert!(ins.get("repo").is_some(), "{ins}");

        // git:diff
        let _ = git_in(&dir, &["init"]);
        let _ = git_in(&dir, &["config", "user.email", "t@example.com"]);
        let _ = git_in(&dir, &["config", "user.name", "Tester"]);
        fs::write(dir.join("a.txt"), "hello\n").unwrap();
        let _ = git_in(&dir, &["add", "a.txt"]);
        let _ = git_in(&dir, &["commit", "-m", "init"]);
        fs::write(dir.join("a.txt"), "hello\nworld\n").unwrap();
        let (cols, rows) = git_source_rows(&dir, "diff").unwrap();
        assert_eq!(
            cols,
            vec!["path", "status", "old_line", "new_line", "kind", "line"]
        );
        assert_eq!(rows.len(), 1, "{rows:?}");

        // git:show, the committed text and not the one on disk
        fs::write(dir.join("b b.txt"), "one\n\nthree\n").unwrap();
        let _ = git_in(&dir, &["add", "b b.txt"]);
        for spec in ["show HEAD:a.txt", "show:HEAD:a.txt"] {
            let (cols, rows) = git_source_rows(&dir, spec).unwrap();
            assert_eq!(cols, vec!["rev", "path", "line_no", "line"]);
            assert_eq!(rows.len(), 1, "{spec}: {rows:?}");
            assert_eq!(rows[0][3], rusqlite::types::Value::Text("hello".into()));
        }
        // Several files, blank lines count, and an empty version is the staged one.
        let (_, rows) = git_source_rows(&dir, "show HEAD:a.txt ':b b.txt'").unwrap();
        assert_eq!(rows.len(), 4, "{rows:?}");
        assert_eq!(rows[3][1], rusqlite::types::Value::Text("b b.txt".into()));
        assert_eq!(rows[3][2], rusqlite::types::Value::Integer(3));
        for bad in ["show", "show HEAD", "show HEAD:none.txt", "show nope:a.txt"] {
            assert!(git_source_rows(&dir, bad).is_err(), "{bad}");
        }
        assert_eq!(
            derive_sql_table_name(Path::new("git:show:main:src/a.rs")),
            "git_show"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_session_databases_survive_a_call_at_the_same_time() {
        let dir = test_dir("attach_race");
        let list = dir.join("attached.json");
        let db = |name: &str| {
            let path = dir.join(name);
            rusqlite::Connection::open(&path)
                .and_then(|c| c.execute_batch("CREATE TABLE t(a)"))
                .unwrap();
            fs::canonicalize(path)
                .unwrap()
                .to_string_lossy()
                .into_owned()
        };
        let (one, two) = (db("one.db"), db("two.db"));
        let open = || rusqlite::Connection::open_in_memory().unwrap();
        // Two calls start with an empty list, and each attaches a database.
        let (a, b) = (open(), open());
        a.execute("ATTACH ?1 AS one", [&one]).unwrap();
        b.execute("ATTACH ?1 AS two", [&two]).unwrap();
        remember_session_dbs(&a, &[], &list);
        remember_session_dbs(&b, &[], &list);
        let both = read_session_dbs(&list);
        assert_eq!(both.len(), 2, "{both:?}");
        // A call that began before that and changed nothing leaves the list alone.
        remember_session_dbs(&open(), &[], &list);
        assert_eq!(read_session_dbs(&list), both);
        // A detach takes away only its own entry.
        let c = open();
        assert!(reattach_session_dbs(&c, &both).is_empty());
        c.execute("DETACH one", []).unwrap();
        remember_session_dbs(&c, &both, &list);
        assert_eq!(read_session_dbs(&list), both[1..]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_line_helpers_show_and_check_lines() {
        let dir = test_dir("line_helpers");
        let f = dir.join("a.rs");
        fs::write(&f, "one\ntwo\nthree\ntwo\n").unwrap();
        let shown = show_lines(&[(&f, 2, 3), (&f, 4, 99)]).unwrap();
        assert!(shown.contains("2  two\n3  three\n=="), "{shown}");
        assert!(shown.ends_with(":4-4\n4  two\n"), "{shown}");
        assert!(show_lines(&[(&f, 5, 9)]).is_err());
        assert!(show_lines(&[(&f, 3, 2)]).is_err());

        let text = "(a.rs:1), a.rs:2-3, a.rs#L3 a.rs:1 \"a.rs:9\" b.rs:1 a.rs:0 a.rs:3-2 \
                    http://x.de:80 at 12:30";
        let got = line_refs(text, &dir).unwrap();
        let got: Vec<_> = got
            .iter()
            .map(|(r, l)| (r.as_str(), l.as_deref()))
            .collect();
        let want = [
            ("a.rs:1", Some("one")),
            ("a.rs:2-3", Some("two\nthree")),
            ("a.rs#L3", Some("three")),
            ("a.rs:9", None),
            ("b.rs:1", None),
            ("a.rs:0", None),
            ("a.rs:3-2", None),
        ];
        assert_eq!(got, want);

        assert!(check_quotes(&[(&f, 1, "one"), (&f, 0, "three"), (&f, 2, "two\nth")]).is_empty());
        let gone = dir.join("gone.rs");
        let wrong = check_quotes(&[
            (&f, 2, "one"),
            (&f, 2, "two"),
            (&f, 1, "x"),
            (&gone, 1, "x"),
        ]);
        assert_eq!(wrong.len(), 4, "{wrong:?}");
        assert!(wrong[0].contains("on line 1, not 2"), "{wrong:?}");
        assert!(wrong[1].contains("2 times, on lines 2, 4"), "{wrong:?}");
        assert!(wrong[2].contains("not found"), "{wrong:?}");
        assert!(wrong[3].contains("cannot be read"), "{wrong:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_around_shows_text_next_to_a_match() {
        let dir = test_dir("around");
        let f = dir.join("app.min.js");
        fs::write(&f, "ééaaKEY1bbKEY2ccccccccccKEY3z").unwrap();
        let got = around(&f, r"KEY\d", 3, 2, 0).unwrap();
        // Characters, not bytes; the offset is in bytes.
        let want = [(6, "éaaKEY1bb"), (12, "1bbKEY2cc"), (26, "cccKEY3z")];
        let want: Vec<_> = want.iter().map(|(at, s)| (*at, s.to_string())).collect();
        assert_eq!(got, want);
        assert_eq!(around(&f, r"KEY\d", 3, 2, 2).unwrap(), want[..2]);
        // KEY2 is in the text that KEY1 shows.
        let got = around(&f, r"KEY\d", 0, 8, 0).unwrap();
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(got[1], (26, "KEY3z".to_string()));
        assert!(around(&f, "none", 3, 3, 0).unwrap().is_empty());
        assert!(around(&f, "(", 3, 3, 0).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_logs_multiline_logfmt_monolog_and_fingerprint() {
        let dir = test_dir("logs_v3");
        let log = dir.join("app.log");
        fs::write(
            &log,
            concat!(
                "[2026-12-19 07:00:01] production.ERROR: SQL timeout for user 123\n",
                "#0 /app/src/Db.php(42): query()\n",
                "#1 /app/src/Index.php(10): run()\n",
                "[2026-12-19 07:00:02] production.ERROR: SQL timeout for user 999\n",
                "level=warn ts=2026-12-19T07:00:03Z service=api msg=\"retrying request 55\" latency_ms=12.5\n",
            ),
        )
        .unwrap();
        let n = mem_sql_load_file("t_logs", format!("logs:{}", log.display())).unwrap();
        assert_eq!(n, 3);
        let rows = mem_sql_query(
            "SELECT format, service, level, stack, fingerprint FROM t_logs ORDER BY line_no",
        )
        .unwrap();
        assert_eq!(rows[0]["format"], "monolog");
        assert_eq!(rows[0]["service"], "production");
        assert!(rows[0]["stack"]
            .as_str()
            .unwrap()
            .contains("#0 /app/src/Db.php"));
        assert_eq!(rows[0]["fingerprint"], rows[1]["fingerprint"]);
        assert_eq!(rows[2]["format"], "logfmt");
        assert_eq!(rows[2]["level"], "WARN");
        assert_eq!(rows[2]["service"], "api");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_strip_think_tags_and_local_llm_opts() {
        assert_eq!(
            strip_think_tags("<think>line1\nline2</think>\n  hello  "),
            "hello"
        );
        assert_eq!(strip_think_tags("plain<think>unclosed"), "plain");

        // Loopback mock server verifying payload, Authorization header, no_think, and messages.
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 8192];
            let n = stream.read(&mut buf).unwrap();
            let raw = String::from_utf8_lossy(&buf[..n]).into_owned();
            let body_str = raw.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
            let resp_body = serde_json::json!({
                "choices": [{ "message": { "content": "<think>reasoning</think>\nOK_RESULT" } }]
            })
            .to_string();
            let http = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp_body.len(),
                resp_body
            );
            stream.write_all(http.as_bytes()).unwrap();
            (raw, body_str)
        });

        let url = format!("http://{addr}/v1/chat/completions");
        let opts = json!({
            "temperature": 0.0,
            "max_tokens": 64,
            "no_think": true,
            "timeout_secs": 10,
            "api_key": "tok-test-123",
            "messages": [
                { "role": "user", "content": "multi-turn" }
            ]
        });
        let ans = local_llm_opts(&url, "qwen3.5:9b", "sys", "ignored", &opts).unwrap();
        let (raw_req, body_str) = srv.join().unwrap();
        assert_eq!(ans, "OK_RESULT");
        assert!(
            raw_req
                .to_ascii_lowercase()
                .contains("authorization: bearer tok-test-123"),
            "{raw_req}"
        );
        let parsed: Value = serde_json::from_str(&body_str).unwrap();
        assert_eq!(parsed["temperature"], 0.0);
        assert_eq!(parsed["max_tokens"], 64);
        assert_eq!(parsed["think"], false);
        assert_eq!(parsed["chat_template_kwargs"]["enable_thinking"], false);
        assert_eq!(parsed["messages"][0]["content"], "multi-turn");
    }

    #[test]
    fn test_sql_alias_rewrite_and_multi_sheet_derivation() {
        let dir = std::env::temp_dir().join(format!("boiler_sql_alias_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let csv_path = dir.join("ad-spend-v031.csv");
        write(&csv_path, "campaign,usd\na,10\nb,25\n").unwrap();
        let n = mem_sql_load_file("ad_spend_v031", &csv_path).unwrap();
        assert_eq!(n, 2);

        // Unquoted filename, quoted filename, and hyphenated stem all resolve; literals/comments untouched.
        let rows = mem_sql_query(
            "SELECT campaign, 'ad-spend-v031.csv' AS lit FROM ad-spend-v031.csv -- ad-spend-v031.csv\nORDER BY usd DESC",
        )
        .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["campaign"], "b");
        assert_eq!(rows[0]["lit"], "ad-spend-v031.csv");

        let rows2 = mem_sql_query("SELECT SUM(usd) AS tot FROM \"ad-spend-v031.csv\"").unwrap();
        assert_eq!(rows2[0]["tot"], 35);

        let rows3 = mem_sql_query("SELECT COUNT(*) AS n FROM ad-spend-v031").unwrap();
        assert_eq!(rows3[0]["n"], 2);

        // Multi-sheet collision derivation without explicit `table=` aliases.
        let specs = vec![
            json!({ "path": "budget_2026.xlsx", "sheet": "Budget" }),
            json!({ "path": "budget_2026.xlsx", "sheet": "Actuals" }),
            json!({ "path": "single_v031.xlsx", "sheet": "Disputes" }),
        ];
        assert_eq!(
            derive_sql_table_names(&specs),
            vec!["budget", "actuals", "single_v031"]
        );
        // Sheet alias resolves back to the loaded single-sheet table.
        register_sql_source_aliases("single_v031", "single_v031.xlsx@Disputes", Some("Disputes"));
        with_mem_conn(|conn| {
            let rw = rewrite_mem_sql_aliases(
                conn,
                "SELECT * FROM Disputes d JOIN single_v031.xlsx@Disputes s ON d.id = s.id",
            );
            assert!(
                rw.contains("FROM single_v031 d JOIN single_v031 s"),
                "unexpected rewrite: {rw}"
            );
            Ok(())
        })
        .unwrap();

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_zero_prefix_loaders_inspect_and_cargo_workspace_deps() {
        let dir = std::env::temp_dir().join(format!("boiler_v031_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("pages")).unwrap();
        fs::create_dir_all(dir.join("crates/core")).unwrap();

        // Zero-prefix .md and .html glob
        write(
            dir.join("pages/index.html"),
            "<html><head><title>Home</title></head><body>Hi</body></html>",
        )
        .unwrap();
        write(dir.join("pages/about.md"), "# About\nHello world\n").unwrap();
        let html_glob = format!("{}/*.html", dir.join("pages").display());
        assert_eq!(mem_sql_load_file("pages_html_v031", &html_glob).unwrap(), 1);
        let md_path = dir.join("pages/about.md");
        assert_eq!(mem_sql_load_file("pages_md_v031", &md_path).unwrap(), 1);
        let html_rows =
            mem_sql_query("SELECT html_select(content, 'title') AS t FROM pages_html_v031")
                .unwrap();
        assert_eq!(html_rows[0]["t"], "Home");

        // Zero-prefix .sqlite read-only attach
        let db_path = dir.join("catalog.sqlite");
        {
            let conn = sqlite_open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE items (sku TEXT, price REAL); INSERT INTO items VALUES ('A1', 9.5);",
            )
            .unwrap();
        }
        assert_eq!(mem_sql_load_file("cat_v031", &db_path).unwrap(), 1);
        let cat_rows = mem_sql_query("SELECT sku, price FROM cat_v031.items").unwrap();
        assert_eq!(cat_rows[0]["sku"], "A1");

        // Enriched mem_inspect_path on .log, .txt, .sqlite, .xml
        write(
            dir.join("app.log"),
            "\nfirst line\nsecond line\nthird line\nfourth line\n",
        )
        .unwrap();
        write(dir.join("notes.txt"), "alpha\nbeta\n").unwrap();
        write(dir.join("feed.xml"), "<catalog><item id=\"1\"/></catalog>").unwrap();
        let ins = mem_inspect_path(&dir).unwrap();
        let dfs = ins["data_files"].as_array().unwrap();
        let find = |ext: &str| dfs.iter().find(|d| d["ext"] == ext).unwrap();
        assert_eq!(find("log")["sample_lines"].as_array().unwrap().len(), 3);
        assert_eq!(find("log")["sample_lines"][0], "first line");
        assert_eq!(find("txt")["lines"], 2);
        assert_eq!(find("sqlite")["tables"][0]["table"], "items");
        assert_eq!(find("xml")["root_tag"], "catalog");

        // deps:Cargo.toml workspace member expansion
        write(
            dir.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/*\"]\n",
        )
        .unwrap();
        write(
            dir.join("crates/core/Cargo.toml"),
            "[package]\nname = \"core\"\nversion = \"0.1.0\"\n[dependencies]\nserde = \"1.0\"\n",
        )
        .unwrap();
        let deps_spec = format!("deps:{}", dir.join("Cargo.toml").display());
        assert_eq!(mem_sql_load_file("ws_deps_v031", &deps_spec).unwrap(), 1);
        let dep_rows = mem_sql_query("SELECT name, version FROM ws_deps_v031").unwrap();
        assert_eq!(dep_rows[0]["name"], "serde");

        assert_eq!(
            sqlite_ro_uri(Path::new(r"\\?\C:\Users\me\a#b?c%.sqlite")),
            "file:///C:/Users/me/a%23b%3fc%25.sqlite?mode=ro"
        );
        assert_eq!(
            sqlite_ro_uri(Path::new(r"\\?\UNC\srv\share\data.db")),
            "file:////srv/share/data.db?mode=ro"
        );
        assert_eq!(
            sqlite_ro_uri(Path::new("/tmp/a?b.sqlite")),
            "file:/tmp/a%3fb.sqlite?mode=ro"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_first_calls_of_a_session_can_run_at_the_same_time() {
        let dir = std::env::temp_dir().join(format!("boiler_first_{}", std::process::id()));
        for round in 0..100 {
            let session = dir.join(round.to_string());
            fs::create_dir_all(&session).unwrap();
            let gate = std::sync::Barrier::new(4);
            std::thread::scope(|s| {
                for i in 0..4 {
                    let (session, gate) = (&session, &gate);
                    s.spawn(move || {
                        TEST_SESSION_DIR_OVERRIDE.with(|c| *c.borrow_mut() = Some(session.clone()));
                        gate.wait();
                        mem_sql_exec(&format!("CREATE TABLE t{i} (a)")).unwrap();
                    });
                }
            });
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_deps_loader_reads_lock_files() {
        let dir = std::env::temp_dir().join(format!("boiler_locks_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("old")).unwrap();
        let rows = |table: &str, file: &str| -> Vec<(String, String, String, String, i64)> {
            let spec = format!("deps:{}", dir.join(file).display());
            mem_sql_load_file(table, spec).unwrap();
            let sql = format!(
                "SELECT ecosystem, name, version, section, dev FROM {table} ORDER BY name, version"
            );
            mem_sql_query(&sql)
                .unwrap()
                .iter()
                .map(|r| {
                    let s = |k: &str| r.str_at(k).to_string();
                    (
                        s("ecosystem"),
                        s("name"),
                        s("version"),
                        s("section"),
                        r.i64_at("dev"),
                    )
                })
                .collect()
        };
        let row = |eco: &str, name: &str, ver: &str, sec: &str, dev: i64| {
            (
                eco.to_string(),
                name.to_string(),
                ver.to_string(),
                sec.to_string(),
                dev,
            )
        };

        let composer = |monolog: &str| {
            json!({
                "packages": [{"name": "monolog/monolog", "version": monolog}],
                "packages-dev": [{"name": "pestphp/pest", "version": "v3.0.1"}]
            })
            .to_string()
        };
        write(dir.join("composer.lock"), composer("3.9.0")).unwrap();
        write(dir.join("old/composer.lock"), composer("3.8.1")).unwrap();
        assert_eq!(
            rows("lock_composer", "composer.lock"),
            vec![
                row("composer", "monolog/monolog", "3.9.0", "packages", 0),
                row("composer", "pestphp/pest", "v3.0.1", "packages-dev", 1),
            ]
        );

        // Lock format 2 and 3 (`packages`), with one package inside another.
        write(
            dir.join("package-lock.json"),
            json!({"lockfileVersion": 3, "packages": {
                "": {"name": "app", "version": "1.0.0"},
                "node_modules/@vue/shared": {"version": "3.5.1"},
                "node_modules/vite": {"version": "6.0.0", "dev": true},
                "node_modules/vite/node_modules/esbuild": {"version": "0.24.0", "dev": true}
            }})
            .to_string(),
        )
        .unwrap();
        assert_eq!(
            rows("lock_npm", "package-lock.json"),
            vec![
                row("npm", "@vue/shared", "3.5.1", "packages", 0),
                row("npm", "esbuild", "0.24.0", "packages", 1),
                row("npm", "vite", "6.0.0", "packages", 1),
            ]
        );
        // Lock format 1 (`dependencies`, nested).
        fs::create_dir_all(dir.join("v1")).unwrap();
        write(
            dir.join("v1/package-lock.json"),
            json!({"lockfileVersion": 1, "dependencies": {
                "lodash": {"version": "4.17.21"},
                "jest": {"version": "29.0.0", "dev": true,
                    "dependencies": {"chalk": {"version": "4.1.2", "dev": true}}}
            }})
            .to_string(),
        )
        .unwrap();
        assert_eq!(
            rows("lock_npm1", "v1/package-lock.json"),
            vec![
                row("npm", "chalk", "4.1.2", "dependencies", 1),
                row("npm", "jest", "29.0.0", "dependencies", 1),
                row("npm", "lodash", "4.17.21", "dependencies", 0),
            ]
        );

        // Yarn 1: one block for several ranges, a scoped name in quotes, two versions of one name.
        write(
            dir.join("yarn.lock"),
            "# yarn lockfile v1\n\n\n\"@babel/core@^7.0.0\", \"@babel/core@^7.20.0\":\n  version \"7.26.0\"\n  resolved \"https://r/x.tgz#abc\"\n  dependencies:\n    semver \"^6.3.1\"\n\nsemver@^6.3.1:\n  version \"6.3.1\"\n\nsemver@^7.5.4:\n  version \"7.6.3\"\n\n\"string-width-cjs@npm:string-width@^4.2.0\":\n  version \"4.2.3\"\n",
        )
        .unwrap();
        assert_eq!(
            rows("lock_yarn", "yarn.lock"),
            vec![
                row("npm", "@babel/core", "7.26.0", "yarn.lock", 0),
                row("npm", "semver", "6.3.1", "yarn.lock", 0),
                row("npm", "semver", "7.6.3", "yarn.lock", 0),
                // An alias: the name is the part in front of the first `@`.
                row("npm", "string-width-cjs", "4.2.3", "yarn.lock", 0),
            ]
        );
        // Yarn 2 and later: YAML, with a `__metadata` block that is not a package.
        fs::create_dir_all(dir.join("berry")).unwrap();
        write(
            dir.join("berry/yarn.lock"),
            "__metadata:\n  version: 8\n  cacheKey: 10\n\n\"@types/node@npm:^22.0.0\":\n  version: 22.9.0\n  resolution: \"@types/node@npm:22.9.0\"\n\n\"left-pad@npm:1.3.0, left-pad@npm:^1.3.0\":\n  version: 1.3.0\n",
        )
        .unwrap();
        assert_eq!(
            rows("lock_berry", "berry/yarn.lock"),
            vec![
                row("npm", "@types/node", "22.9.0", "yarn.lock", 0),
                row("npm", "left-pad", "1.3.0", "yarn.lock", 0),
            ]
        );

        write(
            dir.join("pnpm-lock.yaml"),
            "lockfileVersion: '9.0'\npackages:\n  '@vue/shared@3.5.1':\n    resolution: {integrity: sha512-x}\n  /lodash@4.17.21:\n    dev: true\n  react-dom@18.3.1(react@18.3.1):\n    resolution: {integrity: sha512-y}\n  /is-odd/3.0.1:\n    dev: false\n",
        )
        .unwrap();
        assert_eq!(
            rows("lock_pnpm", "pnpm-lock.yaml"),
            vec![
                row("npm", "@vue/shared", "3.5.1", "packages", 0),
                row("npm", "is-odd", "3.0.1", "packages", 0),
                row("npm", "lodash", "4.17.21", "packages", 1),
                row("npm", "react-dom", "18.3.1", "packages", 0),
            ]
        );

        let toml_lock = "version = 3\n\n[[package]]\nname = \"serde\"\nversion = \"1.0.215\"\n\n[[package]]\nname = \"anyhow\"\nversion = \"1.0.93\"\n";
        for (file, eco) in [
            ("Cargo.lock", "cargo"),
            ("poetry.lock", "python"),
            ("uv.lock", "python"),
        ] {
            write(dir.join(file), toml_lock).unwrap();
            let table = format!("lock_{}", file.replace('.', "_").to_lowercase());
            assert_eq!(
                rows(&table, file),
                vec![
                    row(eco, "anyhow", "1.0.93", "package", 0),
                    row(eco, "serde", "1.0.215", "package", 0),
                ]
            );
        }

        // The difference of two lock files is one join.
        rows("lock_composer_old", "old/composer.lock");
        let moved = mem_sql_query(
            "SELECT b.name, a.version AS was, b.version AS now FROM lock_composer b \
             JOIN lock_composer_old a USING (name) WHERE a.version <> b.version",
        )
        .unwrap();
        assert_eq!(
            moved,
            vec![json!({"name": "monolog/monolog", "was": "3.8.1", "now": "3.9.0"})]
        );

        // A folder gives the manifests only, as before: lock files have thousands of rows.
        write(
            dir.join("package.json"),
            r#"{"dependencies": {"vite": "^6.0.0"}}"#,
        )
        .unwrap();
        mem_sql_load_file("lock_dir_scan", format!("deps:{}", dir.display())).unwrap();
        let scanned = mem_sql_query("SELECT name, version, section FROM lock_dir_scan").unwrap();
        assert_eq!(
            scanned,
            vec![json!({"name": "vite", "version": "^6.0.0", "section": "dependencies"})]
        );
        // A glob that names lock files reads them.
        let glob = format!("deps:{}/**/composer.lock", dir.display());
        assert_eq!(mem_sql_load_file("lock_glob", glob).unwrap(), 4);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_json_diff_lists_changed_paths() {
        let a = json!({
            "name": "app", "port": 80, "gone": [1, 2],
            "db": {"host": "a", "pool": {"max": 5}},
            "tags": ["x", "y", "z"], "same": {"deep": [1, {"k": null}]}
        });
        let b = json!({
            "name": "app", "port": "80", "new": {"k": true},
            "db": {"host": "b", "pool": {"max": 5}},
            "tags": ["x", "Y"], "same": {"deep": [1, {"k": null}]}
        });
        assert_eq!(
            json_diff(&a, &b),
            vec![
                "~ db.host: \"a\" -> \"b\"",
                "- gone: [1,2]",
                "+ new: {\"k\":true}",
                "~ port: 80 -> \"80\"",
                "~ tags[1]: \"y\" -> \"Y\"",
                "- tags[2]: \"z\"",
            ]
        );
        assert!(json_diff(&a, &a).is_empty());
        // A missing key is not the same as a key with `null`.
        assert_eq!(
            json_diff(&json!({"k": null}), &json!({})),
            vec!["- k: null"]
        );
        assert_eq!(
            json_diff(&json!([1]), &json!({"a": 1})),
            vec!["~ (root): [1] -> {\"a\":1}"]
        );
        // A key that is not a plain word is quoted, so the path stays readable.
        assert_eq!(
            json_diff(&json!({"a.b": {"c d": 1}}), &json!({"a.b": {"c d": 2}})),
            vec!["~ [\"a.b\"][\"c d\"]: 1 -> 2"]
        );
        // A long value is cut, on a character boundary.
        let long = json_diff(&json!({"t": "é".repeat(200)}), &json!({"t": 1}));
        assert_eq!(long.len(), 1);
        assert!(long[0].chars().count() < 120, "{}", long[0]);
        assert!(long[0].ends_with("... -> 1"), "{}", long[0]);
    }

    #[test]
    fn test_img_diff_and_img_tile() {
        let dir = std::env::temp_dir().join(format!("boiler_imgdiff_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let save = |name: &str, w: u32, h: u32, paint: &dyn Fn(u32, u32) -> [u8; 4]| {
            let img = image::RgbaImage::from_fn(w, h, |x, y| image::Rgba(paint(x, y)));
            img.save(dir.join(name)).unwrap();
            dir.join(name)
        };
        let red = [200, 0, 0, 255];
        let base = save("a.png", 10, 8, &|_, _| red);
        // 3 pixels far off, 2 pixels 5 steps off in one channel.
        let other = save("b.png", 10, 8, &|x, y| match (x, y) {
            (0..=2, 0) => [0, 0, 250, 255],
            (0..=1, 1) => [205, 0, 0, 255],
            _ => red,
        });
        assert_eq!(img_diff(&base, &base, 0).unwrap(), 0);
        assert_eq!(img_diff(&base, &other, 0).unwrap(), 5);
        assert_eq!(img_diff(&base, &other, 4).unwrap(), 5);
        assert_eq!(img_diff(&base, &other, 5).unwrap(), 3);
        // A change of the alpha value alone counts.
        let clear = save("clear.png", 10, 8, &|x, _| {
            [200, 0, 0, if x == 0 { 0 } else { 255 }]
        });
        assert_eq!(img_diff(&base, &clear, 0).unwrap(), 8);
        // Another size: every pixel that only one image has counts as changed.
        let wide = save("wide.png", 12, 9, &|_, _| red);
        assert_eq!(img_diff(&base, &wide, 0).unwrap(), 12 * 9 - 10 * 8);
        assert_eq!(img_diff(&wide, &base, 0).unwrap(), 12 * 9 - 10 * 8);
        let err = img_diff(&base, dir.join("none.png"), 0).unwrap_err();
        assert!(format!("{err:#}").contains("none.png"), "{err:#}");

        // 3 images in 2 columns: cells of 12x9 (the largest), 2 rows.
        let blue = save("c.png", 4, 4, &|_, _| [0, 0, 255, 255]);
        let sheet = dir.join("out/sheet.png");
        let size = img_tile(&[&base, &wide, &blue], 2, &sheet).unwrap();
        assert_eq!(size, (24, 18));
        let got = image::open(&sheet).unwrap().to_rgba8();
        assert_eq!(got.dimensions(), (24, 18));
        assert_eq!(got.get_pixel(0, 0).0, red);
        assert_eq!(got.get_pixel(9, 7).0, red);
        // Right of and under a smaller image the cell is white.
        assert_eq!(got.get_pixel(10, 0).0, [255, 255, 255, 255]);
        assert_eq!(got.get_pixel(0, 8).0, [255, 255, 255, 255]);
        assert_eq!(got.get_pixel(12, 0).0, red);
        assert_eq!(got.get_pixel(23, 8).0, red);
        assert_eq!(got.get_pixel(0, 9).0, [0, 0, 255, 255]);
        assert_eq!(got.get_pixel(3, 12).0, [0, 0, 255, 255]);
        assert_eq!(got.get_pixel(4, 9).0, [255, 255, 255, 255]);
        // The cell without an image is white.
        assert_eq!(got.get_pixel(12, 9).0, [255, 255, 255, 255]);
        // More columns than images: one row, no empty cells.
        assert_eq!(img_tile(&[&base, &blue], 5, &sheet).unwrap(), (20, 8));
        assert!(img_tile(&[&base], 0, &sheet).is_err());
        assert!(img_tile(&[] as &[&Path], 2, &sheet).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_diff_dirs_lists_added_removed_changed() {
        let dir = std::env::temp_dir().join(format!("boiler_diffdirs_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (a, b) = (dir.join("a"), dir.join("b"));
        for (root, files) in [
            (
                &a,
                vec![
                    ("same.txt", "one"),
                    ("sub/changed.js", "let a = 1;"),
                    ("sub/same_size.js", "abc"),
                    ("gone.css", "x"),
                    // An ignored build folder and a hidden file are what this helper is for.
                    (".ignore", "dist/\n"),
                    ("dist/app.js", "old"),
                    (".cfg/mode", "1"),
                ],
            ),
            (
                &b,
                vec![
                    ("same.txt", "one"),
                    ("sub/changed.js", "let a = 22;"),
                    ("sub/same_size.js", "abd"),
                    ("new/deep/file.md", "y"),
                    (".ignore", "dist/\n"),
                    ("dist/app.js", "new"),
                    (".cfg/mode", "2"),
                ],
            ),
        ] {
            for (rel, text) in files {
                write(root.join(rel), text).unwrap();
            }
        }
        let (added, removed, changed) = diff_dirs(&a, &b).unwrap();
        assert_eq!(added, vec!["new/deep/file.md"]);
        assert_eq!(removed, vec!["gone.css"]);
        assert_eq!(
            changed,
            vec![
                ".cfg/mode",
                "dist/app.js",
                "sub/changed.js",
                "sub/same_size.js"
            ]
        );
        let (added, removed, changed) = diff_dirs(&a, &a).unwrap();
        assert!(added.is_empty() && removed.is_empty() && changed.is_empty());
        let err = diff_dirs(&a, dir.join("none")).unwrap_err();
        assert!(format!("{err:#}").contains("none"), "{err:#}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_env_loader_masks_secret_values() {
        let dir = std::env::temp_dir().join(format!("boiler_envmask_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join(".env");
        write(
            &file,
            "DB_HOST=127.0.0.1\nDB_PASSWORD=s3cretvalue\nSTRIPE_SECRET=sk_test_0123456789abcdefghij\n\
             APP_KEY=\nDATABASE_URL=postgres://app:hunter2pw@db.local:5432/shop\nCACHE_DRIVER=redis\n\
             MONKEY_MODE=on\nSERVICE_KEY=k1\n",
        )
        .unwrap();
        let rows_of = |table: &str| -> HashMap<String, (String, i64)> {
            mem_sql_query(&format!("SELECT key, value, masked FROM {table}"))
                .unwrap()
                .iter()
                .map(|r| {
                    let value = r.str_at("value").to_string();
                    (r.str_at("key").to_string(), (value, r.i64_at("masked")))
                })
                .collect()
        };
        let pair = |v: &str, m: i64| (v.to_string(), m);

        mem_sql_load_file("envmask_t", format!("env:{}", file.display())).unwrap();
        let got = rows_of("envmask_t");
        assert_eq!(got["DB_HOST"], pair("127.0.0.1", 0));
        assert_eq!(got["CACHE_DRIVER"], pair("redis", 0));
        // `KEY` counts only as a whole word of the name.
        assert_eq!(got["MONKEY_MODE"], pair("on", 0));
        // An empty value stays empty: "not set" is the useful fact.
        assert_eq!(got["APP_KEY"], pair("", 0));
        assert_eq!(got["DB_PASSWORD"], pair("*** (11 chars)", 1));
        assert_eq!(got["SERVICE_KEY"], pair("*** (2 chars)", 1));
        // A long secret keeps 4 characters, enough to tell a test key from a live key.
        assert_eq!(got["STRIPE_SECRET"], pair("sk_t*** (28 chars)", 1));
        assert_eq!(
            got["DATABASE_URL"],
            pair("postgres://app:***@db.local:5432/shop", 1)
        );
        let all: String = got.values().map(|(v, _)| v.as_str()).collect();
        for secret in ["s3cretvalue", "hunter2pw", "0123456789"] {
            assert!(!all.contains(secret), "{secret} is in {all}");
        }

        mem_sql_load_file("envmask_raw", format!("env:raw:{}", file.display())).unwrap();
        let raw = rows_of("envmask_raw");
        // The table has the same name with and without `raw:`.
        assert_eq!(
            derive_sql_table_name(Path::new("env:raw:conf/app.env")),
            derive_sql_table_name(Path::new("env:conf/app.env"))
        );
        assert_eq!(raw["DB_PASSWORD"], pair("s3cretvalue", 0));
        assert_eq!(
            raw["DATABASE_URL"],
            pair("postgres://app:hunter2pw@db.local:5432/shop", 0)
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
