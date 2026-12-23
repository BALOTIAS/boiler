use crate::packs::{merge_pack_names, resolve_packs_for_run, ResolvedPack};
use crate::setup::{resolve_toolchain, ToolchainInfo, PRELUDE_LIB_NAME};
use crate::tools::ToolScope;
use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::cell::RefCell;
use std::env;
use std::fs;
use std::io::{Read, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

pub const DEFAULT_TIMEOUT_SECS: u64 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Auto,
    Llvm,
    Cranelift,
}

impl Backend {
    pub fn from_env_or_str(s: Option<&str>) -> Result<Self> {
        let raw = s
            .map(str::to_string)
            .or_else(|| env::var("BOILER_BACKEND").ok())
            .unwrap_or_else(|| "auto".to_string());
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" | "" => Ok(Self::Auto),
            "llvm" => Ok(Self::Llvm),
            "cranelift" => Ok(Self::Cranelift),
            other => bail!("unknown backend `{other}`; expected `auto`, `llvm`, or `cranelift`"),
        }
    }

    pub fn cranelift_available(tc: &ToolchainInfo) -> bool {
        let Some(triple_dir) = tc.sysroot_lib_dir.parent() else {
            return false;
        };
        let backends = triple_dir.join("codegen-backends");
        fs::read_dir(backends)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .contains("rustc_codegen_cranelift")
            })
    }

    pub fn resolve(self, release: bool, tc: &ToolchainInfo) -> Self {
        match self {
            Self::Auto => {
                if !release && Self::cranelift_available(tc) {
                    Self::Cranelift
                } else {
                    Self::Llvm
                }
            }
            other => other,
        }
    }
}

pub struct RunOptions {
    pub code: String,
    pub display_name: String,
    pub release: bool,
    pub no_cache: bool,
    pub auto_heal: bool,
    pub timeout_secs: u64,
    pub max_output: usize,
    pub save_as: Option<String>,
    pub save_scope: Option<ToolScope>,
    pub save_desc: Option<String>,
    pub save_tags: Vec<String>,
    pub save_usage: Option<String>,
    pub stdin_data: Option<Vec<u8>>,
    pub capture_output: bool,
    pub args: Vec<String>,
    pub packs: Vec<String>,
    pub extra_env: Vec<(String, String)>,
    pub backend: Backend,
    pub read_only: bool,
    pub no_net: bool,
    pub dry_run: bool,
}

#[derive(Debug)]
pub struct CheckOptions {
    pub code: String,
    pub display_name: String,
    pub release: bool,
    pub auto_heal: bool,
    pub packs: Vec<String>,
    pub backend: Backend,
}

#[derive(Debug)]
pub struct CheckResult {
    pub healed: bool,
    pub compile_ms: f64,
    pub heal_ms: f64,
}

#[derive(Debug)]
pub struct BuildOptions {
    pub code: String,
    pub display_name: String,
    pub out_path: PathBuf,
    pub release: bool,
    pub auto_heal: bool,
    pub packs: Vec<String>,
    pub backend: Backend,
}

#[derive(Debug)]
pub struct BuildResult {
    pub out_path: PathBuf,
    pub healed: bool,
    pub compile_ms: f64,
    pub heal_ms: f64,
}

#[derive(Debug)]
pub struct RunResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub cache_hit: bool,
    pub healed: bool,
    #[allow(dead_code)]
    pub timed_out: bool,
    pub compile_ms: f64,
    pub heal_ms: f64,
    pub exec_ms: f64,
    pub total_ms: f64,
    /// Bytes the run read from files (prelude telemetry), 0 when not tracked.
    pub input_bytes: usize,
}

pub fn fnv1a_64(data: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

pub fn set_executable_permissions(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

/// A value a repository author cannot know: when and where this machine wrote its prelude
/// library. Mixed into the names of executables cached in the workspace (`.boiler_cache/`), so a
/// committed `.boiler_cache/` cannot plant one under a name Boiler would reuse. Kept out of
/// `prelude_fingerprint`, which pack wheels compare across machines. Empty if unavailable.
pub fn local_cache_salt(prelude_dir: &Path) -> String {
    let Ok(m) = fs::metadata(prelude_dir.join(PRELUDE_LIB_NAME)) else {
        return String::new();
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        format!("{}.{}:{}", m.ctime(), m.ctime_nsec(), m.ino())
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.creation_time().to_string()
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = m;
        String::new()
    }
}

pub fn prelude_fingerprint(prelude_dir: &Path) -> String {
    let lib_path = prelude_dir.join(PRELUDE_LIB_NAME);
    if let Ok(meta) = fs::metadata(&lib_path) {
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        return format!("{}:{mtime}", meta.len());
    }
    "0:0".to_string()
}

/// Strip leading `#!...` shebang line while preserving exact line count.
pub fn strip_shebang(code: &str) -> String {
    if code.starts_with("#!") {
        if let Some(pos) = code.find('\n') {
            return format!("//{}", &code[pos..]);
        }
        return "//".to_string();
    }
    code.to_string()
}

/// Split Rust source into `(is_code, text)` runs; string/char literals and comments are not code.
/// ponytail: no nested `/* */` comments and no byte-string prefixes beyond `r`/`br`.
pub(crate) fn code_segments(src: &str) -> Vec<(bool, &str)> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let (mut i, mut seg) = (0usize, 0usize);
    while i < b.len() {
        let is_ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
        let prev_ident = i > 0 && is_ident(b[i - 1]);
        let lit_end = match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                Some(src[i..].find('\n').map_or(b.len(), |n| i + n))
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                Some(src[i + 2..].find("*/").map_or(b.len(), |n| i + 2 + n + 2))
            }
            b'"' => {
                let mut j = i + 1;
                while j < b.len() && b[j] != b'"' {
                    j += if b[j] == b'\\' { 2 } else { 1 };
                }
                Some((j + 1).min(b.len()))
            }
            b'r' if !prev_ident || (b[i - 1] == b'b' && (i < 2 || !is_ident(b[i - 2]))) => {
                let hashes = b[i + 1..].iter().take_while(|&&c| c == b'#').count();
                if b.get(i + 1 + hashes) == Some(&b'"') {
                    let close = format!("\"{}", "#".repeat(hashes));
                    let body = i + 2 + hashes;
                    Some(
                        src[body..]
                            .find(&close)
                            .map_or(b.len(), |n| body + n + close.len()),
                    )
                } else {
                    None
                }
            }
            b'\'' if b.get(i + 1) == Some(&b'\\') => {
                Some(src[i + 2..].find('\'').map_or(b.len(), |n| i + 2 + n + 1))
            }
            b'\'' if b.get(i + 2) == Some(&b'\'') => Some(i + 3),
            _ => None,
        };
        match lit_end {
            Some(end) => {
                if seg < i {
                    out.push((true, &src[seg..i]));
                }
                out.push((false, &src[i..end]));
                i = end;
                seg = end;
            }
            None => i += 1,
        }
    }
    if seg < b.len() {
        out.push((true, &src[seg..]));
    }
    out
}

/// Point `std::env::args()` / `env::args()` at the prelude shim for warm-worker snippets, whose
/// process argv belongs to the worker. Plain binaries keep the real `std::env::args()`.
/// Strings and comments are left alone. ponytail: `use std::env::args;` imports and
/// `args_os()` are not covered.
fn rewrite_std_env_args(code: &str) -> String {
    code_segments(code)
        .into_iter()
        .map(|(is_code, text)| {
            if is_code {
                rewrite_std_env_args_in_code(text)
            } else {
                text.to_string()
            }
        })
        .collect()
}

fn rewrite_std_env_args_in_code(code: &str) -> String {
    const NEEDLE: &str = "env::args()";
    let mut out = String::with_capacity(code.len());
    let mut rest = code;
    while let Some(pos) = rest.find(NEEDLE) {
        let before = &rest[..pos];
        let start = if before.ends_with("::std::") {
            pos - 7
        } else if before.ends_with("std::") {
            pos - 5
        } else {
            pos
        };
        let standalone = !rest[..start]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == ':');
        out.push_str(&rest[..start]);
        if standalone {
            out.push_str("::boiler_prelude::__boiler_std_args()");
        } else {
            out.push_str(&rest[start..pos + NEEDLE.len()]);
        }
        rest = &rest[pos + NEEDLE.len()..];
    }
    out.push_str(rest);
    out
}

/// `fn main(` in code, not in a string literal or comment.
fn contains_fn_main(code: &str) -> bool {
    code_segments(code)
        .into_iter()
        .any(|(is_code, t)| is_code && (t.contains("fn main(") || t.contains("fn main (")))
}

/// Wrap snippet body if no `fn main(` is defined. Returns `(wrapped_code, header_lines)`.
pub fn wrap_snippet(raw_code: &str) -> (String, usize) {
    wrap_snippet_with_packs(raw_code, &[])
}

/// Wrap snippet body with optional companion packs imported via `use boiler_pack_<name>::*;`.
pub fn wrap_snippet_with_packs(raw_code: &str, packs: &[ResolvedPack]) -> (String, usize) {
    let clean = strip_shebang(raw_code);
    let pack_uses = crate::packs::pack_imports(packs);
    if contains_fn_main(&clean) {
        // A whole program gets the same imports, appended: item order does not matter in Rust,
        // and leading `#![...]` attributes and every line number stay where the user put them.
        // `#![` on line 1 is an inner attribute, not a shebang (a snippet body keeps dropping it).
        let clean = if raw_code.starts_with("#![") {
            raw_code.to_string()
        } else {
            clean
        };
        // Globs only: a named import would clash with an item of the same name in the program.
        let globs: String = packs
            .iter()
            .map(|p| format!("use {}::*;\n", p.crate_ident))
            .collect();
        let imports = format!("use boiler_prelude::*;\n{globs}")
            .lines()
            .map(|u| format!("#[allow(unused_imports)] {u}\n"))
            .collect::<String>();
        return (format!("{clean}\n{imports}"), 0);
    }
    if clean.contains(".await") {
        let wrapped = format!(
            "#![allow(unused_imports, dead_code, unused_variables)]\n\
             use boiler_prelude::*;\n\
             {pack_uses}fn main() -> Result<()> {{ let _boiler_tel = ::boiler_prelude::__BoilerTelemetryGuard::new();\n\
             run_async(async {{\n\
             {clean}\n\
             Ok(())\n\
             }})\n\
             }}\n"
        );
        (wrapped, 4 + packs.len())
    } else {
        let wrapped = format!(
            "#![allow(unused_imports, dead_code, unused_variables)]\n\
             use boiler_prelude::*;\n\
             {pack_uses}fn main() -> Result<()> {{ let _boiler_tel = ::boiler_prelude::__BoilerTelemetryGuard::new();\n\
             {clean}\n\
             Ok(())\n\
             }}\n"
        );
        (wrapped, 3 + packs.len())
    }
}

/// Wrap snippet body as a warm-worker `cdylib` exposing `boiler_cdylib_entry() -> i32`.
/// Returns `None` if the script defines `fn main(` or calls `std::process::exit`.
pub fn wrap_snippet_cdylib(raw_code: &str, packs: &[ResolvedPack]) -> Option<(String, usize)> {
    let clean = rewrite_std_env_args(&strip_shebang(raw_code));
    if contains_fn_main(&clean) || clean.contains("process::exit") {
        return None;
    }
    let pack_uses = crate::packs::pack_imports(packs);
    if clean.contains(".await") {
        let wrapped = format!(
            "#![allow(unused_imports, dead_code, unused_variables)]\n\
             use boiler_prelude::*;\n\
             {pack_uses}#[no_mangle]\n\
             pub extern \"C-unwind\" fn boiler_cdylib_entry() -> i32 {{\n\
             fn __boiler_main() -> Result<()> {{ let _boiler_tel = ::boiler_prelude::__BoilerTelemetryGuard::new();\n\
             run_async(async {{\n\
             {clean}\n\
             #[allow(unreachable_code)] Ok(())\n\
             }})\n\
             }}\n\
             match __boiler_main() {{ Ok(()) => 0, Err(e) => {{ eprintln!(\"{{e:?}}\"); 1 }} }}\n\
             }}\n"
        );
        Some((wrapped, 6 + packs.len()))
    } else {
        let wrapped = format!(
            "#![allow(unused_imports, dead_code, unused_variables)]\n\
             use boiler_prelude::*;\n\
             {pack_uses}#[no_mangle]\n\
             pub extern \"C-unwind\" fn boiler_cdylib_entry() -> i32 {{\n\
             fn __boiler_main() -> Result<()> {{ let _boiler_tel = ::boiler_prelude::__BoilerTelemetryGuard::new();\n\
             {clean}\n\
             #[allow(unreachable_code)] Ok(())\n\
             }}\n\
             match __boiler_main() {{ Ok(()) => 0, Err(e) => {{ eprintln!(\"{{e:?}}\"); 1 }} }}\n\
             }}\n"
        );
        Some((wrapped, 5 + packs.len()))
    }
}

fn contains_call_ident(seg: &str, ident: &str) -> bool {
    let needle = format!("{ident}(");
    let bytes = seg.as_bytes();
    let mut start = 0;
    while let Some(rel) = seg[start..].find(&needle) {
        let pos = start + rel;
        let prev_ok = pos == 0 || {
            let prev = bytes[pos - 1] as char;
            !prev.is_alphanumeric() && prev != '_' && prev != '.'
        };
        if prev_ok {
            return true;
        }
        start = pos + needle.len();
    }
    false
}

/// Static AST-free safety guardrail scanning non-comment/non-string Rust code segments before compile.
pub fn check_safety_policy(code: &str, read_only: bool, no_net: bool, dry_run: bool) -> Result<()> {
    if !read_only && !no_net && !dry_run {
        return Ok(());
    }
    let code_only: String = code_segments(code)
        .into_iter()
        .filter_map(|(is_code, text)| is_code.then_some(text))
        .collect::<Vec<_>>()
        .join(" ");

    if read_only || dry_run {
        let mode = if read_only {
            "--read-only"
        } else {
            "--dry-run"
        };
        for pat in [
            "fs::write",
            "fs::remove_file",
            "fs::remove_dir",
            "fs::remove_dir_all",
            "fs::rename",
            "fs::copy",
            "fs::create_dir",
            "File::create",
            "OpenOptions",
            "Command::new",
        ] {
            if code_only.contains(pat) {
                bail!("blocked by {mode} safety policy: `{pat}` is not permitted");
            }
        }
        for name in [
            "sh",
            "sh_lines",
            "sh_strict",
            "checks",
            "mutate",
            "with_temp_file",
            "cmd",
            "cmd_status",
            "cmd_compact",
            "stage_text",
            "stage_hunks",
        ] {
            if contains_call_ident(&code_only, name) {
                bail!("blocked by {mode} safety policy: `{name}(` is not permitted");
            }
        }
        if read_only
            && (contains_call_ident(&code_only, "write")
                || contains_call_ident(&code_only, "write_lines")
                || contains_call_ident(&code_only, "write_json")
                || contains_call_ident(&code_only, "write_text")
                || contains_call_ident(&code_only, "append")
                || contains_call_ident(&code_only, "edit_file")
                || contains_call_ident(&code_only, "json_edit")
                || contains_call_ident(&code_only, "resolve_conflicts")
                || contains_call_ident(&code_only, "xlsx_write")
                || contains_call_ident(&code_only, "xlsx_write_values")
                || contains_call_ident(&code_only, "img_resize")
                || contains_call_ident(&code_only, "img_convert")
                || contains_call_ident(&code_only, "img_tile")
                || contains_call_ident(&code_only, "store"))
        {
            bail!("blocked by --read-only safety policy: mutating helper call is not permitted");
        }
    }

    if no_net {
        for pat in [
            "reqwest",
            "http_get_sync",
            "http_get_json_sync",
            "http_bench",
            "port_open",
            "dns_lookup",
            "fetch_md",
            "local_llm",
            "TcpStream",
            "TcpListener",
            "UdpSocket",
            "mcp_call",
        ] {
            if code_only.contains(pat) {
                bail!("blocked by --no-net safety policy: `{pat}` is not permitted");
            }
        }
    }
    Ok(())
}

/// Seatbelt profile that makes `--read-only` / `--dry-run` / `--no-net` hold for the script and
/// every process it spawns, whatever the source text looks like. `writable` is the one file the
/// run itself must still write (telemetry).
// ponytail: allow-default profile with targeted denies. It stops writes and sockets, and the
// routes to unsandboxed helpers (Mach services, Apple events, launchd jobs), but it is not a
// hardened jail. Move to a deny-default profile if rails must hold against a macOS-savvy attacker.
#[cfg(target_os = "macos")]
fn seatbelt_profile(deny_write: bool, no_net: bool, writable: Option<&Path>) -> String {
    let quote = |p: &Path| {
        p.to_string_lossy()
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
    };
    // #x80017472 is TIOCSTI: pushing input into the terminal would make the user's shell run
    // commands outside the sandbox.
    let mut sb = String::from(
        "(version 1)\n(allow default)\n(deny appleevent-send)\n(deny job-creation)\n\
         (deny mach-priv-task-port)\n(deny mach-lookup)\n\
         (allow mach-lookup (global-name \"com.apple.system.opendirectoryd.libinfo\"))\n\
         (deny file-ioctl (ioctl-command #x80017472))\n",
    );
    if no_net {
        sb.push_str("(deny network*)\n");
    } else {
        // TLS certificate checks go through trustd.
        sb.push_str(
            "(allow mach-lookup (global-name \"com.apple.trustd.agent\") \
             (global-name \"com.apple.trustd\"))\n",
        );
    }
    if deny_write {
        sb.push_str("(deny file-write*)\n(allow file-write* (subpath \"/dev\"))\n");
        if let Some(w) = writable {
            // Seatbelt matches resolved paths, and the file does not exist yet.
            let resolved = w
                .parent()
                .and_then(|d| d.canonicalize().ok())
                .zip(w.file_name())
                .map(|(d, f)| d.join(f))
                .unwrap_or_else(|| w.to_path_buf());
            sb.push_str(&format!(
                "(allow file-write* (literal \"{}\"))\n",
                quote(&resolved)
            ));
        }
    }
    sb
}

/// Program and arguments that run `bin` under the OS sandbox for the requested rails, or `None`
/// when no rail is set. macOS uses Seatbelt, Linux re-execs `boiler __rails-exec` (Landlock and
/// seccomp, see `rails_linux.rs`). On Windows, or with `BOILER_RAILS=static`, the rails are only
/// the static scan in `check_safety_policy` plus the prelude's runtime checks.
fn sandboxed_argv(
    bin: &Path,
    args: &[String],
    deny_write: bool,
    no_net: bool,
    writable: Option<&Path>,
) -> Option<(PathBuf, Vec<String>)> {
    if (!deny_write && !no_net) || env::var("BOILER_RAILS").as_deref() == Ok("static") {
        return None;
    }
    #[cfg(target_os = "macos")]
    {
        let mut argv = vec![
            "-p".to_string(),
            seatbelt_profile(deny_write, no_net, writable),
            bin.to_string_lossy().into_owned(),
        ];
        argv.extend_from_slice(args);
        Some((PathBuf::from("/usr/bin/sandbox-exec"), argv))
    }
    #[cfg(target_os = "linux")]
    {
        let mut argv = vec!["__rails-exec".to_string()];
        if deny_write {
            argv.push("--deny-write".to_string());
            if let Some(w) = writable {
                argv.push("--writable".to_string());
                argv.push(w.to_string_lossy().into_owned());
            }
        }
        if no_net {
            argv.push("--no-net".to_string());
        }
        argv.push("--".to_string());
        argv.push(bin.to_string_lossy().into_owned());
        argv.extend_from_slice(args);
        // /proc/self/exe rather than current_exe(): no error path, and it still works when the
        // binary was replaced on disk under a long-running `boiler mcp`.
        Some((PathBuf::from("/proc/self/exe"), argv))
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = (bin, args, writable);
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixSpan {
    pub byte_start: usize,
    pub byte_end: usize,
    pub replacement: String,
}

pub fn collect_machine_applicable_fixes(val: &Value, target_file: &str, out: &mut Vec<FixSpan>) {
    if let Some(spans) = val.get("spans").and_then(|s| s.as_array()) {
        for sp in spans {
            let applicability = sp
                .get("suggestion_applicability")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if applicability == "MachineApplicable" {
                let file_name = sp.get("file_name").and_then(|v| v.as_str()).unwrap_or("");
                if file_name == target_file || Path::new(file_name) == Path::new(target_file) {
                    if let (Some(start), Some(end), Some(rep)) = (
                        sp.get("byte_start").and_then(|v| v.as_u64()),
                        sp.get("byte_end").and_then(|v| v.as_u64()),
                        sp.get("suggested_replacement").and_then(|v| v.as_str()),
                    ) {
                        out.push(FixSpan {
                            byte_start: start as usize,
                            byte_end: end as usize,
                            replacement: rep.to_string(),
                        });
                    }
                }
            }
        }
    }
    if let Some(children) = val.get("children").and_then(|c| c.as_array()) {
        for child in children {
            collect_machine_applicable_fixes(child, target_file, out);
        }
    }
}

pub fn apply_fixes(source: &str, mut fixes: Vec<FixSpan>) -> Option<String> {
    if fixes.is_empty() {
        return None;
    }
    fixes.sort_by_key(|f| (f.byte_start, f.byte_end));
    let mut non_overlapping: Vec<FixSpan> = Vec::new();
    let mut last_end = 0usize;
    for f in fixes {
        if f.byte_start <= f.byte_end && f.byte_end <= source.len() && f.byte_start >= last_end {
            last_end = f.byte_end;
            non_overlapping.push(f);
        }
    }
    if non_overlapping.is_empty() {
        return None;
    }
    let mut buf = source.as_bytes().to_vec();
    for f in non_overlapping.into_iter().rev() {
        buf.splice(
            f.byte_start..f.byte_end,
            f.replacement.as_bytes().iter().copied(),
        );
    }
    String::from_utf8(buf).ok()
}

/// For a script that does not compile: a hint when the code after an `r#"..."#` string cannot
/// follow a string, which is what a `"#` inside of its text leaves behind. rustc only reports the
/// text behind it.
fn early_raw_string_end(src: &str, header_lines: usize) -> Option<String> {
    let mut at = 0;
    for (is_code, seg) in code_segments(src) {
        let start = at;
        at += seg.len();
        let hashes = seg.bytes().skip(1).take_while(|&b| b == b'#').count();
        if is_code || hashes == 0 || !seg.starts_with('r') {
            continue;
        }
        let rest = &src[at..];
        let next = rest.trim_start();
        let follows = next.is_empty()
            || next.starts_with([')', ']', '}', ',', ';', '.', '=', '+', ':', '|', '&'])
            || ["!=", "//", "/*", "as ", "if "]
                .iter()
                .any(|t| next.starts_with(t))
            || (next.starts_with('{') && next.len() < rest.len());
        if follows {
            continue;
        }
        let line = |pos: usize| (src[..pos].matches('\n').count() + 1).saturating_sub(header_lines);
        let column = src[..at].rsplit('\n').next().unwrap_or("").chars().count();
        // One more than the longest `"##` from here on, which can also be the end of a later string.
        let runs = src[start..].split('"').skip(1);
        let longest = runs.map(|s| s.len() - s.trim_start_matches('#').len());
        let n = longest.max().unwrap_or(hashes) + 1;
        let (h, more) = ("#".repeat(hashes), "#".repeat(n));
        return Some(format!(
            "the raw string that starts in line {} ends in line {}, column {column}. If its text has `\"{h}` in it, use {n} `#` on both sides: r{more}\"...\"{more}",
            line(start),
            line(at)
        ));
    }
    None
}

/// True when a compile error says that a text, a number or a list is no `Option`.
fn uses_plain_value_as_option(code: &str, msg: &str) -> bool {
    let plain = ["&str", "i64", "f64", "bool"];
    match code {
        "E0599" => {
            let method = msg.strip_prefix("no method named `");
            let is_option_call = method.and_then(|m| m.split('`').next()).is_some_and(|m| {
                m.starts_with("unwrap")
                    || m.starts_with("is_some")
                    || m.starts_with("ok_or")
                    || matches!(m, "expect" | "is_none" | "or" | "or_else" | "and_then")
            });
            let list = "`&[boiler_prelude::Value]`";
            plain.iter().any(|t| {
                // What rustc says about `map`.
                msg == format!("`{t}` is not an iterator")
                    || is_option_call && (msg.contains(&format!("`{t}`")) || msg.contains(list))
            })
        }
        "E0277" => msg.starts_with("can't compare") && msg.contains("Option<"),
        "E0308" => {
            msg.contains("found `Option<_>`")
                || plain
                    .iter()
                    .any(|t| msg.contains(&format!("expected `Option<{t}>`, found `{t}`")))
        }
        _ => false,
    }
}

pub fn format_remapped_diagnostics(
    json_stderr: &str,
    src_path: &Path,
    display_name: &str,
    header_lines: usize,
) -> String {
    let target_str = src_path.to_string_lossy();
    let mut out = Vec::new();
    // Not repaired: `unwrap` asks for a stop when the key is missing, and `str_at` gives "".
    let no_option = "  = help: `str_at`, `i64_at`, `f64_at`, `bool_at` and `arr_at` return the plain value, and an empty one when the key is missing. For an `Option` use `v[\"key\"].as_str()`, for example with `.unwrap_or(\"none\")` or `.context(\"key\")?`".to_string();

    for line in json_stderr.lines() {
        let Ok(val) = serde_json::from_str::<Value>(line) else {
            if !line.trim().is_empty() {
                out.push(line.to_string());
            }
            continue;
        };
        let level = val.get("level").and_then(|v| v.as_str()).unwrap_or("");
        if level != "error" {
            continue;
        }
        let msg = val.get("message").and_then(|v| v.as_str()).unwrap_or("");
        if msg.starts_with("aborting due to") {
            continue;
        }
        let code = val
            .get("code")
            .and_then(|c| c.get("code"))
            .and_then(|v| v.as_str())
            .unwrap_or("");

        let spans = val["spans"].as_array().map_or(&[][..], Vec::as_slice);
        let (main, others): (Vec<_>, Vec<_>) =
            spans.iter().partition(|sp| sp["is_primary"] == true);
        let in_script: Vec<&Value> = main
            .into_iter()
            .chain(others)
            .filter_map(|sp| crate::heal::span_in_script(sp, &target_str))
            .collect();
        let primary = in_script.first();
        // "mismatched types" says little alone, and for a macro rustc adds no note.
        let labels = spans.iter().filter_map(|sp| sp["label"].as_str());
        let types: Vec<&str> = labels.filter(|l| l.contains(", found ")).collect();
        let msg = match code {
            "E0308" if !types.is_empty() => &format!("{msg}: {}", types.join("; ")),
            _ => msg,
        };

        let code_tag = if code.is_empty() {
            String::new()
        } else {
            format!("[{code}]")
        };

        if let Some(sp) = primary {
            let raw_line = sp.get("line_start").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
            let remapped_line = raw_line.saturating_sub(header_lines).max(1);
            let col = sp.get("column_start").and_then(|v| v.as_u64()).unwrap_or(1);
            out.push(format!(
                "{display_name}:{remapped_line}:{col}: error{code_tag}: {msg}"
            ));
            if let Some(src_line) = sp
                .get("text")
                .and_then(|t| t.as_array())
                .and_then(|a| a.first())
                .and_then(|l| l.get("text"))
                .and_then(|v| v.as_str())
            {
                out.push(format!("  | {src_line}"));
            }
        } else {
            out.push(format!("{display_name}: error{code_tag}: {msg}"));
        }

        let on_at_helper = in_script.iter().any(|sp| {
            let line = sp["text"][0]["text"].as_str();
            line.is_some_and(|l| l.contains("_at("))
        });
        if on_at_helper && uses_plain_value_as_option(code, msg) && !out.contains(&no_option) {
            out.push(no_option.clone());
        }

        if let Some(children) = val.get("children").and_then(|c| c.as_array()) {
            for ch in children {
                let ch_level = ch.get("level").and_then(|v| v.as_str()).unwrap_or("");
                let ch_msg = ch.get("message").and_then(|v| v.as_str()).unwrap_or("");
                if !ch_msg.is_empty() && (ch_level == "help" || ch_level == "note") {
                    out.push(format!("  = {ch_level}: {ch_msg}"));
                }
            }
        }
    }

    if out.is_empty() {
        return json_stderr.replace(target_str.as_ref(), display_name);
    }
    let src = fs::read_to_string(src_path).unwrap_or_default();
    if let Some(hint) = early_raw_string_end(&src, header_lines) {
        out.push(format!("  = help: {hint}"));
    }
    out.join("\n")
}

/// Point `panicked at <cache temp src>:L:C:` lines at the user's snippet (`display_name`,
/// `L - header_lines`), the same mapping compile errors get. Other locations are kept.
pub fn remap_panic_locations(stderr: &str, display_name: &str, header_lines: usize) -> String {
    const AT: &str = "panicked at ";
    let mut out = String::with_capacity(stderr.len());
    for line in stderr.split_inclusive('\n') {
        let remapped = line.find(AT).and_then(|i| {
            let loc = line[i + AT.len()..].trim_end().strip_suffix(':')?;
            let (rest, col) = loc.rsplit_once(':')?;
            let (path, ln) = rest.rsplit_once(':')?;
            let ln: usize = ln.parse().ok()?;
            let in_cache = path.contains(".boiler_cache/src/boiler_") && path.ends_with(".rs");
            (in_cache && ln > header_lines).then(|| {
                let nl = if line.ends_with('\n') { "\n" } else { "" };
                format!(
                    "{}{AT}{display_name}:{}:{col}:{nl}",
                    &line[..i],
                    ln - header_lines
                )
            })
        });
        out.push_str(remapped.as_deref().unwrap_or(line));
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EmitKind {
    Metadata,
    Bin,
    Cdylib,
    Obj,
}

/// The `serde` rlib the prelude links, so the `extern crate serde` emitted by
/// `#[derive(Serialize, Deserialize)]` resolves to the very crate behind `boiler_prelude::serde`
/// (rustc unifies them; no duplicate-trait mismatches).
/// ponytail: picks the newest `libserde-*.rlib` if a stale one is left in deps; a clean
/// prelude build (`BOILER_CLEAN_PRELUDE=1`) leaves exactly one.
fn prelude_serde_rlib(deps_dir: &Path) -> Option<PathBuf> {
    fs::read_dir(deps_dir)
        .ok()?
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.starts_with("libserde-") && name.ends_with(".rlib")
        })
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
        .map(|e| e.path())
}

/// Add the rustc arguments that make `boiler_prelude` available, and with `serde` also the crate
/// that `#[derive(Serialize)]` output names.
pub(crate) fn link_prelude(cmd: &mut Command, prelude_dir: &Path, serde: bool) {
    let deps_dir = prelude_dir.join("deps");
    cmd.arg("--extern")
        .arg(format!(
            "boiler_prelude={}",
            prelude_dir.join(PRELUDE_LIB_NAME).display()
        ))
        .arg("-L")
        .arg(format!("dependency={}", deps_dir.display()));
    if let Some(serde_rlib) = prelude_serde_rlib(&deps_dir).filter(|_| serde) {
        cmd.arg("--extern")
            .arg(format!("serde={}", serde_rlib.display()));
    }
}

#[allow(clippy::too_many_arguments)]
fn compile_with_rustc(
    src_path: &Path,
    out_path: &Path,
    release: bool,
    backend: Backend,
    tc: &ToolchainInfo,
    packs: &[ResolvedPack],
    emit: EmitKind,
) -> Result<(bool, String)> {
    let resolved_backend = backend.resolve(release, tc);

    let crate_type = match emit {
        EmitKind::Cdylib | EmitKind::Obj => "cdylib",
        EmitKind::Metadata | EmitKind::Bin => "bin",
    };

    let mut cmd = Command::new(&tc.rustc_bin);
    cmd.arg("--edition=2021")
        .arg("--error-format=json")
        .arg("--crate-type")
        .arg(crate_type)
        .arg("-C")
        .arg(if release {
            "opt-level=3"
        } else {
            "opt-level=0"
        })
        .arg("-C")
        .arg("debuginfo=0")
        .arg("-C")
        .arg("prefer-dynamic");

    match emit {
        EmitKind::Metadata => {
            cmd.arg("--emit=metadata");
        }
        EmitKind::Obj => {
            cmd.arg("--emit=obj");
            if !release {
                cmd.arg("-C").arg("codegen-units=1");
                cmd.arg("-C").arg("embed-bitcode=no");
            }
        }
        EmitKind::Bin | EmitKind::Cdylib => {
            if !release {
                cmd.arg("-C").arg("codegen-units=1");
                cmd.arg("-C").arg("embed-bitcode=no");
                if cfg!(target_os = "macos") {
                    cmd.arg("-C").arg("link-arg=-Wl,-no_deduplicate");
                }
            }
        }
    }
    if resolved_backend == Backend::Cranelift {
        cmd.arg("-Z").arg("codegen-backend=cranelift");
    }
    if let Some(ref root) = tc.root_dir {
        cmd.arg("--sysroot").arg(root);
    }
    if let Ok(extra) = env::var("BOILER_EXTRA_RUSTCFLAGS") {
        for tok in extra.split_whitespace() {
            cmd.arg(tok);
        }
    }

    link_prelude(&mut cmd, &tc.prelude_dir, true);

    for p in packs {
        cmd.arg("--extern")
            .arg(format!("{}={}", p.crate_ident, p.dylib_path.display()))
            .arg("-L")
            .arg(format!("dependency={}", p.deps_dir.display()));
    }

    if matches!(emit, EmitKind::Bin | EmitKind::Cdylib) {
        let prelude_rpath_dir =
            fs::canonicalize(&tc.prelude_dir).unwrap_or_else(|_| tc.prelude_dir.clone());
        let sysroot_rpath_dir =
            fs::canonicalize(&tc.sysroot_lib_dir).unwrap_or_else(|_| tc.sysroot_lib_dir.clone());
        if let Some(ref linker) = tc.linker_bin {
            cmd.arg("-C").arg(format!("linker={}", linker.display()));
        }
        cmd.arg("-L")
            .arg(format!("native={}", tc.sysroot_lib_dir.display()));
        if !cfg!(target_os = "windows") {
            let rpath_prelude = format!("-Wl,-rpath,{}", prelude_rpath_dir.display());
            let rpath_sysroot = format!("-Wl,-rpath,{}", sysroot_rpath_dir.display());
            cmd.arg("-C")
                .arg(format!("link-arg={rpath_prelude}"))
                .arg("-C")
                .arg(format!("link-arg={rpath_sysroot}"));
            for p in packs {
                cmd.arg("-C")
                    .arg(format!("link-arg=-Wl,-rpath,{}", p.rpath_dir.display()))
                    .arg("-C")
                    .arg(format!("link-arg=-Wl,-rpath,{}", p.deps_dir.display()));
            }
        }
    }

    cmd.arg(src_path).arg("-o").arg(out_path);

    let out = cmd
        .output()
        .with_context(|| format!("failed to spawn {}", tc.rustc_bin.display()))?;
    let stderr_str = String::from_utf8_lossy(&out.stderr).to_string();
    Ok((out.status.success(), stderr_str))
}

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempFileGuard(Option<PathBuf>);

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self(Some(path))
    }

    fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if let Some(ref p) = self.0 {
            let _ = fs::remove_file(p);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn compile_with_auto_heal(
    src_path: &Path,
    out_path: &Path,
    wrapped_code: &str,
    display_name: &str,
    header_lines: usize,
    release: bool,
    auto_heal: bool,
    backend: Backend,
    tc: &ToolchainInfo,
    packs: &[ResolvedPack],
    emit: EmitKind,
) -> Result<(f64, bool, f64)> {
    LAST_HEALED_CODE.set(None);
    let uniq = format!(
        "{}_{}",
        std::process::id(),
        TEMP_SEQ.fetch_add(1, Ordering::Relaxed)
    );
    // Keep temp `.rs` stem free of `.` so rustc derives a valid crate name.
    let src_stem = src_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("boiler_src")
        .replace('.', "_");
    let tmp_src = src_path.with_file_name(format!("boiler_{src_stem}_{uniq}.rs"));
    let tmp_out = match (
        out_path.file_stem().and_then(|s| s.to_str()),
        out_path.extension().and_then(|s| s.to_str()),
    ) {
        (Some(stem), Some(ext)) => out_path.with_file_name(format!(".{stem}_{uniq}.tmp.{ext}")),
        _ => {
            let name = out_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("out");
            out_path.with_file_name(format!(".{name}_{uniq}.tmp"))
        }
    };

    let mut tmp_src_guard = TempFileGuard::new(tmp_src.clone());
    let mut tmp_out_guard = TempFileGuard::new(tmp_out.clone());

    fs::write(&tmp_src, wrapped_code)?;
    let c_start = Instant::now();
    let (ok, mut last_stderr) =
        compile_with_rustc(&tmp_src, &tmp_out, release, backend, tc, packs, emit)?;
    let compile_ms = c_start.elapsed().as_secs_f64() * 1000.0;

    let mut healed = false;
    let mut heal_ms = 0.0f64;

    if !ok {
        let mut healed_ok = false;
        if auto_heal {
            let h_start = Instant::now();
            let mut current_code = wrapped_code.to_string();
            let target_str = tmp_src.to_string_lossy().to_string();

            for _pass in 0..2 {
                let mut fixes = Vec::new();
                for line in last_stderr.lines() {
                    if let Ok(val) = serde_json::from_str::<Value>(line) {
                        collect_machine_applicable_fixes(&val, &target_str, &mut fixes);
                    }
                }
                let try_fixes = crate::heal::collect_missing_try_fixes(
                    &last_stderr,
                    &current_code,
                    &target_str,
                    header_lines,
                );
                if !try_fixes.is_empty() {
                    // `?` at the helper call beats rustc's use-site `x?.method()`, which moves `x`.
                    fixes.retain(|f| f.replacement != "?");
                    fixes.extend(try_fixes);
                }
                if fixes.is_empty() {
                    fixes = crate::heal::collect_heuristic_fixes(
                        &last_stderr,
                        &current_code,
                        &target_str,
                        header_lines,
                    );
                }
                let Some(next_code) = apply_fixes(&current_code, fixes) else {
                    break;
                };
                if next_code == current_code {
                    break;
                }
                current_code = next_code;
                fs::write(&tmp_src, &current_code)?;
                let (ok_pass, stderr_pass) =
                    compile_with_rustc(&tmp_src, &tmp_out, release, backend, tc, packs, emit)?;
                last_stderr = stderr_pass;
                if ok_pass {
                    healed = true;
                    heal_ms = h_start.elapsed().as_secs_f64() * 1000.0;
                    healed_ok = true;
                    LAST_HEAL_NOTE.set(heal_note(wrapped_code, &current_code));
                    LAST_HEALED_CODE.set(Some(unwrap_healed_snippet(
                        wrapped_code,
                        &current_code,
                        header_lines,
                    )));
                    break;
                }
            }
        }
        if !healed_ok {
            bail!(
                "{}",
                format_remapped_diagnostics(&last_stderr, &tmp_src, display_name, header_lines)
            );
        }
    }

    if emit == EmitKind::Bin {
        set_executable_permissions(&tmp_out)?;
    }

    match fs::rename(&tmp_out, out_path) {
        Ok(()) => tmp_out_guard.disarm(),
        Err(err) => {
            if !out_path.exists() {
                return Err(err).with_context(|| {
                    format!(
                        "failed to publish compiled artifact to {}",
                        out_path.display()
                    )
                });
            }
        }
    }

    if fs::rename(&tmp_src, src_path).is_ok() {
        tmp_src_guard.disarm();
    }

    Ok((compile_ms, healed, heal_ms))
}

// Each thread has its own values, because the MCP server works on several calls at the same time.
thread_local! {
    static LAST_HEALED_CODE: RefCell<Option<String>> = const { RefCell::new(None) };
    /// What the last auto-heal changed, for the caller that reports `healed=true`.
    static LAST_HEAL_NOTE: RefCell<Option<String>> = const { RefCell::new(None) };
    /// True when the client took back the call that this thread works on.
    static CANCEL: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

/// This thread works on a call that must stop when `flag` becomes true.
pub fn set_cancel_flag(flag: Arc<AtomicBool>) {
    CANCEL.set(Some(flag));
}

/// True when the client took back the call of this thread. Nobody reads its answer then.
pub fn cancelled() -> bool {
    CANCEL.with_borrow(|f| f.as_ref().is_some_and(|f| f.load(Ordering::Relaxed)))
}

/// Before a script starts: an error when nobody waits for it any more.
pub fn stop_if_cancelled() -> Result<()> {
    if cancelled() {
        bail!("the call was cancelled");
    }
    Ok(())
}

/// `recv_timeout` that also gives `Timeout` when the call of this thread is cancelled. Without a
/// `limit` it waits as long as it takes.
pub fn recv_or_cancel<T>(rx: &Receiver<T>, limit: Option<Duration>) -> Result<T, RecvTimeoutError> {
    let start = Instant::now();
    loop {
        let left = limit.map_or(Duration::MAX, |l| l.saturating_sub(start.elapsed()));
        let step = left.min(Duration::from_millis(50));
        match rx.recv_timeout(step) {
            Err(RecvTimeoutError::Timeout) if step < left && !cancelled() => {}
            res => return res,
        }
    }
}

/// Take the unwrapped source code of the last auto-healed compile (`None` when not healed).
pub fn take_healed_code() -> Option<String> {
    LAST_HEALED_CODE.take()
}

/// Strip Boiler's wrapper header/footer from an auto-healed source, keeping any `use` lines
/// added by the auto-healer.
fn unwrap_healed_snippet(wrapped: &str, healed: &str, header_lines: usize) -> String {
    let w_lines: Vec<&str> = wrapped.lines().collect();
    let h_lines: Vec<&str> = healed.lines().collect();

    if header_lines == 0 {
        // Full `fn main` program: wrapper appends `#[allow(unused_imports)] use ...;` lines.
        let mut trailer_len = 0usize;
        for line in w_lines.iter().rev() {
            if line.starts_with("#[allow(unused_imports)] use ") {
                trailer_len += 1;
            } else {
                break;
            }
        }
        let mut end = h_lines.len();
        if trailer_len > 0 && h_lines.len() >= trailer_len {
            let w_tail = &w_lines[w_lines.len() - trailer_len..];
            let h_tail = &h_lines[h_lines.len() - trailer_len..];
            if w_tail == h_tail {
                end -= trailer_len;
                if end > 0 && h_lines[end - 1].is_empty() {
                    end -= 1;
                }
            }
        }
        let mut out = h_lines[..end].join("\n");
        if !out.is_empty() {
            out.push('\n');
        }
        return out;
    }

    // Wrapped snippet (executable or cdylib): find exact wrapper footer lines.
    let footer_len = if w_lines.last().is_some_and(|l| l.trim() == "}")
        && w_lines
            .iter()
            .rev()
            .nth(1)
            .is_some_and(|l| l.trim().starts_with("match __boiler_main()"))
    {
        if w_lines.iter().rev().nth(2).is_some_and(|l| l.trim() == "}")
            && w_lines
                .iter()
                .rev()
                .nth(3)
                .is_some_and(|l| l.trim() == "})")
        {
            5
        } else {
            4
        }
    } else if w_lines
        .iter()
        .rev()
        .nth(1)
        .is_some_and(|l| l.trim() == "})")
    {
        3
    } else {
        2
    };

    let mut end = h_lines.len();
    if h_lines.len() >= footer_len
        && w_lines.len() >= footer_len
        && h_lines[end - footer_len..] == w_lines[w_lines.len() - footer_len..]
    {
        end -= footer_len;
    }

    // Skip matching wrapper header lines while keeping any extra `use` lines added by auto-heal.
    let orig_hdr = &w_lines[..header_lines.min(w_lines.len())];
    let mut extra_hdr: Vec<&str> = Vec::new();
    let mut wi = 0usize;
    let mut hi = 0usize;
    while hi < end && wi < orig_hdr.len() {
        if h_lines[hi] == orig_hdr[wi] {
            wi += 1;
            hi += 1;
        } else if h_lines[hi].trim_start().starts_with("use ") {
            extra_hdr.push(h_lines[hi]);
            hi += 1;
        } else {
            break;
        }
    }
    let mut body = Vec::with_capacity(extra_hdr.len() + end.saturating_sub(hi));
    body.extend(extra_hdr);
    if hi < end {
        body.extend_from_slice(&h_lines[hi..end]);
    }
    let mut out = body.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// Take the note of the last auto-heal (`None` when nothing was healed since the last call).
pub fn take_heal_note() -> Option<String> {
    LAST_HEAL_NOTE.take()
}

/// The lines that the healed source has and the original has not (up to 6), so the next script
/// can be written right the first time.
fn heal_note(original: &str, healed: &str) -> Option<String> {
    let before: std::collections::HashSet<&str> = original.lines().map(str::trim).collect();
    let added: Vec<&str> = healed
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !before.contains(l))
        .collect();
    if added.is_empty() {
        return None;
    }
    let mut note = format!(
        "[boiler healed {} line(s); write them this way next time:",
        added.len()
    );
    for l in added.iter().take(6) {
        let mut line: String = l.chars().take(160).collect();
        if l.chars().count() > 160 {
            line.push_str("...");
        }
        note.push_str("\n  ");
        note.push_str(&line);
    }
    if added.len() > 6 {
        note.push_str(&format!("\n  ... and {} more", added.len() - 6));
    }
    note.push(']');
    Some(note)
}

fn floor_char_boundary_idx(bytes: &[u8], mut idx: usize) -> usize {
    idx = idx.min(bytes.len());
    while idx > 0 && (bytes[idx] & 0b1100_0000) == 0b1000_0000 {
        idx -= 1;
    }
    idx
}

fn ceil_char_boundary_idx(bytes: &[u8], mut idx: usize) -> usize {
    idx = idx.min(bytes.len());
    while idx < bytes.len() && (bytes[idx] & 0b1100_0000) == 0b1000_0000 {
        idx += 1;
    }
    idx
}

/// Truncate bytes preserving 70% head and 30% tail when exceeding `max_bytes`.
/// `full_log` names a file holding the untruncated bytes; the notice points to it.
pub fn truncate_head_tail(data: &[u8], max_bytes: usize, full_log: Option<&Path>) -> Vec<u8> {
    if max_bytes == 0 || data.len() <= max_bytes {
        return data.to_vec();
    }
    let dropped = data.len() - max_bytes;
    let plain = format!("\n... [truncated {dropped} bytes] ...\n");
    // The notice naming the log falls back to the plain one when the cap is too small for it.
    let notice = full_log
        .map(|p| {
            format!(
                "\n... [truncated {dropped} bytes; full output: {}] ...\n",
                p.display()
            )
        })
        .filter(|n| max_bytes > n.len() + 16)
        .unwrap_or(plain);
    if max_bytes <= notice.len() + 16 {
        let end = floor_char_boundary_idx(data, max_bytes);
        return data[..end].to_vec();
    }
    let budget = max_bytes - notice.len();
    let head_target = (budget * 7) / 10;
    let tail_target = budget - head_target;
    let head_end = floor_char_boundary_idx(data, head_target);
    let tail_start = ceil_char_boundary_idx(data, data.len() - tail_target);

    let mut out = Vec::with_capacity(max_bytes + 8);
    out.extend_from_slice(&data[..head_end]);
    out.extend_from_slice(notice.as_bytes());
    out.extend_from_slice(&data[tail_start..]);
    out
}

/// `truncate_head_tail`, saving the complete bytes under `.boiler_cache/outputs/` first
/// so the notice can name them. If the save fails the notice stays the plain one.
pub fn truncate_and_save(data: &[u8], max_bytes: usize) -> Vec<u8> {
    let log = (max_bytes > 0 && data.len() > max_bytes)
        .then(|| crate::compact::save_overflow_log(Path::new(".boiler_cache"), data))
        .flatten();
    truncate_head_tail(data, max_bytes, log.as_deref())
}

/// The log a `truncate_and_save` notice in `text` names, only when `text` is that cut of the
/// log: the log's size fits the notice's byte count, and the text around the notice is the
/// log's own head and tail. Output that merely quotes a notice gets `None`.
pub fn truncation_log_path(text: &str) -> Option<&str> {
    const OPEN: &str = "\n... [truncated ";
    const KEY: &str = " bytes; full output: ";
    const CLOSE: &str = "] ...\n";
    text.match_indices(OPEN).find_map(|(open, _)| {
        let rest = &text[open + OPEN.len()..];
        let (dropped, rest) = rest.split_once(KEY)?;
        let dropped: u64 = dropped.parse().ok()?;
        let path = &rest[..rest.find(CLOSE)?];
        let tail = &rest[path.len() + CLOSE.len()..];
        // Log size = dropped + cap, and the cut is at most 6 bytes under the cap
        // (head and tail each stop at a char boundary).
        let size = fs::metadata(path).ok().filter(|m| m.is_file())?.len();
        let gap = size.checked_sub(dropped.checked_add(text.len() as u64)?)?;
        if gap > 6 {
            return None;
        }
        let full = fs::read(path).ok()?;
        (full.starts_with(&text.as_bytes()[..open]) && full.ends_with(tail.as_bytes()))
            .then_some(path)
    })
}

/// The message for a script that was killed after its timeout. It first restores the files that
/// `mutate` had changed, because the killed script could not do that.
pub fn timeout_message(timeout_secs: u64) -> String {
    timeout_message_for(timeout_secs, &[])
}

/// `running` are the commands that the limit stopped (see `group_commands` and `stop_tree`).
pub fn timeout_message_for(timeout_secs: u64, running: &[String]) -> String {
    let mut msg = format!("boiler: timed out after {timeout_secs}s");
    if !running.is_empty() {
        let names: Vec<String> = running.iter().map(|c| format!("`{c}`")).collect();
        msg.push_str(&format!(" while this ran: {}", names.join(", ")));
    }
    msg.push_str(
        "\nboiler: a longer limit is `timeout_secs` in boiler_run and `--timeout` on the command line",
    );
    for entry in fs::read_dir(".boiler_cache/mutate")
        .into_iter()
        .flatten()
        .flatten()
    {
        if let Some(line) = restore_mutation(&entry.path()) {
            msg.push_str("\nboiler: ");
            msg.push_str(&line);
        }
    }
    msg
}

/// Files that a stopped `mutate` left changed, as `(file, journal)`. Skips live runs and files that
/// have their original text again.
pub fn stopped_mutations() -> Vec<(String, PathBuf)> {
    let mut left = Vec::new();
    for entry in fs::read_dir(".boiler_cache/mutate")
        .into_iter()
        .flatten()
        .flatten()
    {
        let journal = entry.path();
        let Ok(mut file) = fs::OpenOptions::new().read(true).write(true).open(&journal) else {
            continue;
        };
        let mut raw = String::new();
        if file.try_lock().is_err() || file.read_to_string(&mut raw).is_err() {
            continue;
        }
        let Ok(entry) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let field = |k: &str| entry.get(k).and_then(|v| v.as_str());
        if let (Some(path), Some(original)) = (field("path"), field("original")) {
            if fs::read_to_string(path).ok().as_deref() != Some(original) {
                left.push((path.to_string(), journal));
            }
        }
    }
    left
}

/// Restore one file from its `mutate` journal. `None` when a live run still owns the journal or it
/// is not readable. A file that changed since then stays as it is.
fn restore_mutation(journal: &Path) -> Option<String> {
    let mut file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(journal)
        .ok()?;
    // The system drops the lock of a killed process a moment after the kill.
    let mut tries = 0;
    while file.try_lock().is_err() {
        tries += 1;
        if tries > 20 {
            return None;
        }
        thread::sleep(Duration::from_millis(25));
    }
    let mut raw = String::new();
    file.read_to_string(&mut raw).ok()?;
    let entry: Value = serde_json::from_str(&raw).ok()?;
    let field = |k: &str| entry.get(k).and_then(|v| v.as_str());
    let (path, original, mutant) = (field("path")?, field("original")?, field("mutant")?);
    let now = fs::read_to_string(path).ok();
    if now.as_deref() == Some(mutant) {
        if let Err(e) = fs::write(path, original) {
            return Some(format!(
                "cannot restore {path}: {e}. The original text is in {}",
                journal.display()
            ));
        }
    } else if now.as_deref() != Some(original) {
        return Some(format!(
            "{path} changed after `mutate`, so it stays as it is. The original text is in {}",
            journal.display()
        ));
    }
    let _ = fs::remove_file(journal);
    Some(format!("restored {path} after `mutate`"))
}

/// Stop the process group that `pid` leads. Without such a group this does nothing. Windows has
/// no such groups: there it stops `pid` and what it started.
fn kill_group(pid: u32) {
    #[cfg(unix)]
    unsafe {
        libc::kill(-(pid as libc::pid_t), libc::SIGKILL);
    }
    #[cfg(not(unix))]
    stop_tree(pid);
}

/// What still runs in the process group that `pid` leads, as command lines, for the message after
/// a time limit. `own` is the command line of the leader: a subshell has the same one and is no
/// answer to "what hung". Empty where `ps` does not give this.
fn group_commands(pid: u32, own: &str) -> Vec<String> {
    let ps = Command::new("ps")
        .args(["-eo", "pgid=,pid=,args="])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let Ok(ps) = ps else {
        return Vec::new();
    };
    // `ps` prints a script of several lines as it is, or with `?` for each line end.
    let own = own.lines().next().unwrap_or(own);
    let text = String::from_utf8_lossy(&ps.stdout);
    let mut found: Vec<String> = Vec::new();
    for line in text.lines() {
        let mut parts = line.trim_start().splitn(2, char::is_whitespace);
        let (Some(group), Some(rest)) = (parts.next(), parts.next()) else {
            continue;
        };
        let args = rest.trim_start().split_once(char::is_whitespace);
        let Some((_, args)) = args.filter(|_| group.parse() == Ok(pid)) else {
            continue;
        };
        let args = args.trim();
        if args.starts_with(own) || found.iter().any(|f| f == args) {
            continue;
        }
        found.push(cut_command(args, 80));
    }
    found.truncate(3);
    found
}

fn cut_command(text: &str, max_chars: usize) -> String {
    match text.char_indices().nth(max_chars) {
        Some((cut, _)) => format!("{}...", &text[..cut]),
        None => text.to_string(),
    }
}

/// Stop `pid` and every process that it started, and return the command lines of those at the
/// ends of the tree: what the script waited for. This needs no process group, so a script on the
/// command line stays in the group of the terminal.
pub fn stop_tree(pid: u32) -> Vec<String> {
    #[cfg(not(unix))]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        Vec::new()
    }
    #[cfg(unix)]
    {
        let ps = Command::new("ps")
            .args(["-eo", "pid=,ppid=,args="])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        let text = ps.map(|p| String::from_utf8_lossy(&p.stdout).into_owned());
        let text = text.unwrap_or_default();
        // (pid, parent, command line)
        let all: Vec<(u32, u32, &str)> = text
            .lines()
            .filter_map(|line| {
                let (id, rest) = line.trim_start().split_once(char::is_whitespace)?;
                let (parent, args) = rest.trim_start().split_once(char::is_whitespace)?;
                Some((id.parse().ok()?, parent.parse().ok()?, args.trim()))
            })
            .collect();
        let mut tree = vec![pid];
        let mut running: Vec<String> = Vec::new();
        let mut at = 0;
        while at < tree.len() {
            let id = tree[at];
            let before = tree.len();
            tree.extend(all.iter().filter(|p| p.1 == id && p.0 != id).map(|p| p.0));
            if at > 0 && tree.len() == before {
                let own = all.iter().find(|p| p.0 == id);
                if let Some((_, _, args)) = own.filter(|p| !p.2.contains("<defunct>")) {
                    running.push(cut_command(args, 80));
                }
            }
            at += 1;
        }
        // The script first, so it does not go on when its command ends.
        for id in tree {
            unsafe {
                libc::kill(id as libc::pid_t, libc::SIGKILL);
            }
        }
        running.truncate(3);
        running
    }
}

/// Wait until both output pipes are at their end. A process that the script left behind can hold
/// them: at the time limit `at_limit` runs, and the result is `true`.
fn wait_for_output(
    ends: [&Receiver<std::io::Result<()>>; 2],
    limit: Option<Duration>,
    start: Instant,
    mut at_limit: impl FnMut(),
) -> bool {
    let mut held = false;
    for end in ends {
        // After a kill the pipes close at once, unless a process left the group.
        let left = limit.map(|l| {
            let left = l.saturating_sub(start.elapsed());
            left.max(Duration::from_millis(500))
        });
        if matches!(recv_or_cancel(end, left), Err(RecvTimeoutError::Timeout)) {
            at_limit();
            let _ = end.recv_timeout(Duration::from_millis(500));
            held = true;
        }
    }
    held
}

/// A time limit in seconds, where 0 means none.
pub fn time_limit(timeout_secs: u64) -> Option<Duration> {
    (timeout_secs > 0).then(|| Duration::from_secs(timeout_secs))
}

/// `before_kill` runs at the limit, while the processes are still there. A cancelled call ends
/// like one at its limit.
fn wait_with_timeout_then(
    mut child: Child,
    limit: Option<Duration>,
    before_kill: impl FnOnce(),
) -> Result<(i32, bool)> {
    let pid = child.id();
    let (tx, rx) = std::sync::mpsc::channel();
    let waiter = thread::spawn(move || {
        let _ = tx.send(child.wait());
    });
    match recv_or_cancel(&rx, limit) {
        Ok(res) => {
            let status = res?;
            let _ = waiter.join();
            Ok((status.code().unwrap_or(1), false))
        }
        Err(RecvTimeoutError::Timeout) => {
            before_kill();
            kill_group(pid);
            #[cfg(unix)]
            unsafe {
                libc::kill(pid as libc::pid_t, libc::SIGKILL);
            }
            let _ = waiter.join();
            Ok((124, true))
        }
        Err(RecvTimeoutError::Disconnected) => {
            let _ = waiter.join();
            Ok((1, false))
        }
    }
}

pub fn prepend_windows_dll_path(
    run_env: &mut Vec<(String, String)>,
    tc: &ToolchainInfo,
    extra_dirs: &[PathBuf],
) {
    #[cfg(windows)]
    {
        if !run_env.iter().any(|(k, _)| k.eq_ignore_ascii_case("PATH")) {
            let mut dirs: Vec<PathBuf> = vec![
                crate::setup::strip_windows_verbatim(tc.prelude_dir.clone()),
                crate::setup::strip_windows_verbatim(tc.sysroot_lib_dir.clone()),
            ];
            for d in extra_dirs {
                dirs.push(crate::setup::strip_windows_verbatim(d.clone()));
            }
            if let Some(cur) = env::var_os("PATH") {
                dirs.extend(env::split_paths(&cur));
            }
            if let Ok(joined) = env::join_paths(dirs) {
                run_env.push(("PATH".to_string(), joined.to_string_lossy().into_owned()));
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (run_env, tc, extra_dirs);
    }
}

/// On in the MCP server, which runs several calls at once.
pub static IN_SERVER: AtomicBool = AtomicBool::new(false);

/// For a program that can live long: in the MCP server, it gets only its own input and output. macOS
/// makes a pipe and closes it for other programs in two steps. A program that starts between them
/// gets a copy, and the call that reads this pipe waits for the end of the program.
pub fn without_other_pipes(cmd: &mut Command) -> &mut Command {
    #[cfg(target_os = "macos")]
    if IN_SERVER.load(Ordering::Relaxed) {
        unsafe {
            std::os::unix::process::CommandExt::pre_exec(cmd, || {
                // ponytail: files above 1024 stay, `proc_pidinfo` lists them if a server has so many.
                for fd in 3..1024 {
                    libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
                }
                Ok(())
            });
        }
    }
    cmd
}

pub fn execute_binary_with_env(
    bin_path: &Path,
    pass_args: &[String],
    timeout_secs: u64,
    max_output: usize,
    stdin_data: Option<Vec<u8>>,
    capture_output: bool,
    extra_env: &[(String, String)],
) -> Result<(i32, bool, String, String)> {
    let mut cmd = Command::new(bin_path);
    cmd.args(pass_args);
    for (k, v) in extra_env {
        cmd.env(k, v);
    }

    let need_pipe = capture_output || max_output > 0;
    if stdin_data.is_some() {
        cmd.stdin(Stdio::piped());
    }
    if need_pipe {
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    } else {
        cmd.stdout(Stdio::inherit()).stderr(Stdio::inherit());
    }
    without_other_pipes(&mut cmd);

    stop_if_cancelled()?;
    let limit = time_limit(timeout_secs);
    let exec_start = Instant::now();
    let mut child = cmd
        .spawn()
        .with_context(|| format!("failed to execute {}", bin_path.display()))?;
    let pid = child.id();
    let mut running = Vec::new();

    let t_in = if let Some(bytes) = stdin_data {
        let mut stdin_pipe = child.stdin.take().unwrap();
        Some(thread::spawn(move || {
            let _ = stdin_pipe.write_all(&bytes);
        }))
    } else {
        None
    };

    if !need_pipe {
        let (code, timed_out) = wait_with_timeout_then(child, limit, || running = stop_tree(pid))?;
        if let Some(h) = t_in {
            let _ = h.join();
        }
        if timed_out {
            eprintln!("{}", timeout_message_for(timeout_secs, &running));
        }
        return Ok((code, timed_out, String::new(), String::new()));
    }

    let (out_buf, out_end) = read_in_background(child.stdout.take().unwrap());
    let (err_buf, err_end) = read_in_background(child.stderr.take().unwrap());

    let (mut code, mut timed_out) =
        wait_with_timeout_then(child, limit, || running = stop_tree(pid))?;
    if wait_for_output([&out_end, &err_end], limit, exec_start, || {}) {
        (code, timed_out) = (124, true);
    }
    let out_bytes = truncate_and_save(&out_buf.lock().unwrap(), max_output);
    let err_bytes = truncate_and_save(&err_buf.lock().unwrap(), max_output);

    if capture_output {
        let mut stderr_s = String::from_utf8_lossy(&err_bytes).into_owned();
        if timed_out {
            if !stderr_s.is_empty() && !stderr_s.ends_with('\n') {
                stderr_s.push('\n');
            }
            stderr_s.push_str(&timeout_message_for(timeout_secs, &running));
        }
        return Ok((
            code,
            timed_out,
            String::from_utf8_lossy(&out_bytes).into_owned(),
            stderr_s,
        ));
    }

    let _ = std::io::stdout().write_all(&out_bytes);
    let _ = std::io::stderr().write_all(&err_bytes);
    if timed_out {
        eprintln!("{}", timeout_message_for(timeout_secs, &running));
    }
    Ok((code, timed_out, String::new(), String::new()))
}

#[allow(dead_code)]
pub fn execute_binary(
    bin_path: &Path,
    pass_args: &[String],
    timeout_secs: u64,
    max_output: usize,
    stdin_data: Option<Vec<u8>>,
    capture_output: bool,
) -> Result<(i32, bool, String, String)> {
    execute_binary_with_env(
        bin_path,
        pass_args,
        timeout_secs,
        max_output,
        stdin_data,
        capture_output,
        &[],
    )
}

pub fn validate_tool_name(name: &str) -> Result<()> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        bail!("invalid tool name `{name}` (use alphanumeric, '-', or '_')");
    }
    Ok(())
}

pub(crate) fn allocate_telemetry_file() -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    env::temp_dir().join(format!("boiler_tel_{}_{seq}.json", std::process::id()))
}

pub(crate) fn read_and_remove_telemetry(path: &Path) -> (usize, usize) {
    let mut input_bytes = 0usize;
    let mut files_read = 0usize;
    if let Ok(txt) = fs::read_to_string(path) {
        if let Ok(v) = serde_json::from_str::<Value>(&txt) {
            input_bytes = v.get("input_bytes").and_then(|n| n.as_u64()).unwrap_or(0) as usize;
            files_read = v.get("files_read").and_then(|n| n.as_u64()).unwrap_or(0) as usize;
        }
    }
    let _ = fs::remove_file(path);
    (input_bytes, files_read)
}

/// Read the bytes the run took from files and record its `run` event. Nothing is compacted here,
/// so output before and after are the same size; `out_b` is `None` when the output went straight
/// to the terminal and was not measured. `<mcp>` runs are recorded by the MCP handler once it has
/// compacted the output. Returns the bytes read.
fn record_run_gain(
    tel_path: &Option<PathBuf>,
    cache_root: &Path,
    label: &str,
    out_b: Option<usize>,
    total_ms: f64,
    cache_hit: bool,
) -> usize {
    let Some(tp) = tel_path else {
        return 0;
    };
    let (input_bytes, _) = read_and_remove_telemetry(tp);
    if label != "<mcp>" {
        crate::compact::record_gain_event(
            cache_root,
            "run",
            label,
            input_bytes,
            out_b.map(|b| (b, b)),
            total_ms,
            cache_hit,
        );
    }
    input_bytes
}

pub fn run_snippet(opts: RunOptions) -> Result<RunResult> {
    check_safety_policy(&opts.code, opts.read_only, opts.no_net, opts.dry_run)?;
    let total_start = Instant::now();
    let offline = env::var("BOILER_OFFLINE").ok().as_deref() == Some("1");
    let pack_names = merge_pack_names(&opts.packs, &opts.code)?;
    let resolved_packs = resolve_packs_for_run(&pack_names, offline)?;
    let (wrapped_code, header_lines) = wrap_snippet_with_packs(&opts.code, &resolved_packs);
    let cache_root = PathBuf::from(".boiler_cache");
    let tc = resolve_toolchain(&cache_root)?;
    let prelude_fp = prelude_fingerprint(&tc.prelude_dir);
    let packs_fp: String = resolved_packs
        .iter()
        .map(|p| format!("{}:{}", p.crate_ident, p.fingerprint))
        .collect::<Vec<_>>()
        .join(",");
    let resolved_backend = opts.backend.resolve(opts.release, &tc);
    let mode_tag = match (opts.release, resolved_backend) {
        (true, _) => "release",
        (false, Backend::Cranelift) => "fast_cranelift",
        (false, Backend::Llvm | Backend::Auto) => "fast",
    };
    let salt = local_cache_salt(&tc.prelude_dir);
    let hash = fnv1a_64(
        format!("{mode_tag}\n{prelude_fp}\n{salt}\n{packs_fp}\n{wrapped_code}").as_bytes(),
    );

    let src_dir = cache_root.join("src");
    let bin_dir = cache_root.join("bins");
    fs::create_dir_all(&src_dir)?;
    fs::create_dir_all(&bin_dir)?;

    let bin_path = if cfg!(windows) {
        bin_dir.join(format!("{hash}.exe"))
    } else {
        bin_dir.join(&hash)
    };
    let src_path = src_dir.join(format!("{hash}.rs"));

    let cache_hit = !opts.no_cache && bin_path.exists();
    let mut healed = false;
    let mut compile_ms = 0.0f64;
    let mut heal_ms = 0.0f64;

    if !cache_hit {
        let (c_ms, was_healed, h_ms) = compile_with_auto_heal(
            &src_path,
            &bin_path,
            &wrapped_code,
            &opts.display_name,
            header_lines,
            opts.release,
            opts.auto_heal,
            opts.backend,
            &tc,
            &resolved_packs,
            EmitKind::Bin,
        )?;
        compile_ms = c_ms;
        healed = was_healed;
        heal_ms = h_ms;
    }

    if let Some(tool_name) = &opts.save_as {
        let saved_code = if pack_names.is_empty()
            || !crate::packs::extract_pack_directives(&opts.code).is_empty()
            || opts.packs.is_empty()
        {
            opts.code.clone()
        } else {
            format!("// boiler:pack {}\n{}", pack_names.join(", "), opts.code)
        };
        crate::tools::save_tool(
            tool_name,
            opts.save_scope.unwrap_or(ToolScope::Local),
            Some(&saved_code),
            opts.save_desc.as_deref(),
            &opts.save_tags,
            opts.save_usage.as_deref(),
            opts.release,
            Some(&bin_path),
        )?;
    }

    // Start a temporary loopback Local Code Mode bridge for CLI runs when upstreams exist.
    let mut _scoped_bridge: Option<(
        crate::upstreams::BridgeServer,
        crate::upstreams::RunBridgeGuard,
    )> = None;
    let mut run_env = opts.extra_env;
    let has_bridge_already = run_env.iter().any(|(k, _)| k == "BOILER_BRIDGE_URL")
        || env::var("BOILER_BRIDGE_URL").is_ok();
    if !has_bridge_already && crate::upstreams::has_configured_upstreams() {
        let mgr = std::sync::Arc::new(std::sync::Mutex::new(
            crate::upstreams::UpstreamManager::from_env(),
        ));
        let srv = crate::upstreams::BridgeServer::start(mgr)?;
        let guard = srv.mint_run_env(crate::upstreams::DEFAULT_MAX_CALLS_PER_RUN);
        run_env = guard.env_vars();
        _scoped_bridge = Some((srv, guard));
    }

    let pack_rpath_dirs: Vec<PathBuf> =
        resolved_packs.iter().map(|p| p.rpath_dir.clone()).collect();
    prepend_windows_dll_path(&mut run_env, &tc, &pack_rpath_dirs);

    if opts.read_only {
        run_env.push(("BOILER_READ_ONLY".to_string(), "1".to_string()));
    }
    if opts.no_net {
        run_env.push(("BOILER_NO_NET".to_string(), "1".to_string()));
    }
    if opts.dry_run {
        run_env.push(("BOILER_DRY_RUN".to_string(), "1".to_string()));
    }

    let track_gain = opts.display_name != "<doctor>"
        && opts.display_name != "<mem-sql>"
        && env::var("BOILER_NO_GAIN").as_deref() != Ok("1");
    let tel_path = track_gain.then(allocate_telemetry_file);
    if let Some(ref tp) = tel_path {
        if !run_env.iter().any(|(k, _)| k == "BOILER_TELEMETRY_FILE") {
            run_env.push((
                "BOILER_TELEMETRY_FILE".to_string(),
                tp.to_string_lossy().into_owned(),
            ));
        }
    }

    let sandboxed = sandboxed_argv(
        &bin_path,
        &opts.args,
        opts.read_only || opts.dry_run,
        opts.no_net,
        tel_path.as_deref(),
    );
    let (exec_path, exec_args): (&Path, &[String]) = match &sandboxed {
        Some((prog, argv)) => (prog, argv),
        None => (&bin_path, &opts.args),
    };

    let exec_start = Instant::now();
    let (exit_code, timed_out, stdout, stderr) = execute_binary_with_env(
        exec_path,
        exec_args,
        opts.timeout_secs,
        opts.max_output,
        opts.stdin_data,
        opts.capture_output,
        &run_env,
    )?;
    let exec_ms = exec_start.elapsed().as_secs_f64() * 1000.0;
    let total_ms = total_start.elapsed().as_secs_f64() * 1000.0;

    // Without capture the child writes to the terminal itself (so it still sees a TTY and its
    // stdout/stderr interleave as written): its output size is unknown, not zero.
    let input_bytes = record_run_gain(
        &tel_path,
        &cache_root,
        &opts.display_name,
        opts.capture_output.then_some(stdout.len()),
        total_ms,
        cache_hit,
    );

    Ok(RunResult {
        exit_code,
        stdout,
        stderr,
        cache_hit,
        healed,
        timed_out,
        compile_ms,
        heal_ms,
        exec_ms,
        total_ms,
        input_bytes,
    })
}

pub fn run_snippet_warm(
    opts: RunOptions,
    worker: &mut crate::worker::WarmWorker,
) -> Result<RunResult> {
    check_safety_policy(&opts.code, opts.read_only, opts.no_net, opts.dry_run)?;
    if !worker.is_available()
        || opts.save_as.is_some()
        || opts.read_only
        || opts.no_net
        || opts.dry_run
        // Do not wait for the run of someone else.
        || (!crate::packs::uses_mem(&opts.packs, &opts.code) && worker.is_busy())
    {
        return run_snippet(opts);
    }
    if let Err(e) = worker.ensure_started() {
        crate::worker::note_fallback(&e);
        return run_snippet(opts);
    }
    let total_start = Instant::now();
    let offline = env::var("BOILER_OFFLINE").ok().as_deref() == Some("1");
    let pack_names = merge_pack_names(&opts.packs, &opts.code)?;
    let resolved_packs = resolve_packs_for_run(&pack_names, offline)?;
    let Some((wrapped_code, header_lines)) = wrap_snippet_cdylib(&opts.code, &resolved_packs)
    else {
        return run_snippet(opts);
    };

    let cache_root = PathBuf::from(".boiler_cache");
    let tc = resolve_toolchain(&cache_root)?;
    let prelude_fp = prelude_fingerprint(&tc.prelude_dir);
    let packs_fp: String = resolved_packs
        .iter()
        .map(|p| format!("{}:{}", p.crate_ident, p.fingerprint))
        .collect::<Vec<_>>()
        .join(",");
    let resolved_backend = opts.backend.resolve(opts.release, &tc);
    let mode_tag = match (opts.release, resolved_backend) {
        (true, _) => "release",
        (false, Backend::Cranelift) => "fast_cranelift",
        (false, Backend::Llvm | Backend::Auto) => "fast",
    };
    let hash = fnv1a_64(
        format!(
            "cdylib\n{mode_tag}\n{prelude_fp}\n{}\n{packs_fp}\n{wrapped_code}",
            local_cache_salt(&tc.prelude_dir)
        )
        .as_bytes(),
    );

    let src_dir = cache_root.join("src");
    let dylib_dir = cache_root.join("dylibs");
    let obj_dir = cache_root.join("objs");
    fs::create_dir_all(&src_dir)?;
    fs::create_dir_all(&dylib_dir)?;

    let mut _scoped_bridge: Option<(
        crate::upstreams::BridgeServer,
        crate::upstreams::RunBridgeGuard,
    )> = None;
    let mut run_env = opts.extra_env;
    let has_bridge_already = run_env.iter().any(|(k, _)| k == "BOILER_BRIDGE_URL")
        || env::var("BOILER_BRIDGE_URL").is_ok();
    if !has_bridge_already && crate::upstreams::has_configured_upstreams() {
        let mgr = std::sync::Arc::new(std::sync::Mutex::new(
            crate::upstreams::UpstreamManager::from_env(),
        ));
        let srv = crate::upstreams::BridgeServer::start(mgr)?;
        let guard = srv.mint_run_env(crate::upstreams::DEFAULT_MAX_CALLS_PER_RUN);
        run_env.extend(guard.env_vars());
        _scoped_bridge = Some((srv, guard));
    }

    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let stdin_str = opts
        .stdin_data
        .as_deref()
        .map(|b| String::from_utf8_lossy(b).into_owned());

    let track_gain = opts.display_name != "<doctor>"
        && opts.display_name != "<mem-sql>"
        && env::var("BOILER_NO_GAIN").as_deref() != Ok("1");
    let tel_path = track_gain.then(allocate_telemetry_file);
    if let Some(ref tp) = tel_path {
        if !run_env.iter().any(|(k, _)| k == "BOILER_TELEMETRY_FILE") {
            run_env.push((
                "BOILER_TELEMETRY_FILE".to_string(),
                tp.to_string_lossy().into_owned(),
            ));
        }
    }

    let try_obj_jit = cfg!(all(target_os = "macos", target_arch = "aarch64"))
        && env::var("BOILER_NO_JIT").as_deref() != Ok("1");

    if try_obj_jit {
        fs::create_dir_all(&obj_dir)?;
        let obj_path = obj_dir.join(format!("{hash}.o"));
        let src_path = src_dir.join(format!("{hash}_obj.rs"));
        let obj_cache_hit = !opts.no_cache && obj_path.exists();
        let mut obj_healed = false;
        let mut obj_compile_ms = 0.0f64;
        let mut obj_heal_ms = 0.0f64;

        if !obj_cache_hit {
            let (c_ms, was_healed, h_ms) = compile_with_auto_heal(
                &src_path,
                &obj_path,
                &wrapped_code,
                &opts.display_name,
                header_lines,
                opts.release,
                opts.auto_heal,
                opts.backend,
                &tc,
                &resolved_packs,
                EmitKind::Obj,
            )?;
            obj_compile_ms = c_ms;
            obj_healed = was_healed;
            obj_heal_ms = h_ms;
        }

        let abs_obj = fs::canonicalize(&obj_path).unwrap_or(obj_path);
        let pack_libs: Vec<&Path> = resolved_packs
            .iter()
            .map(|p| p.dylib_path.as_path())
            .collect();
        let mut resp = worker.run_obj(
            &abs_obj,
            &pack_libs,
            &cwd,
            &opts.args,
            stdin_str.as_deref(),
            &run_env,
            opts.no_cache,
            opts.timeout_secs,
            opts.max_output,
        )?;
        if !resp.jit_unsupported {
            resp.stderr = remap_panic_locations(&resp.stderr, &opts.display_name, header_lines);
            let timed_out = resp.exit_code == 124 && resp.stderr.contains("timed out");
            if !opts.capture_output {
                let _ = std::io::stdout().write_all(resp.stdout.as_bytes());
                let _ = std::io::stderr().write_all(resp.stderr.as_bytes());
            }
            let total_ms = total_start.elapsed().as_secs_f64() * 1000.0;
            let input_bytes = record_run_gain(
                &tel_path,
                &cache_root,
                &opts.display_name,
                Some(resp.stdout.len()),
                total_ms,
                obj_cache_hit,
            );
            return Ok(RunResult {
                exit_code: resp.exit_code,
                stdout: if opts.capture_output {
                    resp.stdout
                } else {
                    String::new()
                },
                stderr: if opts.capture_output {
                    resp.stderr
                } else {
                    String::new()
                },
                cache_hit: obj_cache_hit,
                healed: obj_healed,
                timed_out,
                compile_ms: obj_compile_ms,
                heal_ms: obj_heal_ms,
                exec_ms: resp.exec_ms,
                total_ms,
                input_bytes,
            });
        }
    }

    let dylib_ext = if cfg!(target_os = "macos") {
        "dylib"
    } else if cfg!(target_os = "windows") {
        "dll"
    } else {
        "so"
    };
    let dylib_path = dylib_dir.join(format!("{hash}.{dylib_ext}"));
    let src_path = src_dir.join(format!("{hash}.rs"));

    let cache_hit = !opts.no_cache && dylib_path.exists();
    let mut healed = false;
    let mut compile_ms = 0.0f64;
    let mut heal_ms = 0.0f64;

    if !cache_hit {
        let (c_ms, was_healed, h_ms) = compile_with_auto_heal(
            &src_path,
            &dylib_path,
            &wrapped_code,
            &opts.display_name,
            header_lines,
            opts.release,
            opts.auto_heal,
            opts.backend,
            &tc,
            &resolved_packs,
            EmitKind::Cdylib,
        )?;
        compile_ms = c_ms;
        healed = was_healed;
        heal_ms = h_ms;
    }

    let abs_dylib = fs::canonicalize(&dylib_path).unwrap_or(dylib_path);
    let mut resp = worker.run_dylib(
        &abs_dylib,
        &cwd,
        &opts.args,
        stdin_str.as_deref(),
        &run_env,
        opts.timeout_secs,
        opts.max_output,
    )?;
    resp.stderr = remap_panic_locations(&resp.stderr, &opts.display_name, header_lines);
    let timed_out = resp.exit_code == 124 && resp.stderr.contains("timed out");
    if !opts.capture_output {
        let _ = std::io::stdout().write_all(resp.stdout.as_bytes());
        let _ = std::io::stderr().write_all(resp.stderr.as_bytes());
    }
    let total_ms = total_start.elapsed().as_secs_f64() * 1000.0;
    let input_bytes = record_run_gain(
        &tel_path,
        &cache_root,
        &opts.display_name,
        Some(resp.stdout.len()),
        total_ms,
        cache_hit,
    );

    Ok(RunResult {
        exit_code: resp.exit_code,
        stdout: if opts.capture_output {
            resp.stdout
        } else {
            String::new()
        },
        stderr: if opts.capture_output {
            resp.stderr
        } else {
            String::new()
        },
        cache_hit,
        healed,
        timed_out,
        compile_ms,
        heal_ms,
        exec_ms: resp.exec_ms,
        total_ms,
        input_bytes,
    })
}

/// Execute a Python snippet or `.py` file via `python3` or `uv run --with ...`.
#[allow(clippy::too_many_arguments)]
pub fn run_python_snippet(
    code_or_file: &str,
    is_inline: bool,
    packages: &[String],
    pass_args: &[String],
    timeout_secs: u64,
    max_output: usize,
    stdin_data: Option<Vec<u8>>,
    capture_output: bool,
) -> Result<RunResult> {
    let mut cmd = if packages.is_empty() {
        let mut c = Command::new("python3");
        if is_inline {
            c.arg("-c").arg(code_or_file);
        } else {
            c.arg(code_or_file);
        }
        c
    } else {
        let uv_bin = env::var("BOILER_UV_BIN")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "uv".to_string());
        let mut c = Command::new(&uv_bin);
        c.arg("run").arg("--no-project");
        for pkg in packages {
            let trimmed = pkg.trim();
            if !trimmed.is_empty() {
                c.arg("--with").arg(trimmed);
            }
        }
        c.arg("python");
        if is_inline {
            c.arg("-c").arg(code_or_file);
        } else {
            c.arg(code_or_file);
        }
        c
    };

    cmd.args(pass_args);
    run_foreign(cmd, timeout_secs, max_output, stdin_data, capture_output)
}

/// Run a shell script with `bash` (or `sh` where there is none) and `pipefail`, so a failing part
/// of a pipeline is not hidden. `$1`... are `pass_args`. The second value says which command
/// failed (see `failed_command_note`). The third is true when the exit code is no failure (see
/// `ends_with_answer`).
pub fn run_shell_snippet(
    code: &str,
    pass_args: &[String],
    timeout_secs: u64,
    max_output: usize,
    stdin_data: Option<Vec<u8>>,
) -> Result<(RunResult, Option<String>, bool)> {
    let failed_file = env::temp_dir().join(format!(
        "boiler_failed_{}_{}",
        std::process::id(),
        TEMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let has_bash = Command::new("bash")
        .args(["-c", "exit 0"])
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|o| o.status.success());
    let mut traps = String::new();
    let mut cmd = if has_bash {
        // The traps stand on the first line of the script, so they move no line numbers. Each
        // adds its name, the exit code, line, subshell level, options, exit codes of the pipe,
        // bash version, function and command, with a zero byte at the end.
        let quote = |s: &str| format!("'{}'", s.replace('\'', r"'\''"));
        let file = failed_file.to_string_lossy().replace('\\', "/");
        let trap = |on: &str| {
            let record = format!(
                r#"{{ printf '{on}\n%s\n%s\n%s\n%s\n%s\n%s\n%s\n%s\0' "$?" "$LINENO" "$BASH_SUBSHELL" "$-" "${{PIPESTATUS[*]}}" "$BASH_VERSINFO" "${{FUNCNAME:-}}" "$BASH_COMMAND" >>{}; }} 2>/dev/null"#,
                quote(&file)
            );
            format!("trap {} {on}; ", quote(&record))
        };
        // In bash 3 the ERR trap overwrites `PIPESTATUS`, so a script that reads it gets none.
        if !code.contains("PIPESTATUS") {
            traps = trap("ERR") + "set -E; ";
        }
        // Without a trap for its end, bash 3 replaces itself with the last command and runs no
        // ERR trap.
        traps += &trap("EXIT");
        let mut c = Command::new("bash");
        c.args(["-o", "pipefail", "-c", &(traps.clone() + code), "bash"]);
        c
    } else {
        let mut c = Command::new("sh");
        let pipefail = "(set -o pipefail) 2>/dev/null && set -o pipefail";
        c.args(["-c", &format!("{pipefail}\n{code}"), "sh"]);
        c
    };
    cmd.args(pass_args);
    let res = run_foreign(cmd, timeout_secs, max_output, stdin_data, true);
    let failed = last_failures(&failed_file).unwrap_or_default();
    let _ = fs::remove_file(&failed_file);
    let mut res = res?;
    // Bash shows the whole line of a syntax error.
    res.stderr = res.stderr.replacen(&traps, "", 1);
    if res.timed_out {
        return Ok((res, None, false));
    }
    let (end, mut failed): (Vec<_>, Vec<_>) = failed
        .split('\0')
        .filter_map(ShellFailure::parse)
        .partition(|f| f.at_exit);
    // Bash reports a failure in a function again for the call of the function.
    failed.dedup_by(|b, a| a.in_function && (b.command, b.status) == (a.command, a.status));
    let script = shell_commands(code);
    let means = [
        (SEARCHES, "the last search found no match"),
        (COMPARISONS, "the files differ"),
    ];
    let means = means.iter().find(|(programs, _)| {
        ends_with_answer(programs, &script, &failed, end.last(), res.exit_code)
    });
    let no_failure = means.is_some();
    let note = match (res.exit_code, means) {
        (0, _) => hidden_failure_note(code, &script, &failed),
        (1, Some((_, means))) => Some(format!(
            "[boiler note: exit 1 only means that {means}, so this run is no error]"
        )),
        (_, Some(_)) => None,
        (exit, None) => {
            let last = failed.last();
            // The ERR trap does not see `[[ ... ]]` in bash 3, and never a command before `&&`.
            let unseen = end.last().filter(|f| {
                let mut pipes = pipes_with(&script, f.command).into_iter();
                f.status == exit
                    && last.is_none_or(|seen| seen.command != f.command)
                    && !f.command.starts_with("exit")
                    && pipes.any(|(_, at)| closed_by(&script, at).is_some())
            });
            let failed = unseen.or(last);
            failed.and_then(|f| failed_command_note(code, &script, f, exit))
        }
    };
    Ok((res, note, no_failure))
}

/// The end of the file that the traps wrote. A long loop can write very many failures, and the
/// last ones are enough.
fn last_failures(file: &Path) -> std::io::Result<String> {
    use std::io::{Read, Seek, SeekFrom};
    const MAX: u64 = 64 * 1024;
    let mut f = fs::File::open(file)?;
    let skip = f.metadata()?.len().saturating_sub(MAX);
    f.seek(SeekFrom::Start(skip))?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    Ok(match text.split_once('\0') {
        // The first one is cut.
        Some((_, rest)) if skip > 0 => rest.to_string(),
        _ => text.into_owned(),
    })
}

/// The commands of a script, each with the sign behind it: `|`, `&` for `&&`, `!` for `||`, a
/// bracket, or `;` for all others. They have no quoted text (see `shell_skeleton`) and no words
/// such as `do` in front. `$(...)` is a part of its command.
fn shell_commands(code: &str) -> Vec<(String, char)> {
    let bare = |cmd: &str| {
        let front = [
            "do", "then", "else", "elif", "if", "while", "until", "time", "{",
        ];
        let words = cmd.split_whitespace().skip_while(|w| front.contains(w));
        words.collect::<Vec<_>>().join(" ")
    };
    let text = crate::inline::shell_skeleton(code) + "\n";
    let mut chars = text.chars().peekable();
    let mut all = Vec::new();
    let (mut cmd, mut depth) = (String::new(), 0);
    while let Some(c) = chars.next() {
        match c {
            '(' if depth > 0 || cmd.ends_with(['$', '<', '>']) => depth += 1,
            ')' if depth > 0 => depth -= 1,
            // `2>&1` and `&>file`
            '&' if cmd.ends_with(['<', '>']) || chars.peek() == Some(&'>') => {}
            '|' | '&' | ';' | '\n' | '(' | ')' if depth == 0 => {
                let sign = match c {
                    '|' if chars.next_if_eq(&'|').is_some() => '!',
                    '&' if chars.next_if_eq(&'&').is_some() => '&',
                    '&' | '\n' => ';',
                    _ => c,
                };
                if c == '|' {
                    chars.next_if_eq(&'&');
                }
                let cmd = std::mem::take(&mut cmd);
                // A line can end behind `|` and `&&`.
                if sign != ';' || !cmd.trim().is_empty() {
                    all.push((bare(&cmd), sign));
                }
                continue;
            }
            _ => {}
        }
        cmd.push(c);
    }
    all
}

/// The first and the last command of each pipe in `script` that has `command` in it.
fn pipes_with(script: &[(String, char)], command: &str) -> Vec<(usize, usize)> {
    // Bash writes the command with other spaces, and bash 3 has its own way for `&>`.
    let packed = |s: &str| s.split_whitespace().collect::<String>().replace("&>", ">&");
    let wanted = packed(&crate::inline::shell_skeleton(command));
    let found = (0..script.len()).filter(|&at| packed(&script[at].0) == wanted);
    let pipe = |at: usize| {
        let before = (0..at).rev().take_while(|&i| script[i].1 == '|');
        let last = (at..script.len()).find(|&i| script[i].1 != '|');
        (before.last().unwrap_or(at), last.unwrap_or(at))
    };
    found.map(pipe).collect()
}

/// What closes loops, branches and brackets behind the command `at`. `None` when another command
/// can run after `at` failed.
fn closed_by(script: &[(String, char)], at: usize) -> Option<Vec<&str>> {
    let mut words = Vec::new();
    // A command behind `&&` does not run after a failure.
    let mut skipped = true;
    for (cmd, sign) in &script[at..] {
        let first = cmd.split(' ').next().unwrap_or("");
        let redirect = first.trim_start_matches(|c: char| c.is_ascii_digit());
        if !skipped {
            let closes = matches!(first, "" | "done" | "fi" | "esac" | "}");
            if !closes && !redirect.starts_with(['<', '>']) || *sign == '|' {
                return None;
            }
            words.push(first);
        }
        match sign {
            '(' | '!' => return None,
            ')' => words.push(")"),
            _ => {}
        }
        skipped = matches!(sign, '&' | '|');
    }
    Some(words)
}

/// What a trap of `run_shell_snippet` wrote: about a command that failed, or at the end of the
/// script about the last command.
struct ShellFailure<'a> {
    at_exit: bool,
    status: i32,
    line_no: usize,
    in_subshell: bool,
    stops: bool,
    /// The exit code of each part of the pipe.
    pipe: Vec<&'a str>,
    version: u32,
    in_function: bool,
    command: &'a str,
}

impl<'a> ShellFailure<'a> {
    fn parse(record: &'a str) -> Option<Self> {
        let mut parts = record.splitn(9, '\n');
        let mut next = || parts.next();
        Some(Self {
            at_exit: next()? == "EXIT",
            status: next()?.parse().ok()?,
            line_no: next()?.parse().ok()?,
            in_subshell: next()? != "0",
            stops: next()?.contains('e'),
            pipe: next()?.split(' ').collect(),
            version: next()?.parse().ok()?,
            in_function: !next()?.is_empty(),
            command: Some(next()?.trim()).filter(|c| !c.is_empty())?,
        })
    }

    /// The line of the script (from 0) with the command.
    fn line_in(&self, lines: &[&str]) -> Option<usize> {
        let has = |at: usize| lines.get(at).is_some_and(|l| l.contains(self.command));
        // Bash 3 counts the lines of `-c` from 0, and in a function it gives the line where the
        // function starts. So the text decides, and the number only between equal lines.
        let hint = match self.version {
            _ if self.at_exit => None,
            0..=3 if self.in_function => None,
            0..=3 => Some(self.line_no),
            _ => self.line_no.checked_sub(1),
        };
        if hint.is_some_and(has) {
            return hint;
        }
        let mut same = (0..lines.len()).filter(|&at| has(at));
        same.next().filter(|_| same.next().is_none())
    }

    /// `line 3: ` and the command, for a note.
    fn place(&self, lines: &[&str]) -> String {
        // The source line shows a whole pipe, `BASH_COMMAND` only its last part.
        let at = self.line_in(lines);
        let first = self.command.lines().next().unwrap_or(self.command);
        let shown = cut_command(at.map_or(first, |at| lines[at].trim()), 120);
        let line = at.map_or(String::new(), |at| format!("line {}: ", at + 1));
        format!("{line}`{shown}` (exit {})", self.status)
    }

    /// True when each failed part of the pipe is one of `programs` with exit 1 (nothing found), or
    /// was stopped by a reader such as `head` (141). What is not clear is false.
    fn is_only(&self, script: &[(String, char)], programs: &[&str]) -> bool {
        let program = |part: &str| {
            let mut words = part
                .split_whitespace()
                .skip_while(|w| w.contains('=') || matches!(*w, "env" | "time"));
            let word = words.next().unwrap_or("");
            let name = word.rsplit('/').next().unwrap_or("");
            match name {
                "git" => words.next().unwrap_or("").to_string(),
                _ => name.to_string(),
            }
        };
        let is_quiet = |&(first, last): &(usize, usize)| {
            let parts = &script[first..=last];
            let mut codes = parts.iter().zip(&self.pipe);
            // Behind `||` the command runs only because another one failed.
            let after_failure = first > 0 && script[first - 1].1 == '!';
            !after_failure
                && parts.len() == self.pipe.len()
                && codes.all(|((part, _), code)| match *code {
                    "0" | "141" => true,
                    "1" => programs.contains(&program(part).as_str()),
                    _ => false,
                })
        };
        let pipes = pipes_with(script, self.command);
        !pipes.is_empty() && pipes.iter().all(is_quiet)
    }
}

const SEARCHES: &[&str] = &["grep", "egrep", "fgrep", "zgrep", "rg", "pgrep"];
const COMPARISONS: &[&str] = &["diff", "cmp"];

/// True when the exit code comes from one of `programs`, a search that found nothing or a
/// comparison that found a difference, or from a pipe that a reader such as `head` closed early.
/// Exit 1 of any other command, also in a pipe before `grep`, is a failure. `end` is what the trap
/// at the end of the script wrote.
fn ends_with_answer(
    programs: &[&str],
    script: &[(String, char)],
    failed: &[ShellFailure],
    end: Option<&ShellFailure>,
    exit: i32,
) -> bool {
    let is_answer = |f: &&ShellFailure| f.status == exit && f.is_only(script, programs);
    let in_main = failed.iter().rfind(|f| !f.in_subshell);
    let last = match end {
        // Bash 3 loses the codes of the pipe when the ERR trap runs, but that trap wrote them.
        Some(e) if e.pipe.iter().all(|code| *code == "0") => {
            in_main.filter(|f| f.command == e.command)
        }
        Some(e) => Some(e),
        // The script has its own trap for its end.
        None => failed.last(),
    };
    let ends_script = last.filter(is_answer).is_some_and(|f| {
        let at = pipes_with(script, f.command).last().map_or(0, |p| p.1);
        // With `set -e` a failure ends the loop.
        let stopped = |words: &[&str]| f.stops && script[at].1 != '&' && words.contains(&"done");
        closed_by(script, at).is_some_and(|w| w.is_empty() || end.is_some() && !stopped(&w))
    });
    // Bash does not name a command in brackets at the end of the script. The ERR trap does, but
    // then the command must stand in the script only once, and in no loop.
    let inner = failed.iter().rfind(|f| f.in_subshell).filter(is_answer);
    let ends_brackets = inner.is_some_and(|f| match pipes_with(script, f.command)[..] {
        [(_, at)] => {
            closed_by(script, at).is_some_and(|w| w.contains(&")") && !w.contains(&"done"))
        }
        _ => false,
    });
    ends_script || ends_brackets
}

/// Name a command that failed in the middle of a script with exit code 0. `None` for searches and
/// comparisons, and when the script itself handles the failure.
fn hidden_failure_note(
    code: &str,
    script: &[(String, char)],
    failed: &[ShellFailure],
) -> Option<String> {
    let lines: Vec<&str> = code.lines().collect();
    let word = regex::Regex::new(r"\b(?:e|f|z|p)?grep\b|\brg\b|\bdiff\b|\bcmp\b").ok()?;
    let checks: &[&str] = &["test", "[", "[[", "pkill", "which", "type", "command"];
    let quiet = [SEARCHES, COMPARISONS, checks].concat();
    // A loop or brackets in a pipe: what failed in them left its own record.
    let groups = [&quiet[..], &["done", "fi", "esac", "}", ""]].concat();
    let expected = |at: usize| {
        let f = &failed[at];
        let inner = failed[..at].iter().rfind(|f| f.in_subshell);
        let quiet = match inner.is_some_and(|f| f.is_only(script, &quiet)) {
            true => &groups,
            false => &quiet,
        };
        // A failure in `$(...)` counts when the whole command fails too, and not when the script
        // handles it, as in `x=$(cmd) || x=none`. And `wait` gives a code above 128 for a program
        // that a signal stopped, mostly the `kill` of the script.
        let stopped = f.status > 128 && f.command.split(' ').next() == Some("wait");
        if f.in_subshell || stopped {
            return true;
        }
        let at = f.line_in(&lines);
        let line = at.map_or(f.command, |at| lines[at]);
        // `x=$(grep ...)` and the like: too unclear for a note.
        let unclear = f.status == 1 && line.contains(['(', '{', '`']) && word.is_match(line);
        let asked = at.is_some_and(|at| lines[at..].iter().take(2).any(|l| l.contains("$?")));
        f.status == 141 || unclear || asked || f.is_only(script, quiet)
    };
    let at = (0..failed.len()).rfind(|&at| !expected(at))?;
    Some(format!(
        "[boiler note: exit 0, but a command before the end failed: {}]",
        failed[at].place(&lines)
    ))
}

/// Name the command that failed last in a shell script, from what its ERR trap wrote. `None` when
/// the script ended with another exit code, because then the command was not the reason.
fn failed_command_note(
    code: &str,
    script: &[(String, char)],
    failed: &ShellFailure,
    exit_code: i32,
) -> Option<String> {
    if failed.status != exit_code {
        return None;
    }
    let lines: Vec<&str> = code.lines().collect();
    let mut note = format!(
        "[boiler note: the last command that failed was {}",
        failed.place(&lines)
    );
    let is_last = pipes_with(script, failed.command)
        .last()
        .and_then(|&(_, at)| closed_by(script, at))
        .is_some_and(|words| !words.contains(&"done"));
    if failed.stops && !failed.in_subshell && !is_last {
        note.push_str(". The script stopped there, so the commands after it did not run");
    }
    note.push(']');
    Some(note)
}

/// Read `pipe` in a thread. The receiver gets a message at the end of the stream; the buffer
/// has what was read so far also when a background process keeps the pipe open.
pub fn read_in_background(
    mut pipe: impl Read + Send + 'static,
) -> (
    Arc<Mutex<Vec<u8>>>,
    std::sync::mpsc::Receiver<std::io::Result<()>>,
) {
    let buf = Arc::new(Mutex::new(Vec::new()));
    let (tx, rx) = std::sync::mpsc::channel();
    let shared = Arc::clone(&buf);
    thread::spawn(move || {
        let mut chunk = [0u8; 65_536];
        let end = loop {
            match pipe.read(&mut chunk) {
                Ok(0) => break Ok(()),
                Ok(n) => shared.lock().unwrap().extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => break Err(e),
            }
        };
        let _ = tx.send(end);
    });
    (buf, rx)
}

/// Run a Python or shell command with a time limit. The limit also covers processes that the
/// script leaves in the background with its output open.
fn run_foreign(
    mut cmd: Command,
    timeout_secs: u64,
    max_output: usize,
    stdin_data: Option<Vec<u8>>,
    capture_output: bool,
) -> Result<RunResult> {
    let total_start = Instant::now();
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    if stdin_data.is_some() {
        cmd.stdin(Stdio::piped());
    } else if capture_output {
        // The MCP server reads its messages from stdin: a script must not take them.
        cmd.stdin(Stdio::null());
    }
    without_other_pipes(&mut cmd);
    #[cfg(unix)]
    if capture_output {
        // A group of its own, so the time limit reaches the children too.
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    }

    stop_if_cancelled()?;
    let limit = time_limit(timeout_secs);
    let exec_start = Instant::now();
    let program = cmd.get_program().to_string_lossy().into_owned();
    let own = cmd.get_args().fold(program.clone(), |line, arg| {
        format!("{line} {}", arg.to_string_lossy())
    });
    let mut child = cmd.spawn().map_err(|e| {
        let missing = e.kind() == std::io::ErrorKind::NotFound;
        let why = match Path::new(&program).file_stem().and_then(|s| s.to_str()) {
            Some("uv") if missing => "it is not installed, or not in PATH. Python packages need it: https://docs.astral.sh/uv/. `BOILER_UV_BIN` can name its place. Without packages, boiler uses `python3`".to_string(),
            _ if missing => "it is not installed, or not in PATH".to_string(),
            _ => e.to_string(),
        };
        anyhow::anyhow!("failed to start `{program}`: {why}")
    })?;
    let pid = child.id();
    let mut running = Vec::new();

    if let (Some(bytes), Some(mut pipe)) = (stdin_data, child.stdin.take()) {
        thread::spawn(move || {
            let _ = pipe.write_all(&bytes);
        });
    }
    let (out_buf, out_end) =
        read_in_background(child.stdout.take().context("missing stdout pipe")?);
    let (err_buf, err_end) =
        read_in_background(child.stderr.take().context("missing stderr pipe")?);

    let (mut code, mut timed_out) = wait_with_timeout_then(child, limit, || {
        if capture_output {
            running = group_commands(pid, &own);
        }
    })?;
    // The script is gone, and a process that it left behind holds its output.
    if wait_for_output([&out_end, &err_end], limit, exec_start, || {
        if capture_output && running.is_empty() {
            running = group_commands(pid, &own);
        }
        kill_group(pid);
    }) {
        (code, timed_out) = (124, true);
    }
    let out_bytes = truncate_and_save(&out_buf.lock().unwrap(), max_output);
    let err_bytes = truncate_and_save(&err_buf.lock().unwrap(), max_output);
    let exec_ms = exec_start.elapsed().as_secs_f64() * 1000.0;
    let total_ms = total_start.elapsed().as_secs_f64() * 1000.0;

    if capture_output {
        let mut stderr_s = String::from_utf8_lossy(&err_bytes).into_owned();
        if timed_out {
            if !stderr_s.is_empty() && !stderr_s.ends_with('\n') {
                stderr_s.push('\n');
            }
            stderr_s.push_str(&timeout_message_for(timeout_secs, &running));
        }
        return Ok(RunResult {
            exit_code: code,
            stdout: String::from_utf8_lossy(&out_bytes).into_owned(),
            stderr: stderr_s,
            cache_hit: false,
            healed: false,
            timed_out,
            compile_ms: 0.0,
            heal_ms: 0.0,
            exec_ms,
            total_ms,
            input_bytes: 0,
        });
    }

    let _ = std::io::stdout().write_all(&out_bytes);
    let _ = std::io::stderr().write_all(&err_bytes);
    if timed_out {
        eprintln!("{}", timeout_message(timeout_secs));
    }
    Ok(RunResult {
        exit_code: code,
        stdout: String::new(),
        stderr: String::new(),
        cache_hit: false,
        healed: false,
        timed_out,
        compile_ms: 0.0,
        heal_ms: 0.0,
        exec_ms,
        total_ms,
        input_bytes: 0,
    })
}

pub fn check_snippet(opts: CheckOptions) -> Result<CheckResult> {
    let offline = env::var("BOILER_OFFLINE").ok().as_deref() == Some("1");
    let pack_names = merge_pack_names(&opts.packs, &opts.code)?;
    let resolved_packs = resolve_packs_for_run(&pack_names, offline)?;
    let (wrapped_code, header_lines) = wrap_snippet_with_packs(&opts.code, &resolved_packs);
    let cache_root = PathBuf::from(".boiler_cache");
    let tc = resolve_toolchain(&cache_root)?;
    let hash = fnv1a_64(wrapped_code.as_bytes());
    let check_dir = cache_root.join("check");
    fs::create_dir_all(&check_dir)?;

    let src_path = check_dir.join(format!("{hash}_{}.rs", std::process::id()));
    let meta_path = check_dir.join(format!("{hash}_{}.rmeta", std::process::id()));

    let res = compile_with_auto_heal(
        &src_path,
        &meta_path,
        &wrapped_code,
        &opts.display_name,
        header_lines,
        opts.release,
        opts.auto_heal,
        opts.backend,
        &tc,
        &resolved_packs,
        EmitKind::Metadata,
    );
    let _ = fs::remove_file(&meta_path);
    let _ = fs::remove_file(&src_path);
    let (compile_ms, healed, heal_ms) = res?;
    Ok(CheckResult {
        healed,
        compile_ms,
        heal_ms,
    })
}

pub fn compile_source_to_bin_with_packs(
    raw_code: &str,
    display_name: &str,
    out_bin: &Path,
    release: bool,
    auto_heal: bool,
    packs: &[String],
    backend: Backend,
) -> Result<(f64, bool, f64)> {
    let offline = env::var("BOILER_OFFLINE").ok().as_deref() == Some("1");
    let pack_names = merge_pack_names(packs, raw_code)?;
    let resolved_packs = resolve_packs_for_run(&pack_names, offline)?;
    let (wrapped_code, header_lines) = wrap_snippet_with_packs(raw_code, &resolved_packs);
    let cache_root = PathBuf::from(".boiler_cache");
    let tc = resolve_toolchain(&cache_root)?;
    let src_dir = cache_root.join("src");
    fs::create_dir_all(&src_dir)?;

    if let Some(parent) = out_bin.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let hash = fnv1a_64(wrapped_code.as_bytes());
    let src_path = src_dir.join(format!("{hash}.rs"));

    let res = compile_with_auto_heal(
        &src_path,
        out_bin,
        &wrapped_code,
        display_name,
        header_lines,
        release,
        auto_heal,
        backend,
        &tc,
        &resolved_packs,
        EmitKind::Bin,
    )?;
    set_executable_permissions(out_bin)?;
    Ok(res)
}

pub fn compile_source_to_bin(
    raw_code: &str,
    display_name: &str,
    out_bin: &Path,
    release: bool,
    auto_heal: bool,
    backend: Backend,
) -> Result<(f64, bool, f64)> {
    compile_source_to_bin_with_packs(
        raw_code,
        display_name,
        out_bin,
        release,
        auto_heal,
        &[],
        backend,
    )
}

pub fn build_snippet(opts: BuildOptions) -> Result<BuildResult> {
    let (compile_ms, healed, heal_ms) = compile_source_to_bin_with_packs(
        &opts.code,
        &opts.display_name,
        &opts.out_path,
        opts.release,
        opts.auto_heal,
        &opts.packs,
        opts.backend,
    )?;
    Ok(BuildResult {
        out_path: opts.out_path,
        healed,
        compile_ms,
        heal_ms,
    })
}

pub fn sanitize_state_key(key: &str) -> Result<String> {
    if key.is_empty() {
        bail!("state key must not be empty");
    }
    Ok(key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect())
}

fn default_state_dir() -> PathBuf {
    PathBuf::from(".boiler_cache/state")
}

pub fn state_list_in(state_dir: &Path) -> Result<Vec<String>> {
    if !state_dir.exists() {
        return Ok(Vec::new());
    }
    let mut keys = Vec::new();
    for e in fs::read_dir(state_dir)?.flatten() {
        let p = e.path();
        if p.extension().and_then(|s| s.to_str()) == Some("json") {
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                keys.push(stem.to_string());
            }
        }
    }
    keys.sort();
    Ok(keys)
}

pub fn state_list() -> Result<Vec<String>> {
    state_list_in(&default_state_dir())
}

pub fn state_get_in(state_dir: &Path, key: &str) -> Result<String> {
    let k = sanitize_state_key(key)?;
    let path = state_dir.join(format!("{k}.json"));
    if !path.exists() {
        bail!("state `{k}` not found; {}", state_keys_note(state_dir));
    }
    fs::read_to_string(&path).with_context(|| format!("failed to read state `{k}`"))
}

/// `keys: a, b` (up to 20) for a not-found state error.
fn state_keys_note(state_dir: &Path) -> String {
    let keys = state_list_in(state_dir).unwrap_or_default();
    format!("keys: {}", crate::tools::name_choices(keys))
}

pub fn state_get(key: &str) -> Result<String> {
    state_get_in(&default_state_dir(), key)
}

pub fn state_set_in(state_dir: &Path, key: &str, val: &Value) -> Result<String> {
    let k = sanitize_state_key(key)?;
    fs::create_dir_all(state_dir)?;
    let pretty = serde_json::to_string_pretty(val)?;
    fs::write(state_dir.join(format!("{k}.json")), pretty)?;
    Ok(k)
}

pub fn state_set(key: &str, val: &Value) -> Result<String> {
    state_set_in(&default_state_dir(), key, val)
}

pub fn state_delete_in(state_dir: &Path, key: &str) -> Result<String> {
    let k = sanitize_state_key(key)?;
    let path = state_dir.join(format!("{k}.json"));
    if !path.exists() {
        bail!("state `{k}` not found; {}", state_keys_note(state_dir));
    }
    fs::remove_file(&path)?;
    Ok(k)
}

pub fn state_delete(key: &str) -> Result<String> {
    state_delete_in(&default_state_dir(), key)
}

pub fn state_clear_in(state_dir: &Path) -> Result<usize> {
    if !state_dir.exists() {
        return Ok(0);
    }
    let mut removed = 0usize;
    for e in fs::read_dir(state_dir)?.flatten() {
        let p = e.path();
        if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("json") {
            fs::remove_file(p)?;
            removed += 1;
        }
    }
    Ok(removed)
}

pub fn state_clear() -> Result<usize> {
    state_clear_in(&default_state_dir())
}

pub fn dir_stats(dir: &Path) -> (usize, u64) {
    let mut count = 0usize;
    let mut bytes = 0u64;
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            if let Ok(m) = e.metadata() {
                if m.is_file() {
                    count += 1;
                    bytes += m.len();
                }
            }
        }
    }
    (count, bytes)
}

pub fn rustc_version_string(rustc_bin: &Path) -> String {
    Command::new(rustc_bin)
        .arg("--version")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

pub fn collect_info_json(cache_root: &Path) -> Result<Value> {
    let (bins, bin_bytes) = dir_stats(&cache_root.join("bins"));
    let (srcs, src_bytes) = dir_stats(&cache_root.join("src"));
    let (tools, tool_bytes) = dir_stats(&cache_root.join("tools"));
    let tc = resolve_toolchain(cache_root)?;
    let rustc_ver = rustc_version_string(&tc.rustc_bin);
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let stack = crate::tools::detect_project_stack(&cwd);
    // Same plates as the MCP tool list: none from an untrusted workspace.
    let relevant_tools: Vec<Value> = crate::tools::dynamic_mcp_tools(&cwd)
        .into_iter()
        .take(10)
        .map(|t| t.to_json_value())
        .collect();
    let packs_json: Vec<Value> = crate::packs::list_packs(None)
        .unwrap_or_default()
        .into_iter()
        .filter(|(p, _)| crate::packs::pack_active(p.scope))
        .map(|(p, built)| p.to_json_value(built))
        .collect();
    let upstreams_json: Vec<Value> = crate::upstreams::load_all_upstreams()
        .values()
        .map(|u| u.to_summary_json())
        .collect();
    Ok(serde_json::json!({
        "boiler_version": crate::docs::VERSION,
        "toolchain_source": tc.source,
        "rustc_version": rustc_ver,
        "rustc_bin": tc.rustc_bin.display().to_string(),
        "prelude_dir": tc.prelude_dir.display().to_string(),
        "sysroot_lib_dir": tc.sysroot_lib_dir.display().to_string(),
        "cache_dir": cache_root.display().to_string(),
        "cache_bins": bins,
        "cache_bin_bytes": bin_bytes,
        "cache_sources": srcs,
        "cache_source_bytes": src_bytes,
        "saved_tools": tools,
        "saved_tool_bytes": tool_bytes,
        "detected_stack": stack,
        "relevant_tools": relevant_tools,
        "packs": packs_json,
        "upstreams": upstreams_json,
        "crates": crate::docs::BUNDLED_CRATES,
        "helpers": crate::docs::BUNDLED_HELPERS,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_local_cache_salt_differs_where_fingerprint_matches() {
        let base = env::temp_dir().join(format!("boiler_salt_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let when = UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        let dirs = [base.join("a"), base.join("b")];
        for d in &dirs {
            fs::create_dir_all(d).unwrap();
            fs::write(d.join(PRELUDE_LIB_NAME), b"same bytes").unwrap();
            fs::File::options()
                .write(true)
                .open(d.join(PRELUDE_LIB_NAME))
                .unwrap()
                .set_modified(when)
                .unwrap();
        }
        // A repository author can match size and mtime, which is all `prelude_fingerprint` sees.
        assert_eq!(prelude_fingerprint(&dirs[0]), prelude_fingerprint(&dirs[1]));
        let (a, b) = (local_cache_salt(&dirs[0]), local_cache_salt(&dirs[1]));
        assert!(!a.is_empty());
        // Unix: the inode always differs. Windows creation times can tie within a clock tick.
        #[cfg(unix)]
        assert_ne!(a, b);
        let _ = b;
        assert_eq!(local_cache_salt(&base.join("missing")), "");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn test_strip_shebang_preserves_lines() {
        let input = "#!/usr/bin/env boiler\nlet x = 1;\nprintln!(\"{x}\");";
        let out = strip_shebang(input);
        assert_eq!(out, "//\nlet x = 1;\nprintln!(\"{x}\");");
        assert_eq!(out.lines().count(), input.lines().count());
    }

    #[test]
    fn test_wrap_sync_and_async_header_lines() {
        let sync = "let x = 1;";
        let (ws, hs) = wrap_snippet(sync);
        assert_eq!(hs, 3);
        assert_eq!(ws.lines().nth(3), Some("let x = 1;"));

        let async_src = "tokio::time::sleep(Duration::from_millis(1)).await;";
        let (wa, ha) = wrap_snippet(async_src);
        assert_eq!(ha, 4);
        assert_eq!(
            wa.lines().nth(4),
            Some("tokio::time::sleep(Duration::from_millis(1)).await;")
        );

        // A whole program keeps its lines and inner attributes; the prelude import goes after it.
        let full = "#![allow(dead_code)]\nfn main() { println!(\"hi\"); }";
        let (wf, hf) = wrap_snippet(full);
        assert_eq!(hf, 0);
        assert!(wf.starts_with(full), "{wf}");
        assert!(wf.ends_with("\n#[allow(unused_imports)] use boiler_prelude::*;\n"));
        // `fn main(` in a string or comment is not a program's `fn main`.
        let (_, hq) = wrap_snippet("// fn main() {}\nprintln!(\"fn main() {{}}\");");
        assert_eq!(hq, 3);
    }

    #[test]
    fn test_rewrite_std_env_args_only_standalone_paths() {
        let shim = "::boiler_prelude::__boiler_std_args()";
        assert_eq!(
            rewrite_std_env_args("let a = std::env::args().nth(1);"),
            format!("let a = {shim}.nth(1);")
        );
        assert_eq!(
            rewrite_std_env_args("env::args().len()"),
            format!("{shim}.len()")
        );
        assert_eq!(
            rewrite_std_env_args("(::std::env::args())"),
            format!("({shim})")
        );
        for keep in [
            "my_env::args()",
            "mystd::env::args()",
            "foo::env::args()",
            "std::env::args_os()",
            "args()",
        ] {
            assert_eq!(rewrite_std_env_args(keep), keep);
        }
        // strings, raw strings, char literals and comments are not code
        let src = "let s = \"std::env::args() \\\" env::args()\"; // env::args()\n\
                   let r = r#\"env::args()\"#; /* env::args() */ let c = '\"';\n\
                   let a = env::args();";
        let out = rewrite_std_env_args(src);
        assert_eq!(out.matches(shim).count(), 1, "{out}");
        assert!(out.ends_with(&format!("let a = {shim};")), "{out}");
        let (wrapped, _) = wrap_snippet_cdylib("let x = env::args().nth(1);", &[]).unwrap();
        assert!(wrapped.contains(shim));
        // plain binaries keep the real argv
        let (bin, _) = wrap_snippet("let x = env::args().nth(1);");
        assert!(!bin.contains(shim));
    }

    #[test]
    fn test_remap_diagnostics_line_numbers() {
        let src = Path::new("/tmp/.boiler_cache/src/abc.rs");
        let json = r#"{"rendered":"unused","children":[{"children":[],"code":null,"level":"help","message":"consider mut","rendered":null,"spans":[]}],"code":{"code":"E0384","explanation":null},"level":"error","message":"cannot assign twice to immutable variable `x`","spans":[{"byte_end":90,"byte_start":89,"column_end":5,"column_start":1,"expansion":null,"file_name":"/tmp/.boiler_cache/src/abc.rs","is_primary":true,"label":null,"line_end":5,"line_start":5,"suggested_replacement":null,"suggestion_applicability":null,"text":[{"highlight_end":5,"highlight_start":1,"text":"x = 2;"}]}]}"#;
        let out = format_remapped_diagnostics(json, src, "my_script.rs", 3);
        assert!(out.contains("my_script.rs:2:1: error[E0384]: cannot assign twice"));
        assert!(out.contains("x = 2;"));
        assert!(out.contains("= help: consider mut"));
    }

    #[test]
    fn test_safety_policy_matches_whole_function_names() {
        for ok in [
            "d.push(k);",
            "let h = hash(x);",
            "my_cmd(1);",
            "precheck(1); prechecks(1);",
            "s.stage_text(1);",
        ] {
            assert!(check_safety_policy(ok, true, false, false).is_ok(), "{ok}");
            assert!(check_safety_policy(ok, false, false, true).is_ok(), "{ok}");
        }
        for bad in [
            "sh(\"ls\")?;",
            "let x = sh(c);",
            "boiler_prelude::sh(c);",
            "v.push(sh(c)?);",
            "cmd(\"ls\", &[])?;",
            "checks(&[])?;",
            "mutate(c, &[])?;",
            "stage_text(p, t)?;",
            "stage_hunks(p, t)?;",
        ] {
            assert!(
                check_safety_policy(bad, true, false, false).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn test_early_end_of_a_raw_string_is_named() {
        let hint = |src: &str| early_raw_string_end(src, 0);
        let got = hint("let a = 1;\nwrite(\"a\", r#\"<a href=\"#top\">\"#)?;").unwrap();
        assert!(
            got.contains("starts in line 2 ends in line 2, column 24") && got.contains("r##\""),
            "{got}"
        );
        // The text decides how many are necessary.
        let got = hint("sh(r#\"echo \"#### a\"\necho \"## b\"\n\"#)?;").unwrap();
        assert!(got.contains("use 5 `#` on both sides: r#####\""), "{got}");
        // The line numbers are those of the snippet, and the string can have more lines.
        let src = "h1\nh2\nlet s = r##\"x\n  $(\"##id\")\n\"##;";
        let got = early_raw_string_end(src, 2).unwrap();
        assert!(
            got.contains("starts in line 1 ends in line 2, column 7") && got.contains("r###\""),
            "{got}"
        );
        for fine in [
            "let s = r#\"a\"#;",
            "f(r#\"a\"#, r#\"b\"# , r#\"c\"#.len())",
            "[r#\"a\"#]",
            "matches!(x, r#\"a\"# | r#\"b\"#) && r#\"a\"# == x",
            "match x { r#\"a\"# => 1, r#\"b\"# if y => 2 }",
            "let s = r\"a\"; let t = \"#\";",
            "r#\"a\"# // note\n",
            "if x == r#\"a\"# { 1 }",
        ] {
            assert_eq!(hint(fine), None, "{fine}");
        }
    }

    #[test]
    fn test_remap_panic_locations_to_snippet_lines() {
        let err = "pre\nthread 'main' (42) panicked at .boiler_cache/src/boiler_1b02_obj_907_0.rs:6:73:\n\
                   called `Option::unwrap()` on a `None` value\n\
                   thread 'main' panicked at /rustc/x/library/core/src/str/mod.rs:9:1:\nboom\n";
        let out = remap_panic_locations(err, "my.rs", 5);
        assert!(
            out.contains("(42) panicked at my.rs:1:73:\ncalled"),
            "{out}"
        );
        // locations outside the snippet are left alone
        assert!(
            out.contains("panicked at /rustc/x/library/core/src/str/mod.rs:9:1:"),
            "{out}"
        );
        assert_eq!(
            remap_panic_locations("no panic here", "my.rs", 5),
            "no panic here"
        );
    }

    #[test]
    fn test_apply_multi_span_fixes() {
        let code = "let a = 0; let b = 0; a += 1; b += 1;";
        let fixes = vec![
            FixSpan {
                byte_start: 15,
                byte_end: 15,
                replacement: "mut ".to_string(),
            },
            FixSpan {
                byte_start: 4,
                byte_end: 4,
                replacement: "mut ".to_string(),
            },
        ];
        let healed = apply_fixes(code, fixes).unwrap();
        assert_eq!(healed, "let mut a = 0; let mut b = 0; a += 1; b += 1;");
    }

    #[test]
    fn test_truncate_head_tail() {
        let small = b"hello world";
        assert_eq!(truncate_head_tail(small, 50, None), small);

        let big = vec![b'a'; 1000];
        let truncated = truncate_head_tail(&big, 200, None);
        let text = String::from_utf8(truncated).unwrap();
        assert!(text.contains("... [truncated 800 bytes] ..."));
        assert!(text.len() <= 210);

        let log = Path::new(".boiler_cache/outputs/out_1_0.log");
        let text = String::from_utf8(truncate_head_tail(&big, 200, Some(log))).unwrap();
        assert!(text.contains(
            "... [truncated 800 bytes; full output: .boiler_cache/outputs/out_1_0.log] ..."
        ));
        assert!(text.len() <= 210);

        // A cap too small for the notice with the path keeps the plain notice.
        let text = String::from_utf8(truncate_head_tail(&big, 80, Some(log))).unwrap();
        assert!(text.contains("... [truncated 920 bytes] ..."), "{text}");
    }

    #[test]
    fn test_truncation_log_path_accepts_only_a_real_cut() {
        let dir = std::env::temp_dir().join(format!("boiler_trunc_log_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let log = dir.join("full.log");
        let data: String = (0..300).map(|i| format!("line {i} 🚀é\n")).collect();
        fs::write(&log, &data).unwrap();
        let p = log.to_str().unwrap();
        for cap in [200, 201, 202, 203, 777] {
            let cut = truncate_head_tail(data.as_bytes(), cap, Some(&log));
            let cut = String::from_utf8(cut).unwrap();
            assert_eq!(truncation_log_path(&cut), Some(p), "cap {cap}");
        }
        // The same notice quoted inside other output names a file that is not this output.
        let cut = String::from_utf8(truncate_head_tail(data.as_bytes(), 200, Some(&log))).unwrap();
        assert_eq!(truncation_log_path(&format!("earlier run:\n{cut}")), None);
        assert_eq!(truncation_log_path(&format!("{cut}and more\n")), None);
        assert_eq!(truncation_log_path("no notice here"), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_truncate_utf8_boundaries() {
        let mut s = String::new();
        for _ in 0..200 {
            s.push_str("🚀é");
        }
        let truncated = truncate_head_tail(s.as_bytes(), 150, None);
        assert!(String::from_utf8(truncated).is_ok());
    }

    #[test]
    fn test_validate_tool_name() {
        assert!(validate_tool_name("my_tool-1").is_ok());
        assert!(validate_tool_name("").is_err());
        assert!(validate_tool_name("../evil").is_err());
        assert!(validate_tool_name("a/b").is_err());
        assert!(validate_tool_name("foo bar").is_err());
    }

    #[test]
    fn test_backend_parsing() {
        assert_eq!(
            Backend::from_env_or_str(Some("auto")).unwrap(),
            Backend::Auto
        );
        assert_eq!(
            Backend::from_env_or_str(Some("llvm")).unwrap(),
            Backend::Llvm
        );
        assert_eq!(
            Backend::from_env_or_str(Some("Cranelift")).unwrap(),
            Backend::Cranelift
        );
        assert!(Backend::from_env_or_str(Some("gcc")).is_err());
    }

    #[test]
    fn test_state_crud_and_sanitize() {
        assert!(sanitize_state_key("").is_err());
        assert_eq!(sanitize_state_key("my/key:1").unwrap(), "my_key_1");

        let dir = std::env::temp_dir().join(format!("boiler_state_unit_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        assert!(state_list_in(&dir).unwrap().is_empty());
        let val = serde_json::json!({"ok": true, "n": 42});
        assert_eq!(state_set_in(&dir, "cfg.main", &val).unwrap(), "cfg_main");
        assert_eq!(state_list_in(&dir).unwrap(), vec!["cfg_main"]);
        let raw = state_get_in(&dir, "cfg.main").unwrap();
        assert!(raw.contains("42"));
        assert_eq!(state_delete_in(&dir, "cfg.main").unwrap(), "cfg_main");
        assert!(state_delete_in(&dir, "cfg.main").is_err());

        state_set_in(&dir, "a", &serde_json::json!(1)).unwrap();
        state_set_in(&dir, "b", &serde_json::json!(2)).unwrap();
        assert_eq!(state_clear_in(&dir).unwrap(), 2);
        assert!(state_list_in(&dir).unwrap().is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_check_safety_policy_ignores_comments_and_strings() {
        let harmless = "// fs::write(\"foo\", b\"x\")\nlet s = \"Command::new(rm) http_get_sync\";\nprintln!(\"{s}\");";
        assert!(check_safety_policy(harmless, true, true, false).is_ok());

        assert!(check_safety_policy("fs::write(\"a\", b\"x\")?;", true, false, false).is_err());
        assert!(check_safety_policy("write_text(\"a\", \"x\")?;", true, false, false).is_err());
        assert!(check_safety_policy("Command::new(\"ls\");", false, false, true).is_err());
        assert!(
            check_safety_policy("fetch_md(\"https://example.com\")?;", false, true, false).is_err()
        );
    }
}
