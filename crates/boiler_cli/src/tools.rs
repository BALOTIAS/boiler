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
use std::sync::atomic::{AtomicU64, Ordering};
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

/// Shown wherever a workspace's own plates, upstream servers or packs are held back for lack of trust.
pub const TRUST_NOTE: &str = "[this workspace is not trusted: its plates are not listed as MCP tools, and its project upstream servers and packs are not used, until a person runs `boiler trust` here]";

/// User-level list of trusted workspace roots, one per line, beside the global plates dir.
/// A workspace's own plates (`.boiler/plates`, `.boiler_cache/tools`), project upstreams and
/// project packs come with the repository, so they are used only in these.
fn trust_file() -> Option<PathBuf> {
    // Unit tests never touch the user's trust file.
    if cfg!(test) {
        return None;
    }
    Some(
        global_tools_dir()
            .ok()?
            .parent()?
            .join("trusted_workspaces"),
    )
}

fn trusted_in(file: &Path, root: &Path) -> bool {
    let key = root.to_string_lossy();
    fs::read_to_string(file).is_ok_and(|s| s.lines().any(|l| l == key))
}

fn set_trust_in(file: &Path, root: &Path, trusted: bool) -> Result<()> {
    let key = root.to_string_lossy();
    if key.contains(['\n', '\r']) {
        bail!("cannot trust a path that contains a line break");
    }
    let old = fs::read_to_string(file).unwrap_or_default();
    let mut lines: Vec<&str> = old.lines().filter(|l| !l.is_empty() && *l != key).collect();
    if trusted {
        lines.push(&key);
    }
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let body: String = lines.iter().map(|l| format!("{l}\n")).collect();
    // ponytail: two writers at once can still lose one update; add a lock file if that shows up.
    write_whole(file, body).with_context(|| format!("failed to write {}", file.display()))
}

/// Write a file in one step: a reader, also in another process, never sees a part of it.
pub fn write_whole(file: &Path, body: impl AsRef<[u8]>) -> std::io::Result<()> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    // A link stays, and the file behind it changes.
    let file = &fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    let tmp = file.with_extension(format!("tmp{}_{n}", std::process::id()));
    let res = fs::write(&tmp, body).and_then(|()| fs::rename(&tmp, file));
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

/// Whether the workspace around `cwd` is trusted. A missing or unreadable trust file trusts nothing.
pub fn workspace_trusted(cwd: &Path) -> bool {
    trust_file().is_some_and(|f| trusted_in(&f, &crate::worker::resolve_workspace_root(cwd)))
}

/// `boiler trust [--revoke]`: returns the workspace root and its `workspace_counts`.
pub fn set_workspace_trust(cwd: &Path, trusted: bool) -> Result<(PathBuf, (usize, usize, usize))> {
    let root = crate::worker::resolve_workspace_root(cwd);
    let file = trust_file().ok_or_else(|| anyhow!("no location for the trust file"))?;
    set_trust_in(&file, &root, trusted)?;
    Ok((root.clone(), workspace_counts(&root)))
}

/// Plates (project and local), project upstream servers and project packs that `dir` holds.
pub fn workspace_counts(dir: &Path) -> (usize, usize, usize) {
    (
        scan_scope_dir(&dir.join(".boiler/plates"), ToolScope::Project).len()
            + scan_scope_dir(&dir.join(".boiler_cache/tools"), ToolScope::Local).len(),
        crate::upstreams::project_upstream_count(dir),
        crate::packs::project_pack_count(dir),
    )
}

/// The directory a workspace file such as `.boiler/plates` or `.boiler/upstreams.json` sits in.
pub fn workspace_dir_of(path: &Path) -> &Path {
    match path.parent().and_then(Path::parent) {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

/// After Boiler wrote the first plate, upstream or pack into `ws`, which held none before:
/// nothing foreign is there, so trust the workspace. Every workspace-scope plate write (save,
/// --save-as, install, promote), project upstream write and project pack manifest write lands here.
pub fn grant_first_write(ws: &Path) {
    let root = crate::worker::resolve_workspace_root(ws);
    // The trusted root can sit above `ws` (no `.boiler` / `.git` in `ws`): it must be empty too.
    if fs::canonicalize(ws).ok().as_ref() != Some(&root) && workspace_counts(&root) != (0, 0, 0) {
        return;
    }
    if let Some(file) = trust_file() {
        let _ = set_trust_in(&file, &root, true);
    }
}

/// After a write to `scope` from the current directory: the note to show if this workspace's
/// plates are not offered as MCP tools.
pub fn trust_note(scope: ToolScope) -> Option<&'static str> {
    (scope != ToolScope::Global && !workspace_trusted(Path::new("."))).then_some(TRUST_NOTE)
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
        let mut meta = meta;
        if scope == ToolScope::Project {
            if let Some((runs, last)) = project_run_stats(&name) {
                // The cache holds the total, counted up from the value in the tracked file.
                meta.run_count = runs;
                meta.last_used_unix = last;
            }
        }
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
    let first_write =
        scope != ToolScope::Global && workspace_counts(workspace_dir_of(scope_dir)) == (0, 0, 0);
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

    write_whole(
        &json_path,
        serde_json::to_string_pretty(&meta.to_json_value())?,
    )?;
    if first_write {
        grant_first_write(workspace_dir_of(scope_dir));
    }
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
    Ok(merged_tools(
        &[ToolScope::Project, ToolScope::Local, ToolScope::Global],
        &stack,
    ))
}

/// One plate per name, the first of `scopes` winning.
fn merged_tools(scopes: &[ToolScope], stack: &[String]) -> Vec<ToolMeta> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut items = Vec::new();
    for &scope in scopes {
        if let Ok(dir) = scope.dir() {
            for t in scan_scope_dir(&dir, scope) {
                if seen.insert(t.name.clone()) {
                    items.push(t);
                }
            }
        }
    }
    sort_tools(&mut items, stack);
    items
}

/// Plates that may be MCP tools: the workspace's own (project, local) only when it is trusted,
/// so a Global plate sharing a name with an untrusted workspace plate still shows.
fn mcp_eligible_tools(cwd: &Path, stack: &[String]) -> Vec<ToolMeta> {
    let scopes: &[ToolScope] = if workspace_trusted(cwd) {
        &[ToolScope::Project, ToolScope::Local, ToolScope::Global]
    } else {
        &[ToolScope::Global]
    };
    merged_tools(scopes, stack)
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
    let mut names = Vec::new();
    for s in scopes {
        let dir = s.dir()?;
        let mut found = scan_scope_dir(&dir, s);
        if let Some(i) = found.iter().position(|t| t.name == name) {
            return Ok(found.swap_remove(i));
        }
        names.extend(found.into_iter().map(|t| t.name));
    }
    let names = name_choices(names);
    match scope {
        Some(s) => bail!(
            "tool `{name}` not found in `{}` scope; saved: {names}",
            s.as_str()
        ),
        None => {
            bail!("tool `{name}` not found in project, local, or global toolbelts; saved: {names}")
        }
    }
}

/// Up to 20 names, sorted, for an error that names the valid choices.
pub(crate) fn name_choices(mut names: Vec<String>) -> String {
    names.sort();
    names.dedup();
    if names.is_empty() {
        return "none".to_string();
    }
    let more = names.len().saturating_sub(20);
    names.truncate(20);
    let mut s = names.join(", ");
    if more > 0 {
        s.push_str(&format!(" (+{more} more)"));
    }
    s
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
            "{mode_tag}\n{}\n{}\n{packs_fp}\n{wrapped}",
            prelude_fingerprint(&tc.prelude_dir),
            crate::runner::local_cache_salt(&tc.prelude_dir)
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

/// Run counter of a project plate. It lives in the cache, because `.boiler/plates/` is tracked
/// by git and a run must not change a tracked file.
fn project_run_stats_path(name: &str) -> PathBuf {
    PathBuf::from(".boiler_cache/plate_runs").join(format!("{name}.json"))
}

/// `(run_count, last_used_unix)` of a project plate, if it ran in this checkout.
fn project_run_stats(name: &str) -> Option<(u64, u64)> {
    let raw = fs::read_to_string(project_run_stats_path(name)).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    Some((
        v.get("run_count")?.as_u64()?,
        v.get("last_used_unix")?.as_u64()?,
    ))
}

fn record_tool_run(meta: &ToolMeta) {
    if meta.scope == ToolScope::Project {
        let path = project_run_stats_path(&meta.name);
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let stats = json!({
            "run_count": meta.run_count.saturating_add(1),
            "last_used_unix": now_unix(),
        });
        let _ = write_whole(&path, stats.to_string());
        return;
    }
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
        let _ = write_whole(&json_path, pretty);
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
) -> Result<(i32, bool, String, String, usize)> {
    let meta = find_tool(name, scope)?;
    let cache_root = PathBuf::from(".boiler_cache");
    // A prebuilt local binary can come with the repository: run it only in a trusted workspace.
    let bin_ok = meta.scope != ToolScope::Local || workspace_trusted(Path::new("."));

    let exec_path = if let Some(bin) = meta.bin_path.as_ref().filter(|b| bin_ok && b.is_file()) {
        bin.clone()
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
    } else if let Some(ref bin) = meta.bin_path {
        if bin_ok {
            bail!("tool `{name}` binary missing at {}", bin.display());
        }
        bail!(
            "plate `{name}` is a prebuilt binary in .boiler_cache/tools with no source, and this workspace is not trusted; a person can allow it by running `boiler trust`"
        );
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

    let (code, timed_out, out, err) = execute_binary_with_env(
        &exec_path,
        args,
        timeout_secs,
        max_output,
        stdin_data,
        capture_output,
        &run_env,
    )?;
    let input_bytes = tel_path
        .map(|tp| crate::runner::read_and_remove_telemetry(&tp).0)
        .unwrap_or(0);
    record_tool_run(&meta);
    Ok((code, timed_out, out, err, input_bytes))
}

/// Record a plate call: `input_bytes` read from files and `output` as (before compaction,
/// returned), or `None` when the output went straight to the terminal and was not measured.
pub fn record_plate_gain(name: &str, input_bytes: usize, output: Option<(usize, usize)>, ms: f64) {
    crate::compact::record_gain_event(
        Path::new(".boiler_cache"),
        "plate",
        &format!("plate:{name}"),
        input_bytes,
        output,
        ms,
        true,
    );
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
    let start = std::time::Instant::now();
    let (code, timed_out, out, err, input_bytes) = run_tool_with_env(
        name,
        scope,
        args,
        timeout_secs,
        max_output,
        stdin_data,
        capture_output,
        &[],
    )?;
    // Without capture the plate writes to the terminal itself: its output size is unknown, not zero.
    record_plate_gain(
        name,
        input_bytes,
        capture_output.then_some((out.len(), out.len())),
        start.elapsed().as_secs_f64() * 1000.0,
    );
    Ok((code, timed_out, out, err))
}

pub fn mcp_dynamic_tool_name(name: &str) -> String {
    format!("boiler_user_{}", name.replace('-', "_"))
}

pub fn dynamic_mcp_tools(cwd: &Path) -> Vec<ToolMeta> {
    let stack = detect_project_stack(cwd);
    let mut selected: Vec<ToolMeta> = mcp_eligible_tools(cwd, &stack)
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
    mcp_eligible_tools(cwd, &detect_project_stack(cwd))
        .into_iter()
        .find(|t| mcp_dynamic_tool_name(&t.name) == mcp_name)
}

/// The workspace plate behind `mcp_name` when it is hidden because the workspace is not trusted.
pub fn untrusted_workspace_plate(mcp_name: &str, cwd: &Path) -> Option<String> {
    if workspace_trusted(cwd) {
        return None;
    }
    merged_tools(&[ToolScope::Project, ToolScope::Local], &[])
        .into_iter()
        .map(|t| t.name)
        .find(|n| mcp_dynamic_tool_name(n) == mcp_name)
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
    (
        "repo",
        &[
            "repo-health",
            "dep-audit",
            "pr-brief",
            "todo-blame",
            "env-drift",
        ],
    ),
    (
        "ops",
        &[
            "log-triage",
            "env-check",
            "env-drift",
            "http-probe",
            "cron-preview",
        ],
    ),
    ("data", &["sheet-profile", "doc-extract", "csv-clean"]),
    ("security", &["secret-scan", "jwt-inspect", "cert-check"]),
    (
        "web",
        &["link-check", "http-probe", "route-audit", "i18n-audit"],
    ),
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
    StarterToolSpec {
        name: "sheet-profile",
        description: "Profile .xlsx, .csv, .tsv, or .jsonl columns: row counts, nulls, numeric stats, and top values",
        tags: &["data", "xlsx", "csv", "eda"],
        usage: "boiler plate sheet-profile <file> [sheet]",
        code: r##"let argv = args();
let path = argv.first().ok_or_else(|| anyhow!("Usage: boiler plate sheet-profile <file> [sheet]"))?;
let sheet_arg = argv.get(1).map(String::as_str);
let ext = Path::new(path).extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();

let mut headers: Vec<String> = Vec::new();
let mut rows: Vec<Vec<String>> = Vec::new();
match ext.as_str() {
    "xlsx" | "xlsm" | "xls" | "ods" => {
        let sheets = xlsx_sheets(path)?;
        let target = sheet_arg.unwrap_or_else(|| sheets.first().map(String::as_str).unwrap_or(""));
        println!("file={path} sheets={:?} active_sheet={target}", sheets);
        let raw = xlsx_rows(path, target)?;
        if let Some((hdr, body)) = raw.split_first() {
            headers = hdr.clone();
            rows = body.to_vec();
        }
    }
    "jsonl" | "ndjson" => {
        let vals = jsonl_file(path)?;
        let mut key_set: IndexSet<String> = IndexSet::new();
        for v in &vals {
            if let Some(obj) = v.as_object() {
                for k in obj.keys() { key_set.insert(k.clone()); }
            }
        }
        headers = key_set.into_iter().collect();
        for v in vals {
            rows.push(headers.iter().map(|k| match v.get(k) {
                None | Some(Value::Null) => String::new(),
                Some(Value::String(s)) => s.clone(),
                Some(other) => other.to_string(),
            }).collect());
        }
    }
    "tsv" => {
        let txt = read_text_auto(path)?;
        let mut rdr = csv::ReaderBuilder::new().delimiter(b'\t').flexible(true).from_reader(txt.as_bytes());
        if let Ok(hdr) = rdr.headers() { headers = hdr.iter().map(str::to_string).collect(); }
        for rec in rdr.records().flatten() {
            rows.push(rec.iter().map(str::to_string).collect());
        }
    }
    _ => {
        let parsed = csv_rows(&read_text_auto(path)?);
        if let Some((hdr, body)) = parsed.split_first() {
            headers = hdr.clone();
            rows = body.to_vec();
        }
    }
}

println!("rows={} cols={}", rows.len(), headers.len());
let mut summary_rows: Vec<Vec<String>> = Vec::new();
for (ci, h) in headers.iter().enumerate() {
    let mut nulls = 0usize;
    let mut nums: Vec<f64> = Vec::new();
    let mut freq: HashMap<String, usize> = HashMap::new();
    for r in &rows {
        let val = r.get(ci).map(|s| s.trim()).unwrap_or("");
        if val.is_empty() {
            nulls += 1;
        } else {
            if let Ok(n) = val.parse::<f64>() {
                if n.is_finite() { nums.push(n); }
            }
            *freq.entry(val.to_string()).or_insert(0) += 1;
        }
    }
    let kind = if !nums.is_empty() && nums.len() == rows.len().saturating_sub(nulls) { "num" } else { "text" };
    let stats = if kind == "num" && !nums.is_empty() {
        let (mean, std) = mean_std(&nums, 1);
        let p50 = percentile(&nums, 50.0);
        format!("mean={mean:.2} std={std:.2} p50={p50:.2}")
    } else {
        let top: Vec<String> = top_n(freq.clone(), 3).into_iter().map(|(k, n)| format!("{k}({n})")).collect();
        format!("uniq={} top=[{}]", freq.len(), top.join(", "))
    };
    summary_rows.push(vec![h.clone(), kind.to_string(), nulls.to_string(), stats]);
}
table(&["column", "type", "nulls", "summary"], &summary_rows);
"##,
    },
    StarterToolSpec {
        name: "doc-extract",
        description: "Extract text from .pdf, .docx, .pptx, .xlsx, or .html with optional --grep <regex> and --json",
        tags: &["data", "pdf", "docx", "pptx"],
        usage: "boiler plate doc-extract <file> [--grep <regex>] [--json]",
        code: r##"let argv = args();
let mut path_opt: Option<String> = None;
let mut grep_pat: Option<String> = None;
let mut as_json = false;
let mut i = 0;
while i < argv.len() {
    match argv[i].as_str() {
        "--grep" => {
            i += 1;
            grep_pat = argv.get(i).cloned();
        }
        "--json" => as_json = true,
        other if !other.starts_with("--") && path_opt.is_none() => path_opt = Some(other.to_string()),
        other => bail!("unknown flag `{other}`"),
    }
    i += 1;
}
let path = path_opt.ok_or_else(|| anyhow!("Usage: boiler plate doc-extract <file> [--grep <regex>] [--json]"))?;
let ext = Path::new(&path).extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
let text = match ext.as_str() {
    "pdf" => pdf_text(&path)?,
    "docx" => docx_text(&path)?,
    "pptx" => pptx_text(&path)?,
    "xlsx" | "xlsm" | "xls" | "ods" => {
        let mut out = Vec::new();
        for s in xlsx_sheets(&path)? {
            out.push(format!("--- Sheet: {s} ---"));
            for row in xlsx_rows(&path, &s)? { out.push(row.join("\t")); }
        }
        out.join("\n")
    }
    "html" | "htm" => html_to_md(&read_text_auto(&path)?),
    _ => read_text_auto(&path)?,
};
let filtered = if let Some(pat) = grep_pat {
    let re = regex_cached(&pat)?;
    text.lines().filter(|l| re.is_match(l)).collect::<Vec<_>>().join("\n")
} else {
    text
};
if as_json {
    println!("{}", serde_json::to_string_pretty(&json!({
        "file": path,
        "ext": ext,
        "chars": filtered.len(),
        "lines": filtered.lines().count(),
        "text": filtered,
    }))?);
} else {
    println!("{filtered}");
}
"##,
    },
    StarterToolSpec {
        name: "csv-clean",
        description: "Auto-decode BOM/Win-1252 CSV, trim cells, deduplicate rows, validate widths, and write CSV or .xlsx",
        tags: &["data", "csv", "xlsx"],
        usage: "boiler plate csv-clean <input.csv> [--out <clean.csv|clean.xlsx>]",
        code: r##"let argv = args();
let mut in_path: Option<String> = None;
let mut out_path: Option<String> = None;
let mut i = 0;
while i < argv.len() {
    match argv[i].as_str() {
        "--out" => {
            i += 1;
            out_path = argv.get(i).cloned();
        }
        other if !other.starts_with("--") && in_path.is_none() => in_path = Some(other.to_string()),
        other => bail!("unknown flag `{other}`"),
    }
    i += 1;
}
let src = in_path.ok_or_else(|| anyhow!("Usage: boiler plate csv-clean <input.csv> [--out <clean.csv|clean.xlsx>]"))?;
let raw = read_text_auto(&src)?;
let parsed = csv_rows(&raw);
if parsed.is_empty() {
    bail!("empty CSV input: {src}");
}
let expected_cols = parsed[0].len();
let header: Vec<String> = parsed[0].iter().map(|s| s.trim().to_string()).collect();
let mut seen: HashSet<Vec<String>> = HashSet::new();
let mut clean_rows: Vec<Vec<String>> = vec![header];
let mut bad_width = 0usize;
let mut too_long = 0usize;
let mut dupes = 0usize;
for row in parsed.into_iter().skip(1) {
    let mut trimmed: Vec<String> = row.into_iter().map(|c| c.trim().to_string()).collect();
    if trimmed.iter().all(|c| c.is_empty()) { continue; }
    if trimmed.len() != expected_cols {
        bad_width += 1;
        let extra = trimmed.iter().skip(expected_cols).join(",");
        trimmed.resize(expected_cols, String::new());
        if !extra.trim_matches(',').is_empty() {
            too_long += 1;
            trimmed.push(extra);
        }
    }
    if !seen.insert(trimmed.clone()) {
        dupes += 1;
        continue;
    }
    clean_rows.push(trimmed);
}
if too_long > 0 {
    clean_rows[0].push("_extra".to_string());
    for r in &mut clean_rows { r.resize(expected_cols + 1, String::new()); }
    eprintln!("too_long={too_long}: values without a header are in `_extra`, and the other values of these rows can stand in the wrong columns");
}
if let Some(out) = out_path {
    if out.ends_with(".xlsx") {
        xlsx_write(&out, "clean", &clean_rows)?;
    } else {
        let mut wtr = csv::Writer::from_writer(Vec::new());
        for r in &clean_rows { wtr.write_record(r)?; }
        write(&out, wtr.into_inner()?)?;
    }
    println!("wrote={} rows={} dupes_removed={} width_fixed={bad_width}", out, clean_rows.len() - 1, dupes);
} else {
    let mut wtr = csv::Writer::from_writer(Vec::new());
    for r in &clean_rows { wtr.write_record(r)?; }
    print!("{}", String::from_utf8(wtr.into_inner()?)?);
    eprintln!("rows={} dupes_removed={} width_fixed={bad_width}", clean_rows.len() - 1, dupes);
}
"##,
    },
    StarterToolSpec {
        name: "secret-scan",
        description: "Scan tracked repo files (or --diff changed files) for leaked keys/tokens with masked output",
        tags: &["security", "repo", "git"],
        usage: "boiler plate secret-scan [dir] [--diff [rev]]",
        code: r##"let argv = args();
let mut root = ".".to_string();
let mut diff_mode = false;
let mut diff_rev: Option<String> = None;
let mut i = 0;
while i < argv.len() {
    match argv[i].as_str() {
        "--diff" => {
            diff_mode = true;
            if let Some(next) = argv.get(i + 1) {
                if !next.starts_with("--") {
                    diff_rev = Some(next.clone());
                    i += 1;
                }
            }
        }
        other if !other.starts_with("--") => root = other.to_string(),
        other => bail!("unknown flag `{other}`"),
    }
    i += 1;
}
let paths: Vec<PathBuf> = if diff_mode {
    git_diff_files(diff_rev.as_deref())?
        .into_iter()
        .filter_map(|v| v.get("path").and_then(|p| p.as_str()).map(PathBuf::from))
        .filter(|p| p.is_file())
        .collect()
} else {
    walk_repo(&root, &[])
};
let mut findings: Vec<Value> = paths
    .par_iter()
    .filter_map(|p| scan_secrets(p).ok())
    .flatten()
    .collect();
findings.sort_by(|a, b| {
    a.str_at("file").cmp(b.str_at("file"))
        .then_with(|| a.i64_at("line").cmp(&b.i64_at("line")))
});
if findings.is_empty() {
    println!("clean: scanned {} files, 0 secrets found", paths.len());
} else {
    for f in &findings {
        println!("{}:{}: {} ({})", f.str_at("file"), f.i64_at("line"), f.str_at("kind"), f.str_at("masked"));
    }
    bail!("found {} potential secret(s) across {} files", findings.len(), paths.len());
}
"##,
    },
    StarterToolSpec {
        name: "jwt-inspect",
        description: "Decode a JWT from arg or stdin, format timestamps, and warn on alg=none or expiration",
        tags: &["security", "jwt", "ops"],
        usage: "boiler plate jwt-inspect [<token>]   (reads stdin if omitted)",
        code: r##"let tok = match args().into_iter().next() {
    Some(t) => t,
    None => read_stdin()?,
};
let trimmed = tok.trim();
if trimmed.is_empty() {
    bail!("Usage: boiler plate jwt-inspect <token>");
}
let (hdr, claims) = jwt_decode(trimmed)?;
let alg = hdr.str_at("alg");
let mut warnings: Vec<String> = Vec::new();
if alg.eq_ignore_ascii_case("none") || alg.is_empty() {
    warnings.push(format!("insecure or missing JWT alg `{alg}`"));
}
let now = Utc::now().timestamp();
let mut ts_human = serde_json::Map::new();
for k in ["iat", "nbf", "exp"] {
    if let Some(sec) = claims.get(k).and_then(|v| v.as_i64()) {
        if let Some(dt) = chrono::DateTime::from_timestamp(sec, 0) {
            ts_human.insert(k.to_string(), json!(dt.to_rfc3339()));
        }
        if k == "exp" && sec < now {
            warnings.push(format!("token expired {}s ago", now - sec));
        }
    }
}
println!("{}", serde_json::to_string_pretty(&json!({
    "header": hdr,
    "claims": claims,
    "timestamps": ts_human,
    "warnings": warnings,
}))?);
if !warnings.is_empty() {
    bail!("{} JWT warning(s) detected", warnings.len());
}
"##,
    },
    StarterToolSpec {
        name: "cert-check",
        description: "Inspect X.509 PEM certificate subject, issuer, serial, and expiry (--warn-days N)",
        tags: &["security", "tls", "ops"],
        usage: "boiler plate cert-check [<cert.pem>] [--warn-days 14]",
        code: r##"let argv = args();
let mut path_opt: Option<String> = None;
let mut warn_days: i64 = 14;
let mut i = 0;
while i < argv.len() {
    match argv[i].as_str() {
        "--warn-days" => {
            i += 1;
            warn_days = argv.get(i).and_then(|s| s.parse().ok()).ok_or_else(|| anyhow!("invalid --warn-days"))?;
        }
        other if !other.starts_with("--") && path_opt.is_none() => path_opt = Some(other.to_string()),
        other => bail!("unknown flag `{other}`"),
    }
    i += 1;
}
let pem_raw = match path_opt {
    Some(p) => read(&p)?,
    None => read_stdin()?,
};
let info = x509_inspect_pem(&pem_raw)?;
println!("{}", serde_json::to_string_pretty(&info)?);
let expired = info.bool_at("expired");
let rem = info.i64_at("days_remaining");
if expired {
    bail!("certificate expired ({} days)", rem);
}
if rem < warn_days {
    bail!("certificate expires in {rem} days (< warn threshold {warn_days})");
}
"##,
    },
    StarterToolSpec {
        name: "pr-brief",
        description: "Compact PR/diff digest: changed files, affected symbols, secret check, and 30d hot files",
        tags: &["repo", "git"],
        usage: "boiler plate pr-brief [rev_range]",
        code: r##"let rev = args().into_iter().next();
let diffs = git_diff_files(rev.as_deref())?;
let mut changed_rows: Vec<Vec<String>> = Vec::new();
let mut symbols_out: Vec<Value> = Vec::new();
let mut secrets_out: Vec<Value> = Vec::new();
for d in &diffs {
    let status = d.str_at("status").to_string();
    let path = d.str_at("path").to_string();
    let (syms_n, sec_n) = if Path::new(&path).is_file() {
        let s = code_symbols(&path).unwrap_or_default();
        let sc = scan_secrets(&path).unwrap_or_default();
        let sn = s.len();
        let scn = sc.len();
        if !s.is_empty() {
            symbols_out.push(json!({ "file": path, "symbols": s.into_iter().take(15).collect::<Vec<_>>() }));
        }
        secrets_out.extend(sc);
        (sn, scn)
    } else {
        (0, 0)
    };
    changed_rows.push(vec![status, path, syms_n.to_string(), sec_n.to_string()]);
}
let hot = git_hot_files(30, 8).unwrap_or_default();
println!("changed_files={} secrets_found={}", changed_rows.len(), secrets_out.len());
if !changed_rows.is_empty() {
    table(&["status", "path", "symbols", "secrets"], &changed_rows);
}
if !hot.is_empty() {
    println!("hot_30d: {}", hot.iter().map(|(p, n)| format!("{p}({n})")).collect::<Vec<_>>().join(", "));
}
if !secrets_out.is_empty() {
    bail!("secret scan flagged {} hit(s) in changed files", secrets_out.len());
}
"##,
    },
    StarterToolSpec {
        name: "todo-blame",
        description: "Find TODO/FIXME/HACK comments in repo files enriched with git blame author and date",
        tags: &["repo", "git"],
        usage: "boiler plate todo-blame [dir] [max_items]",
        code: r##"let argv = args();
let root = argv.first().map(String::as_str).unwrap_or(".");
let limit: usize = argv.get(1).and_then(|s| s.parse().ok()).unwrap_or(50);
let re = regex_cached(r"\b(TODO|FIXME|HACK)\b")?;
let paths = walk_repo(root, &[]);
let mut hits: Vec<(String, usize, String, String, String)> = Vec::new();
for p in paths {
    let Ok(txt) = fs::read_to_string(&p) else { continue };
    let line_hits: Vec<(usize, String)> = txt
        .lines()
        .enumerate()
        .filter_map(|(idx, l)| re.is_match(l).then(|| (idx + 1, l.trim().chars().take(80).collect())))
        .collect();
    if line_hits.is_empty() { continue; }
    let blame = git_blame_lines(&p).unwrap_or_default();
    for (ln, snippet) in line_hits {
        let entry = blame.iter().find(|b| b.i64_at("line") as usize == ln);
        let author = entry.map(|b| b.str_at("author")).unwrap_or("uncommitted").to_string();
        let date = entry.map(|b| b.str_at("date")).unwrap_or("").to_string();
        hits.push((date, ln, p.to_string_lossy().into_owned(), author, snippet));
    }
}
hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(&b.2)));
println!("total_todos={}", hits.len());
let rows: Vec<Vec<String>> = hits
    .into_iter()
    .take(limit)
    .map(|(d, ln, f, a, s)| vec![d, format!("{f}:{ln}"), a, s])
    .collect();
if !rows.is_empty() {
    table(&["date", "location", "author", "text"], &rows);
}
"##,
    },
    StarterToolSpec {
        name: "link-check",
        description: "Check Markdown and HTML files for broken relative file links and missing #anchor IDs",
        tags: &["web", "docs", "lint"],
        usage: "boiler plate link-check [dir]",
        code: r##"let root = PathBuf::from(args().into_iter().next().unwrap_or_else(|| ".".to_string()));
let files = walk_repo(&root, &[".md", ".html", ".htm"]);
let id_sel = scraper::Selector::parse("[id]").map_err(|e| anyhow!("{e:?}"))?;
let a_sel = scraper::Selector::parse("a[href]").map_err(|e| anyhow!("{e:?}"))?;
let mut broken: Vec<String> = Vec::new();
let mut checked = 0usize;

fn check_target(src_file: &Path, href: &str, local_ids: &HashSet<String>, id_sel: &scraper::Selector, broken: &mut Vec<String>) {
    let h = href.trim();
    if h.is_empty() || h.starts_with("http://") || h.starts_with("https://") || h.starts_with("mailto:") || h.starts_with("javascript:") || h.starts_with("data:") {
        return;
    }
    if let Some(frag) = h.strip_prefix('#') {
        if !frag.is_empty() && !local_ids.is_empty() && !local_ids.contains(frag) {
            broken.push(format!("{}: missing anchor #{frag}", src_file.display()));
        }
        return;
    }
    let (rel_part, frag_opt) = match h.split_once('#') {
        Some((r, f)) => (r, Some(f)),
        None => (h, None),
    };
    let clean_rel = rel_part.split('?').next().unwrap_or(rel_part);
    let target = src_file.parent().unwrap_or_else(|| Path::new(".")).join(clean_rel);
    if !target.exists() {
        broken.push(format!("{}: missing target {h}", src_file.display()));
        return;
    }
    if let Some(frag) = frag_opt.filter(|f| !f.is_empty()) {
        if target.is_file() && matches!(target.extension().and_then(|s| s.to_str()), Some("html" | "htm")) {
            if let Ok(html) = fs::read_to_string(&target) {
                let doc = scraper::Html::parse_document(&html);
                let has_id = doc.select(id_sel).any(|el| el.value().id() == Some(frag));
                if !has_id {
                    broken.push(format!("{}: missing anchor #{frag} in {}", src_file.display(), target.display()));
                }
            }
        }
    }
}

for f in &files {
    let Ok(txt) = fs::read_to_string(f) else { continue };
    let ext = f.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext == "md" {
        let parser = pulldown_cmark::Parser::new(&txt);
        let empty_ids = HashSet::new();
        for ev in parser {
            if let pulldown_cmark::Event::Start(pulldown_cmark::Tag::Link { dest_url, .. }) = ev {
                checked += 1;
                check_target(f, dest_url.as_ref(), &empty_ids, &id_sel, &mut broken);
            }
        }
    } else {
        let doc = scraper::Html::parse_document(&txt);
        let ids: HashSet<String> = doc.select(&id_sel).filter_map(|el| el.value().id().map(str::to_string)).collect();
        for el in doc.select(&a_sel) {
            if let Some(href) = el.value().attr("href") {
                checked += 1;
                check_target(f, href, &ids, &id_sel, &mut broken);
            }
        }
    }
}
println!("files={} links_checked={} broken={}", files.len(), checked, broken.len());
for b in &broken { println!("  {b}"); }
if !broken.is_empty() {
    bail!("{} broken link(s) found", broken.len());
}
"##,
    },
    StarterToolSpec {
        name: "http-probe",
        description: "Probe one or more URLs (args or stdin) for DNS, status code, and latency",
        tags: &["ops", "web", "net"],
        usage: "boiler plate http-probe <url...> [--timeout 10]",
        code: r##"let argv = args();
let mut urls: Vec<String> = Vec::new();
let mut timeout_secs: u64 = 10;
let mut i = 0;
while i < argv.len() {
    match argv[i].as_str() {
        "--timeout" => {
            i += 1;
            timeout_secs = argv.get(i).and_then(|s| s.parse().ok()).ok_or_else(|| anyhow!("invalid --timeout"))?;
        }
        other if !other.starts_with("--") => urls.push(other.to_string()),
        other => bail!("unknown flag `{other}`"),
    }
    i += 1;
}
if urls.is_empty() {
    let stdin = read_stdin()?;
    urls = stdin.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
}
if urls.is_empty() {
    bail!("Usage: boiler plate http-probe <url...> [--timeout 10]");
}
let client = reqwest::blocking::Client::builder()
    .timeout(Duration::from_secs(timeout_secs))
    .build()?;
let mut rows: Vec<Vec<String>> = Vec::new();
let mut failures = 0usize;
for u in &urls {
    let parsed = Url::parse(u).with_context(|| format!("invalid URL `{u}`"))?;
    let host = parsed.host_str().unwrap_or("");
    let dns = dns_lookup(host).map(|ips| ips.into_iter().take(2).collect::<Vec<_>>().join(",")).unwrap_or_else(|_| "dns_err".to_string());
    let t0 = Instant::now();
    match client.get(u).send() {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            if status >= 400 { failures += 1; }
            rows.push(vec![u.clone(), status.to_string(), format!("{ms:.1}ms"), dns]);
        }
        Err(e) => {
            failures += 1;
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            rows.push(vec![u.clone(), format!("ERR: {e}"), format!("{ms:.1}ms"), dns]);
        }
    }
}
table(&["url", "status", "latency", "dns"], &rows);
if failures > 0 {
    bail!("{failures} URL probe(s) failed");
}
"##,
    },
    StarterToolSpec {
        name: "cron-preview",
        description: "Validate a cron expression and print the next N runs in UTC and an optional IANA timezone",
        tags: &["ops", "cron"],
        usage: "boiler plate cron-preview \"<cron_expr>\" [count] [timezone]",
        code: r##"let argv = args();
let expr = argv.first().ok_or_else(|| anyhow!("Usage: boiler plate cron-preview \"<cron_expr>\" [count] [timezone]"))?;
let count: usize = argv.get(1).and_then(|s| s.parse().ok()).unwrap_or(5);
let tz_name = argv.get(2).map(String::as_str).unwrap_or("UTC");
let tz = parse_tz(tz_name)?;
let runs = cron_next(expr, count)?;
let rows: Vec<Vec<String>> = runs
    .into_iter()
    .enumerate()
    .map(|(i, dt)| {
        let local = dt.with_timezone(&tz);
        vec![(i + 1).to_string(), dt.to_rfc3339(), local.to_rfc3339()]
    })
    .collect();
table(&["#", "utc", tz_name], &rows);
"##,
    },
    StarterToolSpec {
        name: "env-drift",
        description: "Find env vars referenced in code vs .env and .env.example without printing secret values",
        tags: &["ops", "repo", "env", "audit"],
        usage: "boiler plate env-drift [dir]",
        code: r###"let root = args().into_iter().next().unwrap_or_else(|| ".".to_string());
let exts = ["ts", "tsx", "js", "jsx", "mjs", "cjs", "vue", "svelte", "py", "php", "go", "rs", "rb", "java"];
let files = walk_repo(&root, &exts);
let patterns = [
    r"process\.env\.([A-Z][A-Z0-9_]+)",
    r"import\.meta\.env\.([A-Z][A-Z0-9_]+)",
    r#"env\(\s*['"]([A-Z][A-Z0-9_]+)['"]"#,
    r#"getenv\(\s*['"]([A-Z][A-Z0-9_]+)['"]"#,
    r#"os\.environ(?:\.get)?\s*[\[\(]\s*['"]([A-Z][A-Z0-9_]+)['"]"#,
    r#"os\.getenv\(\s*['"]([A-Z][A-Z0-9_]+)['"]"#,
    r#"os\.Getenv\(\s*"([A-Z][A-Z0-9_]+)""#,
    r#"env_var\(\s*"([A-Z][A-Z0-9_]+)""#,
    r#"env::var\(\s*"([A-Z][A-Z0-9_]+)""#,
];
let regexes: Vec<Regex> = patterns.iter().filter_map(|p| regex_cached(p).ok()).collect();
let mut code_refs: BTreeSet<String> = BTreeSet::new();
for p in &files {
    let Ok(txt) = read_text_auto(p) else { continue };
    for re in &regexes {
        for c in re.captures_iter(&txt) {
            code_refs.insert(c[1].to_string());
        }
    }
}
let env_path = Path::new(&root).join(".env");
let ex_path = Path::new(&root).join(".env.example");
let env_keys: BTreeSet<String> = if env_path.is_file() {
    dotenv_file(&env_path)?.into_keys().collect()
} else {
    BTreeSet::new()
};
let ex_keys: BTreeSet<String> = if ex_path.is_file() {
    dotenv_file(&ex_path)?.into_keys().collect()
} else {
    BTreeSet::new()
};
let missing_in_env: Vec<&String> = code_refs.iter().filter(|k| !env_keys.contains(*k)).collect();
let missing_in_example: Vec<&String> = code_refs.iter().filter(|k| !ex_keys.contains(*k)).collect();
let unused_in_env: Vec<&String> = env_keys.iter().filter(|k| !code_refs.contains(*k)).collect();
println!(
    "{}",
    serde_json::to_string_pretty(&json!({
        "code_refs": code_refs.iter().collect::<Vec<_>>(),
        "missing_in_env": missing_in_env,
        "missing_in_example": missing_in_example,
        "unused_in_env": unused_in_env,
    }))?
);
"###,
    },
    StarterToolSpec {
        name: "route-audit",
        description: "Cross-check backend routes (Next.js, Express, FastAPI, Laravel, OpenAPI) against frontend fetch/axios/route calls",
        tags: &["web", "api", "audit"],
        usage: "boiler plate route-audit [dir]",
        code: r###"let root = args().into_iter().next().unwrap_or_else(|| ".".to_string());
let root_p = Path::new(&root);
let mut backend: BTreeSet<String> = BTreeSet::new();
let mut frontend: BTreeSet<String> = BTreeSet::new();

let norm_path = |raw: &str| -> String {
    let p = raw.split('?').next().unwrap_or(raw).trim();
    if p.is_empty() { return String::new(); }
    let mut s = if p.starts_with('/') { p.to_string() } else { format!("/{p}") };
    if s.len() > 1 && s.ends_with('/') { s.pop(); }
    s
};

let re_express = regex_cached(r#"\.(?:get|post|put|patch|delete)\(\s*['"](/[^'"\s]+)['"]"#)?;
let re_fastapi = regex_cached(r#"@(?:app|router)\.(?:get|post|put|patch|delete)\(\s*['"](/[^'"\s]+)['"]"#)?;
let re_laravel = regex_cached(r#"Route::(?:get|post|put|patch|delete)\(\s*['"]([^'"\s]+)['"]"#)?;
let re_fetch = regex_cached(r#"fetch\(\s*['"`](/[^'"`\s$]+)['"`]"#)?;
let re_axios = regex_cached(r#"axios\.(?:get|post|put|patch|delete)\(\s*['"`](/[^'"`\s$]+)['"`]"#)?;
let re_route_fn = regex_cached(r#"\broute\(\s*['"]([^'"\s]+)['"]"#)?;

for p in walk_repo(&root, &["ts", "tsx", "js", "jsx", "mjs", "py", "php", "vue", "svelte"]) {
    let ps = p.to_string_lossy().replace('\\', "/");
    if ps.contains("/app/api/") && (ps.ends_with("/route.ts") || ps.ends_with("/route.js")) {
        if let Some((_, tail)) = ps.split_once("/app/api/") {
            let trimmed = tail
                .trim_end_matches("/route.ts")
                .trim_end_matches("/route.js");
            backend.insert(norm_path(&format!("/api/{trimmed}")));
        }
    }
    let Ok(txt) = read_text_auto(&p) else { continue };
    for re in [&re_express, &re_fastapi, &re_laravel] {
        for c in re.captures_iter(&txt) {
            let np = norm_path(&c[1]);
            if !np.is_empty() { backend.insert(np); }
        }
    }
    for re in [&re_fetch, &re_axios] {
        for c in re.captures_iter(&txt) {
            let np = norm_path(&c[1]);
            if !np.is_empty() { frontend.insert(np); }
        }
    }
    for c in re_route_fn.captures_iter(&txt) {
        let np = norm_path(&c[1]);
        if !np.is_empty() { frontend.insert(np); }
    }
}

for name in ["openapi.json", "openapi.yaml", "openapi.yml"] {
    let op = root_p.join(name);
    if !op.is_file() { continue; }
    let val_opt = if name.ends_with(".json") {
        json_file(&op).ok()
    } else {
        read_text_auto(&op).ok().and_then(|s| yaml_to_json(&s).ok())
    };
    if let Some(paths) = val_opt.and_then(|v| v.get("paths").and_then(|x| x.as_object()).cloned()) {
        for k in paths.keys() {
            backend.insert(norm_path(k));
        }
    }
}

let unmatched_frontend: Vec<&String> = frontend.iter().filter(|f| !backend.contains(*f)).collect();
let unreferenced_backend: Vec<&String> = backend.iter().filter(|b| !frontend.contains(*b)).collect();
println!(
    "{}",
    serde_json::to_string_pretty(&json!({
        "backend_count": backend.len(),
        "frontend_count": frontend.len(),
        "unmatched_frontend": unmatched_frontend,
        "unreferenced_backend": unreferenced_backend,
    }))?
);
"###,
    },
    StarterToolSpec {
        name: "i18n-audit",
        description: "Compare locale JSON keys against t()/$t()/__()/i18n.t() usages to find missing and orphaned keys",
        tags: &["web", "i18n", "audit"],
        usage: "boiler plate i18n-audit [dir]",
        code: r###"fn flatten_keys(prefix: &str, v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(map) => {
            for (k, child) in map {
                let next = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                flatten_keys(&next, child, out);
            }
        }
        _ => {
            if !prefix.is_empty() {
                out.insert(prefix.to_string());
            }
        }
    }
}

let root = args().into_iter().next().unwrap_or_else(|| ".".to_string());
let mut locales: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
for p in walk_repo(&root, &["json"]) {
    let ps = p.to_string_lossy().replace('\\', "/");
    if !(ps.contains("/locales/") || ps.contains("/lang/") || ps.contains("/i18n/")
        || ps.starts_with("locales/") || ps.starts_with("lang/") || ps.starts_with("i18n/"))
    {
        continue;
    }
    if let Ok(v) = json_file(&p) {
        let mut keys = BTreeSet::new();
        flatten_keys("", &v, &mut keys);
        if !keys.is_empty() {
            locales.insert(ps, keys);
        }
    }
}

let re_t = regex_cached(r#"(?:\bi18n\.t|\$t|\bt|__)\(\s*['"]([A-Za-z0-9_.\-]+)['"]"#)?;
let mut used: BTreeSet<String> = BTreeSet::new();
for p in walk_repo(&root, &["ts", "tsx", "js", "jsx", "vue", "svelte", "php", "blade.php", "py"]) {
    let Ok(txt) = read_text_auto(&p) else { continue };
    for c in re_t.captures_iter(&txt) {
        used.insert(c[1].to_string());
    }
}

let base_keys: BTreeSet<String> = locales.values().flat_map(|s| s.iter().cloned()).collect();
let missing_in_locales: BTreeMap<String, Vec<String>> = locales
    .iter()
    .filter_map(|(loc, keys)| {
        let miss: Vec<String> = base_keys.difference(keys).cloned().collect();
        if miss.is_empty() { None } else { Some((loc.clone(), miss)) }
    })
    .collect();
let missing_from_base: Vec<&String> = used.iter().filter(|k| !base_keys.contains(*k)).collect();
let orphaned: Vec<&String> = base_keys.iter().filter(|k| !used.contains(*k)).collect();
println!(
    "{}",
    serde_json::to_string_pretty(&json!({
        "locale_files": locales.len(),
        "total_keys": base_keys.len(),
        "used_keys": used.len(),
        "missing_in_locales": missing_in_locales,
        "missing_from_base": missing_from_base,
        "orphaned": orphaned,
    }))?
);
"###,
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

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_file_stays_a_link() {
        let dir = env::temp_dir().join(format!("boiler_link_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (file, link) = (dir.join("real.json"), dir.join("p.json"));
        fs::write(&file, "old").unwrap();
        std::os::unix::fs::symlink("real.json", &link).unwrap();
        write_whole(&link, "new").unwrap();
        let got = fs::read_to_string(&file).unwrap();
        let is_link = link.is_symlink();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!((got.as_str(), is_link), ("new", true));
    }

    #[test]
    fn a_file_is_never_seen_half_written() {
        let dir = env::temp_dir().join(format!("boiler_whole_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("p.json");
        let body = "x".repeat(20_000);
        write_whole(&file, &body).unwrap();
        std::thread::scope(|s| {
            for _ in 0..3 {
                s.spawn(|| (0..200).for_each(|_| drop(write_whole(&file, &body))));
            }
            for _ in 0..600 {
                assert_eq!(fs::read_to_string(&file).unwrap().len(), body.len());
            }
        });
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "files are left");
        fs::remove_dir_all(&dir).unwrap();
    }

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
        assert_eq!(cat["tools"].as_array().unwrap().len(), 19);
        assert_eq!(cat["bundles"].as_array().unwrap().len(), 6);

        let installed =
            install_tool_from_source_in(&proj, ToolScope::Project, "starter", None).unwrap();
        assert_eq!(installed.len(), 5);
        for name in [
            "repo-health",
            "log-triage",
            "dep-audit",
            "json-diff",
            "env-check",
        ] {
            assert!(proj.join(format!("{name}.rs")).is_file());
            assert!(proj.join(format!("{name}.json")).is_file());
        }
        for bundle in ["repo", "ops", "data", "security", "web"] {
            let b = install_tool_from_source_in(&proj, ToolScope::Project, bundle, None).unwrap();
            assert!(!b.is_empty(), "bundle `{bundle}` should install >= 1 tool");
        }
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

    #[test]
    fn test_trust_store_add_revoke_dedup_canonical() {
        let dir = std::env::temp_dir().join(format!("boiler_trust_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let ws = dir.join("ws");
        fs::create_dir_all(ws.join(".boiler/plates")).unwrap();
        fs::create_dir_all(ws.join("sub")).unwrap();
        let file = dir.join("state/trusted_workspaces");
        let root = crate::worker::resolve_workspace_root(&ws.join("sub/.."));
        assert_eq!(root, fs::canonicalize(&ws).unwrap());

        // Missing file: nothing trusted.
        assert!(!trusted_in(&file, &root));
        set_trust_in(&file, &root, true).unwrap();
        assert!(trusted_in(&file, &root));
        // The same workspace reached from a subdirectory is the same entry.
        assert!(trusted_in(
            &file,
            &crate::worker::resolve_workspace_root(&ws.join("sub"))
        ));
        assert!(!trusted_in(&file, &dir));

        // Duplicate lines collapse to one on add, and all go on revoke.
        let key = root.to_string_lossy().into_owned();
        fs::write(&file, format!("{key}\n/other\n{key}\n")).unwrap();
        set_trust_in(&file, &root, true).unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            format!("/other\n{key}\n")
        );
        set_trust_in(&file, &root, false).unwrap();
        assert!(!trusted_in(&file, &root));
        assert_eq!(fs::read_to_string(&file).unwrap(), "/other\n");

        assert!(set_trust_in(&file, Path::new("/a\n/b"), true).is_err());
        assert_eq!(workspace_counts(&root), (0, 0, 0));
        fs::write(ws.join(".boiler/plates/p.rs"), "").unwrap();
        fs::create_dir_all(ws.join(".boiler_cache/tools")).unwrap();
        fs::write(ws.join(".boiler_cache/tools/bin-only"), "").unwrap();
        assert_eq!(workspace_counts(&root), (2, 0, 0));
        // The rename leaves no temp file behind.
        assert_eq!(fs::read_dir(dir.join("state")).unwrap().count(), 1);
        assert_eq!(
            workspace_dir_of(Path::new(".boiler/plates")),
            Path::new(".")
        );
        assert_eq!(
            workspace_dir_of(&ws.join(".boiler_cache/tools")),
            ws.as_path()
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
