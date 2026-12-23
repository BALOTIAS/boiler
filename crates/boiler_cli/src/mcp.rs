use crate::edits::{apply_file_edits, parse_blocks};
use crate::packs::{
    add_pack, build_pack, list_packs, parse_crates_map_json, remove_pack, show_pack, CrateDepSpec,
    PackScope,
};
use crate::runner::{
    collect_info_json, run_python_snippet, run_shell_snippet, run_snippet, run_snippet_warm,
    state_delete, state_get, state_list, state_set, Backend, RunOptions, DEFAULT_TIMEOUT_SECS,
};
use crate::tools::{
    dynamic_mcp_tools, list_tools_detailed, mcp_dynamic_tool_name, parse_tags_csv, promote_tool,
    remove_tool_scoped, resolve_dynamic_mcp_tool, run_tool_with_env, save_tool, search_tools,
    show_tool, ToolMeta, ToolScope,
};
use crate::upstreams::{
    has_configured_upstreams, BridgeServer, RunBridgeGuard, UpstreamManager,
    DEFAULT_MAX_CALLS_PER_RUN,
};
use crate::worker::WarmWorker;
use anyhow::Result;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, Weak};

struct SessionBridge {
    manager: Arc<Mutex<UpstreamManager>>,
    server: Mutex<Option<BridgeServer>>,
}

/// Idle workers that are kept for the next scripts. Each one takes some MB of memory.
const MAX_FREE_WORKERS: usize = 4;

/// What the calls of one client share. The calls run at the same time, each in its own thread,
/// because several agents can use one client.
struct SessionContext {
    bridge: SessionBridge,
    /// Runs `boiler_mem` and the scripts with `mem_` helpers, one at a time: their tables and
    /// values are in the memory of this process.
    mem_worker: Mutex<WarmWorker>,
    /// Closes when the last call that waits for `mem_worker` is done.
    mem_queue: Mutex<mpsc::Receiver<()>>,
    /// Workers for all other Rust scripts, those that are free now.
    free_workers: Mutex<Vec<WarmWorker>>,
    runs: Mutex<HashMap<String, String>>,
}

impl SessionContext {
    fn new() -> Self {
        Self {
            bridge: SessionBridge::new(),
            mem_worker: Mutex::new(WarmWorker::new()),
            mem_queue: Mutex::new(mpsc::channel().1),
            free_workers: Mutex::default(),
            runs: Mutex::default(),
        }
    }
}

/// A call that panicked must not stop the others.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// One call, in its thread.
struct Call<'a> {
    session: &'a SessionContext,
    /// The server reads the next message when this is gone. Before that, a call applies its edits,
    /// takes its run id and its place in the queue, all in the order of the calls. What can take
    /// long comes after it, next to the other calls.
    turn: Option<mpsc::Sender<()>>,
}

impl Call<'_> {
    fn let_next_start(&mut self) {
        self.turn = None;
    }

    /// Call `f` with a worker that no other call uses.
    fn with_free_worker<T>(&mut self, f: impl FnOnce(&mut WarmWorker) -> T) -> T {
        self.let_next_start();
        let free = lock(&self.session.free_workers).pop();
        let mut worker = free.unwrap_or_default();
        let res = f(&mut worker);
        let mut free = lock(&self.session.free_workers);
        if free.len() < MAX_FREE_WORKERS {
            free.push(worker);
        }
        res
    }

    /// Call `f` with the worker that has the memory of the session, after all earlier calls that
    /// need it.
    fn with_mem_worker<T>(&mut self, f: impl FnOnce(&mut WarmWorker) -> T) -> T {
        let (done, next) = mpsc::channel::<()>();
        let before = std::mem::replace(&mut *lock(&self.session.mem_queue), next);
        self.let_next_start();
        // Nothing is sent: this ends when the call before drops its `done`.
        let _ = before.recv();
        let res = f(&mut lock(&self.session.mem_worker));
        drop(done);
        res
    }
}

impl SessionBridge {
    fn new() -> Self {
        Self {
            manager: Arc::new(Mutex::new(UpstreamManager::from_env())),
            server: Mutex::default(),
        }
    }

    fn mint_run_guard(&self) -> Option<RunBridgeGuard> {
        if !has_configured_upstreams() {
            return None;
        }
        let mut server = lock(&self.server);
        if server.is_none() {
            *server = BridgeServer::start(Arc::clone(&self.manager)).ok();
        }
        server
            .as_ref()
            .map(|s| s.mint_run_env(DEFAULT_MAX_CALLS_PER_RUN))
    }
}

const DEFAULT_MCP_MAX_OUTPUT: usize = 65_536;

fn tools_schema_with_dynamic(dynamic: &[ToolMeta]) -> Value {
    let mut tools = vec![
        json!({
            "name": "boiler_run",
            "_meta": { "anthropic/alwaysLoad": true },
            "description": "Edit many files, then test or commit, in one call. Also runs scripts instead of python3/node/bash: Rust (prelude in scope, fn main optional) or `lang`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "code": { "type": "string" },
                    "run_id": { "type": "string", "description": "Prior rN ID to rerun/patch." },
                    "patch": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "old": { "type": "string" },
                                "new": { "type": "string" }
                            },
                            "required": ["old", "new"]
                        }
                    },
                    "edits": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "path": { "type": "string" },
                                "old": { "type": "string" },
                                "new": { "type": "string" },
                                "regex": { "type": "boolean" },
                                "count": { "type": "integer" }
                            },
                            "required": ["path", "old", "new"]
                        },
                        "description": "Atomic edits, then `code` runs, any lang (`count`=1; `regex`: $1)."
                    },
                    "edit_blocks": { "type": "string", "description": "path line + SEARCH/REPLACE blocks." },
                    "release": { "type": "boolean", "description": "-O3 (>50MB)." },
                    "save_as": { "type": "string" },
                    "save_scope": { "type": "string", "enum": ["local", "project", "global"] },
                    "save_description": { "type": "string" },
                    "save_tags": { "type": "array", "items": { "type": "string" } },
                    "save_usage": { "type": "string" },
                    "timeout_secs": { "type": "integer" },
                    "max_output": { "type": "integer" },
                    "compact": { "type": "boolean", "description": "Default: true." },
                    "stdin": { "type": "string" },
                    "args": { "type": "array", "items": { "type": "string" } },
                    "packs": { "type": "array", "items": { "type": "string" } },
                    "lang": { "type": "string", "enum": ["rust", "python", "sh"] },
                    "py_packages": { "type": "array", "items": { "type": "string" } },
                    "read_only": { "type": "boolean", "description": "Rust only, as no_net, dry_run." },
                    "no_net": { "type": "boolean" },
                    "dry_run": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "boiler_plate",
            "description": "Saved plates (alias: boiler_tool).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["run", "list", "search", "show", "save", "promote", "rm"]
                    },
                    "name": { "type": "string" },
                    "scope": {
                        "type": "string",
                        "enum": ["all", "local", "project", "global"]
                    },
                    "to": {
                        "type": "string",
                        "enum": ["project", "global"]
                    },
                    "query": { "type": "string" },
                    "tag": { "type": "string" },
                    "code": { "type": "string" },
                    "description": { "type": "string" },
                    "tags": { "type": "array", "items": { "type": "string" } },
                    "usage": { "type": "string" },
                    "release": { "type": "boolean" },
                    "args": { "type": "array", "items": { "type": "string" } },
                    "stdin": { "type": "string" },
                    "timeout_secs": { "type": "integer" },
                    "max_output": { "type": "integer" },
                    "compact": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "boiler_pack",
            "description": "Helper/crate packs (extend adds, add replaces). crates.io needs BOILER_ALLOW_MCP_PACK_ADD=1.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["list", "show", "build", "extend", "add", "rm"]
                    },
                    "name": { "type": "string" },
                    "scope": {
                        "type": "string",
                        "enum": ["all", "project", "global"]
                    },
                    "description": { "type": "string" },
                    "tags": { "type": "array", "items": { "type": "string" } },
                    "crates": { "type": "object" },
                    "helpers_code": { "type": "string", "description": "`pub fn`s; prelude in scope." },
                    "offline": { "type": "boolean" }
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "boiler_upstream",
            "description": "Upstream MCP tools for mcp_call() in boiler_run.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["list", "search", "inspect"]
                    },
                    "server": { "type": "string" },
                    "query": { "type": "string" },
                    "tool": { "type": "string" }
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "boiler_state",
            "description": "KV in .boiler_cache/state (store()/load()).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["list", "get", "set", "delete"]
                    },
                    "key": { "type": "string" },
                    "value": {}
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "boiler_mem",
            "_meta": { "anthropic/alwaysLoad": true },
            "description": "SQLite & inspector over files, dirs, code, docs, git; no compile.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["sql", "load", "tables", "inspect", "list", "get", "set", "rm", "clear"] },
                    "key": { "type": "string" },
                    "value": {},
                    "sql": { "type": "string" },
                    "queries": { "type": "object", "additionalProperties": { "type": "string" }, "description": "{k: SELECT...}" },
                    "flatten": { "type": "boolean", "description": "Default: true." },
                    "path": { "type": "string", "description": "fs:|text:|lines:|symbols:|imports:|deps:|schema:|pdf:|docx:|logs:|env:|git: (yaml/toml/json@a.b, xlsx@*)." },
                    "table": { "type": "string" },
                    "sheet": { "type": "string" },
                    "filter_regex": { "type": "string", "description": "Parallel regex pre-filter." },
                    "index": { "type": "array", "items": { "type": "string" } },
                    "load": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "path": { "type": "string" },
                                "table": { "type": "string" },
                                "sheet": { "type": "string" },
                                "filter_regex": { "type": "string" },
                                "index": { "type": "array", "items": { "type": "string" } }
                            },
                            "required": ["path"]
                        }
                    },
                    "out": { "type": "string", "description": "Write .json/.jsonl/.csv or 2-col .svg chart." },
                    "title": { "type": "string" },
                    "max_rows": { "type": "integer", "description": "Row cap (default: 200; 0=all)." }
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "boiler_info",
            "description": "Signatures for `query`; else toolchain, stack, saved tools, cache stats.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Name, or the need in your words (helpers, SQL functions, loaders, crates)." }
                }
            }
        }),
    ];

    for t in dynamic {
        let mut desc = if t.description.is_empty() {
            format!("Saved {} tool `{}`.", t.scope.as_str(), t.name)
        } else {
            format!("[{}] {}", t.scope.as_str(), t.description)
        };
        if !t.usage.is_empty() {
            desc.push_str(&format!(" Usage: {}", t.usage));
        }
        tools.push(json!({
            "name": mcp_dynamic_tool_name(&t.name),
            "description": desc,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "args": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "CLI arguments forwarded to this tool."
                    },
                    "stdin": {
                        "type": "string",
                        "description": "Optional UTF-8 stdin passed to this tool."
                    },
                    "timeout_secs": {
                        "type": "integer",
                        "description": "Timeout in seconds (default: 30)."
                    },
                    "max_output": {
                        "type": "integer",
                        "description": "Max output bytes per stream (default: 65536)."
                    }
                }
            }
        }));
    }

    Value::Array(tools)
}

fn tools_schema() -> Value {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let dyn_tools = dynamic_mcp_tools(&cwd);
    tools_schema_with_dynamic(&dyn_tools)
}

/// The `action` values a built-in tool's schema lists.
fn tool_actions(tool: &str) -> Vec<String> {
    tools_schema_with_dynamic(&[])
        .as_array()
        .and_then(|t| t.iter().find(|t| t["name"] == tool))
        .and_then(|t| t["inputSchema"]["properties"]["action"]["enum"].as_array())
        .map(|e| {
            e.iter()
                .filter_map(|a| Some(a.as_str()?.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

/// `unknown <tool> action `x``, naming the actions the tool's schema lists.
fn unknown_action(tool: &str, action: &str) -> Value {
    tool_text_result(
        format!(
            "unknown {tool} action `{action}`; expected one of: {}",
            tool_actions(tool).join(", ")
        ),
        true,
    )
}

fn tool_text_result(text: String, is_error: bool) -> Value {
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": is_error
    })
}

fn extract_str_array(val: Option<&Value>) -> Vec<String> {
    match val {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(|v| v.as_str().map(str::trim))
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
        Some(Value::String(s)) => parse_tags_csv(s),
        _ => Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn format_tool_exec_result(
    name: &str,
    code: i32,
    out: String,
    err: String,
    compact: bool,
    max_output: usize,
    input_bytes: usize,
    ms: f64,
) -> Value {
    let label = format!("boiler_plate:{name}");
    let raw_b = out.len() + err.len();
    let (out, err) = if compact {
        let co = crate::compact::compact_generic_output(
            &out,
            max_output,
            Some(Path::new(".boiler_cache")),
            &label,
        );
        let ce = crate::compact::compact_generic_output(
            &err,
            max_output,
            Some(Path::new(".boiler_cache")),
            &label,
        );
        (co.text, ce.text)
    } else {
        (out, err)
    };
    crate::tools::record_plate_gain(name, input_bytes, Some((raw_b, out.len() + err.len())), ms);
    let mut text = out;
    if !err.is_empty() {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str("[stderr]\n");
        text.push_str(&err);
    }
    if text.is_empty() {
        text = format!("[boiler tool `{name}` exited {code}]");
    }
    tool_text_result(text, code != 0)
}

fn apply_run_patches(mut src: String, patches: &[Value]) -> Result<String, String> {
    for p in patches {
        let old = p
            .get("old")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "each patch entry requires non-empty `old` string".to_string())?;
        let new = p
            .get("new")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "each patch entry requires `new` string".to_string())?;
        if !src.contains(old) {
            return Err(format!(
                "patch `old` text not found in saved run: {:?}",
                old
            ));
        }
        src = src.replacen(old, new, 1);
    }
    Ok(src)
}

/// `boiler_run` sources by run id in `.boiler_cache/runs/r<N>.rs` (the session dir's cache, so one
/// store per workspace), so a `run_id` outlives the MCP server that issued it.
mod run_store {
    use serde_json::{json, Value};
    use std::fs;
    use std::path::PathBuf;

    /// Newest runs kept; older files are pruned when a new id is allocated.
    const KEEP: usize = 200;

    fn dir() -> PathBuf {
        PathBuf::from(".boiler_cache/runs")
    }

    pub fn num(id: &str) -> Option<u64> {
        id.strip_prefix('r')?.parse().ok()
    }

    /// Stored run numbers, ascending.
    pub fn ids() -> Vec<u64> {
        let mut ids: Vec<u64> = fs::read_dir(dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| num(e.file_name().to_str()?.strip_suffix(".rs")?))
            .collect();
        ids.sort_unstable();
        ids
    }

    /// `r<N>.ok` marks a run whose stored source exited 0.
    fn ok_marker(n: u64) -> PathBuf {
        dir().join(format!("r{n}.ok"))
    }

    /// `r<N>.edits.json`: the edits of a call in which some did not apply.
    fn edits_file(n: u64) -> PathBuf {
        dir().join(format!("r{n}.edits.json"))
    }

    /// Keep the edits of run `id` and the positions (from 0) of those that did not apply.
    pub fn save_edits(id: &str, edits: &[Value], failed: &[usize]) -> Option<()> {
        let kept = json!({"edits": edits, "failed": failed});
        fs::write(edits_file(num(id)?), kept.to_string()).ok()
    }

    pub fn load_edits(id: &str) -> Option<(Vec<Value>, Vec<usize>)> {
        let text = fs::read_to_string(edits_file(num(id)?)).ok()?;
        let mut kept: Value = serde_json::from_str(&text).ok()?;
        let failed = serde_json::from_value(kept["failed"].take()).ok()?;
        Some((serde_json::from_value(kept["edits"].take()).ok()?, failed))
    }

    pub fn remove_edits(id: &str) {
        if let Some(n) = num(id) {
            let _ = fs::remove_file(edits_file(n));
        }
    }

    /// `r<N>.lang`: the language of a run that is not Rust, for a repeat with only `run_id`.
    fn lang_file(n: u64) -> PathBuf {
        dir().join(format!("r{n}.lang"))
    }

    pub fn save_lang(id: &str, lang: &str) {
        if let Some(n) = num(id) {
            let _ = if lang == "rust" {
                fs::remove_file(lang_file(n))
            } else {
                fs::write(lang_file(n), lang)
            };
        }
    }

    pub fn load_lang(id: &str) -> Option<String> {
        fs::read_to_string(lang_file(num(id)?)).ok()
    }

    pub fn mark_ok(id: &str) {
        if let Some(n) = num(id) {
            let _ = fs::write(ok_marker(n), "");
        }
    }

    /// Sources of the successful runs other than `id`, oldest first.
    pub fn successful_except(id: &str) -> Vec<String> {
        ids()
            .into_iter()
            .filter(|&n| Some(n) != num(id) && ok_marker(n).exists())
            .filter_map(|n| load(&format!("r{n}")))
            .collect()
    }

    pub fn load(id: &str) -> Option<String> {
        fs::read_to_string(dir().join(format!("r{}.rs", num(id)?))).ok()
    }

    pub fn save(id: &str, src: &str) {
        if let Some(n) = num(id) {
            let _ = fs::remove_file(ok_marker(n));
            let _ = fs::write(dir().join(format!("r{n}.rs")), src);
        }
    }

    /// Store `src` under a new number above every stored one. `create_new` makes the claim atomic,
    /// so two servers in one workspace never get the same id.
    pub fn alloc(src: &str) -> Option<u64> {
        fs::create_dir_all(dir()).ok()?;
        let ids = ids();
        for stale in &ids[..ids.len().saturating_sub(KEEP - 1)] {
            let _ = fs::remove_file(dir().join(format!("r{stale}.rs")));
            let _ = fs::remove_file(ok_marker(*stale));
            let _ = fs::remove_file(edits_file(*stale));
            let _ = fs::remove_file(lang_file(*stale));
        }
        let mut n = ids.last().copied().unwrap_or(0) + 1;
        loop {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(dir().join(format!("r{n}.rs")))
            {
                Ok(mut f) => {
                    std::io::Write::write_all(&mut f, src.as_bytes()).ok()?;
                    return Some(n);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
                Err(_) => return None,
            }
        }
    }
}

/// Name and signature (without whitespace) of each `fn` at the start of a line.
fn helper_signatures(src: &str) -> Vec<(String, String)> {
    let code: String = crate::runner::code_segments(src)
        .into_iter()
        .filter_map(|(is_code, text)| is_code.then_some(text))
        .collect();
    let mut out = Vec::new();
    let mut at = 0;
    for line in code.split_inclusive('\n') {
        let rest = &code[at..];
        at += line.len();
        let rest = rest.strip_prefix("pub ").unwrap_or(rest);
        let Some((sig, _)) = rest.strip_prefix("fn ").and_then(|r| r.split_once('{')) else {
            continue;
        };
        let name = sig.split(['(', '<']).next().unwrap_or("").trim();
        if name != "main" {
            out.push((name.to_string(), sig.split_whitespace().collect()));
        }
    }
    out
}

/// The folder that a call works in, as far as the call shows it: where a script changes to, else
/// the first absolute path in the arguments. A path in a shell variable is not seen.
fn call_folder(code: &str, args: &Value) -> Option<PathBuf> {
    let goes_to = r#"(?:\bcd|\bgit -C|\bchdir\(|\bset_current_dir\()\s*["']?([^\s"';&|)]+)"#;
    let from_code = regex::Regex::new(goes_to).ok().and_then(|re| {
        re.captures_iter(code)
            .map(|c| PathBuf::from(&c[1]))
            .find(|p| p.is_dir())
    });
    let first = |v: &Value| v["path"].as_str().map(str::to_string);
    let listed = ["load", "edits"].iter().filter_map(|k| args[*k].as_array());
    let blocks = args["edit_blocks"].as_str().and_then(|b| b.lines().next());
    let paths = first(args)
        .into_iter()
        .chain(listed.flatten().filter_map(first))
        .chain(blocks.map(str::to_string));
    from_code.or_else(|| {
        paths
            .map(|p| {
                // Without the source prefix of boiler_mem, such as `lines:`. Drive letters stay.
                match p.split_once(':') {
                    Some((prefix, rest)) if prefix.len() > 1 => PathBuf::from(rest),
                    _ => PathBuf::from(p),
                }
            })
            .filter(|p| p.is_absolute())
            .find_map(|p| Some(p.ancestors().find(|a| a.is_dir())?.to_path_buf()))
    })
}

/// A note for a script that does by hand what boiler has. Each entry was seen often in real
/// sessions, where the helper was then asked for although it exists. Only the first match counts,
/// so the note stays one line. `has_edits`: the call itself had `edits`.
pub fn habit_tip(code: &str, has_edits: bool) -> Option<&'static str> {
    const MUTATE: &str = "`mutate(cmd, &[(path, old, new)])?` in a Rust run changes a file, runs the test, says whether it fails, and always puts the file back";
    const TIPS: &[(&str, &str)] = &[
        (
            r"\bgit show [^\s|;&]*:",
            "`git_show(rev, path)?` reads a file at a git version, also with read_only",
        ),
        (
            r"\|\s*python3? -c\b",
            "`| boiler mem sql - \"SELECT ... FROM stdin\"` reads JSON or CSV from a pipe",
        ),
        (
            r"\bsed -i\b|\bperl -0?pi\b",
            "`edits` or `edit_blocks` of boiler_run change files in the same call, with no shell quoting",
        ),
        (
            r#"(?s)\.replace\(.*(\.write(_text)?\(|open\([^)]*["']w)"#,
            "`edits` or `edit_blocks` replace text that must occur exactly once, before `code` runs in the same call (also with lang=\"python\" or \"sh\")",
        ),
        (
            r"\b(montage|magick)\b|\bcompare -metric\b|\+append\b",
            "`img_tile(&paths, columns, dst)?` joins images and `img_diff(a, b, fuzz)?` counts changed pixels",
        ),
    ];
    // A script with `edit_file` does the same in its own run.
    let edits_itself = has_edits || code.contains("edit_file(");
    let hit = |pattern: &str| regex::Regex::new(pattern).is_ok_and(|re| re.is_match(code));
    let (_, tip) = TIPS.iter().find(|(pattern, _)| hit(pattern))?;
    match tip.starts_with("`edits`") {
        true if restores_a_copy(code) => Some(MUTATE),
        true if edits_itself => None,
        _ => Some(tip),
    }
}

/// True for a script that copies a file and later copies it back.
fn restores_a_copy(code: &str) -> bool {
    let copy = r#"\b(?:cp|mv)(?: -\w+)* +("[^"]+"|[^\s;&|]+) +("[^"]+"|[^\s;&|]+)"#;
    regex::Regex::new(copy).is_ok_and(|re| {
        let copies: Vec<_> = re.captures_iter(code).map(|c| c.extract().1).collect();
        let is_undone = |(i, [from, to]): (usize, &[&str; 2])| copies[i..].contains(&[*to, *from]);
        copies.iter().enumerate().any(is_undone)
    })
}

/// A note for a script that writes a helper again which a pack or an earlier successful script of
/// this workspace has, with the same name and signature.
fn repeated_helper_note(code: &str, run_id: &str) -> Option<String> {
    let helpers = helper_signatures(code);
    if helpers.is_empty() {
        return None;
    }
    let names_in = |src: &str| -> Vec<String> {
        let there = helper_signatures(src);
        let common = helpers.iter().filter(|h| there.contains(h));
        common.map(|(name, _)| format!("`{name}`")).collect()
    };
    for (pack, _) in list_packs(None).unwrap_or_default() {
        if !crate::packs::pack_active(pack.scope) {
            continue;
        }
        let src = pack
            .helpers_path
            .and_then(|p| std::fs::read_to_string(p).ok());
        let names = names_in(&src.unwrap_or_default());
        if !names.is_empty() {
            return Some(format!(
                "[boiler note: pack `{0}` already has {1}; pass packs=[\"{0}\"] and leave the fn out]",
                pack.name,
                names.join(", ")
            ));
        }
    }
    let earlier = run_store::successful_except(run_id);
    let repeats: Vec<Vec<String>> = earlier.iter().map(|s| names_in(s)).collect();
    let repeats: Vec<_> = repeats.into_iter().filter(|n| !n.is_empty()).collect();
    // At the 2nd, 3rd, 5th, 9th ... script with the helper, so that an ignored note does not nag.
    if !repeats.len().is_power_of_two() {
        return None;
    }
    Some(format!(
        "[boiler note: {} was also in an earlier script; keep it with boiler_pack(action=\"extend\", name=\"helpers\", helpers_code=\"pub fn ...\"), then pass packs=[\"helpers\"]]",
        repeats.last()?.join(", ")
    ))
}

/// How to repeat a call in which some edits did not apply.
fn repeat_edits_note(id: &str, failed: &[usize]) -> String {
    let which: Vec<String> = failed.iter().map(|i| (i + 1).to_string()).collect();
    format!(
        "[boiler run_id={id}] The edits and the code are kept. Send run_id=\"{id}\" with only edits {}, corrected and in this order.",
        which.join(", ")
    )
}

/// True when a script can only be shell code: its first command is a program with an argument, a
/// variable or a shell keyword, in a form that Rust does not have.
fn looks_like_shell(code: &str) -> bool {
    static FIRST: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let first = FIRST.get_or_init(|| {
        regex::Regex::new(
            r#"^(?:set -[a-z]|(?:cd|git|gh|npm|npx|pnpm|yarn|bun|node|python3?|uv|pip3?|php|composer|cargo|go|make|docker|kubectl|ls|cat|head|tail|grep|rg|find|sed|awk|jq|curl|wget|echo|printf|export|source|mkdir|rm|cp|mv|touch|chmod|bash|sh|zsh|time|sleep|which|test|brew|ssh|boiler)[ \t]+(?:-{1,2}[A-Za-z]|[\w./~"'$@])|[A-Za-z_]\w*=[^=]|for \w+ in [^{]*;\s*do\b|(?:if|while) (?:\[|!? ?\w+ .*;\s*(?:then|do)\b))"#,
        )
        .expect("a fixed pattern")
    });
    let mut lines = code.lines().map(str::trim);
    match lines.find(|l| {
        !l.is_empty() && (!l.starts_with('#') || l.starts_with("#!/") || l.starts_with("#["))
    }) {
        Some(l) if l.starts_with("#!") => l.ends_with("sh") || l.contains("sh "),
        Some(l) => first.is_match(l),
        None => false,
    }
}

fn handle_boiler_run(args: &Value, ctx: Option<&mut Call>) -> (Value, bool) {
    let kept_lang = || run_store::load_lang(args["run_id"].as_str()?.trim());
    let lang = args["lang"].as_str().map(str::to_string).or_else(kept_lang);
    // Before the edits, so that the same call can be sent again.
    if lang.is_none_or(|l| l.trim().eq_ignore_ascii_case("rust"))
        && args["code"].as_str().is_some_and(looks_like_shell)
    {
        let text = "This is a shell script, and `boiler_run` reads `code` as Rust by default. Send the same call with lang=\"sh\". Nothing ran and no file was changed.";
        return (tool_text_result(text.to_string(), true), false);
    }
    let flag = |k: &str| args.get(k).and_then(|v| v.as_bool()) == Some(true);
    let mut edits = match args.get("edits") {
        Some(Value::Array(edits)) => edits.clone(),
        _ => Vec::new(),
    };
    let blocks = args.get("edit_blocks").and_then(|v| v.as_str());
    if let Some(blocks) = blocks.filter(|b| !b.trim().is_empty()) {
        match parse_blocks(blocks) {
            Ok(more) => edits.extend(more),
            Err(e) => return (tool_text_result(e, true), false),
        }
    }
    let str_arg = |k: &str| {
        args.get(k)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let run_id = str_arg("run_id");
    let kept = run_id.and_then(|id| Some((id, run_store::load_edits(id)?)));
    if let Some((id, (mut all, failed))) = kept {
        // All edits again is fine too, and other ones after a dry run.
        let replaced = failed.is_empty() && !edits.is_empty();
        if edits.len() != all.len() && !replaced {
            if edits.len() != failed.len() {
                let text = format!(
                    "{} edits are missing, so nothing ran and no file was changed.\n{}",
                    failed.len(),
                    repeat_edits_note(id, &failed)
                );
                return (tool_text_result(text, true), false);
            }
            for (at, edit) in failed.into_iter().zip(edits) {
                all[at] = edit;
            }
            edits = all;
        }
    }
    if edits.is_empty() {
        return run_script(args, ctx);
    }
    if flag("read_only") {
        let text = "`edits` writes files, so it does not work with read_only".to_string();
        return (tool_text_result(text, true), false);
    }
    let in_session = ctx.is_some();
    let id_to_keep = || {
        run_id.map(str::to_string).or_else(|| {
            let code = str_arg("code").unwrap_or("");
            let n = in_session.then(|| run_store::alloc(code)).flatten()?;
            Some(format!("r{n}"))
        })
    };
    let mut note = match apply_file_edits(&edits, flag("dry_run")) {
        Ok(note) => note,
        Err(e) => {
            let mut text = e.text;
            if let Some(id) = id_to_keep().filter(|_| !e.failed.is_empty()) {
                if let (Some(id), Some(code)) = (run_id, str_arg("code")) {
                    run_store::save(id, code);
                }
                if let Some(lang) = str_arg("lang") {
                    run_store::save_lang(&id, &lang.to_ascii_lowercase());
                }
                if run_store::save_edits(&id, &edits, &e.failed).is_some() {
                    text = format!("{text}\n{}", repeat_edits_note(&id, &e.failed));
                }
            }
            return (tool_text_result(text, true), false);
        }
    };
    // A kept call without code has an empty script.
    let is_empty = |id| run_store::load(id).is_some_and(|c| c.trim().is_empty());
    let no_code = str_arg("code").is_none() && run_id.is_none_or(is_empty);
    let mut kept_args = None;
    if flag("dry_run") {
        let kept = id_to_keep().filter(|id| run_store::save_edits(id, &edits, &[]).is_some());
        if let Some(id) = kept {
            let then = if no_code { "" } else { " and run the code" };
            note.push_str(&format!(
                "\n[boiler run_id={id}] Nothing is written yet. Send run_id=\"{id}\" without dry_run to write these edits{then}."
            ));
            let args = kept_args.insert(args.clone());
            args["run_id"] = Value::String(id);
        }
    } else if let Some(id) = run_id {
        run_store::remove_edits(id);
    }
    if no_code {
        return (tool_text_result(note, false), false);
    }
    let (mut res, changed) = run_script(kept_args.as_ref().unwrap_or(args), ctx);
    let text = res["content"][0]["text"].as_str().unwrap_or("");
    let hint = if res["isError"] == true && !flag("dry_run") {
        " The edits are written, only the code failed. Run it again with run_id, without the edits."
    } else {
        ""
    };
    res["content"][0]["text"] = Value::String(format!("{note}{hint}\n{text}"));
    (res, changed)
}

fn run_script(args: &Value, ctx: Option<&mut Call>) -> (Value, bool) {
    let session = ctx.as_ref().map(|c| c.session);
    let explicit_code = args.get("code").and_then(|v| v.as_str());
    let req_run_id = args
        .get("run_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let patches = args.get("patch").and_then(|v| v.as_array());
    let has_edits = ["edits", "edit_blocks"].iter().any(|k| !args[*k].is_null());

    let (code, active_run_id) = match (req_run_id, explicit_code) {
        (Some(rid), code_opt) => {
            let base = if let Some(c) = code_opt {
                c.to_string()
            } else if let Some(saved) =
                run_store::load(rid).or_else(|| lock(&session?.runs).get(rid).cloned())
            {
                saved
            } else {
                let mut ids: Vec<u64> = run_store::ids();
                if let Some(s) = session {
                    ids.extend(lock(&s.runs).keys().filter_map(|k| run_store::num(k)));
                }
                ids.sort_unstable();
                ids.dedup();
                let skipped = ids.len().saturating_sub(20);
                let mut valid = ids[skipped..]
                    .iter()
                    .map(|n| format!("r{n}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                if valid.is_empty() {
                    valid = "none yet".to_string();
                } else if skipped > 0 {
                    valid = format!("{valid} (and {skipped} older)");
                }
                return (
                    tool_text_result(
                        format!(
                            "unknown `run_id` `{rid}` in this workspace; valid run ids: {valid}"
                        ),
                        true,
                    ),
                    false,
                );
            };
            let patched = if let Some(p_arr) = patches {
                match apply_run_patches(base, p_arr) {
                    Ok(s) => s,
                    Err(e) => {
                        return (
                            tool_text_result(format!("{e}\n[boiler run_id={rid}]"), true),
                            false,
                        )
                    }
                }
            } else {
                base
            };
            if let Some(s) = session {
                run_store::save(rid, &patched);
                lock(&s.runs).insert(rid.to_string(), patched.clone());
            }
            (patched, Some(rid.to_string()))
        }
        (None, Some(c_str)) => {
            let mut src = c_str.to_string();
            if let Some(p_arr) = patches {
                match apply_run_patches(src, p_arr) {
                    Ok(s) => src = s,
                    Err(e) => return (tool_text_result(e, true), false),
                }
            }
            let rid = session.map(|s| {
                let mut runs = lock(&s.runs);
                // Disk first, so the id outlives this server; memory only if the cache is not writable.
                let n = run_store::alloc(&src).unwrap_or_else(|| {
                    let last = runs.keys().filter_map(|k| run_store::num(k)).max();
                    last.unwrap_or(0) + 1
                });
                let id = format!("r{n}");
                runs.insert(id.clone(), src.clone());
                id
            });
            (src, rid)
        }
        (None, None) => {
            return (
                tool_text_result(
                    "missing required argument `code` (or `edits`, or an existing `run_id`)"
                        .to_string(),
                    true,
                ),
                false,
            );
        }
    };
    if let Some(folder) = call_folder(&code, &Value::Null) {
        crate::compact::set_gain_folder(Some(&folder));
    }
    let rid_tag = active_run_id
        .as_deref()
        .map(|id| format!(" run_id={id}"))
        .unwrap_or_default();
    // Every patchable failure ends with its id so the agent can `run_id`+`patch` instead of resending.
    let err_result = |e: String| {
        let text = if rid_tag.is_empty() {
            e
        } else {
            format!("{e}\n[boiler{rid_tag}]")
        };
        (tool_text_result(text, true), false)
    };
    let release = args
        .get("release")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let save_as = args
        .get("save_as")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let save_scope = match args.get("save_scope").and_then(|v| v.as_str()) {
        Some(s) => match ToolScope::from_str(s) {
            Ok(sc) => Some(sc),
            Err(e) => return (tool_text_result(format!("{e}"), true), false),
        },
        None => None,
    };
    let save_desc = args
        .get("save_description")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let save_tags = extract_str_array(args.get("save_tags"));
    let save_usage = args
        .get("save_usage")
        .and_then(|v| v.as_str())
        .map(str::to_string);

    let timeout_secs = args
        .get("timeout_secs")
        .and_then(|v| v.as_u64())
        .unwrap_or(DEFAULT_TIMEOUT_SECS);
    let max_output = args
        .get("max_output")
        .and_then(|v| v.as_u64())
        .map(|v| v as usize)
        .unwrap_or(DEFAULT_MCP_MAX_OUTPUT);
    let compact = args
        .get("compact")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let capture_limit = if compact {
        max_output.max(4 * 1024 * 1024)
    } else {
        max_output
    };
    let stdin_data = args
        .get("stdin")
        .and_then(|v| v.as_str())
        .map(|s| s.as_bytes().to_vec());
    let pass_args = extract_str_array(args.get("args"));
    let packs = extract_str_array(args.get("packs"));
    let mut lang = args
        .get("lang")
        .and_then(|v| v.as_str())
        .map(|l| l.trim().to_ascii_lowercase())
        .or_else(|| run_store::load_lang(req_run_id?))
        .unwrap_or_else(|| "rust".to_string());
    match lang.as_str() {
        "py" => lang = "python".to_string(),
        "bash" | "shell" => lang = "sh".to_string(),
        _ => {}
    }
    if let Some(id) = &active_run_id {
        run_store::save_lang(id, &lang);
    }
    let py_packages = extract_str_array(args.get("py_packages"));

    if lang == "python" || lang == "sh" {
        let (name, helper) = if lang == "sh" {
            ("shell", "sh_strict(cmd)")
        } else {
            ("Python", "py_run(code, &[packages])")
        };
        let label = format!("boiler_run:{lang}");
        if save_as.is_some() {
            return err_result(format!(
                "save_as is not supported for {name} runs: nothing was run or saved. Save a Rust plate that calls {helper}, or drop save_as"
            ));
        }
        let is_on = |k: &str| args[k] == true;
        let kept_edits = active_run_id.as_deref().and_then(run_store::load_edits);
        if is_on("dry_run") && kept_edits.is_some() {
            let text =
                format!("The script did not run: for {name}, `dry_run` covers only the edits.");
            return (tool_text_result(text, false), false);
        }
        if ["read_only", "no_net", "dry_run"].into_iter().any(is_on) {
            return err_result(format!(
                "read_only, no_net and dry_run are not supported for {name} runs, only for Rust. The script did not run. Send it again without them"
            ));
        }
        if let Some(c) = ctx {
            c.let_next_start();
        }
        let res = if lang == "sh" {
            run_shell_snippet(&code, &pass_args, timeout_secs, capture_limit, stdin_data)
        } else {
            let no_note = |res| (res, None, false);
            run_python_snippet(
                &code,
                true,
                &py_packages,
                &pass_args,
                timeout_secs,
                capture_limit,
                stdin_data,
                true,
            )
            .map(no_note)
        };
        match res {
            Ok((res, failed_note, no_failure)) => {
                let raw_b = res.stdout.len() + res.stderr.len();
                let (stdout, stderr) = if compact {
                    (
                        crate::compact::compact_generic_output(
                            &res.stdout,
                            max_output,
                            Some(Path::new(".boiler_cache")),
                            &label,
                        )
                        .text,
                        crate::compact::compact_generic_output(
                            &res.stderr,
                            max_output,
                            Some(Path::new(".boiler_cache")),
                            &label,
                        )
                        .text,
                    )
                } else {
                    (res.stdout, res.stderr)
                };
                crate::compact::record_gain_event(
                    Path::new(".boiler_cache"),
                    "run",
                    &label,
                    0,
                    Some((raw_b, stdout.len() + stderr.len())),
                    res.total_ms,
                    res.cache_hit,
                );
                let mut text = stdout;
                if !stderr.is_empty() {
                    if !text.is_empty() && !text.ends_with('\n') {
                        text.push('\n');
                    }
                    text.push_str("[stderr]\n");
                    text.push_str(&stderr);
                }
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(&format!(
                    "[boiler lang={lang} exit={} exec_ms={:.1} total_ms={:.1}{rid_tag}]",
                    res.exit_code, res.exec_ms, res.total_ms
                ));
                if let Some(note) = failed_note {
                    text.push_str(&format!("\n{note}"));
                }
                if lang == "sh" && res.exit_code == 141 {
                    text.push_str("\n[boiler note: exit 141 means that a reader such as `head` closed the pipe before the command in front of it was done. The output of that pipe is complete; with `set -e` the script stops there.]");
                }
                if let Some(tip) = habit_tip(&code, has_edits) {
                    text.push_str(&format!("\n[boiler tip: {tip}]"));
                }
                return (
                    tool_text_result(text, res.exit_code != 0 && !no_failure),
                    false,
                );
            }
            Err(e) => return err_result(format!("{e}")),
        }
    } else if lang != "rust" {
        return (
            tool_text_result(
                format!("unknown lang `{lang}`; expected `rust`, `python` or `sh`"),
                true,
            ),
            false,
        );
    }

    let read_only = args
        .get("read_only")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let no_net = args
        .get("no_net")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let dry_run = args
        .get("dry_run")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let uses_mem = crate::packs::uses_mem(&packs, &code);
    let _guard = session.and_then(|s| s.bridge.mint_run_guard());
    let extra_env = _guard.as_ref().map(|g| g.env_vars()).unwrap_or_default();

    let saved_name = save_as.clone();
    let saved_scope = save_scope.unwrap_or(ToolScope::Local);
    let opts = RunOptions {
        code: code.to_string(),
        display_name: "<mcp>".to_string(),
        release,
        no_cache: false,
        auto_heal: true,
        timeout_secs,
        max_output: capture_limit,
        save_as,
        save_scope,
        save_desc,
        save_tags,
        save_usage,
        stdin_data,
        capture_output: true,
        args: pass_args,
        packs,
        extra_env,
        backend: Backend::from_env_or_str(None).unwrap_or(Backend::Auto),
        read_only,
        no_net,
        dry_run,
    };

    let res = match ctx {
        Some(c) if uses_mem => c.with_mem_worker(|w| run_snippet_warm(opts, w)),
        Some(c) => c.with_free_worker(|w| run_snippet_warm(opts, w)),
        None => run_snippet(opts),
    };
    match res {
        Ok(res) => {
            let raw_b = res.stdout.len() + res.stderr.len();
            let (stdout, stderr) = if compact {
                (
                    crate::compact::compact_generic_output(
                        &res.stdout,
                        max_output,
                        Some(Path::new(".boiler_cache")),
                        "boiler_run",
                    )
                    .text,
                    crate::compact::compact_generic_output(
                        &res.stderr,
                        max_output,
                        Some(Path::new(".boiler_cache")),
                        "boiler_run",
                    )
                    .text,
                )
            } else {
                (res.stdout, res.stderr)
            };
            // One event per MCP run: the runner skips `<mcp>` so the compaction is not counted twice.
            crate::compact::record_gain_event(
                Path::new(".boiler_cache"),
                "run",
                "boiler_run",
                res.input_bytes,
                Some((raw_b, stdout.len() + stderr.len())),
                res.total_ms,
                res.cache_hit,
            );
            let mut text = String::new();
            if !stdout.is_empty() {
                text.push_str(&stdout);
            }
            if !stderr.is_empty() {
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str("[stderr]\n");
                text.push_str(&stderr);
            }
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&format!(
                "[boiler exit={} cache_hit={} healed={} compile_ms={:.1} heal_ms={:.1} exec_ms={:.1} total_ms={:.1}{rid_tag}]",
                res.exit_code,
                res.cache_hit,
                res.healed,
                res.compile_ms,
                res.heal_ms,
                res.exec_ms,
                res.total_ms,
            ));
            if let Some(note) = crate::runner::take_heal_note().filter(|_| res.healed) {
                text.push_str(&format!("\n{note}"));
            }
            if let Some(id) = active_run_id.as_deref().filter(|_| res.exit_code == 0) {
                if !res.cache_hit {
                    if let Some(note) = repeated_helper_note(&code, id) {
                        text.push_str(&format!("\n{note}"));
                    }
                }
                run_store::mark_ok(id);
            }
            if let Some(tip) = habit_tip(&code, has_edits) {
                text.push_str(&format!("\n[boiler tip: {tip}]"));
            }
            if let Some(name) = &saved_name {
                text.push_str(&format!("\n{}", crate::tools::rerun_hint(name)));
                if let Some(note) = crate::tools::trust_note(saved_scope) {
                    text.push_str(&format!("\n{note}"));
                }
            }
            (
                tool_text_result(text, res.exit_code != 0),
                saved_name.is_some(),
            )
        }
        Err(e) => err_result(format!("{e}")),
    }
}

fn parse_optional_scope(val: Option<&Value>) -> Result<Option<ToolScope>> {
    match val.and_then(|v| v.as_str()) {
        None | Some("all") | Some("") => Ok(None),
        Some(s) => Ok(Some(ToolScope::from_str(s)?)),
    }
}

fn handle_boiler_plate(args: &Value, bridge: Option<&SessionBridge>) -> (Value, bool) {
    let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("run");
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    match action {
        "list" => {
            let scope = match parse_optional_scope(args.get("scope")) {
                Ok(s) => s,
                Err(e) => return (tool_text_result(format!("{e}"), true), false),
            };
            match list_tools_detailed(scope, &cwd) {
                Ok(items) if items.is_empty() => (
                    tool_text_result("(no saved tools)".to_string(), false),
                    false,
                ),
                Ok(items) => {
                    let vals: Vec<Value> = items.iter().map(ToolMeta::to_json_value).collect();
                    let mut text = serde_json::to_string_pretty(&vals).unwrap();
                    if items.iter().any(|t| t.scope != ToolScope::Global) {
                        if let Some(note) = crate::tools::trust_note(ToolScope::Local) {
                            text.push_str(&format!("\n{note}"));
                        }
                    }
                    (tool_text_result(text, false), false)
                }
                Err(e) => (tool_text_result(format!("{e}"), true), false),
            }
        }
        "search" => {
            let query = args.get("query").and_then(|v| v.as_str());
            let tag = args.get("tag").and_then(|v| v.as_str());
            match search_tools(query, tag, &cwd) {
                Ok(items) => {
                    let vals: Vec<Value> = items.iter().map(ToolMeta::to_json_value).collect();
                    (
                        tool_text_result(serde_json::to_string_pretty(&vals).unwrap(), false),
                        false,
                    )
                }
                Err(e) => (tool_text_result(format!("{e}"), true), false),
            }
        }
        "show" => {
            let Some(name) = args.get("name").and_then(|v| v.as_str()) else {
                return (
                    tool_text_result("missing `name` for show".to_string(), true),
                    false,
                );
            };
            let scope = match parse_optional_scope(args.get("scope")) {
                Ok(s) => s,
                Err(e) => return (tool_text_result(format!("{e}"), true), false),
            };
            match show_tool(name, scope) {
                Ok((meta, src)) => {
                    let mut out = meta.to_json_value();
                    out["source"] = Value::String(src.unwrap_or_default());
                    (
                        tool_text_result(serde_json::to_string_pretty(&out).unwrap(), false),
                        false,
                    )
                }
                Err(e) => (tool_text_result(format!("{e}"), true), false),
            }
        }
        "save" => {
            let Some(name) = args.get("name").and_then(|v| v.as_str()) else {
                return (
                    tool_text_result("missing `name` for save".to_string(), true),
                    false,
                );
            };
            let Some(code) = args.get("code").and_then(|v| v.as_str()) else {
                return (
                    tool_text_result("missing `code` for save".to_string(), true),
                    false,
                );
            };
            let scope = match parse_optional_scope(args.get("scope")) {
                Ok(Some(s)) => s,
                Ok(None) => ToolScope::Project,
                Err(e) => return (tool_text_result(format!("{e}"), true), false),
            };
            let desc = args.get("description").and_then(|v| v.as_str());
            let tags = extract_str_array(args.get("tags"));
            let usage = args.get("usage").and_then(|v| v.as_str());
            let release = args
                .get("release")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            match save_tool(name, scope, Some(code), desc, &tags, usage, release, None) {
                Ok(meta) => (
                    tool_text_result(
                        format!(
                            "{}\n{}{}",
                            serde_json::to_string_pretty(&meta.to_json_value()).unwrap(),
                            crate::tools::rerun_hint(&meta.name),
                            crate::tools::trust_note(scope)
                                .map(|n| format!("\n{n}"))
                                .unwrap_or_default()
                        ),
                        false,
                    ),
                    true,
                ),
                Err(e) => (tool_text_result(format!("{e}"), true), false),
            }
        }
        "promote" => {
            let Some(name) = args.get("name").and_then(|v| v.as_str()) else {
                return (
                    tool_text_result("missing `name` for promote".to_string(), true),
                    false,
                );
            };
            let to = match args.get("to").and_then(|v| v.as_str()) {
                Some(s) => match ToolScope::from_str(s) {
                    Ok(sc) => sc,
                    Err(e) => return (tool_text_result(format!("{e}"), true), false),
                },
                None => ToolScope::Global,
            };
            let desc = args.get("description").and_then(|v| v.as_str());
            let tags = extract_str_array(args.get("tags"));
            let usage = args.get("usage").and_then(|v| v.as_str());
            match promote_tool(name, to, desc, &tags, usage) {
                Ok(meta) => (
                    tool_text_result(
                        format!(
                            "{}{}",
                            serde_json::to_string_pretty(&meta.to_json_value()).unwrap(),
                            crate::tools::trust_note(to)
                                .map(|n| format!("\n{n}"))
                                .unwrap_or_default()
                        ),
                        false,
                    ),
                    true,
                ),
                Err(e) => (tool_text_result(format!("{e}"), true), false),
            }
        }
        "rm" => {
            let Some(name) = args.get("name").and_then(|v| v.as_str()) else {
                return (
                    tool_text_result("missing `name` for rm".to_string(), true),
                    false,
                );
            };
            let scope = match parse_optional_scope(args.get("scope")) {
                Ok(s) => s,
                Err(e) => return (tool_text_result(format!("{e}"), true), false),
            };
            match remove_tool_scoped(name, scope) {
                Ok(removed_from) => (
                    tool_text_result(
                        format!("removed {name} from {} scope", removed_from.as_str()),
                        false,
                    ),
                    true,
                ),
                Err(e) => (tool_text_result(format!("{e}"), true), false),
            }
        }
        "run" => {
            let Some(name) = args.get("name").and_then(|v| v.as_str()) else {
                return (
                    tool_text_result("missing `name` for run".to_string(), true),
                    false,
                );
            };
            let scope = match parse_optional_scope(args.get("scope")) {
                Ok(s) => s,
                Err(e) => return (tool_text_result(format!("{e}"), true), false),
            };
            let pass_args = extract_str_array(args.get("args"));
            let timeout_secs = args
                .get("timeout_secs")
                .and_then(|v| v.as_u64())
                .unwrap_or(DEFAULT_TIMEOUT_SECS);
            let max_output = args
                .get("max_output")
                .and_then(|v| v.as_u64())
                .map(|v| v as usize)
                .unwrap_or(DEFAULT_MCP_MAX_OUTPUT);
            let compact = args
                .get("compact")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let capture_limit = if compact {
                max_output.max(4 * 1024 * 1024)
            } else {
                max_output
            };
            let stdin_data = args
                .get("stdin")
                .and_then(|v| v.as_str())
                .map(|s| s.as_bytes().to_vec());

            let _guard = bridge.and_then(SessionBridge::mint_run_guard);
            let extra_env = _guard.as_ref().map(|g| g.env_vars()).unwrap_or_default();

            let start = std::time::Instant::now();
            match run_tool_with_env(
                name,
                scope,
                &pass_args,
                timeout_secs,
                capture_limit,
                stdin_data,
                true,
                &extra_env,
            ) {
                Ok((code, _timed_out, out, err, input_bytes)) => (
                    format_tool_exec_result(
                        name,
                        code,
                        out,
                        err,
                        compact,
                        max_output,
                        input_bytes,
                        start.elapsed().as_secs_f64() * 1000.0,
                    ),
                    false,
                ),
                Err(e) => (tool_text_result(format!("{e}"), true), false),
            }
        }
        other => (unknown_action("boiler_plate", other), false),
    }
}

fn parse_optional_pack_scope(val: Option<&Value>) -> Result<Option<PackScope>> {
    match val.and_then(|v| v.as_str()) {
        None | Some("all") | Some("") => Ok(None),
        Some(s) => Ok(Some(PackScope::from_str(s)?)),
    }
}

fn handle_boiler_pack(args: &Value) -> Value {
    let action = args
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("list");
    let offline = args
        .get("offline")
        .and_then(|v| v.as_bool())
        .unwrap_or_else(|| std::env::var("BOILER_OFFLINE").ok().as_deref() == Some("1"));

    match action {
        "list" => {
            let scope = match parse_optional_pack_scope(args.get("scope")) {
                Ok(s) => s,
                Err(e) => return tool_text_result(format!("{e}"), true),
            };
            match list_packs(scope) {
                Ok(items) => {
                    let vals: Vec<Value> = items
                        .iter()
                        .map(|(m, built)| {
                            let mut v = m.to_json_value(*built);
                            v["active"] = Value::Bool(crate::packs::pack_active(m.scope));
                            v
                        })
                        .collect();
                    let mut text = serde_json::to_string_pretty(&vals).unwrap();
                    if vals.iter().any(|v| v["active"] == false) {
                        text.push_str(&format!("\n{}", crate::tools::TRUST_NOTE));
                    }
                    tool_text_result(text, false)
                }
                Err(e) => tool_text_result(format!("{e}"), true),
            }
        }
        "show" => {
            let Some(name) = args.get("name").and_then(|v| v.as_str()) else {
                return tool_text_result("missing `name` for boiler_pack show".to_string(), true);
            };
            let scope = match parse_optional_pack_scope(args.get("scope")) {
                Ok(s) => s,
                Err(e) => return tool_text_result(format!("{e}"), true),
            };
            match show_pack(name, scope) {
                Ok((meta, built, helpers)) => {
                    let mut out = meta.to_json_value(built);
                    out["helpers_source"] = Value::String(helpers.unwrap_or_default());
                    tool_text_result(serde_json::to_string_pretty(&out).unwrap(), false)
                }
                Err(e) => tool_text_result(format!("{e}"), true),
            }
        }
        "build" => {
            let Some(name) = args.get("name").and_then(|v| v.as_str()) else {
                return tool_text_result("missing `name` for boiler_pack build".to_string(), true);
            };
            let scope = match parse_optional_pack_scope(args.get("scope")) {
                Ok(s) => s,
                Err(e) => return tool_text_result(format!("{e}"), true),
            };
            match build_pack(name, scope, offline) {
                Ok(rp) => tool_text_result(
                    serde_json::to_string_pretty(&json!({
                        "name": rp.name,
                        "crate_ident": rp.crate_ident,
                        "dylib_path": rp.dylib_path,
                        "fingerprint": rp.fingerprint,
                    }))
                    .unwrap(),
                    false,
                ),
                Err(e) => tool_text_result(format!("{e}"), true),
            }
        }
        "add" => {
            let Some(name) = args.get("name").and_then(|v| v.as_str()) else {
                return tool_text_result("missing `name` for boiler_pack add".to_string(), true);
            };
            let scope = match parse_optional_pack_scope(args.get("scope")) {
                Ok(Some(s)) => s,
                Ok(None) => PackScope::Project,
                Err(e) => return tool_text_result(format!("{e}"), true),
            };
            let desc = args
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let tags = extract_str_array(args.get("tags"));
            let crates = match args.get("crates") {
                Some(v) => match parse_crates_map_json(v) {
                    Ok(m) => m,
                    Err(e) => return tool_text_result(format!("{e}"), true),
                },
                None => BTreeMap::new(),
            };
            let helpers_code = args.get("helpers_code").and_then(|v| v.as_str());

            let has_external = crates.values().any(CrateDepSpec::is_external);
            let allow_ext = std::env::var("BOILER_ALLOW_MCP_PACK_ADD").ok().as_deref() == Some("1");
            if has_external && !allow_ext {
                let specs: Vec<String> = crates
                    .iter()
                    .map(|(k, v)| match v {
                        CrateDepSpec::Registry {
                            version, features, ..
                        } => {
                            if features.is_empty() {
                                format!("{k}={version}")
                            } else {
                                format!("{k}={version}[{}]", features.join(","))
                            }
                        }
                        CrateDepSpec::Path { path, .. } => format!("{k}=path:{path}"),
                    })
                    .collect();
                return tool_text_result(
                    format!(
                        "Adding external crates.io dependencies via MCP is gated for safety. Ask the user to approve and run:\n  boiler pack add {name} --scope {} --crates \"{}\"\n(Or set BOILER_ALLOW_MCP_PACK_ADD=1 if pre-approved; pure helper packs without external registry crates are allowed directly.)",
                        scope.as_str(),
                        specs.join(",")
                    ),
                    true,
                );
            }

            let bundled = crate::packs::bundled_crates_note(&crates);
            match add_pack(name, scope, desc, tags, crates, helpers_code, true, offline) {
                Ok((meta, rp)) => {
                    let mut out = meta.to_json_value(rp.is_some());
                    if let Some(built) = rp {
                        out["dylib_path"] = Value::String(built.dylib_path.display().to_string());
                    }
                    let mut text = serde_json::to_string_pretty(&out).unwrap();
                    if let Some(note) = bundled {
                        text.push_str(&format!("\n{note}"));
                    }
                    if !crate::packs::pack_active(meta.scope) {
                        text.push_str(&format!("\n{}", crate::tools::TRUST_NOTE));
                    }
                    tool_text_result(text, false)
                }
                Err(e) => tool_text_result(format!("{e}"), true),
            }
        }
        "extend" => {
            let text = |k: &str| args.get(k).and_then(|v| v.as_str());
            let (Some(name), Some(code)) = (text("name"), text("helpers_code")) else {
                let e = "boiler_pack extend needs `name` and `helpers_code`";
                return tool_text_result(e.to_string(), true);
            };
            let scope = match parse_optional_pack_scope(args.get("scope")) {
                Ok(s) => s,
                Err(e) => return tool_text_result(format!("{e}"), true),
            };
            match crate::packs::extend_pack(name, scope, code, offline) {
                Ok((meta, built)) => {
                    let has = built.map(|b| b.exports.join(", ")).unwrap_or_default();
                    let mut text = format!(
                        "pack `{name}` ({}) has: {has}. Use it with packs=[\"{name}\"].",
                        meta.scope.as_str()
                    );
                    if !crate::packs::pack_active(meta.scope) {
                        text.push_str(&format!("\n{}", crate::tools::TRUST_NOTE));
                    }
                    tool_text_result(text, false)
                }
                Err(e) => tool_text_result(format!("{e:#}"), true),
            }
        }
        "rm" => {
            let Some(name) = args.get("name").and_then(|v| v.as_str()) else {
                return tool_text_result("missing `name` for boiler_pack rm".to_string(), true);
            };
            let scope = match parse_optional_pack_scope(args.get("scope")) {
                Ok(s) => s,
                Err(e) => return tool_text_result(format!("{e}"), true),
            };
            match remove_pack(name, scope) {
                Ok(removed_from) => tool_text_result(
                    format!("removed pack `{name}` from {} scope", removed_from.as_str()),
                    false,
                ),
                Err(e) => tool_text_result(format!("{e}"), true),
            }
        }
        other => unknown_action("boiler_pack", other),
    }
}

fn handle_boiler_upstream(args: &Value, bridge: Option<&SessionBridge>) -> Value {
    let action = args
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("list");
    let local_mgr;
    let mgr_arc = match bridge {
        Some(b) => Arc::clone(&b.manager),
        None => {
            local_mgr = Arc::new(Mutex::new(UpstreamManager::from_env()));
            local_mgr
        }
    };
    let mut mgr = lock(&mgr_arc);
    mgr.reload_configs();

    match action {
        "list" => {
            let inactive = crate::upstreams::inactive_project_upstreams();
            let mut items: Vec<Value> = mgr
                .configs()
                .values()
                .map(|c| c.to_summary_json())
                .collect();
            items.extend(inactive.iter().map(|c| {
                let mut v = c.to_summary_json();
                v["active"] = Value::Bool(false);
                v
            }));
            let mut text = serde_json::to_string_pretty(&items).unwrap();
            if !inactive.is_empty() {
                text.push_str(&format!("\n{}", crate::tools::TRUST_NOTE));
            }
            tool_text_result(text, false)
        }
        "search" => {
            let server = args.get("server").and_then(|v| v.as_str());
            let query = args.get("query").and_then(|v| v.as_str());
            match mgr.search_tools(server, query) {
                Ok(items) => tool_text_result(serde_json::to_string_pretty(&items).unwrap(), false),
                Err(e) => tool_text_result(format!("{e}"), true),
            }
        }
        "inspect" => {
            let Some(server) = args.get("server").and_then(|v| v.as_str()) else {
                return tool_text_result(
                    "missing `server` for boiler_upstream inspect".to_string(),
                    true,
                );
            };
            let Some(tool) = args.get("tool").and_then(|v| v.as_str()) else {
                return tool_text_result(
                    "missing `tool` for boiler_upstream inspect".to_string(),
                    true,
                );
            };
            match mgr.inspect_tool(server, tool) {
                Ok(v) => tool_text_result(serde_json::to_string_pretty(&v).unwrap(), false),
                Err(e) => tool_text_result(format!("{e}"), true),
            }
        }
        other => unknown_action("boiler_upstream", other),
    }
}

fn handle_boiler_state(args: &Value) -> Value {
    let Some(action) = args.get("action").and_then(|v| v.as_str()) else {
        return tool_text_result("missing `action`".to_string(), true);
    };
    match action {
        "list" => match state_list() {
            Ok(keys) if keys.is_empty() => tool_text_result("(empty)".to_string(), false),
            Ok(keys) => tool_text_result(keys.join("\n"), false),
            Err(e) => tool_text_result(format!("{e}"), true),
        },
        "get" => {
            let Some(key) = args.get("key").and_then(|v| v.as_str()) else {
                return tool_text_result("missing `key`".to_string(), true);
            };
            match state_get(key) {
                Ok(txt) => tool_text_result(txt, false),
                Err(e) => tool_text_result(format!("{e}"), true),
            }
        }
        "set" => {
            let Some(key) = args.get("key").and_then(|v| v.as_str()) else {
                return tool_text_result("missing `key`".to_string(), true);
            };
            let Some(val) = args.get("value") else {
                return tool_text_result("missing `value`".to_string(), true);
            };
            match state_set(key, val) {
                Ok(k) => tool_text_result(format!("stored `{k}`"), false),
                Err(e) => tool_text_result(format!("{e}"), true),
            }
        }
        "delete" => {
            let Some(key) = args.get("key").and_then(|v| v.as_str()) else {
                return tool_text_result("missing `key`".to_string(), true);
            };
            match state_delete(key) {
                Ok(k) => tool_text_result(format!("deleted `{k}`"), false),
                Err(e) => tool_text_result(format!("{e}"), true),
            }
        }
        other => unknown_action("boiler_state", other),
    }
}

fn collect_mem_load_specs(args: &Value) -> Vec<Value> {
    let mut specs = Vec::new();
    match args.get("load") {
        Some(Value::Array(arr)) => {
            for item in arr {
                match item {
                    Value::Object(_) => specs.push(item.clone()),
                    Value::String(s) if !s.trim().is_empty() => {
                        specs.push(json!({ "path": s }));
                    }
                    _ => {}
                }
            }
        }
        Some(Value::Object(_)) => {
            specs.push(args["load"].clone());
        }
        Some(Value::String(s)) if !s.trim().is_empty() => {
            specs.push(json!({ "path": s }));
        }
        _ => {}
    }
    if let Some(path) = args
        .get("path")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let mut obj = serde_json::Map::new();
        obj.insert("path".to_string(), json!(path));
        if let Some(table) = args
            .get("table")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            obj.insert("table".to_string(), json!(table));
        }
        if let Some(sheet) = args
            .get("sheet")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            obj.insert("sheet".to_string(), json!(sheet));
        }
        if let Some(fr) = args
            .get("filter_regex")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            obj.insert("filter_regex".to_string(), json!(fr));
        }
        if let Some(idx) = args.get("index").filter(|v| !v.is_null()) {
            obj.insert("index".to_string(), idx.clone());
        }
        specs.push(Value::Object(obj));
    }
    specs
}

fn handle_boiler_mem(args: &Value, worker: Option<&mut WarmWorker>) -> Value {
    let Some(action) = args.get("action").and_then(|v| v.as_str()) else {
        return tool_text_result("missing `action` for boiler_mem".to_string(), true);
    };
    // Checked here: the worker path would answer only `unknown mem action`.
    if !tool_actions("boiler_mem").iter().any(|a| a == action) {
        return unknown_action("boiler_mem", action);
    }
    let key = args.get("key").and_then(|v| v.as_str());
    let value = args.get("value");
    let sql = args.get("sql").and_then(|v| v.as_str());
    let load_specs = if action == "inspect" {
        Vec::new()
    } else {
        collect_mem_load_specs(args)
    };
    let out = args.get("out").and_then(|v| v.as_str());
    let mut extra = serde_json::Map::new();
    if action == "inspect" {
        let inspect_path = args
            .get("path")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(".");
        extra.insert("path".to_string(), json!(inspect_path));
    }
    if let Some(queries) = args.get("queries").and_then(Value::as_object) {
        // `[[name, sql], ...]`: the worker sorts object keys, an array keeps the written order.
        let pairs = queries.iter().map(|(k, v)| json!([k, v])).collect();
        extra.insert("queries".to_string(), Value::Array(pairs));
    }
    if let Some(flatten) = args.get("flatten").and_then(|v| v.as_bool()) {
        extra.insert("flatten".to_string(), json!(flatten));
    }
    if let Some(title) = args
        .get("title")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        extra.insert("title".to_string(), json!(title));
    }
    if let Some(max_rows) = args.get("max_rows").and_then(|v| v.as_u64()) {
        extra.insert("max_rows".to_string(), json!(max_rows));
    }

    if let Some(worker) = worker {
        if worker.is_available() {
            let mem_start = std::time::Instant::now();
            return match worker.call_mem_req_ext(
                action,
                key,
                value,
                sql,
                Some(&load_specs),
                out,
                (!extra.is_empty()).then_some(&extra),
            ) {
                Ok(v) => {
                    let raw = serde_json::to_string(&v).unwrap();
                    let raw_b = raw.len();
                    let text = if raw_b > DEFAULT_MCP_MAX_OUTPUT {
                        let trunc = crate::runner::truncate_and_save(
                            raw.as_bytes(),
                            DEFAULT_MCP_MAX_OUTPUT,
                        );
                        let mut text = String::from_utf8_lossy(&trunc).into_owned();
                        text.push_str(
                            "\n[truncated; use LIMIT or pass out=\"file.jsonl\" to export all rows]",
                        );
                        text
                    } else {
                        raw
                    };
                    if matches!(action, "sql" | "load" | "tables" | "inspect") {
                        // Same as `boiler mem`: source file bytes read, JSON output before and after truncation.
                        let src_b: usize = load_specs
                            .iter()
                            .filter_map(|s| s.get("path"))
                            .chain(extra.get("path"))
                            .filter_map(|p| std::fs::metadata(p.as_str()?).ok())
                            .filter(|m| m.is_file())
                            .map(|m| m.len() as usize)
                            .sum();
                        crate::compact::record_gain_event(
                            Path::new(".boiler_cache"),
                            "mem",
                            &format!("mem:{action}"),
                            src_b,
                            Some((raw_b, text.len())),
                            mem_start.elapsed().as_secs_f64() * 1000.0,
                            true,
                        );
                    }
                    tool_text_result(text, false)
                }
                Err(e) => tool_text_result(format!("{e:#}"), true),
            };
        }
    }

    // Fallback when running without an active boiler_worker binary (e.g. unit dispatch tests)
    let kv_dir = std::env::var("BOILER_SESSION_DIR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(".boiler_cache/session"))
        .join("kv");
    let valid_key = |k: &str| -> Result<String> {
        if k.is_empty()
            || k.contains("..")
            || !k
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        {
            anyhow::bail!("invalid session key `{k}`");
        }
        Ok(k.to_string())
    };
    match action {
        "list" => {
            let mut keys = Vec::new();
            if let Ok(rd) = std::fs::read_dir(&kv_dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("bin") {
                        if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                            keys.push(stem.to_string());
                        }
                    }
                }
            }
            keys.sort();
            tool_text_result(serde_json::to_string_pretty(&keys).unwrap(), false)
        }
        "get" => match key.ok_or_else(|| anyhow::anyhow!("missing `key`")).and_then(valid_key) {
            Ok(k) => match std::fs::read_to_string(kv_dir.join(format!("{k}.bin"))) {
                Ok(txt) => tool_text_result(txt, false),
                Err(e) => tool_text_result(format!("failed to read `{k}`: {e}"), true),
            },
            Err(e) => tool_text_result(format!("{e}"), true),
        },
        "set" => match key.ok_or_else(|| anyhow::anyhow!("missing `key`")).and_then(valid_key) {
            Ok(k) => {
                let val = value.cloned().unwrap_or(Value::Null);
                if let Err(e) = std::fs::create_dir_all(&kv_dir) {
                    return tool_text_result(format!("{e}"), true);
                }
                match std::fs::write(kv_dir.join(format!("{k}.bin")), serde_json::to_vec(&val).unwrap()) {
                    Ok(()) => tool_text_result("null".to_string(), false),
                    Err(e) => tool_text_result(format!("{e}"), true),
                }
            }
            Err(e) => tool_text_result(format!("{e}"), true),
        },
        "rm" => match key.ok_or_else(|| anyhow::anyhow!("missing `key`")).and_then(valid_key) {
            Ok(k) => {
                let p = kv_dir.join(format!("{k}.bin"));
                let existed = if p.exists() {
                    let _ = std::fs::remove_file(p);
                    true
                } else {
                    false
                };
                tool_text_result(existed.to_string(), false)
            }
            Err(e) => tool_text_result(format!("{e}"), true),
        },
        "clear" => {
            if kv_dir.exists() {
                let _ = std::fs::remove_dir_all(&kv_dir);
            }
            tool_text_result("null".to_string(), false)
        }
        "sql" | "load" | "tables" | "inspect" => tool_text_result(
            "boiler_mem SQL/load/tables/inspect actions require the warm `boiler_worker` binary (run scripts/build.sh)"
                .to_string(),
            true,
        ),
        other => unknown_action("boiler_mem", other),
    }
}

fn handle_boiler_info(args: &Value) -> Value {
    if let Some(q) = args
        .get("query")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return tool_text_result(crate::docs::format_docs_brief(q), false);
    }
    match collect_info_json(&PathBuf::from(".boiler_cache")) {
        Ok(info) => tool_text_result(serde_json::to_string(&info).unwrap(), false),
        Err(e) => tool_text_result(format!("{e}"), true),
    }
}

fn handle_dynamic_tool(
    mcp_name: &str,
    args: &Value,
    bridge: Option<&SessionBridge>,
) -> Option<Value> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let Some(meta) = resolve_dynamic_mcp_tool(mcp_name, &cwd) else {
        let plate = crate::tools::untrusted_workspace_plate(mcp_name, &cwd)?;
        return Some(tool_text_result(
            format!(
                "`{plate}` is a plate in this workspace, not offered as a tool because this workspace is not trusted.\n\
                 Look at it with boiler_plate action=show name={plate}; it can still run from source with boiler_plate action=run name={plate}.\n\
                 A person can enable this workspace's plates and upstream servers by running `boiler trust`."
            ),
            true,
        ));
    };
    let pass_args = extract_str_array(args.get("args"));
    let timeout_secs = args
        .get("timeout_secs")
        .and_then(|v| v.as_u64())
        .unwrap_or(DEFAULT_TIMEOUT_SECS);
    let max_output = args
        .get("max_output")
        .and_then(|v| v.as_u64())
        .map(|v| v as usize)
        .unwrap_or(DEFAULT_MCP_MAX_OUTPUT);
    let compact = args
        .get("compact")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let capture_limit = if compact {
        max_output.max(4 * 1024 * 1024)
    } else {
        max_output
    };
    let stdin_data = args
        .get("stdin")
        .and_then(|v| v.as_str())
        .map(|s| s.as_bytes().to_vec());

    let _guard = bridge.and_then(SessionBridge::mint_run_guard);
    let extra_env = _guard.as_ref().map(|g| g.env_vars()).unwrap_or_default();

    let start = std::time::Instant::now();
    match run_tool_with_env(
        &meta.name,
        Some(meta.scope),
        &pass_args,
        timeout_secs,
        capture_limit,
        stdin_data,
        true,
        &extra_env,
    ) {
        Ok((code, _timed_out, out, err, input_bytes)) => Some(format_tool_exec_result(
            &meta.name,
            code,
            out,
            err,
            compact,
            max_output,
            input_bytes,
            start.elapsed().as_secs_f64() * 1000.0,
        )),
        Err(e) => Some(tool_text_result(format!("{e}"), true)),
    }
}

/// Injected into the client's system prompt via the `initialize` result.
const MCP_INSTRUCTIONS: &str = "Use boiler over python3/node/bash scripts for files, audits, edits, configs, logs, stats. Python (`lang=\"python\"`) only for PyPI/ML; shell: `lang=\"sh\"`.\n\
Edit and test in one call: `boiler_run(edits=[{path,old,new}], lang=\"sh\", code=\"npm test\")`; also `edit_blocks`.\n\
Look first: `boiler_mem(action=\"inspect\", path=\"f\")` (files/repo), `action=\"load\"` (columns). Never guess columns; boiler output is authoritative.\n\
`boiler_run`: Rust statements (`fn main` optional); json!, Value, Regex, Result, anyhow!, bail!, maps/sets, Serde, Itertools, rayon, bundled crates in scope. Helpers (&str|PathBuf): read(p)?, read_symbol(p,n)?, repo_overview(d)?, write(p,s)?, append(p,s)?, write_json(p,&v)?, glob_files(\"src/**/*.rs\")?, walk_repo(d,&[\".rs\"]) (both Vec<PathBuf>), json_file(p)?, jsonl_file(p)?, yaml_to_json(&s)?, toml_file(p)?, toml_set(&mut doc,k,v,None)?, v.str_at/i64_at/f64_at/arr_at, regex_cached(p)?, counter(it), percentile(&xs,99.0), xlsx_rows(p,s)?, xlsx_write(p,s,&rows)?, pdf_text(p)?, git_show(rev,p)?, stage_hunks(p,re)?, json_diff(&a,&b), diff_dirs(a,b)?, img_diff(a,b,fuzz)?, around(p,re,80,200,5)? (minified files), show_lines(&[(p,from,to)])?, line_refs(text,root)? (path:line -> code), check_quotes(&[(p,line,s)]), render_template(t,&ctx)?, sh(c)?, checks(&[c])?. Patch via `run_id`; save via `save_as`. Search `boiler_info(query=...)` before you write a helper.\n\
`boiler_mem(action=\"sql\")`: jsonl/csv/tsv/json/yaml/toml(@k.p)/xlsx(@S,@*), fs:|text:|lines:|symbols:|imports:|deps: (manifests, lock files)|schema:|pdf:|docx:|logs:|env: (secrets masked)|git:log|files|blame|diff|show rev:file (`load=[{path,table}]`). In sh: `cmd | boiler mem sql - \"SELECT .. FROM stdin\"`. SQL: percentile, median, stddev, REGEXP, sha256, html_*, FTS5, ATTACH. `queries`+`out=\"r.json\"` writes reports.";

fn dispatch_with_context(req: &Value, mut ctx: Option<&mut Call>) -> (Option<Value>, bool) {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");

    // Notifications have no id; never send a response for them.
    if id.is_none() || method == "notifications/initialized" {
        return (None, false);
    }
    let id = id.unwrap();

    let mut tools_changed = false;
    let resp = match method {
        "initialize" => {
            if let Some(c) = ctx {
                let mut worker = WarmWorker::new();
                worker.prewarm();
                lock(&c.session.free_workers).push(worker);
            }
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": { "listChanged": true } },
                    "serverInfo": { "name": "boiler", "version": crate::docs::VERSION },
                    "instructions": MCP_INSTRUCTIONS
                }
            })
        }
        "ping" => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": { "tools": tools_schema() }
        }),
        "tools/call" => {
            let params = req.get("params").cloned().unwrap_or(json!({}));
            let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            let folder = call_folder("", &args);
            crate::compact::set_gain_folder(folder.as_deref());
            let bridge = ctx.as_ref().map(|c| &c.session.bridge);
            // These let the next call start by themselves, when their part that needs the order
            // of the calls is done, or at their end: the next call can need what they save.
            let ordered = match tool_name {
                "boiler_run" | "boiler_mem" | "boiler_state" | "boiler_pack" => true,
                "boiler_plate" | "boiler_tool" => {
                    args["action"].as_str().is_some_and(|a| a != "run")
                }
                _ => false,
            };
            if let Some(c) = ctx.as_deref_mut().filter(|_| !ordered) {
                c.let_next_start();
            }
            let result = match tool_name {
                "boiler_run" => {
                    let (r, changed) = handle_boiler_run(&args, ctx);
                    tools_changed = changed;
                    r
                }
                "boiler_plate" | "boiler_tool" => {
                    let (r, changed) = handle_boiler_plate(&args, bridge);
                    tools_changed = changed;
                    r
                }
                "boiler_pack" => handle_boiler_pack(&args),
                "boiler_upstream" => handle_boiler_upstream(&args, bridge),
                "boiler_state" => handle_boiler_state(&args),
                "boiler_mem" => match ctx {
                    Some(c) => c.with_mem_worker(|w| handle_boiler_mem(&args, Some(w))),
                    None => handle_boiler_mem(&args, None),
                },
                "boiler_info" => handle_boiler_info(&args),
                other => handle_dynamic_tool(other, &args, bridge)
                    .unwrap_or_else(|| tool_text_result(format!("unknown tool `{other}`"), true)),
            };
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": result
            })
        }
        other => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("Method not found: {other}") }
        }),
    };
    (Some(resp), tools_changed)
}

pub fn dispatch_with_notify(req: &Value) -> (Option<Value>, bool) {
    dispatch_with_context(req, None)
}

#[allow(dead_code)]
pub fn dispatch_message(req: &Value) -> Option<Value> {
    dispatch_with_notify(req).0
}

/// Reads requests until the input ends, and then waits for the calls that still run.
pub fn run_stdio_loop<R: BufRead, W: Write + Send>(reader: R, writer: W) -> Result<()> {
    crate::runner::IN_SERVER.store(true, Ordering::Relaxed);
    let session = SessionContext::new();
    let writer = Mutex::new(writer);
    let send = |resp: &Value, tools_changed: bool| {
        let mut text = format!("{resp}\n");
        if tools_changed {
            let note = json!({
                "jsonrpc": "2.0",
                "method": "notifications/tools/list_changed"
            });
            text.push_str(&format!("{note}\n"));
        }
        let mut writer = lock(&writer);
        // This fails only when the client is gone, and then the input ends too.
        let _ = writer
            .write_all(text.as_bytes())
            .and_then(|()| writer.flush());
    };
    let error = |id: &Value, code: i64, message: String| json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}});
    std::thread::scope(|threads| {
        // The flag of each open call, by request id. The call owns it.
        let mut open: HashMap<String, Weak<AtomicBool>> = HashMap::new();
        for line in reader.lines() {
            let line = line?;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let req = match serde_json::from_str::<Value>(trimmed) {
                Ok(req) => req,
                Err(e) => {
                    send(
                        &error(&Value::Null, -32700, format!("Parse error: {e}")),
                        false,
                    );
                    continue;
                }
            };
            if req["method"] == "notifications/cancelled" {
                let id = req["params"]["requestId"].to_string();
                if let Some(cancel) = open.get(&id).and_then(Weak::upgrade) {
                    cancel.store(true, Ordering::Relaxed);
                }
                continue;
            }
            let cancel = Arc::new(AtomicBool::new(false));
            open.retain(|_, flag| flag.strong_count() > 0);
            open.insert(req["id"].to_string(), Arc::downgrade(&cancel));
            let (turn, next) = mpsc::channel();
            let (session, send) = (&session, &send);
            threads.spawn(move || {
                crate::runner::set_cancel_flag(cancel);
                let mut call = Call {
                    session,
                    turn: Some(turn),
                };
                // Without an answer the client waits for ever.
                let run = std::panic::AssertUnwindSafe(|| {
                    dispatch_with_context(&req, Some(&mut call))
                });
                let (resp, tools_changed) = std::panic::catch_unwind(run).unwrap_or_else(|_| {
                    let text = "boiler had an internal error in this call. The log of the MCP server has the details";
                    (Some(error(&req["id"], -32603, text.to_string())), false)
                });
                if let Some(resp) = resp.filter(|_| !crate::runner::cancelled()) {
                    send(&resp, tools_changed);
                }
            });
            // Nothing is sent: this ends when the call drops its `turn`.
            let _ = next.recv();
        }
        Ok(())
    })
}

pub fn cmd_mcp() -> Result<()> {
    run_stdio_loop(io::stdin().lock(), io::stdout())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_scripts_without_lang_are_seen_and_rust_is_not() {
        for code in [
            "cd /tmp && ls",
            "git status",
            "\n# check\nnpm test 2>&1 | tail -3",
            "#!/bin/bash\nx",
            "#!/usr/bin/env bash\nx",
            "set -e\ncargo test",
            "set -euo pipefail",
            "D=/tmp/x; ls $D",
            "for f in *.rs; do wc -l $f; done",
            "if [ -f x ]; then cat x; fi",
            "echo \"hi\"",
            "ls -la",
        ] {
            assert!(looks_like_shell(code), "{code}");
        }
        for code in [
            "",
            "println!(\"cd /tmp\");",
            "let x = 5;",
            "// git status\nlet x = 1;",
            "#[derive(Debug)]\nstruct A;",
            "#![allow(unused)]\nfn main() {}",
            "sh(\"git status\")?;",
            "for f in walk_repo(\".\", &[\".rs\"]) { println!(\"{}\", f.display()); }",
            "for i in 0..3 { }",
            "if x.is_empty() { }",
            "while let Some(x) = it.next() { }",
            "find(\"a\")",
            "use std::fs;",
            "echo::run()",
            "r\"git status\".len()",
            "import json",
        ] {
            assert!(!looks_like_shell(code), "{code}");
        }
    }
    use std::io::Cursor;

    #[test]
    fn test_mcp_initialize_and_tools_list() {
        let input = "\
{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\n\
{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n\
{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"ping\"}\n";
        let mut out = Vec::new();
        run_stdio_loop(Cursor::new(input), &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        let lines: Vec<Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["id"], 1);
        assert_eq!(lines[0]["result"]["protocolVersion"], "2024-11-05");
        assert!(!lines[0]["result"]["instructions"]
            .as_str()
            .unwrap()
            .trim()
            .is_empty());
        assert_eq!(lines[1]["id"], 3);

        let schema = tools_schema_with_dynamic(&[]);
        assert_eq!(schema.as_array().unwrap().len(), 7);
        // Only the two core tools skip Claude Code's deferred ToolSearch round trip.
        let eager: Vec<&str> = schema
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["_meta"]["anthropic/alwaysLoad"] == true)
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert_eq!(eager, ["boiler_run", "boiler_mem"]);
        assert!(
            lines[0]["result"]["instructions"]
                .as_str()
                .unwrap()
                .chars()
                .count()
                <= 2000
        );
        // Agents copy helper calls literally: fallible ones must carry their `?`.
        assert!(
            MCP_INSTRUCTIONS.contains("read(p)?")
                && MCP_INSTRUCTIONS.contains("glob_files(\"src/**/*.rs\")?")
        );

        let with_dyn = tools_schema_with_dynamic(&[ToolMeta {
            name: "check-routes".into(),
            scope: ToolScope::Project,
            description: "Check routes".into(),
            tags: vec!["laravel".into()],
            usage: "boiler tool check-routes".into(),
            release: true,
            run_count: 1,
            created_at_unix: 0,
            last_used_unix: 0,
            source_path: None,
            bin_path: None,
        }]);
        let arr = with_dyn.as_array().unwrap();
        assert_eq!(arr.len(), 8);
        assert_eq!(arr[7]["name"], "boiler_user_check_routes");
    }

    #[test]
    fn test_mcp_state_roundtrip() {
        let key = "mcp_unit_test_key";
        let set_req = json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "tools/call",
            "params": {
                "name": "boiler_state",
                "arguments": { "action": "set", "key": key, "value": { "ok": 123 } }
            }
        });
        let r1 = dispatch_message(&set_req).unwrap();
        assert_eq!(r1["result"]["isError"], false);

        let get_req = json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tools/call",
            "params": {
                "name": "boiler_state",
                "arguments": { "action": "get", "key": key }
            }
        });
        let r2 = dispatch_message(&get_req).unwrap();
        assert!(r2["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("123"));

        let del_req = json!({
            "jsonrpc": "2.0",
            "id": 12,
            "method": "tools/call",
            "params": {
                "name": "boiler_state",
                "arguments": { "action": "delete", "key": key }
            }
        });
        let r3 = dispatch_message(&del_req).unwrap();
        assert_eq!(r3["result"]["isError"], false);
    }

    #[test]
    fn test_mcp_error_handling() {
        let unknown_method = json!({ "jsonrpc": "2.0", "id": 99, "method": "nope/method" });
        let r_method = dispatch_message(&unknown_method).unwrap();
        assert_eq!(r_method["error"]["code"], -32601);

        let unknown_tool = json!({
            "jsonrpc": "2.0",
            "id": 100,
            "method": "tools/call",
            "params": { "name": "nonexistent_tool", "arguments": {} }
        });
        let r_tool = dispatch_message(&unknown_tool).unwrap();
        assert_eq!(r_tool["result"]["isError"], true);

        let missing_code = json!({
            "jsonrpc": "2.0",
            "id": 101,
            "method": "tools/call",
            "params": { "name": "boiler_run", "arguments": {} }
        });
        let r_arg = dispatch_message(&missing_code).unwrap();
        assert_eq!(r_arg["result"]["isError"], true);

        // An unknown action names the valid ones.
        for (tool, want) in [
            (
                "boiler_mem",
                "expected one of: sql, load, tables, inspect, list, get, set, rm, clear",
            ),
            (
                "boiler_pack",
                "expected one of: list, show, build, extend, add, rm",
            ),
        ] {
            let call = json!({
                "jsonrpc": "2.0",
                "id": 102,
                "method": "tools/call",
                "params": { "name": tool, "arguments": { "action": "nope" } }
            });
            let r = dispatch_message(&call).unwrap();
            let text = r["result"]["content"][0]["text"].as_str().unwrap();
            assert!(
                r["result"]["isError"] == true
                    && text == format!("unknown {tool} action `nope`; {want}"),
                "{text}"
            );
        }

        let mut out = Vec::new();
        run_stdio_loop(Cursor::new("{not json\n"), &mut out).unwrap();
        let err_line: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(err_line["error"]["code"], -32700);
    }
}
