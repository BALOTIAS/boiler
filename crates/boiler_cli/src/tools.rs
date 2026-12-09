use crate::runner::{
    compile_source_to_bin, execute_binary_with_env, fnv1a_64, prelude_fingerprint,
    validate_tool_name, wrap_snippet, Backend,
};
use crate::setup::resolve_toolchain;
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::cmp::Reverse;
use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_DYNAMIC_MCP_TOOLS: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ToolScope {
    Project,
    Local,
    Global,
}

impl ToolScope {
    pub fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "project" => Ok(Self::Project),
            "local" | "session" => Ok(Self::Local),
            "global" => Ok(Self::Global),
            other => {
                bail!("unknown tool scope `{other}`; expected `project`, `global`, or `local`")
            }
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Local => "local",
            Self::Global => "global",
        }
    }

    pub fn dir(self) -> Result<PathBuf> {
        match self {
            Self::Project => Ok(PathBuf::from(".boiler/plates")),
            Self::Local => Ok(PathBuf::from(".boiler_cache/tools")),
            Self::Global => global_tools_dir(),
        }
    }
}

pub fn global_tools_dir() -> Result<PathBuf> {
    if let Ok(p) =
        env::var("BOILER_GLOBAL_PLATES_DIR").or_else(|_| env::var("BOILER_GLOBAL_TOOLS_DIR"))
    {
        if !p.trim().is_empty() {
            return Ok(PathBuf::from(p));
        }
    }
    let home = env::var("HOME").context("HOME environment variable not set")?;
    Ok(PathBuf::from(home).join(".local/share/boiler/plates"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolMeta {
    pub name: String,
    pub scope: ToolScope,
    pub description: String,
    pub tags: Vec<String>,
    pub usage: String,
    pub release: bool,
    pub run_count: u64,
    pub created_at_unix: u64,
    pub last_used_unix: u64,
    pub source_path: Option<PathBuf>,
    pub bin_path: Option<PathBuf>,
}

impl ToolMeta {
    pub fn to_json_value(&self) -> Value {
        json!({
            "name": self.name,
            "scope": self.scope.as_str(),
            "description": self.description,
            "tags": self.tags,
            "usage": self.usage,
            "release": self.release,
            "run_count": self.run_count,
            "created_at_unix": self.created_at_unix,
            "last_used_unix": self.last_used_unix,
            "has_source": self.source_path.as_ref().map(|p| p.is_file()).unwrap_or(false),
        })
    }

    fn from_json_str(
        raw: &str,
        fallback_name: &str,
        scope: ToolScope,
        source_path: Option<PathBuf>,
        bin_path: Option<PathBuf>,
    ) -> Result<Self> {
        let v: Value = serde_json::from_str(raw)?;
        let tags = v
            .get("tags")
            .and_then(|t| t.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(str::trim))
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        Ok(Self {
            name: v
                .get("name")
                .and_then(|x| x.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(fallback_name)
                .to_string(),
            scope,
            description: v
                .get("description")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            tags,
            usage: v
                .get("usage")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            release: v.get("release").and_then(|x| x.as_bool()).unwrap_or(false),
            run_count: v.get("run_count").and_then(|x| x.as_u64()).unwrap_or(0),
            created_at_unix: v
                .get("created_at_unix")
                .and_then(|x| x.as_u64())
                .unwrap_or(0),
            last_used_unix: v
                .get("last_used_unix")
                .and_then(|x| x.as_u64())
                .unwrap_or(0),
            source_path,
            bin_path,
        })
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn parse_tags_csv(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn detect_project_stack(cwd: &Path) -> Vec<String> {
    let mut stack = Vec::new();
    let mut push_unique = |tag: &str| {
        if !stack.iter().any(|existing| existing == tag) {
            stack.push(tag.to_string());
        }
    };

    if cwd.join("composer.json").is_file() {
        push_unique("php");
        if cwd.join("artisan").is_file() {
            push_unique("laravel");
        }
    }
    if cwd.join("package.json").is_file() {
        push_unique("js");
        push_unique("node");
    }
    if cwd.join("tsconfig.json").is_file() {
        push_unique("ts");
    }
    for next_cfg in ["next.config.js", "next.config.mjs", "next.config.ts"] {
        if cwd.join(next_cfg).is_file() {
            push_unique("nextjs");
            break;
        }
    }
    for vite_cfg in ["vite.config.js", "vite.config.ts", "vite.config.mjs"] {
        if cwd.join(vite_cfg).is_file() {
            push_unique("vite");
            break;
        }
    }
    if cwd.join("Cargo.toml").is_file() {
        push_unique("rust");
    }
    if cwd.join("pyproject.toml").is_file() || cwd.join("requirements.txt").is_file() {
        push_unique("python");
    }
    if cwd.join("go.mod").is_file() {
        push_unique("go");
    }
    for d in [
        "Dockerfile",
        "docker-compose.yml",
        "docker-compose.yaml",
        "compose.yml",
    ] {
        if cwd.join(d).is_file() {
            push_unique("docker");
            break;
        }
    }
    if cwd.join(".git").exists() {
        push_unique("git");
    }
    stack
}

fn scan_scope_dir(dir: &Path, scope: ToolScope) -> Vec<ToolMeta> {
    if !dir.is_dir() {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut names: HashSet<String> = HashSet::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let fname = entry.file_name().to_string_lossy().into_owned();
        if fname.starts_with('.') || !path.is_file() {
            continue;
        }
        match scope {
            ToolScope::Local => {
                if let Some(stem) = fname
                    .strip_suffix(".rs")
                    .or_else(|| fname.strip_suffix(".json"))
                {
                    if validate_tool_name(stem).is_ok() {
                        names.insert(stem.to_string());
                    }
                } else if validate_tool_name(&fname).is_ok() {
                    names.insert(fname);
                }
            }
            ToolScope::Project | ToolScope::Global => {
                if let Some(stem) = fname.strip_suffix(".rs") {
                    if validate_tool_name(stem).is_ok() {
                        names.insert(stem.to_string());
                    }
                } else if let Some(stem) = fname.strip_suffix(".json") {
                    if dir.join(format!("{stem}.rs")).is_file() && validate_tool_name(stem).is_ok()
                    {
                        names.insert(stem.to_string());
                    }
                }
            }
        }
    }

    let mut out = Vec::with_capacity(names.len());
    for name in names {
        let rs_path = dir.join(format!("{name}.rs"));
        let json_path = dir.join(format!("{name}.json"));
        let local_bin_path = dir.join(&name);

        let src_opt = rs_path.is_file().then_some(rs_path);
        let bin_opt =
            (scope == ToolScope::Local && local_bin_path.is_file()).then_some(local_bin_path);

        let meta = if let Ok(raw) = fs::read_to_string(&json_path) {
            ToolMeta::from_json_str(&raw, &name, scope, src_opt.clone(), bin_opt.clone())
                .unwrap_or_else(|_| ToolMeta {
                    name: name.clone(),
                    scope,
                    description: String::new(),
                    tags: Vec::new(),
                    usage: String::new(),
                    release: false,
                    run_count: 0,
                    created_at_unix: 0,
                    last_used_unix: 0,
                    source_path: src_opt,
                    bin_path: bin_opt,
                })
        } else {
            ToolMeta {
                name: name.clone(),
                scope,
                description: String::new(),
                tags: Vec::new(),
                usage: String::new(),
                release: false,
                run_count: 0,
                created_at_unix: 0,
                last_used_unix: 0,
                source_path: src_opt,
                bin_path: bin_opt,
            }
        };
        out.push(meta);
    }
    out
}

fn scope_rank(scope: ToolScope) -> u8 {
    match scope {
        ToolScope::Project => 0,
        ToolScope::Local => 1,
        ToolScope::Global => 2,
    }
}

fn matches_any_stack_tag(meta: &ToolMeta, stack: &[String]) -> bool {
    meta.tags
        .iter()
        .any(|t| stack.iter().any(|s| s.eq_ignore_ascii_case(t)))
}

fn sort_tools(tools: &mut [ToolMeta], stack: &[String]) {
    tools.sort_by(|a, b| {
        scope_rank(a.scope)
            .cmp(&scope_rank(b.scope))
            .then_with(|| matches_any_stack_tag(b, stack).cmp(&matches_any_stack_tag(a, stack)))
            .then_with(|| Reverse(a.run_count).cmp(&Reverse(b.run_count)))
            .then_with(|| a.name.cmp(&b.name))
    });
}

#[allow(clippy::too_many_arguments)]
pub fn save_tool_in(
    scope_dir: &Path,
    scope: ToolScope,
    name: &str,
    raw_code: Option<&str>,
    description: Option<&str>,
    tags: &[String],
    usage: Option<&str>,
    release: bool,
    prebuilt_bin: Option<&Path>,
) -> Result<ToolMeta> {
    validate_tool_name(name)?;
    fs::create_dir_all(scope_dir)
        .with_context(|| format!("failed to create tools dir {}", scope_dir.display()))?;

    let json_path = scope_dir.join(format!("{name}.json"));
    let rs_path = scope_dir.join(format!("{name}.rs"));
    let existing = fs::read_to_string(&json_path)
        .ok()
        .and_then(|s| ToolMeta::from_json_str(&s, name, scope, None, None).ok());

    let now = now_unix();
    let meta = ToolMeta {
        name: name.to_string(),
        scope,
        description: description.map(str::to_string).unwrap_or_else(|| {
            existing
                .as_ref()
                .map(|e| e.description.clone())
                .unwrap_or_default()
        }),
        tags: if !tags.is_empty() {
            tags.iter()
                .map(|t| t.trim().to_ascii_lowercase())
                .filter(|t| !t.is_empty())
                .collect()
        } else {
            existing
                .as_ref()
                .map(|e| e.tags.clone())
                .unwrap_or_default()
        },
        usage: usage.map(str::to_string).unwrap_or_else(|| {
            existing
                .as_ref()
                .map(|e| e.usage.clone())
                .unwrap_or_default()
        }),
        release,
        run_count: existing.as_ref().map(|e| e.run_count).unwrap_or(0),
        created_at_unix: existing
            .as_ref()
            .map(|e| e.created_at_unix)
            .filter(|&ts| ts > 0)
            .unwrap_or(now),
        last_used_unix: existing.as_ref().map(|e| e.last_used_unix).unwrap_or(0),
        source_path: raw_code.map(|_| rs_path.clone()),
        bin_path: None,
    };

    if let Some(code) = raw_code {
        fs::write(&rs_path, code)?;
    } else if scope != ToolScope::Local && !rs_path.is_file() {
        bail!("saving to `{}` scope requires source code", scope.as_str());
    }

    if let Some(bin_src) = prebuilt_bin {
        if scope == ToolScope::Local {
            let local_bin = scope_dir.join(name);
            fs::copy(bin_src, &local_bin)?;
            crate::runner::set_executable_permissions(&local_bin)?;
        }
    }

    fs::write(
        &json_path,
        serde_json::to_string_pretty(&meta.to_json_value())?,
    )?;
    Ok(meta)
}

/// One line telling a later agent turn how to re-run a saved plate from a shell, with no MCP
/// tool discovery (dynamic `boiler_user_*` tools are not always loaded).
pub fn rerun_hint(name: &str) -> String {
    format!("[saved plate `{name}`; re-run from a shell: boiler plate run {name} [args...]]")
}

#[allow(clippy::too_many_arguments)]
pub fn save_tool(
    name: &str,
    scope: ToolScope,
    raw_code: Option<&str>,
    description: Option<&str>,
    tags: &[String],
    usage: Option<&str>,
    release: bool,
    prebuilt_bin: Option<&Path>,
) -> Result<ToolMeta> {
    let dir = scope.dir()?;
    save_tool_in(
        &dir,
        scope,
        name,
        raw_code,
        description,
        tags,
        usage,
        release,
        prebuilt_bin,
    )
}

pub fn list_tools_detailed(scope_filter: Option<ToolScope>, cwd: &Path) -> Result<Vec<ToolMeta>> {
    let stack = detect_project_stack(cwd);
    if let Some(scope) = scope_filter {
        let mut items = scan_scope_dir(&scope.dir()?, scope);
        sort_tools(&mut items, &stack);
        return Ok(items);
    }

    let mut seen: HashSet<String> = HashSet::new();
    let mut items = Vec::new();
    for scope in [ToolScope::Project, ToolScope::Local, ToolScope::Global] {
        if let Ok(dir) = scope.dir() {
            for t in scan_scope_dir(&dir, scope) {
                if seen.insert(t.name.clone()) {
                    items.push(t);
                }
            }
        }
    }
    sort_tools(&mut items, &stack);
    Ok(items)
}

pub fn search_tools_in(
    project_dir: &Path,
    local_dir: &Path,
    global_dir: &Path,
    query: Option<&str>,
    tag: Option<&str>,
    stack: &[String],
) -> Vec<ToolMeta> {
    let mut all = Vec::new();
    all.extend(scan_scope_dir(project_dir, ToolScope::Project));
    all.extend(scan_scope_dir(local_dir, ToolScope::Local));
    all.extend(scan_scope_dir(global_dir, ToolScope::Global));

    let q = query
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let tag_filter = tag
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let mut filtered: Vec<ToolMeta> = all
        .into_iter()
        .filter(|m| {
            let tag_ok = match &tag_filter {
                Some(t) => m.tags.iter().any(|mt| mt.eq_ignore_ascii_case(t)),
                None => true,
            };
            let query_ok = match &q {
                Some(q_str) => {
                    let name_l = m.name.to_ascii_lowercase();
                    let desc_l = m.description.to_ascii_lowercase();
                    let usage_l = m.usage.to_ascii_lowercase();
                    let tags_l: Vec<String> =
                        m.tags.iter().map(|t| t.to_ascii_lowercase()).collect();
                    q_str.split_whitespace().all(|tok| {
                        name_l.contains(tok)
                            || desc_l.contains(tok)
                            || usage_l.contains(tok)
                            || tags_l.iter().any(|t| t.contains(tok))
                    })
                }
                None => true,
            };
            tag_ok && query_ok
        })
        .collect();

    sort_tools(&mut filtered, stack);
    filtered
}

pub fn search_tools(query: Option<&str>, tag: Option<&str>, cwd: &Path) -> Result<Vec<ToolMeta>> {
    let stack = detect_project_stack(cwd);
    let project_dir = ToolScope::Project.dir()?;
    let local_dir = ToolScope::Local.dir()?;
    let global_dir = ToolScope::Global.dir()?;
    Ok(search_tools_in(
        &project_dir,
        &local_dir,
        &global_dir,
        query,
        tag,
        &stack,
    ))
}

fn find_tool(name: &str, scope: Option<ToolScope>) -> Result<ToolMeta> {
    validate_tool_name(name)?;
    let scopes = match scope {
        Some(s) => vec![s],
        None => vec![ToolScope::Project, ToolScope::Local, ToolScope::Global],
    };
    for s in scopes {
        let dir = s.dir()?;
        if let Some(found) = scan_scope_dir(&dir, s).into_iter().find(|t| t.name == name) {
            return Ok(found);
        }
    }
    match scope {
        Some(s) => bail!("tool `{name}` not found in `{}` scope", s.as_str()),
        None => bail!("tool `{name}` not found in project, local, or global toolbelts"),
    }
}

pub fn show_tool(name: &str, scope: Option<ToolScope>) -> Result<(ToolMeta, Option<String>)> {
    let meta = find_tool(name, scope)?;
    let src = meta
        .source_path
        .as_ref()
        .and_then(|p| fs::read_to_string(p).ok());
    Ok((meta, src))
}

#[allow(clippy::too_many_arguments)]
pub fn promote_tool_in(
    src_dir: &Path,
    src_scope: ToolScope,
    dst_dir: &Path,
    dst_scope: ToolScope,
    name: &str,
    desc: Option<&str>,
    tags: &[String],
    usage: Option<&str>,
) -> Result<ToolMeta> {
    validate_tool_name(name)?;
    let meta = scan_scope_dir(src_dir, src_scope)
        .into_iter()
        .find(|t| t.name == name)
        .ok_or_else(|| anyhow!("tool `{name}` not found in `{}` scope", src_scope.as_str()))?;
    let Some(ref src_path) = meta.source_path else {
        bail!(
            "tool `{name}` in `{}` scope has no `.rs` source to promote; re-save it with source code",
            src_scope.as_str()
        );
    };
    let code = fs::read_to_string(src_path)
        .with_context(|| format!("failed to read source {}", src_path.display()))?;

    let merged_desc = desc.unwrap_or(&meta.description);
    let merged_usage = usage.unwrap_or(&meta.usage);
    let merged_tags: Vec<String> = if !tags.is_empty() {
        tags.to_vec()
    } else {
        meta.tags.clone()
    };

    save_tool_in(
        dst_dir,
        dst_scope,
        name,
        Some(&code),
        Some(merged_desc),
        &merged_tags,
        Some(merged_usage),
        meta.release,
        meta.bin_path.as_deref(),
    )
}

pub fn promote_tool(
    name: &str,
    target: ToolScope,
    desc: Option<&str>,
    tags: &[String],
    usage: Option<&str>,
) -> Result<ToolMeta> {
    if target == ToolScope::Local {
        bail!("cannot promote to `local`; target must be `project` or `global`");
    }
    let existing = find_tool(name, None)?;
    if existing.scope == target {
        bail!("tool `{name}` is already in `{}` scope", target.as_str());
    }
    let src_dir = existing.scope.dir()?;
    let dst_dir = target.dir()?;
    promote_tool_in(
        &src_dir,
        existing.scope,
        &dst_dir,
        target,
        name,
        desc,
        tags,
        usage,
    )
}

pub fn remove_tool_scoped(name: &str, scope: Option<ToolScope>) -> Result<ToolScope> {
    validate_tool_name(name)?;
    let scopes = match scope {
        Some(s) => vec![s],
        None => vec![ToolScope::Local, ToolScope::Project, ToolScope::Global],
    };
    for s in scopes {
        let dir = s.dir()?;
        let bin = dir.join(name);
        let rs = dir.join(format!("{name}.rs"));
        let js = dir.join(format!("{name}.json"));
        let existed = bin.exists() || rs.exists() || js.exists();
        if existed {
            for p in [bin, rs, js] {
                if p.is_file() {
                    fs::remove_file(p)?;
                }
            }
            return Ok(s);
        }
    }
    bail!("tool `{name}` not found");
}

fn cached_bin_for_source(meta: &ToolMeta, raw_code: &str, cache_root: &Path) -> Result<PathBuf> {
    let tc = resolve_toolchain(cache_root)?;
    let (wrapped, _) = wrap_snippet(raw_code);
    let offline = env::var("BOILER_OFFLINE").ok().as_deref() == Some("1");
    let packs_fp = crate::packs::pack_fingerprints_for_source(raw_code, offline);
    let mode_tag = if meta.release { "release" } else { "fast" };
    let hash = fnv1a_64(
        format!(
            "{mode_tag}\n{}\n{packs_fp}\n{wrapped}",
            prelude_fingerprint(&tc.prelude_dir)
        )
        .as_bytes(),
    );

    if meta.scope == ToolScope::Global {
        if let Ok(gdir) = global_tools_dir() {
            let bins_dir = gdir.join(".bins");
            if fs::create_dir_all(&bins_dir).is_ok() {
                return Ok(bins_dir.join(format!(
                    "{}_{hash}{}",
                    meta.name,
                    env::consts::EXE_SUFFIX
                )));
            }
        }
    }

    let local_bins = cache_root.join("tool_bins");
    fs::create_dir_all(&local_bins)?;
    Ok(local_bins.join(format!(
        "{}_{}_{hash}{}",
        meta.scope.as_str(),
        meta.name,
        env::consts::EXE_SUFFIX
    )))
}

fn record_tool_run(meta: &ToolMeta) {
    let Ok(dir) = meta.scope.dir() else {
        return;
    };
    if meta.scope == ToolScope::Local && !dir.join(format!("{}.json", meta.name)).is_file() {
        return;
    }
    let json_path = dir.join(format!("{}.json", meta.name));
    let mut updated = meta.clone();
    updated.run_count = updated.run_count.saturating_add(1);
    updated.last_used_unix = now_unix();
    if updated.created_at_unix == 0 {
        updated.created_at_unix = updated.last_used_unix;
    }
    if let Ok(pretty) = serde_json::to_string_pretty(&updated.to_json_value()) {
        let _ = fs::write(json_path, pretty);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_tool_with_env(
    name: &str,
    scope: Option<ToolScope>,
    args: &[String],
    timeout_secs: u64,
    max_output: usize,
    stdin_data: Option<Vec<u8>>,
    capture_output: bool,
    extra_env: &[(String, String)],
) -> Result<(i32, bool, String, String)> {
    let meta = find_tool(name, scope)?;
    let cache_root = PathBuf::from(".boiler_cache");

    let exec_path = if let Some(ref bin) = meta.bin_path {
        if bin.is_file() {
            bin.clone()
        } else if let Some(ref rs_path) = meta.source_path {
            let raw = fs::read_to_string(rs_path)?;
            let bin_out = cached_bin_for_source(&meta, &raw, &cache_root)?;
            if !bin_out.is_file() {
                compile_source_to_bin(
                    &raw,
                    &rs_path.display().to_string(),
                    &bin_out,
                    meta.release,
                    true,
                    Backend::from_env_or_str(None).unwrap_or(Backend::Llvm),
                )?;
            }
            bin_out
        } else {
            bail!("tool `{name}` binary missing at {}", bin.display());
        }
    } else if let Some(ref rs_path) = meta.source_path {
        let raw = fs::read_to_string(rs_path)
            .with_context(|| format!("failed to read {}", rs_path.display()))?;
        let bin_out = cached_bin_for_source(&meta, &raw, &cache_root)?;
        if !bin_out.is_file() {
            compile_source_to_bin(
                &raw,
                &rs_path.display().to_string(),
                &bin_out,
                meta.release,
                true,
                Backend::from_env_or_str(None).unwrap_or(Backend::Llvm),
            )?;
        }
        bin_out
    } else {
        bail!("tool `{name}` has neither a compiled binary nor `.rs` source");
    };

    let mut _scoped_bridge: Option<(
        crate::upstreams::BridgeServer,
        crate::upstreams::RunBridgeGuard,
    )> = None;
    let mut run_env: Vec<(String, String)> = extra_env.to_vec();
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

    if let Ok(tc) = resolve_toolchain(&cache_root) {
        let mut pack_rpath_dirs = Vec::new();
        if let Some(ref rs_path) = meta.source_path {
            if let Ok(raw) = fs::read_to_string(rs_path) {
                let directives = crate::packs::extract_pack_directives(&raw);
                if !directives.is_empty() {
                    let offline = env::var("BOILER_OFFLINE").ok().as_deref() == Some("1");
                    if let Ok(resolved) = crate::packs::resolve_packs_for_run(&directives, offline)
                    {
                        pack_rpath_dirs = resolved.into_iter().map(|p| p.rpath_dir).collect();
                    }
                }
            }
        }
        crate::runner::prepend_windows_dll_path(&mut run_env, &tc, &pack_rpath_dirs);
    }

    let track_gain = env::var("BOILER_NO_GAIN").as_deref() != Ok("1");
    let tel_path = track_gain.then(crate::runner::allocate_telemetry_file);
    if let Some(ref tp) = tel_path {
        if !run_env.iter().any(|(k, _)| k == "BOILER_TELEMETRY_FILE") {
            run_env.push((
                "BOILER_TELEMETRY_FILE".to_string(),
                tp.to_string_lossy().into_owned(),
            ));
        }
    }

    let exec_start = std::time::Instant::now();
    let res = execute_binary_with_env(
        &exec_path,
        args,
        timeout_secs,
        max_output,
        stdin_data,
        capture_output,
        &run_env,
    )?;
    let exec_ms = exec_start.elapsed().as_secs_f64() * 1000.0;
    if let Some(ref tp) = tel_path {
        let (input_bytes, _) = crate::runner::read_and_remove_telemetry(tp);
        let out_b = res.2.len();
        crate::compact::record_gain_event(
            &cache_root,
            "tool",
            &format!("tool:{name}"),
            input_bytes.max(out_b),
            out_b,
            exec_ms,
            true,
        );
    }
    record_tool_run(&meta);
    Ok(res)
}

pub fn run_tool(
    name: &str,
    scope: Option<ToolScope>,
    args: &[String],
    timeout_secs: u64,
    max_output: usize,
    stdin_data: Option<Vec<u8>>,
    capture_output: bool,
) -> Result<(i32, bool, String, String)> {
    run_tool_with_env(
        name,
        scope,
        args,
        timeout_secs,
        max_output,
        stdin_data,
        capture_output,
        &[],
    )
}

pub fn mcp_dynamic_tool_name(name: &str) -> String {
    format!("boiler_user_{}", name.replace('-', "_"))
}

pub fn dynamic_mcp_tools(cwd: &Path) -> Vec<ToolMeta> {
    let stack = detect_project_stack(cwd);
    let Ok(all) = list_tools_detailed(None, cwd) else {
        return Vec::new();
    };
    let mut selected: Vec<ToolMeta> = all
        .into_iter()
        .filter(|t| match t.scope {
            ToolScope::Project | ToolScope::Local => true,
            ToolScope::Global => t.tags.is_empty() || matches_any_stack_tag(t, &stack),
        })
        .collect();
    selected.truncate(MAX_DYNAMIC_MCP_TOOLS);
    selected
}

pub fn resolve_dynamic_mcp_tool(mcp_name: &str, cwd: &Path) -> Option<ToolMeta> {
    if !mcp_name.starts_with("boiler_user_") {
        return None;
    }
    let mut candidates = dynamic_mcp_tools(cwd);
    if let Some(pos) = candidates
        .iter()
        .position(|t| mcp_dynamic_tool_name(&t.name) == mcp_name)
    {
        return Some(candidates.swap_remove(pos));
    }
    list_tools_detailed(None, cwd).ok().and_then(|all| {
        all.into_iter()
            .find(|t| mcp_dynamic_tool_name(&t.name) == mcp_name)
    })
}

pub struct StarterToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub tags: &'static [&'static str],
    pub usage: &'static str,
    pub code: &'static str,
}

pub const STARTER_BUNDLES: &[(&str, &[&str])] = &[
    (
        "starter",
        &[
            "repo-health",
            "log-triage",
            "dep-audit",
            "json-diff",
            "env-check",
        ],
    ),
    ("repo", &["repo-health", "dep-audit"]),
    ("ops", &["log-triage", "env-check"]),
];

pub const STARTER_TOOLS: &[StarterToolSpec] = &[
    StarterToolSpec {
        name: "repo-health",
        description:
            "Language file/LOC breakdown, largest files, TODO/FIXME count, and hot git files",
        tags: &["repo", "git", "starter"],
        usage: "boiler tool repo-health [dir]",
        code: r#"let root = args().into_iter().next().unwrap_or_else(|| ".".to_string());
let paths = walk_repo(&root, &[]);
let mut by_ext: BTreeMap<String, (usize, usize)> = BTreeMap::new();
let mut largest: Vec<(usize, String)> = Vec::new();
let mut todo_count = 0usize;
for p in &paths {
    let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("(none)").to_ascii_lowercase();
    let len_bytes = fs::metadata(p).map(|m| m.len() as usize).unwrap_or(0);
    largest.push((len_bytes, p.to_string_lossy().into_owned()));
    let lines = fs::read_to_string(p).ok().map(|s| {
        todo_count += s.matches("TODO").count() + s.matches("FIXME").count();
        s.lines().count()
    }).unwrap_or(0);
    let e = by_ext.entry(ext).or_insert((0, 0));
    e.0 += 1;
    e.1 += lines;
}
let mut ext_rows: Vec<(usize, usize, String)> = by_ext.into_iter().map(|(e, (c, l))| (l, c, e)).collect();
ext_rows.sort_by(|a, b| b.cmp(a));
let tbl_rows: Vec<Vec<String>> = ext_rows.iter().take(12).map(|(l, c, e)| vec![e.clone(), c.to_string(), l.to_string()]).collect();
println!("files={} total_lines={} todo_or_fixme={todo_count}", paths.len(), ext_rows.iter().map(|r| r.0).sum::<usize>());
table(&["ext", "files", "lines"], &tbl_rows);
largest.sort_by(|a, b| b.cmp(a));
println!("largest_files:");
for (sz, p) in largest.iter().take(10) {
    println!("  {:>8} B  {}", sz, p);
}
if let Ok(hot) = git_hot_files(30, 8) {
    if !hot.is_empty() {
        println!("hot_files_30d:");
        for (p, n) in hot {
            println!("  {:>3}x  {}", n, p);
        }
    }
}
"#,
    },
    StarterToolSpec {
        name: "log-triage",
        description: "Normalize noisy timestamps/IDs/IPs and rank recurring WARN/ERROR signatures",
        tags: &["ops", "logs", "starter"],
        usage: "boiler tool log-triage [logfile]   (reads stdin if no path given)",
        code: r#"let raw = if let Some(path) = args().into_iter().next() {
    read(&path)?
} else {
    read_stdin()?
};
let re_ts = regex_cached(r"\b\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}(?:\.\d+)?Z?\b")?;
let re_uuid = regex_cached(r"\b[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\b")?;
let re_ip = regex_cached(r"\b\d{1,3}(?:\.\d{1,3}){3}(?::\d+)?\b")?;
let re_num = regex_cached(r"\b\d+\b")?;
let mut counts: HashMap<String, usize> = HashMap::new();
let mut total_lines = 0usize;
let mut matched_lines = 0usize;
for line in raw.lines() {
    total_lines += 1;
    let upper = line.to_ascii_uppercase();
    if upper.contains("ERROR") || upper.contains("WARN") || upper.contains("FATAL") || upper.contains("PANIC") {
        matched_lines += 1;
        let s = re_ts.replace_all(line.trim(), "<TS>");
        let s = re_uuid.replace_all(&s, "<UUID>");
        let s = re_ip.replace_all(&s, "<IP>");
        let s = re_num.replace_all(&s, "<N>");
        let sig: String = s.chars().take(160).collect();
        *counts.entry(sig).or_insert(0) += 1;
    }
}
println!("lines={total_lines} alert_lines={matched_lines} unique_signatures={}", counts.len());
for (sig, n) in top_n(counts, 15) {
    println!("{n:>5}x  {sig}");
}
"#,
    },
    StarterToolSpec {
        name: "dep-audit",
        description:
            "Summarize dependencies from Cargo.toml, package.json, pyproject.toml, and go.mod",
        tags: &["repo", "deps", "starter"],
        usage: "boiler tool dep-audit [dir]",
        code: r#"let root = PathBuf::from(args().into_iter().next().unwrap_or_else(|| ".".to_string()));
let mut found = 0usize;
let cargo = root.join("Cargo.toml");
if cargo.is_file() {
    found += 1;
    let doc = toml_file(&cargo)?;
    for sec in ["dependencies", "dev-dependencies"] {
        if let Some(tbl) = doc.get(sec).and_then(|v| v.as_table()) {
            println!("Cargo.toml [{sec}] ({}): {}", tbl.len(), tbl.keys().cloned().collect::<Vec<_>>().join(", "));
        }
    }
}
let pkg = root.join("package.json");
if pkg.is_file() {
    found += 1;
    let v = json_file(&pkg)?;
    for sec in ["dependencies", "devDependencies"] {
        if let Some(obj) = v.get(sec).and_then(|x| x.as_object()) {
            println!("package.json [{sec}] ({}): {}", obj.len(), obj.keys().cloned().collect::<Vec<_>>().join(", "));
        }
    }
}
let py = root.join("pyproject.toml");
if py.is_file() {
    found += 1;
    let doc = toml_file(&py)?;
    if let Some(deps) = doc.get("project").and_then(|p| p.get("dependencies")).and_then(|d| d.as_array()) {
        let list: Vec<String> = deps.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
        println!("pyproject.toml [dependencies] ({}): {}", list.len(), list.join(", "));
    }
}
let gomod = root.join("go.mod");
if gomod.is_file() {
    found += 1;
    let txt = read(&gomod)?;
    let requires: Vec<&str> = txt.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("module ") && !l.starts_with("go ") && !l.starts_with("//") && !l.starts_with("require") && *l != ")").collect();
    println!("go.mod ({}): {}", requires.len(), requires.into_iter().take(20).collect::<Vec<_>>().join(", "));
}
if found == 0 {
    println!("no Cargo.toml, package.json, pyproject.toml, or go.mod found in {}", root.display());
}
"#,
    },
    StarterToolSpec {
        name: "json-diff",
        description: "Structural recursive diff for two JSON, JSON5, YAML, or TOML files",
        tags: &["data", "config", "starter"],
        usage: "boiler tool json-diff <left> <right>",
        code: r#"let a_vec = args();
if a_vec.len() < 2 {
    bail!("Usage: boiler tool json-diff <left> <right>");
}
fn load_any(p: &str) -> Result<Value> {
    let ext = Path::new(p).extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    let txt = read(p)?;
    match ext.as_str() {
        "yaml" | "yml" => yaml_to_json(&txt),
        "toml" => Ok(serde_json::to_value(toml_str(&txt)?)?),
        "json5" => json5_str(&txt),
        _ => json_str(&txt),
    }
}
fn walk_diff(prefix: &str, l: &Value, r: &Value, out: &mut Vec<String>) {
    if l == r { return; }
    match (l, r) {
        (Value::Object(lm), Value::Object(rm)) => {
            for k in lm.keys() {
                let path = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                match rm.get(k) {
                    Some(rv) => walk_diff(&path, &lm[k], rv, out),
                    None => out.push(format!("- {path}")),
                }
            }
            for k in rm.keys() {
                if !lm.contains_key(k) {
                    let path = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                    out.push(format!("+ {path}"));
                }
            }
        }
        _ => {
            let p = if prefix.is_empty() { "<root>" } else { prefix };
            out.push(format!("~ {p}: {l} -> {r}"));
        }
    }
}
let lv = load_any(&a_vec[0])?;
let rv = load_any(&a_vec[1])?;
let mut diffs = Vec::new();
walk_diff("", &lv, &rv, &mut diffs);
if diffs.is_empty() {
    println!("no structural differences");
} else {
    diffs.sort();
    for line in diffs { println!("{line}"); }
}
"#,
    },
    StarterToolSpec {
        name: "env-check",
        description: "Compare .env vs .env.example keys without printing any secret values",
        tags: &["ops", "security", "starter"],
        usage: "boiler tool env-check [.env [.env.example]]",
        code: r#"let argv = args();
let actual_p = argv.first().cloned().unwrap_or_else(|| ".env".to_string());
let example_p = argv.get(1).cloned().unwrap_or_else(|| ".env.example".to_string());
let actual = if Path::new(&actual_p).is_file() { dotenv_file(&actual_p)? } else { HashMap::new() };
let example = if Path::new(&example_p).is_file() { dotenv_file(&example_p)? } else { bail!("missing template env file: {example_p}"); };
let mut missing: Vec<String> = example.keys().filter(|k| !actual.contains_key(*k)).cloned().collect();
let mut extra: Vec<String> = actual.keys().filter(|k| !example.contains_key(*k)).cloned().collect();
missing.sort();
extra.sort();
println!("env={} template={} missing={} extra={}", actual_p, example_p, missing.len(), extra.len());
if !missing.is_empty() { println!("missing_keys: {}", missing.join(", ")); }
if !extra.is_empty() { println!("extra_keys: {}", extra.join(", ")); }
"#,
    },
];

pub fn catalog_json() -> Value {
    let bundles: Vec<Value> = STARTER_BUNDLES
        .iter()
        .map(|(name, tools)| json!({ "name": name, "tools": tools }))
        .collect();
    let tools: Vec<Value> = STARTER_TOOLS
        .iter()
        .map(|t| {
            json!({
                "name": t.name,
                "description": t.description,
                "tags": t.tags,
                "usage": t.usage,
            })
        })
        .collect();
    json!({
        "bundles": bundles,
        "tools": tools,
    })
}

fn install_starter_spec_in(
    scope_dir: &Path,
    scope: ToolScope,
    spec: &StarterToolSpec,
    name_override: Option<&str>,
) -> Result<ToolMeta> {
    let name = name_override.unwrap_or(spec.name);
    let tags: Vec<String> = spec.tags.iter().map(|s| s.to_string()).collect();
    save_tool_in(
        scope_dir,
        scope,
        name,
        Some(spec.code),
        Some(spec.description),
        &tags,
        Some(spec.usage),
        false,
        None,
    )
}

pub fn install_tool_from_source_in(
    scope_dir: &Path,
    scope: ToolScope,
    source: &str,
    name_override: Option<&str>,
) -> Result<Vec<ToolMeta>> {
    let src_trimmed = source.trim();
    if src_trimmed.is_empty() {
        bail!("empty install source");
    }

    if let Some((_, members)) = STARTER_BUNDLES.iter().find(|(b, _)| *b == src_trimmed) {
        if name_override.is_some() {
            bail!("--name cannot be used when installing bundle `{src_trimmed}`");
        }
        let mut installed = Vec::new();
        for m in *members {
            let spec = STARTER_TOOLS
                .iter()
                .find(|t| t.name == *m)
                .ok_or_else(|| anyhow!("unknown starter tool `{m}`"))?;
            installed.push(install_starter_spec_in(scope_dir, scope, spec, None)?);
        }
        return Ok(installed);
    }

    if let Some(spec) = STARTER_TOOLS.iter().find(|t| t.name == src_trimmed) {
        return Ok(vec![install_starter_spec_in(
            scope_dir,
            scope,
            spec,
            name_override,
        )?]);
    }

    let local_path = Path::new(src_trimmed);
    if local_path.is_file() {
        let code = fs::read_to_string(local_path)
            .with_context(|| format!("failed to read {}", local_path.display()))?;
        let derived = local_path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| anyhow!("cannot derive tool name from {}", local_path.display()))?;
        let target_name = name_override.unwrap_or(derived);
        let meta = save_tool_in(
            scope_dir,
            scope,
            target_name,
            Some(&code),
            None,
            &[],
            None,
            false,
            None,
        )?;
        return Ok(vec![meta]);
    }

    let (rs_url, json_url_opt, derived_name) = if let Some(spec_str) =
        src_trimmed.strip_prefix("github:")
    {
        let parts: Vec<&str> = spec_str.split('/').filter(|s| !s.is_empty()).collect();
        if parts.len() != 3 {
            bail!("expected `github:<owner>/<repo>/<tool-name>`, got `{src_trimmed}`");
        }
        let (owner, repo, tool) = (parts[0], parts[1], parts[2]);
        validate_tool_name(tool)?;
        (
            format!(
                "https://raw.githubusercontent.com/{owner}/{repo}/main/.boiler/plates/{tool}.rs"
            ),
            Some(format!(
                "https://raw.githubusercontent.com/{owner}/{repo}/main/.boiler/plates/{tool}.json"
            )),
            tool.to_string(),
        )
    } else if src_trimmed.starts_with("https://") || src_trimmed.starts_with("http://") {
        let last = src_trimmed
            .rsplit('/')
            .next()
            .unwrap_or("tool.rs")
            .split('?')
            .next()
            .unwrap_or("tool.rs");
        let stem = last.strip_suffix(".rs").unwrap_or(last).to_string();
        (src_trimmed.to_string(), None, stem)
    } else {
        bail!(
            "unknown starter tool/bundle, missing local file, or unsupported source `{src_trimmed}` (run `boiler tool catalog`)"
        );
    };

    let code_out = std::process::Command::new("curl")
        .args(["-fsSL", &rs_url])
        .output()
        .context("failed to run curl")?;
    if !code_out.status.success() {
        let stderr = String::from_utf8_lossy(&code_out.stderr);
        bail!("failed to fetch {rs_url}: {}", stderr.trim());
    }
    let code =
        String::from_utf8(code_out.stdout).context("remote tool source is not valid UTF-8")?;

    let mut desc: Option<String> = None;
    let mut tags: Vec<String> = Vec::new();
    let mut usage: Option<String> = None;
    let mut release = false;
    if let Some(j_url) = json_url_opt {
        if let Ok(j_out) = std::process::Command::new("curl")
            .args(["-fsSL", &j_url])
            .output()
        {
            if j_out.status.success() {
                if let Ok(val) = serde_json::from_slice::<Value>(&j_out.stdout) {
                    desc = val
                        .get("description")
                        .and_then(|v| v.as_str())
                        .map(str::to_string);
                    usage = val
                        .get("usage")
                        .and_then(|v| v.as_str())
                        .map(str::to_string);
                    release = val
                        .get("release")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    if let Some(arr) = val.get("tags").and_then(|v| v.as_array()) {
                        tags = arr
                            .iter()
                            .filter_map(|v| v.as_str().map(str::to_string))
                            .collect();
                    }
                }
            }
        }
    }

    let target_name = name_override.unwrap_or(&derived_name);
    let meta = save_tool_in(
        scope_dir,
        scope,
        target_name,
        Some(&code),
        desc.as_deref(),
        &tags,
        usage.as_deref(),
        release,
        None,
    )?;
    Ok(vec![meta])
}

pub fn install_tool_from_source(
    source: &str,
    name_override: Option<&str>,
    scope: ToolScope,
) -> Result<Vec<ToolMeta>> {
    let dir = scope.dir()?;
    install_tool_from_source_in(&dir, scope, source, name_override)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stack_detection_and_dynamic_name() {
        let dir = std::env::temp_dir().join(format!("boiler_plates_stack_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::write(dir.join("composer.json"), "{}").unwrap();
        fs::write(dir.join("artisan"), "#!/usr/bin/env php").unwrap();
        fs::write(dir.join("package.json"), "{}").unwrap();
        fs::write(dir.join("tsconfig.json"), "{}").unwrap();

        let stack = detect_project_stack(&dir);
        assert!(stack.contains(&"php".to_string()));
        assert!(stack.contains(&"laravel".to_string()));
        assert!(stack.contains(&"js".to_string()));
        assert!(stack.contains(&"ts".to_string()));
        assert!(stack.contains(&"git".to_string()));

        assert_eq!(
            mcp_dynamic_tool_name("unused-i18n"),
            "boiler_user_unused_i18n"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_toolbelt_save_search_promote_isolated() {
        let dir = std::env::temp_dir().join(format!("boiler_plates_crud_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let proj = dir.join("proj/.boiler/plates");
        let loc = dir.join("proj/.boiler_cache/tools");
        let glob = dir.join("global");

        let meta = save_tool_in(
            &proj,
            ToolScope::Project,
            "route-audit",
            Some("println!(\"ok\");\n"),
            Some("Audit Laravel routes"),
            &["laravel".into(), "php".into()],
            Some("boiler tool route-audit [path]"),
            false,
            None,
        )
        .unwrap();
        assert_eq!(meta.scope, ToolScope::Project);
        assert!(proj.join("route-audit.rs").is_file());
        assert!(proj.join("route-audit.json").is_file());

        save_tool_in(
            &glob,
            ToolScope::Global,
            "log-top",
            Some("println!(\"top\");\n"),
            Some("Top errors in nginx log"),
            &["ops".into(), "logs".into()],
            Some("boiler tool log-top <file>"),
            true,
            None,
        )
        .unwrap();

        let hits = search_tools_in(&proj, &loc, &glob, Some("route"), None, &["laravel".into()]);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "route-audit");

        let tag_hits = search_tools_in(&proj, &loc, &glob, None, Some("logs"), &[]);
        assert_eq!(tag_hits.len(), 1);
        assert_eq!(tag_hits[0].name, "log-top");

        let promoted = promote_tool_in(
            &proj,
            ToolScope::Project,
            &glob,
            ToolScope::Global,
            "route-audit",
            None,
            &[],
            None,
        )
        .unwrap();
        assert_eq!(promoted.scope, ToolScope::Global);
        assert!(glob.join("route-audit.rs").is_file());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_starter_catalog_and_install_bundle_or_file() {
        let dir =
            std::env::temp_dir().join(format!("boiler_plates_install_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let proj = dir.join(".boiler/plates");

        let cat = catalog_json();
        assert_eq!(cat["tools"].as_array().unwrap().len(), 5);
        assert_eq!(cat["bundles"].as_array().unwrap().len(), 3);

        let installed =
            install_tool_from_source_in(&proj, ToolScope::Project, "starter", None).unwrap();
        assert_eq!(installed.len(), 5);
        for spec in STARTER_TOOLS {
            assert!(proj.join(format!("{}.rs", spec.name)).is_file());
            assert!(proj.join(format!("{}.json", spec.name)).is_file());
        }

        let local_src = dir.join("my_custom.rs");
        fs::write(&local_src, "println!(\"custom_ok\");\n").unwrap();
        let single = install_tool_from_source_in(
            &proj,
            ToolScope::Project,
            &local_src.to_string_lossy(),
            Some("custom-renamed"),
        )
        .unwrap();
        assert_eq!(single.len(), 1);
        assert_eq!(single[0].name, "custom-renamed");
        assert!(proj.join("custom-renamed.rs").is_file());

        let _ = fs::remove_dir_all(&dir);
    }
}
