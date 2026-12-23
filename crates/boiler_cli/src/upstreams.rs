use crate::runner::{truncate_head_tail, validate_tool_name};
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_MAX_CALLS_PER_RUN: usize = 100;
const MAX_BRIDGE_BODY_BYTES: usize = 4 * 1024 * 1024;
static TOKEN_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum UpstreamScope {
    Project,
    Global,
}

impl UpstreamScope {
    pub fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "project" => Ok(Self::Project),
            "global" => Ok(Self::Global),
            other => bail!("unknown upstream scope `{other}`; expected `project` or `global`"),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Global => "global",
        }
    }

    pub fn file_path(self) -> Result<PathBuf> {
        match self {
            Self::Project => Ok(PathBuf::from(".boiler/upstreams.json")),
            Self::Global => global_upstreams_file(),
        }
    }
}

pub fn global_upstreams_file() -> Result<PathBuf> {
    if let Ok(p) = env::var("BOILER_GLOBAL_UPSTREAMS_FILE") {
        if !p.trim().is_empty() {
            return Ok(PathBuf::from(p));
        }
    }
    let home = env::var("HOME").context("HOME environment variable not set")?;
    Ok(PathBuf::from(home).join(".local/share/boiler/upstreams.json"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpstreamTransport {
    Stdio {
        command: String,
        args: Vec<String>,
        env: BTreeMap<String, String>,
        cwd: Option<String>,
    },
    Http {
        url: String,
        headers: BTreeMap<String, String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpstreamConfig {
    pub name: String,
    pub scope: UpstreamScope,
    pub transport: UpstreamTransport,
    pub allow: Vec<String>,
    pub deny: Vec<String>,
    pub max_calls_per_run: Option<usize>,
}

impl UpstreamConfig {
    pub fn transport_kind(&self) -> &'static str {
        match self.transport {
            UpstreamTransport::Stdio { .. } => "stdio",
            UpstreamTransport::Http { .. } => "http",
        }
    }

    pub fn to_json_value(&self) -> Value {
        let mut obj = serde_json::Map::new();
        match &self.transport {
            UpstreamTransport::Stdio {
                command,
                args,
                env,
                cwd,
            } => {
                obj.insert("command".into(), json!(command));
                if !args.is_empty() {
                    obj.insert("args".into(), json!(args));
                }
                if !env.is_empty() {
                    obj.insert("env".into(), json!(env));
                }
                if let Some(c) = cwd {
                    obj.insert("cwd".into(), json!(c));
                }
            }
            UpstreamTransport::Http { url, headers } => {
                obj.insert("url".into(), json!(url));
                if !headers.is_empty() {
                    obj.insert("headers".into(), json!(headers));
                }
            }
        }
        if !self.allow.is_empty() {
            obj.insert("allow".into(), json!(self.allow));
        }
        if !self.deny.is_empty() {
            obj.insert("deny".into(), json!(self.deny));
        }
        if let Some(limit) = self.max_calls_per_run {
            obj.insert("max_calls_per_run".into(), json!(limit));
        }
        Value::Object(obj)
    }

    pub fn to_summary_json(&self) -> Value {
        let target = match &self.transport {
            UpstreamTransport::Stdio { command, args, .. } => {
                if args.is_empty() {
                    command.clone()
                } else {
                    format!("{command} {}", args.join(" "))
                }
            }
            UpstreamTransport::Http { url, .. } => url.clone(),
        };
        json!({
            "name": self.name,
            "scope": self.scope.as_str(),
            "transport": self.transport_kind(),
            "target": target,
            "allow": self.allow,
            "deny": self.deny,
            "max_calls_per_run": self.max_calls_per_run.unwrap_or(DEFAULT_MAX_CALLS_PER_RUN),
        })
    }

    fn from_json_entry(name: &str, scope: UpstreamScope, val: &Value) -> Result<Self> {
        validate_tool_name(name)?;
        let obj = val
            .as_object()
            .ok_or_else(|| anyhow!("upstream `{name}` must be a JSON object"))?;

        let allow = extract_string_vec(obj.get("allow"));
        let deny = extract_string_vec(obj.get("deny"));
        let max_calls_per_run = obj
            .get("max_calls_per_run")
            .and_then(|v| v.as_u64())
            .map(|n| n as usize);

        let transport = if let Some(url) = obj.get("url").and_then(|v| v.as_str()) {
            let headers = extract_string_map(obj.get("headers"));
            UpstreamTransport::Http {
                url: url.trim().to_string(),
                headers,
            }
        } else if let Some(cmd_val) = obj.get("command") {
            let (command, mut args) = if let Some(s) = cmd_val.as_str() {
                (s.to_string(), extract_string_vec(obj.get("args")))
            } else if let Some(arr) = cmd_val.as_array() {
                let mut items: Vec<String> = arr
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect();
                if items.is_empty() {
                    bail!("upstream `{name}` command array must not be empty");
                }
                let cmd = items.remove(0);
                (cmd, items)
            } else {
                bail!("upstream `{name}` has invalid `command` field");
            };
            if cmd_val.is_array() {
                args.extend(extract_string_vec(obj.get("args")));
            }
            let env = extract_string_map(obj.get("env").or_else(|| obj.get("environment")));
            let cwd = obj.get("cwd").and_then(|v| v.as_str()).map(str::to_string);
            UpstreamTransport::Stdio {
                command,
                args,
                env,
                cwd,
            }
        } else {
            bail!("upstream `{name}` must define either `command` (stdio) or `url` (http)");
        };

        Ok(Self {
            name: name.to_string(),
            scope,
            transport,
            allow,
            deny,
            max_calls_per_run,
        })
    }
}

fn extract_string_vec(val: Option<&Value>) -> Vec<String> {
    val.and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn extract_string_map(val: Option<&Value>) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    if let Some(obj) = val.and_then(|v| v.as_object()) {
        for (k, v) in obj {
            if let Some(s) = v.as_str() {
                map.insert(k.clone(), s.to_string());
            }
        }
    }
    map
}

/// Expand `${VAR_NAME}` placeholders from host process environment at runtime.
pub fn expand_env_vars(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        if let Some(end) = after.find('}') {
            let var_name = &after[..end];
            if !var_name.is_empty()
                && var_name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                if let Ok(val) = env::var(var_name) {
                    out.push_str(&val);
                }
            } else {
                out.push_str("${");
                out.push_str(var_name);
                out.push('}');
            }
            rest = &after[end + 1..];
        } else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}

/// Wildcard glob matcher supporting `*` (zero or more chars) and `?` (single char).
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            pi += 1;
            star_ti = ti;
        } else if let Some(s) = star {
            pi = s + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

pub fn check_tool_policy(cfg: &UpstreamConfig, tool: &str) -> Result<()> {
    for pat in &cfg.deny {
        if glob_match(pat, tool) {
            bail!(
                "tool `{tool}` on upstream `{}` is blocked by deny rule `{pat}`",
                cfg.name
            );
        }
    }
    if !cfg.allow.is_empty() && !cfg.allow.iter().any(|pat| glob_match(pat, tool)) {
        bail!(
            "tool `{tool}` on upstream `{}` is not permitted by allow list",
            cfg.name
        );
    }
    Ok(())
}

fn load_scope_map(scope: UpstreamScope) -> Result<BTreeMap<String, UpstreamConfig>> {
    load_map_file(&scope.file_path()?, scope)
}

fn load_map_file(path: &Path, scope: UpstreamScope) -> Result<BTreeMap<String, UpstreamConfig>> {
    if !path.is_file() {
        return Ok(BTreeMap::new());
    }
    let raw = fs::read_to_string(path)
        .with_context(|| format!("failed to read upstreams file {}", path.display()))?;
    if raw.trim().is_empty() {
        return Ok(BTreeMap::new());
    }
    let root: Value = serde_json::from_str(&raw)
        .with_context(|| format!("invalid JSON in {}", path.display()))?;
    let map_val = root
        .get("upstreams")
        .or_else(|| root.get("mcpServers"))
        .unwrap_or(&root);
    let Some(obj) = map_val.as_object() else {
        return Ok(BTreeMap::new());
    };
    let mut out = BTreeMap::new();
    for (name, entry) in obj {
        if let Ok(cfg) = UpstreamConfig::from_json_entry(name, scope, entry) {
            out.insert(name.clone(), cfg);
        }
    }
    Ok(out)
}

fn write_scope_map(scope: UpstreamScope, map: &BTreeMap<String, UpstreamConfig>) -> Result<()> {
    let path = scope.file_path()?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let mut obj = serde_json::Map::new();
    for (k, cfg) in map {
        obj.insert(k.clone(), cfg.to_json_value());
    }
    let body = json!({ "upstreams": Value::Object(obj) });
    let ws = crate::tools::workspace_dir_of(&path);
    let first_write = scope == UpstreamScope::Project
        && !map.is_empty()
        && crate::tools::workspace_counts(ws) == (0, 0, 0);
    fs::write(&path, serde_json::to_string_pretty(&body)?)?;
    if first_write {
        crate::tools::grant_first_write(ws);
    }
    Ok(())
}

/// Project upstream servers defined in `dir/.boiler/upstreams.json`.
pub fn project_upstream_count(dir: &Path) -> usize {
    load_map_file(&dir.join(".boiler/upstreams.json"), UpstreamScope::Project)
        .map(|m| m.len())
        .unwrap_or(0)
}

/// Project upstreams held back because the workspace is not trusted (they come with the repo).
pub fn inactive_project_upstreams() -> Vec<UpstreamConfig> {
    if crate::tools::workspace_trusted(Path::new(".")) {
        return Vec::new();
    }
    load_scope_map(UpstreamScope::Project)
        .map(|m| m.into_values().collect())
        .unwrap_or_default()
}

/// Upstreams to use: project ones (over global) only in a trusted workspace.
pub fn load_all_upstreams() -> BTreeMap<String, UpstreamConfig> {
    let mut merged = load_scope_map(UpstreamScope::Global).unwrap_or_default();
    if !crate::tools::workspace_trusted(Path::new(".")) {
        return merged;
    }
    if let Ok(proj) = load_scope_map(UpstreamScope::Project) {
        for (k, v) in proj {
            merged.insert(k, v);
        }
    }
    merged
}

pub fn has_configured_upstreams() -> bool {
    !load_all_upstreams().is_empty()
}

pub fn save_upstream(cfg: UpstreamConfig) -> Result<()> {
    validate_tool_name(&cfg.name)?;
    let mut map = load_scope_map(cfg.scope)?;
    map.insert(cfg.name.clone(), cfg.clone());
    write_scope_map(cfg.scope, &map)
}

pub fn remove_upstream(name: &str, scope_filter: Option<UpstreamScope>) -> Result<UpstreamScope> {
    validate_tool_name(name)?;
    let scopes = match scope_filter {
        Some(s) => vec![s],
        None => vec![UpstreamScope::Project, UpstreamScope::Global],
    };
    for s in scopes {
        let mut map = load_scope_map(s)?;
        if map.remove(name).is_some() {
            write_scope_map(s, &map)?;
            return Ok(s);
        }
    }
    bail!("upstream `{name}` not found")
}

fn is_self_boiler_server(name: &str, cfg: &UpstreamConfig) -> bool {
    if matches!(name.to_ascii_lowercase().as_str(), "boiler" | "boiler_mcp") {
        return true;
    }
    if let UpstreamTransport::Stdio { command, args, .. } = &cfg.transport {
        let stem = Path::new(command)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        if stem == "boiler" && args.first().map(String::as_str) == Some("mcp") {
            return true;
        }
    }
    false
}

fn sanitize_upstream_name(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if clean.is_empty() {
        "upstream".to_string()
    } else {
        clean
    }
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_dq = false;
    let mut in_sq = false;
    let mut esc = false;
    for (idx, ch) in line.char_indices() {
        if esc {
            esc = false;
            continue;
        }
        match ch {
            '\\' if in_dq => esc = true,
            '"' if !in_sq => in_dq = !in_dq,
            '\'' if !in_dq => in_sq = !in_sq,
            '#' if !in_dq && !in_sq => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn unquote_toml_str(raw: &str) -> Option<String> {
    let t = raw.trim();
    if let Some(inner) = t.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        if let Ok(v) = serde_json::from_str::<String>(t) {
            return Some(v);
        }
        return Some(inner.to_string());
    }
    if let Some(inner) = t.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        return Some(inner.to_string());
    }
    None
}

fn parse_toml_str_array(raw: &str) -> Vec<String> {
    let t = raw.trim();
    let Some(inner) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut esc = false;
    for ch in inner.chars() {
        if esc {
            cur.push(ch);
            esc = false;
            continue;
        }
        if let Some(q) = quote {
            if ch == '\\' && q == '"' {
                cur.push(ch);
                esc = true;
            } else if ch == q {
                quote = None;
                cur.push(ch);
                if let Some(s) = unquote_toml_str(&cur) {
                    out.push(s);
                }
                cur.clear();
            } else {
                cur.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
            cur.clear();
            cur.push(ch);
        }
    }
    out
}

pub fn parse_codex_toml_upstreams(
    raw: &str,
    scope: UpstreamScope,
) -> Vec<(String, UpstreamConfig)> {
    #[derive(Default)]
    struct Builder {
        command: Option<String>,
        args: Vec<String>,
        url: Option<String>,
        cwd: Option<String>,
        env: BTreeMap<String, String>,
        headers: BTreeMap<String, String>,
    }

    let mut builders: BTreeMap<String, Builder> = BTreeMap::new();
    enum Section {
        None,
        Main(String),
        Env(String),
        Headers(String),
    }

    let mut sec = Section::None;
    let mut pending_key: Option<String> = None;
    let mut pending_val = String::new();

    let flush_kv =
        |sec: &Section, k: &str, v: &str, builders: &mut BTreeMap<String, Builder>| match sec {
            Section::Main(name) => {
                let b = builders.entry(name.clone()).or_default();
                match k {
                    "command" => b.command = unquote_toml_str(v),
                    "args" => b.args = parse_toml_str_array(v),
                    "url" => b.url = unquote_toml_str(v),
                    "cwd" => b.cwd = unquote_toml_str(v),
                    _ => {}
                }
            }
            Section::Env(name) => {
                if let Some(s) = unquote_toml_str(v) {
                    builders
                        .entry(name.clone())
                        .or_default()
                        .env
                        .insert(k.to_string(), s);
                }
            }
            Section::Headers(name) => {
                if let Some(s) = unquote_toml_str(v) {
                    builders
                        .entry(name.clone())
                        .or_default()
                        .headers
                        .insert(k.to_string(), s);
                }
            }
            Section::None => {}
        };

    for raw_line in raw.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(k) = pending_key.take() {
            pending_val.push(' ');
            pending_val.push_str(line);
            if pending_val.trim().ends_with(']') {
                flush_kv(&sec, &k, &pending_val, &mut builders);
                pending_val.clear();
            } else {
                pending_key = Some(k);
            }
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let hdr = line[1..line.len() - 1].trim();
            if let Some(rest) = hdr.strip_prefix("mcp_servers.") {
                let clean_rest = rest.trim();
                if let Some((srv, sub)) = clean_rest.split_once('.') {
                    let srv_name = srv.trim().trim_matches('"').trim_matches('\'').to_string();
                    match sub.trim() {
                        "env" => sec = Section::Env(srv_name),
                        "http_headers" | "headers" => sec = Section::Headers(srv_name),
                        _ => sec = Section::None,
                    }
                } else {
                    let srv_name = clean_rest.trim_matches('"').trim_matches('\'').to_string();
                    sec = Section::Main(srv_name);
                }
            } else {
                sec = Section::None;
            }
            continue;
        }
        if let Some((k_raw, v_raw)) = line.split_once('=') {
            let k = k_raw.trim().trim_matches('"').trim_matches('\'');
            let v = v_raw.trim();
            if v.starts_with('[') && !v.ends_with(']') {
                pending_key = Some(k.to_string());
                pending_val = v.to_string();
            } else {
                flush_kv(&sec, k, v, &mut builders);
            }
        }
    }

    let mut out = Vec::new();
    for (raw_name, b) in builders {
        let name = sanitize_upstream_name(&raw_name);
        let transport = if let Some(url) = b.url {
            UpstreamTransport::Http {
                url,
                headers: b.headers,
            }
        } else if let Some(command) = b.command {
            UpstreamTransport::Stdio {
                command,
                args: b.args,
                env: b.env,
                cwd: b.cwd,
            }
        } else {
            continue;
        };
        out.push((
            name.clone(),
            UpstreamConfig {
                name,
                scope,
                transport,
                allow: Vec::new(),
                deny: Vec::new(),
                max_calls_per_run: None,
            },
        ));
    }
    out
}

pub fn parse_import_file(
    path: &Path,
    scope: UpstreamScope,
) -> Result<Vec<(String, UpstreamConfig)>> {
    let raw =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    if path.extension().and_then(|s| s.to_str()) == Some("toml") {
        return Ok(parse_codex_toml_upstreams(&raw, scope));
    }
    let v: Value = serde_json::from_str(&raw)
        .with_context(|| format!("failed to parse JSON config {}", path.display()))?;
    let mut candidates = Vec::new();
    for key in ["mcpServers", "mcp", "upstreams"] {
        if let Some(obj) = v.get(key).and_then(|m| m.as_object()) {
            for (raw_name, entry) in obj {
                let clean = sanitize_upstream_name(raw_name);
                if let Ok(cfg) = UpstreamConfig::from_json_entry(&clean, scope, entry) {
                    candidates.push((clean, cfg));
                }
            }
        }
    }
    Ok(candidates)
}

pub fn import_upstreams_from_paths(
    paths: &[PathBuf],
    scope: UpstreamScope,
) -> Result<(Vec<String>, Vec<String>)> {
    let mut existing = load_scope_map(scope)?;
    let mut imported = Vec::new();
    let mut skipped = Vec::new();

    for path in paths {
        if !path.is_file() {
            continue;
        }
        let Ok(entries) = parse_import_file(path, scope) else {
            continue;
        };
        for (name, cfg) in entries {
            if is_self_boiler_server(&name, &cfg) {
                skipped.push(name);
                continue;
            }
            existing.insert(name.clone(), cfg);
            if !imported.contains(&name) {
                imported.push(name);
            }
        }
    }
    write_scope_map(scope, &existing)?;
    Ok((imported, skipped))
}

pub fn default_host_mcp_config_paths() -> Vec<PathBuf> {
    let Ok(home) = env::var("HOME") else {
        return Vec::new();
    };
    let h = PathBuf::from(&home);
    let mut paths = vec![
        h.join(".claude.json"),
        h.join(".cursor/mcp.json"),
        h.join(".codex/config.toml"),
        env::var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| h.join(".config"))
            .join("opencode/opencode.json"),
    ];
    if cfg!(target_os = "macos") {
        paths.push(h.join("Library/Application Support/Claude/claude_desktop_config.json"));
    } else {
        paths.push(
            env::var("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|_| h.join(".config"))
                .join("Claude/claude_desktop_config.json"),
        );
    }
    paths
}

struct StdioSession {
    child: Child,
    stdin: BufWriter<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl Drop for StdioSession {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl StdioSession {
    fn connect(
        command: &str,
        args: &[String],
        env_map: &BTreeMap<String, String>,
        cwd: Option<&str>,
    ) -> Result<Self> {
        let resolved_cmd = expand_env_vars(command);
        let mut cmd = Command::new(&resolved_cmd);
        for a in args {
            cmd.arg(expand_env_vars(a));
        }
        for (k, v) in env_map {
            cmd.env(k, expand_env_vars(v));
        }
        if let Some(dir) = cwd {
            let expanded_dir = expand_env_vars(dir);
            if !expanded_dir.trim().is_empty() {
                cmd.current_dir(expanded_dir);
            }
        }
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let mut child = crate::runner::without_other_pipes(&mut cmd)
            .spawn()
            .with_context(|| format!("failed to spawn upstream MCP command `{resolved_cmd}`"))?;
        let stdin = BufWriter::new(
            child
                .stdin
                .take()
                .ok_or_else(|| anyhow!("missing stdin on upstream `{resolved_cmd}`"))?,
        );
        let stdout = BufReader::new(
            child
                .stdout
                .take()
                .ok_or_else(|| anyhow!("missing stdout on upstream `{resolved_cmd}`"))?,
        );

        let mut session = Self {
            child,
            stdin,
            stdout,
            next_id: 1,
        };
        session.rpc_call(
            "initialize",
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "boiler", "version": crate::docs::VERSION }
            }),
        )?;
        session.notify("notifications/initialized", json!({}))?;
        Ok(session)
    }

    fn notify(&mut self, method: &str, params: Value) -> Result<()> {
        let msg = json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        });
        serde_json::to_writer(&mut self.stdin, &msg)?;
        self.stdin.write_all(b"\n")?;
        self.stdin.flush()?;
        Ok(())
    }

    fn rpc_call(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        serde_json::to_writer(&mut self.stdin, &req)?;
        self.stdin.write_all(b"\n")?;
        self.stdin.flush()?;

        loop {
            let mut line = String::new();
            let n = self.stdout.read_line(&mut line)?;
            if n == 0 {
                bail!("upstream MCP stdio server closed stdout unexpectedly during `{method}`");
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            let matches_id = val.get("id").and_then(|v| v.as_u64()) == Some(id);
            if !matches_id {
                continue;
            }
            if let Some(err) = val.get("error") {
                let msg = err
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("upstream JSON-RPC error");
                bail!("{msg}");
            }
            return Ok(val.get("result").cloned().unwrap_or(Value::Null));
        }
    }
}

struct HttpSession {
    url: String,
    headers: Vec<(String, String)>,
    session_id: Option<String>,
    next_id: u64,
}

impl HttpSession {
    fn connect(url: &str, headers: &BTreeMap<String, String>) -> Result<Self> {
        let resolved_url = expand_env_vars(url);
        let resolved_headers: Vec<(String, String)> = headers
            .iter()
            .map(|(k, v)| (k.clone(), expand_env_vars(v)))
            .collect();
        let mut session = Self {
            url: resolved_url,
            headers: resolved_headers,
            session_id: None,
            next_id: 1,
        };
        session.rpc_call(
            "initialize",
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "boiler", "version": crate::docs::VERSION }
            }),
        )?;
        let _ = session.send_raw(
            json!({
                "jsonrpc": "2.0",
                "method": "notifications/initialized",
                "params": {}
            }),
            None,
        );
        Ok(session)
    }

    fn send_raw(&mut self, msg: Value, expect_id: Option<u64>) -> Result<Value> {
        let hdr_tmp = env::temp_dir().join(format!(
            "boiler_http_hdr_{}_{}.txt",
            std::process::id(),
            TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let mut cmd = Command::new("curl");
        cmd.arg("-sS")
            .arg("--noproxy")
            .arg("127.0.0.1,localhost,[::1]")
            .arg("-D")
            .arg(&hdr_tmp)
            .arg("-X")
            .arg("POST")
            .arg("-H")
            .arg("Content-Type: application/json")
            .arg("-H")
            .arg("Accept: application/json, text/event-stream");
        if let Some(ref sid) = self.session_id {
            cmd.arg("-H").arg(format!("Mcp-Session-Id: {sid}"));
        }
        for (k, v) in &self.headers {
            cmd.arg("-H").arg(format!("{k}: {v}"));
        }
        cmd.arg("--data-binary")
            .arg("@-")
            .arg(&self.url)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .context("failed to spawn `curl` for HTTP MCP upstream")?;
        if let Some(mut stdin) = child.stdin.take() {
            let body_str = msg.to_string();
            let _ = stdin.write_all(body_str.as_bytes());
        }
        let out = child.wait_with_output()?;
        if let Ok(hdrs) = fs::read_to_string(&hdr_tmp) {
            for line in hdrs.lines() {
                if let Some((k, v)) = line.split_once(':') {
                    if k.trim().eq_ignore_ascii_case("mcp-session-id") {
                        let sid = v.trim();
                        if !sid.is_empty() {
                            self.session_id = Some(sid.to_string());
                        }
                    }
                }
            }
        }
        let _ = fs::remove_file(&hdr_tmp);

        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            bail!("HTTP MCP request to {} failed: {err}", self.url);
        }
        if expect_id.is_none() {
            return Ok(Value::Null);
        }

        let body = String::from_utf8_lossy(&out.stdout);
        let trimmed = body.trim();
        let parsed = if trimmed.starts_with('{') {
            serde_json::from_str::<Value>(trimmed).with_context(|| {
                format!(
                    "invalid JSON from HTTP MCP upstream {}: {trimmed}",
                    self.url
                )
            })?
        } else {
            let mut found: Option<Value> = None;
            let mut last_json: Option<Value> = None;
            for line in body.lines() {
                if let Some(data_part) = line.trim_start().strip_prefix("data:") {
                    let payload = data_part.trim();
                    if let Ok(v) = serde_json::from_str::<Value>(payload) {
                        if expect_id.is_some() && v.get("id").and_then(|x| x.as_u64()) == expect_id
                        {
                            found = Some(v);
                            break;
                        }
                        last_json = Some(v);
                    }
                }
            }
            found.or(last_json).ok_or_else(|| {
                anyhow!("empty or unparseable HTTP/SSE response from {}", self.url)
            })?
        };

        if let Some(err) = parsed.get("error") {
            let emsg = err
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("HTTP MCP JSON-RPC error");
            bail!("{emsg}");
        }
        Ok(parsed.get("result").cloned().unwrap_or(Value::Null))
    }

    fn rpc_call(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        self.send_raw(req, Some(id))
    }
}

enum UpstreamClient {
    Stdio(StdioSession),
    Http(HttpSession),
}

impl UpstreamClient {
    fn connect(cfg: &UpstreamConfig) -> Result<Self> {
        match &cfg.transport {
            UpstreamTransport::Stdio {
                command,
                args,
                env,
                cwd,
            } => Ok(Self::Stdio(StdioSession::connect(
                command,
                args,
                env,
                cwd.as_deref(),
            )?)),
            UpstreamTransport::Http { url, headers } => {
                Ok(Self::Http(HttpSession::connect(url, headers)?))
            }
        }
    }

    fn rpc_call(&mut self, method: &str, params: Value) -> Result<Value> {
        match self {
            Self::Stdio(s) => s.rpc_call(method, params),
            Self::Http(h) => h.rpc_call(method, params),
        }
    }
}

pub struct UpstreamManager {
    configs: BTreeMap<String, UpstreamConfig>,
    clients: HashMap<String, UpstreamClient>,
    tools_cache: HashMap<String, Vec<Value>>,
}

impl UpstreamManager {
    pub fn from_env() -> Self {
        Self {
            configs: load_all_upstreams(),
            clients: HashMap::new(),
            tools_cache: HashMap::new(),
        }
    }

    pub fn reload_configs(&mut self) {
        self.configs = load_all_upstreams();
    }

    pub fn server_names(&self) -> Vec<String> {
        self.configs.keys().cloned().collect()
    }

    pub fn configs(&self) -> &BTreeMap<String, UpstreamConfig> {
        &self.configs
    }

    fn ensure_client(&mut self, server: &str) -> Result<(&UpstreamConfig, &mut UpstreamClient)> {
        if !self.configs.contains_key(server) {
            self.reload_configs();
        }
        let Some(cfg) = self.configs.get(server) else {
            if inactive_project_upstreams()
                .iter()
                .any(|c| c.name == server)
            {
                bail!("upstream `{server}` is defined in this workspace's .boiler/upstreams.json, which is not used because this workspace is not trusted; a person can enable it by running `boiler trust`");
            }
            bail!(
                "unknown MCP upstream `{server}`; configured: {}",
                crate::tools::name_choices(self.configs.keys().cloned().collect())
            );
        };
        if !self.clients.contains_key(server) {
            let client = UpstreamClient::connect(cfg)?;
            self.clients.insert(server.to_string(), client);
        }
        let cfg_ref = self.configs.get(server).unwrap();
        let client_ref = self.clients.get_mut(server).unwrap();
        Ok((cfg_ref, client_ref))
    }

    pub fn list_tools(&mut self, server: &str) -> Result<Vec<Value>> {
        if let Some(cached) = self.tools_cache.get(server) {
            return Ok(cached.clone());
        }
        let mut all_tools = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..10 {
            let params = match cursor {
                Some(ref c) => json!({ "cursor": c }),
                None => json!({}),
            };
            let (_, client) = self.ensure_client(server)?;
            let res = client.rpc_call("tools/list", params)?;
            if let Some(arr) = res.get("tools").and_then(|v| v.as_array()) {
                for t in arr {
                    let tname = t.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    if let Some(cfg) = self.configs.get(server) {
                        if check_tool_policy(cfg, tname).is_err() {
                            continue;
                        }
                    }
                    all_tools.push(t.clone());
                }
            }
            cursor = res
                .get("nextCursor")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            if cursor.is_none() {
                break;
            }
        }
        self.tools_cache
            .insert(server.to_string(), all_tools.clone());
        Ok(all_tools)
    }

    pub fn search_tools(
        &mut self,
        server_filter: Option<&str>,
        query: Option<&str>,
    ) -> Result<Vec<Value>> {
        self.reload_configs();
        let targets: Vec<String> = match server_filter.map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => vec![s.to_string()],
            None => self.server_names(),
        };
        let q = query
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());

        let mut matches = Vec::new();
        for srv in targets {
            let tools = self.list_tools(&srv)?;
            for t in tools {
                let name = t.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let desc = t.get("description").and_then(|v| v.as_str()).unwrap_or("");
                let ok = match &q {
                    Some(qs) => {
                        let nl = name.to_ascii_lowercase();
                        let dl = desc.to_ascii_lowercase();
                        let sl = srv.to_ascii_lowercase();
                        qs.split_whitespace()
                            .all(|tok| nl.contains(tok) || dl.contains(tok) || sl.contains(tok))
                    }
                    None => true,
                };
                if ok {
                    matches.push(json!({
                        "server": srv,
                        "name": name,
                        "description": desc,
                        "inputSchema": t.get("inputSchema").cloned().unwrap_or(json!({})),
                    }));
                }
            }
        }
        Ok(matches)
    }

    pub fn inspect_tool(&mut self, server: &str, tool: &str) -> Result<Value> {
        let tools = self.list_tools(server)?;
        let mut names = Vec::new();
        for t in tools {
            let name = t.get("name").and_then(|v| v.as_str()).unwrap_or_default();
            if name == tool {
                return Ok(json!({
                    "server": server,
                    "tool": t,
                }));
            }
            names.push(name.to_string());
        }
        bail!(
            "tool `{tool}` not found (or blocked by policy) on upstream `{server}`; available: {}",
            crate::tools::name_choices(names)
        )
    }

    pub fn call_tool(&mut self, server: &str, tool: &str, arguments: Value) -> Result<Value> {
        let (cfg, client) = self.ensure_client(server)?;
        check_tool_policy(cfg, tool)?;
        client.rpc_call(
            "tools/call",
            json!({
                "name": tool,
                "arguments": arguments,
            }),
        )
    }
}

fn generate_bearer_token() -> String {
    if let Ok(mut f) = fs::File::open("/dev/urandom") {
        let mut buf = [0u8; 16];
        if f.read_exact(&mut buf).is_ok() {
            return buf.iter().map(|b| format!("{b:02x}")).collect();
        }
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!(
        "{:016x}{:016x}",
        nanos as u64 ^ std::process::id() as u64,
        seq.wrapping_mul(0x9e3779b97f4a7c15)
    )
}

struct RunBudget {
    used: usize,
    default_limit: usize,
}

pub struct RunBridgeGuard {
    token: String,
    url: String,
    budgets: Arc<Mutex<HashMap<String, RunBudget>>>,
}

impl RunBridgeGuard {
    pub fn env_vars(&self) -> Vec<(String, String)> {
        vec![
            ("BOILER_BRIDGE_URL".to_string(), self.url.clone()),
            ("BOILER_BRIDGE_TOKEN".to_string(), self.token.clone()),
        ]
    }
}

impl Drop for RunBridgeGuard {
    fn drop(&mut self) {
        if let Ok(mut map) = self.budgets.lock() {
            map.remove(&self.token);
        }
    }
}

pub struct BridgeServer {
    addr: SocketAddr,
    budgets: Arc<Mutex<HashMap<String, RunBudget>>>,
    shutdown: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl BridgeServer {
    pub fn start(manager: Arc<Mutex<UpstreamManager>>) -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .context("failed to bind loopback Local Code Mode bridge")?;
        let addr = listener.local_addr()?;
        let budgets: Arc<Mutex<HashMap<String, RunBudget>>> = Arc::new(Mutex::new(HashMap::new()));
        let shutdown = Arc::new(AtomicBool::new(false));

        let mgr_bg = Arc::clone(&manager);
        let budgets_bg = Arc::clone(&budgets);
        let stop_bg = Arc::clone(&shutdown);

        let handle = thread::spawn(move || {
            for stream_res in listener.incoming() {
                if stop_bg.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(stream) = stream_res else {
                    break;
                };
                if stop_bg.load(Ordering::Relaxed) {
                    break;
                }
                handle_bridge_conn(stream, &mgr_bg, &budgets_bg);
            }
        });

        Ok(Self {
            addr,
            budgets,
            shutdown,
            handle: Some(handle),
        })
    }

    pub fn mint_run_env(&self, default_limit: usize) -> RunBridgeGuard {
        let token = generate_bearer_token();
        if let Ok(mut map) = self.budgets.lock() {
            map.insert(
                token.clone(),
                RunBudget {
                    used: 0,
                    default_limit,
                },
            );
        }
        RunBridgeGuard {
            token,
            url: format!("http://{}", self.addr),
            budgets: Arc::clone(&self.budgets),
        }
    }
}

impl Drop for BridgeServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(self.addr);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn write_json_http(mut stream: TcpStream, status_line: &str, body: &Value) {
    let bytes = truncate_head_tail(body.to_string().as_bytes(), MAX_BRIDGE_BODY_BYTES, None);
    let hdr = format!(
        "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    let _ = stream.write_all(hdr.as_bytes());
    let _ = stream.write_all(&bytes);
    let _ = stream.flush();
}

fn handle_bridge_conn(
    stream: TcpStream,
    manager: &Arc<Mutex<UpstreamManager>>,
    budgets: &Arc<Mutex<HashMap<String, RunBudget>>>,
) {
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let mut req_line = String::new();
    if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
        return;
    }
    let path = req_line.split_whitespace().nth(1).unwrap_or("").to_string();

    let mut content_len = 0usize;
    let mut bearer_token = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            if kl == "content-length" {
                content_len = v.trim().parse().unwrap_or(0);
            } else if kl == "authorization" {
                if let Some(tok) = v.trim().strip_prefix("Bearer ") {
                    bearer_token = tok.trim().to_string();
                }
            }
        }
    }

    if content_len > MAX_BRIDGE_BODY_BYTES {
        write_json_http(
            stream,
            "413 Payload Too Large",
            &json!({ "ok": false, "error": "request body too large" }),
        );
        return;
    }

    let mut body_bytes = vec![0u8; content_len];
    if content_len > 0 && reader.read_exact(&mut body_bytes).is_err() {
        return;
    }

    let valid_token = budgets
        .lock()
        .map(|m| !bearer_token.is_empty() && m.contains_key(&bearer_token))
        .unwrap_or(false);
    if !valid_token {
        write_json_http(
            stream,
            "401 Unauthorized",
            &json!({ "ok": false, "error": "invalid BOILER_BRIDGE_TOKEN" }),
        );
        return;
    }

    let payload: Value = if body_bytes.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(&body_bytes) {
            Ok(v) => v,
            Err(e) => {
                write_json_http(
                    stream,
                    "400 Bad Request",
                    &json!({ "ok": false, "error": format!("invalid JSON: {e}") }),
                );
                return;
            }
        }
    };

    let resp = match path.as_str() {
        "/servers" => {
            let mut mgr = manager.lock().unwrap();
            mgr.reload_configs();
            json!({ "ok": true, "result": mgr.server_names() })
        }
        "/tools" => {
            let server = payload
                .get("server")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty());
            let query = payload.get("query").and_then(|v| v.as_str());
            let mut mgr = manager.lock().unwrap();
            match mgr.search_tools(server, query) {
                Ok(items) => json!({ "ok": true, "result": items }),
                Err(e) => json!({ "ok": false, "error": format!("{e}") }),
            }
        }
        "/call" => {
            let server = payload.get("server").and_then(|v| v.as_str()).unwrap_or("");
            let tool = payload.get("tool").and_then(|v| v.as_str()).unwrap_or("");
            let args = payload.get("arguments").cloned().unwrap_or(json!({}));

            let mut mgr = manager.lock().unwrap();
            mgr.reload_configs();
            let server_limit = mgr.configs().get(server).and_then(|c| c.max_calls_per_run);

            // Enforce per-run loop guardrail before issuing the upstream RPC.
            {
                let mut bmap = budgets.lock().unwrap();
                if let Some(b) = bmap.get_mut(&bearer_token) {
                    let limit = server_limit.unwrap_or(b.default_limit);
                    if limit > 0 && b.used >= limit {
                        drop(bmap);
                        drop(mgr);
                        write_json_http(
                            stream,
                            "200 OK",
                            &json!({
                                "ok": false,
                                "error": format!("per-run MCP call budget exceeded (limit={limit}) on `{server}.{tool}`")
                            }),
                        );
                        return;
                    }
                    b.used += 1;
                }
            }

            match mgr.call_tool(server, tool, args) {
                Ok(res) => json!({ "ok": true, "result": res }),
                Err(e) => json!({ "ok": false, "error": format!("{e}") }),
            }
        }
        _ => json!({ "ok": false, "error": format!("unknown bridge endpoint `{path}`") }),
    };

    write_json_http(stream, "200 OK", &resp);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_glob_match_and_env_expansion() {
        assert!(glob_match("list_*", "list_prs"));
        assert!(!glob_match("delete_*", "list_prs"));
        assert!(glob_match("get_?tem", "get_item"));
        assert!(glob_match("*", "anything"));

        std::env::set_var("BOILER_TEST_EXP_VAR", "secret123");
        assert_eq!(
            expand_env_vars("Bearer ${BOILER_TEST_EXP_VAR}-ok/${BOILER_TEST_MISSING}"),
            "Bearer secret123-ok/"
        );
        std::env::remove_var("BOILER_TEST_EXP_VAR");
    }

    #[test]
    fn test_import_json_and_codex_toml_skips_boiler() {
        let dir = env::temp_dir().join(format!("boiler_upstreams_unit_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let claude_json = dir.join("claude.json");
        fs::write(
            &claude_json,
            r#"{
  "mcpServers": {
    "boiler": { "command": "/usr/local/bin/boiler", "args": ["mcp"] },
    "github": { "command": "npx", "args": ["-y", "gh-mcp"], "env": { "TOKEN": "${GH_TOKEN}" } },
    "linear": { "url": "https://mcp.linear.app/mcp", "headers": { "Authorization": "Bearer ${LIN}" } }
  }
}"#,
        )
        .unwrap();

        let parsed_json = parse_import_file(&claude_json, UpstreamScope::Project).unwrap();
        let names: Vec<String> = parsed_json.iter().map(|(n, _)| n.clone()).collect();
        assert!(names.contains(&"github".to_string()));
        assert!(names.contains(&"linear".to_string()));
        assert!(is_self_boiler_server(
            "boiler",
            &parsed_json.iter().find(|(n, _)| n == "boiler").unwrap().1
        ));

        let codex_toml = r#"
[mcp_servers.boiler]
command = "/Users/me/.local/bin/boiler"
args = [ "mcp" ]

[mcp_servers.postgres]
command = "uvx"
args = ["mcp-postgres", "${DATABASE_URL}"]

[mcp_servers.postgres.env]
PGSSLMODE = "require"
"#;
        let parsed_toml = parse_codex_toml_upstreams(codex_toml, UpstreamScope::Project);
        let pg = &parsed_toml.iter().find(|(n, _)| n == "postgres").unwrap().1;
        assert_eq!(
            pg.transport,
            UpstreamTransport::Stdio {
                command: "uvx".into(),
                args: vec!["mcp-postgres".into(), "${DATABASE_URL}".into()],
                env: BTreeMap::from([("PGSSLMODE".into(), "require".into())]),
                cwd: None,
            }
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
