use crate::runner::{fnv1a_64, prelude_fingerprint, rustc_version_string, validate_tool_name};
use crate::setup::resolve_toolchain;
use crate::tools::parse_tags_csv;
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PackScope {
    Project,
    Global,
}

impl PackScope {
    pub fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "project" => Ok(Self::Project),
            "global" => Ok(Self::Global),
            other => bail!("unknown pack scope `{other}`; expected `project` or `global`"),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Global => "global",
        }
    }

    pub fn dir(self) -> Result<PathBuf> {
        match self {
            Self::Project => Ok(PathBuf::from(".boiler/packs")),
            Self::Global => global_packs_dir(),
        }
    }

    pub fn cache_root(self) -> Result<PathBuf> {
        match self {
            Self::Project => Ok(PathBuf::from(".boiler_cache/packs/project")),
            Self::Global => Ok(global_packs_dir()?.join(".cache")),
        }
    }
}

pub fn global_packs_dir() -> Result<PathBuf> {
    if let Ok(p) = env::var("BOILER_GLOBAL_PACKS_DIR") {
        if !p.trim().is_empty() {
            return Ok(PathBuf::from(p));
        }
    }
    let home = env::var("HOME").context("HOME environment variable not set")?;
    Ok(PathBuf::from(home).join(".local/share/boiler/packs"))
}

pub fn pack_crate_ident(name: &str) -> String {
    format!("boiler_pack_{}", name.replace('-', "_"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CrateDepSpec {
    Registry {
        version: String,
        features: Vec<String>,
        default_features: Option<bool>,
    },
    Path {
        path: String,
        features: Vec<String>,
        default_features: Option<bool>,
    },
}

impl CrateDepSpec {
    pub fn is_external(&self) -> bool {
        matches!(self, Self::Registry { .. })
    }

    pub fn to_json_value(&self) -> Value {
        match self {
            Self::Registry {
                version,
                features,
                default_features,
            } => {
                if features.is_empty() && default_features.is_none() {
                    json!(version)
                } else {
                    let mut m = serde_json::Map::new();
                    m.insert("version".into(), json!(version));
                    if !features.is_empty() {
                        m.insert("features".into(), json!(features));
                    }
                    if let Some(df) = default_features {
                        m.insert("default_features".into(), json!(df));
                    }
                    Value::Object(m)
                }
            }
            Self::Path {
                path,
                features,
                default_features,
            } => {
                let mut m = serde_json::Map::new();
                m.insert("path".into(), json!(path));
                if !features.is_empty() {
                    m.insert("features".into(), json!(features));
                }
                if let Some(df) = default_features {
                    m.insert("default_features".into(), json!(df));
                }
                Value::Object(m)
            }
        }
    }

    pub fn from_json_value(v: &Value) -> Result<Self> {
        if let Some(ver) = v.as_str() {
            let trimmed = ver.trim();
            if trimmed.is_empty() {
                bail!("crate version string must not be empty");
            }
            if let Some(p) = trimmed.strip_prefix("path:") {
                let p = p.trim();
                if p.is_empty() {
                    bail!("crate path must not be empty");
                }
                return Ok(Self::Path {
                    path: p.to_string(),
                    features: Vec::new(),
                    default_features: None,
                });
            }
            return Ok(Self::Registry {
                version: trimmed.to_string(),
                features: Vec::new(),
                default_features: None,
            });
        }

        let obj = v
            .as_object()
            .ok_or_else(|| anyhow!("crate dependency spec must be a version string or object"))?;
        let features = obj
            .get("features")
            .and_then(|x| x.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|s| s.as_str().map(str::trim))
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let default_features = obj.get("default_features").and_then(|x| x.as_bool());

        if let Some(path) = obj.get("path").and_then(|x| x.as_str()) {
            let trimmed = path.trim();
            if trimmed.is_empty() {
                bail!("crate `path` must not be empty");
            }
            return Ok(Self::Path {
                path: trimmed.to_string(),
                features,
                default_features,
            });
        }
        if let Some(ver) = obj.get("version").and_then(|x| x.as_str()) {
            let trimmed = ver.trim();
            if trimmed.is_empty() {
                bail!("crate `version` must not be empty");
            }
            return Ok(Self::Registry {
                version: trimmed.to_string(),
                features,
                default_features,
            });
        }
        bail!("crate dependency object must specify `version` or `path`");
    }

    fn render_cargo_toml_line(&self, name: &str, manifest_parent: &Path) -> Result<String> {
        let mut parts = Vec::new();
        let (features, default_features) = match self {
            Self::Registry {
                version,
                features,
                default_features,
            } => {
                parts.push(format!("version = {}", serde_json::to_string(version)?));
                (features, default_features)
            }
            Self::Path {
                path,
                features,
                default_features,
            } => {
                let abs = resolve_local_crate_path(path, manifest_parent)?;
                let abs_str = abs.to_string_lossy().into_owned();
                parts.push(format!("path = {}", serde_json::to_string(&abs_str)?));
                (features, default_features)
            }
        };
        if let Some(df) = default_features {
            parts.push(format!("default-features = {df}"));
        }
        if !features.is_empty() {
            let quoted: Vec<String> = features
                .iter()
                .map(|f| serde_json::to_string(f).unwrap_or_else(|_| format!("\"{f}\"")))
                .collect();
            parts.push(format!("features = [{}]", quoted.join(", ")));
        }
        Ok(format!("{name} = {{ {} }}", parts.join(", ")))
    }
}

fn resolve_local_crate_path(raw: &str, manifest_parent: &Path) -> Result<PathBuf> {
    let p = Path::new(raw);
    if p.is_absolute() {
        return Ok(fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()));
    }
    let from_cwd = PathBuf::from(raw);
    if from_cwd.exists() {
        return Ok(fs::canonicalize(&from_cwd).unwrap_or(from_cwd));
    }
    let from_manifest = manifest_parent.join(p);
    if from_manifest.exists() {
        return Ok(fs::canonicalize(&from_manifest).unwrap_or(from_manifest));
    }
    Ok(from_cwd)
}

/// Parse `"sqlparser=0.53"`, `"serde_qs=0.13[axum,actix]"`, or `"my_mod=path:../my_mod[feat]"`.
pub fn parse_crate_spec(raw: &str) -> Result<(String, CrateDepSpec)> {
    let trimmed = raw.trim();
    let Some((name_raw, rest_raw)) = trimmed.split_once('=') else {
        bail!("invalid crate spec `{raw}`; expected `name=version` or `name=path:dir`");
    };
    let name = name_raw.trim();
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        bail!("invalid crate name `{name}` in `{raw}`");
    }

    let rest = rest_raw.trim();
    let (target, features) = if let Some(open) = rest.find('[') {
        if !rest.ends_with(']') {
            bail!("malformed feature brackets in `{raw}`");
        }
        let target_part = rest[..open].trim();
        let feat_part = &rest[open + 1..rest.len() - 1];
        let feats: Vec<String> = feat_part
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        (target_part, feats)
    } else {
        (rest, Vec::new())
    };

    if target.is_empty() {
        bail!("missing version or path in crate spec `{raw}`");
    }

    if let Some(path_part) = target.strip_prefix("path:") {
        let p = path_part.trim();
        if p.is_empty() {
            bail!("missing path after `path:` in `{raw}`");
        }
        return Ok((
            name.to_string(),
            CrateDepSpec::Path {
                path: p.to_string(),
                features,
                default_features: None,
            },
        ));
    }

    Ok((
        name.to_string(),
        CrateDepSpec::Registry {
            version: target.to_string(),
            features,
            default_features: None,
        },
    ))
}

pub fn parse_crates_map_json(val: &Value) -> Result<BTreeMap<String, CrateDepSpec>> {
    let mut map = BTreeMap::new();
    let Some(obj) = val.as_object() else {
        bail!("`crates` must be a JSON object mapping crate names to versions or objects");
    };
    for (k, v) in obj {
        let name = k.trim();
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            bail!("invalid crate name `{name}`");
        }
        map.insert(name.to_string(), CrateDepSpec::from_json_value(v)?);
    }
    Ok(map)
}

#[derive(Clone, Debug)]
pub struct PackMeta {
    pub name: String,
    pub scope: PackScope,
    pub description: String,
    pub tags: Vec<String>,
    pub crates: BTreeMap<String, CrateDepSpec>,
    pub created_at_unix: u64,
    pub manifest_path: PathBuf,
    pub helpers_path: Option<PathBuf>,
}

impl PackMeta {
    pub fn crate_ident(&self) -> String {
        pack_crate_ident(&self.name)
    }

    pub fn has_external_crates(&self) -> bool {
        self.crates.values().any(CrateDepSpec::is_external)
    }

    pub fn to_json_value(&self, built: bool) -> Value {
        let mut crates_obj = serde_json::Map::new();
        for (k, v) in &self.crates {
            crates_obj.insert(k.clone(), v.to_json_value());
        }
        json!({
            "name": self.name,
            "crate_ident": self.crate_ident(),
            "scope": self.scope.as_str(),
            "description": self.description,
            "tags": self.tags,
            "crates": Value::Object(crates_obj),
            "has_helpers": self.helpers_path.as_ref().map(|p| p.is_file()).unwrap_or(false),
            "has_external_crates": self.has_external_crates(),
            "built": built,
            "created_at_unix": self.created_at_unix,
        })
    }

    fn write_manifest(&self) -> Result<()> {
        let mut crates_obj = serde_json::Map::new();
        for (k, v) in &self.crates {
            crates_obj.insert(k.clone(), v.to_json_value());
        }
        let body = json!({
            "name": self.name,
            "description": self.description,
            "tags": self.tags,
            "crates": Value::Object(crates_obj),
            "created_at_unix": self.created_at_unix,
        });
        if let Some(parent) = self.manifest_path.parent() {
            fs::create_dir_all(parent)?;
        }
        // `.boiler/packs/<name>.json`: the workspace is two levels above the packs dir.
        let ws =
            crate::tools::workspace_dir_of(self.manifest_path.parent().unwrap_or(Path::new(".")));
        let first_write =
            self.scope == PackScope::Project && crate::tools::workspace_counts(ws) == (0, 0, 0);
        // A run reads it at any time, also without the lock of the pack.
        crate::tools::write_whole(&self.manifest_path, serde_json::to_string_pretty(&body)?)?;
        if first_write {
            crate::tools::grant_first_write(ws);
        }
        Ok(())
    }

    fn load(manifest_path: &Path, scope: PackScope) -> Result<Self> {
        let raw = fs::read_to_string(manifest_path)
            .with_context(|| format!("failed to read pack manifest {}", manifest_path.display()))?;
        let v: Value = serde_json::from_str(&raw).with_context(|| {
            format!("invalid JSON in pack manifest {}", manifest_path.display())
        })?;
        let fallback = manifest_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        let name = v
            .get("name")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback)
            .to_string();
        let description = v
            .get("description")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let tags = v
            .get("tags")
            .and_then(|x| x.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|s| s.as_str().map(str::trim))
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let crates = match v.get("crates") {
            Some(cval) => parse_crates_map_json(cval)?,
            None => BTreeMap::new(),
        };
        let created_at_unix = v
            .get("created_at_unix")
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        let helpers_candidate = manifest_path.with_extension("rs");
        let helpers_path = if helpers_candidate.is_file() {
            Some(helpers_candidate)
        } else {
            None
        };
        Ok(Self {
            name,
            scope,
            description,
            tags,
            crates,
            created_at_unix,
            manifest_path: manifest_path.to_path_buf(),
            helpers_path,
        })
    }
}

#[derive(Clone, Debug)]
pub struct ResolvedPack {
    pub name: String,
    pub crate_ident: String,
    pub dylib_path: PathBuf,
    pub deps_dir: PathBuf,
    pub rpath_dir: PathBuf,
    pub fingerprint: String,
    /// Names a script gets from the pack, see `pack_imports`.
    pub exports: Vec<String>,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Extract pack names from leading `// boiler:pack name1, name2` directives.
pub fn extract_pack_directives(raw_code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for line in raw_code.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("#!") {
            continue;
        }
        if let Some(comment) = trimmed.strip_prefix("//") {
            let c = comment.trim_start();
            let matched = ["boiler:pack", "boil:pack", "bl:pack"]
                .iter()
                .find(|p| c.len() >= p.len() && c[..p.len()].eq_ignore_ascii_case(p));
            if let Some(p) = matched {
                let after = &c[p.len()..];
                if after.is_empty()
                    || after.starts_with(char::is_whitespace)
                    || after.starts_with(':')
                {
                    let rest = after.trim_start_matches(':').trim();
                    for tok in rest.split(|ch: char| ch == ',' || ch.is_whitespace()) {
                        let t = tok.trim();
                        if !t.is_empty()
                            && validate_tool_name(t).is_ok()
                            && seen.insert(t.to_string())
                        {
                            out.push(t.to_string());
                        }
                    }
                }
            }
            continue;
        }
        break;
    }
    out
}

pub fn merge_pack_names(cli_packs: &[String], raw_code: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for entry in cli_packs {
        for tok in entry.split(',') {
            let t = tok.trim();
            if t.is_empty() {
                continue;
            }
            validate_tool_name(t)?;
            if seen.insert(t.to_string()) {
                out.push(t.to_string());
            }
        }
    }
    for dir_pack in extract_pack_directives(raw_code) {
        if seen.insert(dir_pack.clone()) {
            out.push(dir_pack);
        }
    }
    Ok(out)
}

/// The fingerprint is in the name, so that a changed pack is another library for the loader: the
/// warm worker keeps every library it loaded, and would run the old code under an equal name.
/// On Windows the name is fixed at link time, and there is no warm worker.
fn dylib_filename(crate_ident: &str, fingerprint: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("lib{crate_ident}-{fingerprint}.dylib")
    } else if cfg!(windows) {
        format!("{crate_ident}.dll")
    } else {
        format!("lib{crate_ident}-{fingerprint}.so")
    }
}

/// One top-level item of Rust source: its byte range with the comments above it, a key that is
/// equal for two items that cannot stand side by side, and its name when it is `pub`.
struct Item {
    range: std::ops::Range<usize>,
    key: String,
    public_name: Option<String>,
}

/// Split helper code into its top-level items.
/// ponytail: a brace matcher, not a parser. It does not expand macros, and `#[cfg]` twins count as
/// one item; the compiler then reports what is missing, and the caller restores the old file.
fn top_items(src: &str) -> Vec<Item> {
    // Same length as `src`, with strings and comments blanked, so that only code is matched.
    let mut code = String::with_capacity(src.len());
    for (is_code, text) in crate::runner::code_segments(src) {
        if is_code {
            code.push_str(text);
        } else {
            code.extend(text.bytes().map(|b| if b == b'\n' { '\n' } else { ' ' }));
        }
    }
    let bytes = code.as_bytes();
    let mut items = Vec::new();
    let mut pos = 0;
    while let Some(skip) = code[pos..].find(|c: char| !c.is_whitespace()) {
        let start = pos + skip;
        let mut head = start;
        while code[head..].starts_with("#[") {
            let mut depth = 0;
            let close = code[head..].bytes().position(|b| {
                depth += i32::from(b == b'[') - i32::from(b == b']');
                b == b']' && depth == 0
            });
            let Some(close) = close else { return items };
            head += close + 1;
            head += code[head..].len() - code[head..].trim_start().len();
        }
        let header = &code[head..];
        let stop = header.find(['{', ';', '=']).unwrap_or(header.len());
        let words: Vec<&str> = header[..stop]
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .filter(|w| !w.is_empty())
            .collect();
        const KINDS: [&str; 10] = [
            "fn", "struct", "enum", "union", "trait", "mod", "type", "const", "static", "use",
        ];
        let is_fn = words.iter().take(5).any(|w| *w == "fn") && !header.starts_with("impl");
        let kind = words.iter().take(4).position(|w| {
            if is_fn {
                *w == "fn"
            } else {
                *w == "impl" || KINDS.contains(w)
            }
        });
        let kind_word = kind.map(|k| words[k]).unwrap_or("");
        let to_semicolon = matches!(kind_word, "type" | "const" | "static" | "use");
        let mut depth = 0;
        let end = (head..bytes.len()).find(|&i| match bytes[i] {
            b'{' | b'(' | b'[' => {
                depth += 1;
                false
            }
            b')' | b']' => {
                depth -= 1;
                false
            }
            b'}' => {
                depth -= 1;
                depth == 0 && !to_semicolon
            }
            b';' => depth == 0,
            _ => false,
        });
        let end = end.map_or(src.len(), |e| e + 1);
        let name = match kind_word {
            "" | "impl" | "use" => None,
            _ => kind.and_then(|k| words[k + 1..].iter().find(|w| **w != "mut")),
        };
        let key = match (kind_word, name) {
            ("fn" | "const" | "static", Some(n)) => format!("value {n}"),
            (_, Some(n)) => format!("type {n}"),
            ("impl", None) => header[..stop].split_whitespace().collect(),
            _ => code[head..end].split_whitespace().collect(),
        };
        let mut from = start;
        while let Some(line) = src[pos..from]
            .trim_end_matches([' ', '\t'])
            .strip_suffix('\n')
        {
            let line_start = pos + line.rfind('\n').map_or(0, |n| n + 1);
            if !src[line_start..from].trim_start().starts_with("//") {
                break;
            }
            from = line_start;
        }
        let public = header.starts_with("pub ");
        items.push(Item {
            range: from..end,
            key,
            public_name: name.filter(|_| public).map(|n| n.to_string()),
        });
        pos = end;
    }
    items
}

/// `old` with the items of `new`: an item that both have is replaced, the others are added.
fn merge_helpers(old: &str, new: &str) -> String {
    let keys: HashSet<String> = top_items(new).into_iter().map(|i| i.key).collect();
    let mut kept = String::new();
    let mut pos = 0;
    for item in top_items(old) {
        if keys.contains(&item.key) {
            kept.push_str(&old[pos..item.range.start]);
            pos = item.range.end;
        }
    }
    kept.push_str(&old[pos..]);
    format!("{}\n\n{}\n", kept.trim(), new.trim())
        .trim_start()
        .to_string()
}

/// Add helpers to a pack, or replace those it has with the same name; the rest of the pack stays.
/// A pack that does not exist is created. If the pack does not build, its old helpers are restored.
pub fn extend_pack(
    name: &str,
    scope: Option<PackScope>,
    helpers_code: &str,
    offline: bool,
) -> Result<(PackMeta, Option<ResolvedPack>)> {
    if helpers_code.trim().is_empty() {
        bail!("pack extend needs the code of at least one helper");
    }
    let exists = |s: PackScope| {
        s.dir()
            .is_ok_and(|d| d.join(format!("{name}.json")).is_file())
    };
    let found = [PackScope::Project, PackScope::Global]
        .into_iter()
        .filter(|s| scope.is_none() || scope == Some(*s))
        .find(|s| exists(*s));
    let Some(found) = found else {
        let scope = scope.unwrap_or(PackScope::Project);
        let none = BTreeMap::new();
        return add_pack(
            name,
            scope,
            "",
            vec![],
            none,
            Some(helpers_code),
            true,
            offline,
        );
    };
    let _lock = lock_pack(name, found);
    let dir = found.dir()?;
    let mut meta = PackMeta::load(&dir.join(format!("{name}.json")), found)?;
    let rs_path = dir.join(format!("{name}.rs"));
    let old = fs::read_to_string(&rs_path).ok();
    fs::write(
        &rs_path,
        merge_helpers(old.as_deref().unwrap_or(""), helpers_code),
    )?;
    meta.helpers_path = Some(rs_path.clone());
    meta.write_manifest()?;
    if !pack_active(found) {
        return Ok((meta, None));
    }
    match build_locked(name, found, offline) {
        Ok(rp) => Ok((meta, Some(rp))),
        Err(e) => {
            match old {
                Some(text) => fs::write(&rs_path, text)?,
                None => {
                    fs::remove_file(&rs_path)?;
                    meta.helpers_path = None;
                    meta.write_manifest()?;
                }
            }
            Err(e.context(format!("pack `{name}` was not changed")))
        }
    }
}

/// Names that a script gets from a pack: its crates and its `pub` helpers.
fn pack_exports(meta: &PackMeta) -> Vec<String> {
    let mut names: Vec<String> = meta.crates.keys().map(|c| c.replace('-', "_")).collect();
    let src = meta.helpers_path.as_ref().map(fs::read_to_string);
    if let Some(Ok(src)) = src {
        names.extend(top_items(&src).into_iter().filter_map(|i| i.public_name));
    }
    names
}

/// The imports of the packs for a script body, one line per pack. A named import wins over the
/// glob import of the prelude, so a pack can have its own `semver` or its own `clip`. A name that
/// two packs have stays ambiguous, and the compiler says so when the script uses it.
pub fn pack_imports(packs: &[ResolvedPack]) -> String {
    let mut out = String::new();
    for p in packs {
        let elsewhere = |n: &String| {
            packs
                .iter()
                .any(|o| o.crate_ident != p.crate_ident && o.exports.contains(n))
        };
        let names: BTreeSet<&str> = p
            .exports
            .iter()
            .filter(|n| !elsewhere(n))
            .map(String::as_str)
            .collect();
        out.push_str(&format!("use {}::*;", p.crate_ident));
        for n in names {
            out.push_str(&format!(" use {}::{n};", p.crate_ident));
        }
        out.push('\n');
    }
    out
}

/// Whether a script uses the tables and values of `boiler_mem`, which are in the memory of one
/// worker. All helpers for them have `mem_` in their name.
pub fn uses_mem(packs: &[String], code: &str) -> bool {
    code.contains("mem_") || packs_may_use(packs, code, &["mem_"])
}

/// Whether the packs of a script can use something: their helper code has one of `words`, or they
/// contain a local crate. ponytail: a crate from crates.io that does it on its own is not seen.
pub fn packs_may_use(cli_packs: &[String], raw_code: &str, words: &[&str]) -> bool {
    let names = merge_pack_names(cli_packs, raw_code).unwrap_or_default();
    names.iter().any(|n| {
        let Ok(meta) = locate_pack(n, None) else {
            return false;
        };
        let src = meta.helpers_path.as_ref().map(fs::read_to_string);
        meta.crates.values().any(|c| !c.is_external())
            || matches!(src, Some(Ok(s)) if words.iter().any(|w| s.contains(w)))
    })
}

/// A note for a pack that lists crates which the prelude bundles.
pub fn bundled_crates_note(crates: &BTreeMap<String, CrateDepSpec>) -> Option<String> {
    let same = |a: &str, b: &str| a.replace('-', "_") == b.replace('-', "_");
    let dup: Vec<String> = crates
        .keys()
        .filter(|c| crate::docs::BUNDLED_CRATES.iter().any(|b| same(c, b)))
        .map(|c| format!("`{c}`"))
        .collect();
    (!dup.is_empty()).then(|| {
        format!(
            "note: boiler already bundles {}. Scripts with this pack use the pack's own copy, whose types do not match those of the prelude helpers. Leave it out unless you need another version.",
            dup.join(", ")
        )
    })
}

/// Remove the libraries of earlier versions of a pack from its own build directory. A run that
/// started before a new version still needs the one before, so it stays for an hour after that.
fn remove_old_dylibs(dir: &Path, crate_ident: &str) {
    let prefix = format!("lib{crate_ident}-");
    let files = fs::read_dir(dir).into_iter().flatten().flatten();
    let mut libs: Vec<(SystemTime, PathBuf)> = files
        .filter(|f| f.file_name().to_string_lossy().starts_with(&prefix))
        .map(|f| f.path())
        .filter(|p| is_shared_lib_file(p))
        .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p)))
        .collect();
    libs.sort();
    for versions in libs.windows(2) {
        let (replaced_at, _) = versions[1];
        if replaced_at.elapsed().is_ok_and(|t| t.as_secs() > 3600) {
            let _ = fs::remove_file(&versions[0].1);
        }
    }
}

#[cfg(target_os = "macos")]
fn parse_macho_64_offsets(buf: &[u8], path: &Path) -> Result<(usize, usize)> {
    const MH_MAGIC_64: u32 = 0xFEED_FACF;
    const LC_SYMTAB: u32 = 0x2;
    const LC_SEGMENT_64: u32 = 0x19;

    if buf.len() < 32 {
        bail!("Mach-O file too small: {}", path.display());
    }
    let magic = u32::from_le_bytes(buf[0..4].try_into()?);
    if magic != MH_MAGIC_64 {
        bail!(
            "unsupported Mach-O magic 0x{magic:08x} in {}",
            path.display()
        );
    }
    let ncmds = u32::from_le_bytes(buf[16..20].try_into()?) as usize;
    let mut symtab_off = None;
    let mut linkedit_off = None;
    let mut off = 32usize;
    for _ in 0..ncmds {
        if off + 8 > buf.len() {
            break;
        }
        let cmd = u32::from_le_bytes(buf[off..off + 4].try_into()?);
        let cmdsize = u32::from_le_bytes(buf[off + 4..off + 8].try_into()?) as usize;
        if cmd == LC_SYMTAB {
            symtab_off = Some(off);
        } else if cmd == LC_SEGMENT_64 && off + 24 <= buf.len() {
            let seg = &buf[off + 8..off + 24];
            let seg_name = seg.split(|&b| b == 0).next().unwrap_or(&[]);
            if seg_name == b"__LINKEDIT" {
                linkedit_off = Some(off);
            }
        }
        if cmdsize == 0 {
            break;
        }
        off += cmdsize;
    }
    match (symtab_off, linkedit_off) {
        (Some(s), Some(l)) => Ok((s, l)),
        _ => bail!("missing LC_SYMTAB or __LINKEDIT in {}", path.display()),
    }
}

#[cfg(target_os = "macos")]
fn fix_macos_dylib_align(path: &Path) -> Result<()> {
    const PAGE_SIZE: u64 = 0x4000;
    if !path.is_file() {
        return Ok(());
    }
    let data = fs::read(path)?;
    let (symtab_off, _) = parse_macho_64_offsets(&data, path)?;
    let stroff = u32::from_le_bytes(data[symtab_off + 16..symtab_off + 20].try_into()?) as usize;
    if stroff.is_multiple_of(8) {
        return Ok(());
    }

    let rm_status = Command::new("codesign")
        .arg("--remove-signature")
        .arg(path)
        .status()
        .context("failed to run codesign --remove-signature")?;
    if !rm_status.success() {
        bail!("codesign --remove-signature failed for {}", path.display());
    }

    let data = fs::read(path)?;
    let (symtab_off, linkedit_off) = parse_macho_64_offsets(&data, path)?;
    let symoff = u32::from_le_bytes(data[symtab_off + 8..symtab_off + 12].try_into()?) as usize;
    let stroff = u32::from_le_bytes(data[symtab_off + 16..symtab_off + 20].try_into()?) as usize;
    let strsize = u32::from_le_bytes(data[symtab_off + 20..symtab_off + 24].try_into()?) as usize;
    let vmsize = u64::from_le_bytes(data[linkedit_off + 32..linkedit_off + 40].try_into()?);
    let fileoff = u64::from_le_bytes(data[linkedit_off + 40..linkedit_off + 48].try_into()?);
    let filesize = u64::from_le_bytes(data[linkedit_off + 48..linkedit_off + 56].try_into()?);

    if symoff >= stroff {
        bail!("unexpected Mach-O layout in {}", path.display());
    }
    let pad = (8 - (stroff % 8)) % 8;
    if pad == 0 {
        let sign_status = Command::new("codesign")
            .args(["--force", "--sign", "-"])
            .arg(path)
            .status()?;
        if !sign_status.success() {
            bail!("codesign --force failed for {}", path.display());
        }
        return Ok(());
    }

    let mut patched = Vec::with_capacity(data.len() + pad);
    patched.extend_from_slice(&data[..stroff]);
    patched.extend(std::iter::repeat_n(0u8, pad));
    patched.extend_from_slice(&data[stroff..]);

    let new_stroff = (stroff + pad) as u32;
    let new_filesize =
        (filesize + pad as u64).max((new_stroff as u64 + strsize as u64).saturating_sub(fileoff));
    let new_vmsize = if new_filesize > vmsize {
        new_filesize.div_ceil(PAGE_SIZE) * PAGE_SIZE
    } else {
        vmsize
    };

    patched[symtab_off + 16..symtab_off + 20].copy_from_slice(&new_stroff.to_le_bytes());
    patched[linkedit_off + 32..linkedit_off + 40].copy_from_slice(&new_vmsize.to_le_bytes());
    patched[linkedit_off + 48..linkedit_off + 56].copy_from_slice(&new_filesize.to_le_bytes());

    fs::write(path, &patched)?;
    let sign_status = Command::new("codesign")
        .args(["--force", "--sign", "-"])
        .arg(path)
        .status()
        .context("failed to run codesign --force")?;
    if !sign_status.success() {
        bail!("codesign --force failed for {}", path.display());
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn fix_macos_dylib_align(_path: &Path) -> Result<()> {
    Ok(())
}

fn is_rust_artifact_file(p: &Path) -> bool {
    matches!(
        p.extension().and_then(|s| s.to_str()),
        Some("rlib" | "dylib" | "so" | "dll")
    )
}

fn is_shared_lib_file(p: &Path) -> bool {
    matches!(
        p.extension().and_then(|s| s.to_str()),
        Some("dylib" | "so" | "dll")
    )
}

fn stage_file_hardlink_or_copy(src: &Path, dst: &Path) -> Result<bool> {
    if !src.is_file() {
        return Ok(false);
    }
    if let (Ok(cs), Ok(cd)) = (fs::canonicalize(src), fs::canonicalize(dst)) {
        if cs == cd {
            return Ok(true);
        }
    }
    if dst.exists() {
        let _ = fs::remove_file(dst);
    }
    if fs::hard_link(src, dst).is_err() {
        fs::copy(src, dst)
            .with_context(|| format!("failed staging {} -> {}", src.display(), dst.display()))?;
    }
    Ok(true)
}

/// Stage `.rlib` and shared library artifacts from Cargo `--message-format=json-render-diagnostics` output.
/// Ensures compatibility with Cargo 1.100+ per-unit artifact layouts where deps are no longer flat in `deps/`.
fn stage_cargo_json_artifacts(
    stdout: &str,
    deps_dir: &Path,
    root_crate_ident: &str,
    root_dylib_dst: &Path,
) -> Result<usize> {
    fs::create_dir_all(deps_dir)?;
    if let Some(parent) = root_dylib_dst.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut staged = HashSet::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('{') {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if msg.get("reason").and_then(|v| v.as_str()) != Some("compiler-artifact") {
            continue;
        }
        let target = msg.get("target");
        let is_root_dylib = target.and_then(|t| t.get("name")).and_then(|v| v.as_str())
            == Some(root_crate_ident)
            && target
                .and_then(|t| t.get("kind"))
                .and_then(|k| k.as_array())
                .is_some_and(|kinds| kinds.iter().any(|v| v.as_str() == Some("dylib")));

        if let Some(files) = msg.get("filenames").and_then(|v| v.as_array()) {
            for fval in files {
                let Some(fstr) = fval.as_str() else {
                    continue;
                };
                let src = Path::new(fstr);
                if !is_rust_artifact_file(src) {
                    continue;
                }
                if let Some(fname) = src.file_name() {
                    let dst = deps_dir.join(fname);
                    if stage_file_hardlink_or_copy(src, &dst)? {
                        staged.insert(dst);
                    }
                }
                if is_root_dylib && is_shared_lib_file(src) {
                    stage_file_hardlink_or_copy(src, root_dylib_dst)?;
                }
            }
        }
    }
    Ok(staged.len())
}

/// Project packs come with the repository: they are used only in a trusted workspace.
pub fn pack_active(scope: PackScope) -> bool {
    scope == PackScope::Global || crate::tools::workspace_trusted(Path::new("."))
}

fn untrusted_pack(name: &str) -> anyhow::Error {
    anyhow!("pack `{name}` is defined in this workspace's .boiler/packs, which is not used because this workspace is not trusted; a person can enable it by running `boiler trust`")
}

/// Project packs defined in `dir/.boiler/packs`.
pub fn project_pack_count(dir: &Path) -> usize {
    scan_pack_dir(&dir.join(".boiler/packs"), PackScope::Project).len()
}

fn locate_pack(name: &str, scope_filter: Option<PackScope>) -> Result<PackMeta> {
    validate_tool_name(name)?;
    let scopes = match scope_filter {
        Some(s) => vec![s],
        None => vec![PackScope::Project, PackScope::Global],
    };
    let mut ignored = false;
    for s in scopes {
        let dir = s.dir()?;
        let mp = dir.join(format!("{name}.json"));
        if mp.is_file() {
            if pack_active(s) {
                return PackMeta::load(&mp, s);
            }
            ignored = true;
        }
    }
    if ignored {
        return Err(untrusted_pack(name));
    }
    let saved = list_packs(scope_filter)
        .map(|p| {
            p.into_iter()
                .filter(|(m, _)| pack_active(m.scope))
                .map(|(m, _)| m.name)
                .collect()
        })
        .unwrap_or_default();
    bail!(
        "pack `{name}` not found; saved: {}. Add one with `boiler pack add {name} ...`.",
        crate::tools::name_choices(saved)
    )
}

/// First line of a pack's helper code: the same names are in scope as in a script.
const USE_PRELUDE: &str = "use boiler_prelude::*;";

fn generate_pack_files(meta: &PackMeta) -> Result<(String, String, String)> {
    let manifest_parent = meta
        .manifest_path
        .parent()
        .unwrap_or_else(|| Path::new("."));
    let crate_ident = meta.crate_ident();

    let mut cargo_lines = vec![
        "[package]".to_string(),
        format!("name = \"{crate_ident}\""),
        "version = \"0.1.0\"".to_string(),
        "edition = \"2021\"".to_string(),
        String::new(),
        "[lib]".to_string(),
        "crate-type = [\"dylib\"]".to_string(),
        String::new(),
        // Its own root: the cache can lie inside a repository that is a Cargo workspace.
        "[workspace]".to_string(),
        String::new(),
        "[dependencies]".to_string(),
    ];
    for (dep_name, spec) in &meta.crates {
        cargo_lines.push(spec.render_cargo_toml_line(dep_name, manifest_parent)?);
    }
    let cargo_toml = cargo_lines.join("\n") + "\n";

    let mut lib_lines = vec!["#![allow(unused_imports, dead_code, unused_variables)]".to_string()];
    for dep_name in meta.crates.keys() {
        let ident = dep_name.replace('-', "_");
        // `::`, so that the crate wins over one of the same name from the prelude.
        lib_lines.push(format!("pub use ::{ident};"));
    }
    if let Some(hp) = &meta.helpers_path {
        if hp.is_file() {
            let helper_src = fs::read_to_string(hp)?;
            if !helper_src.trim().is_empty() {
                lib_lines.push(USE_PRELUDE.to_string());
                lib_lines.push(String::new());
                lib_lines.push(helper_src);
            }
        }
    }
    let lib_rs = lib_lines.join("\n") + "\n";

    // Include local path crate source timestamps in fingerprint so local edits trigger rebuild.
    let mut local_inputs = String::new();
    for spec in meta.crates.values() {
        if let CrateDepSpec::Path { path, .. } = spec {
            let abs = resolve_local_crate_path(path, manifest_parent)?;
            for rel in ["Cargo.toml", "src/lib.rs"] {
                let fp = abs.join(rel);
                if let Ok(md) = fs::metadata(&fp) {
                    let mtime = md
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    local_inputs.push_str(&format!("{}:{}:{mtime}\n", fp.display(), md.len()));
                }
            }
        }
    }

    Ok((cargo_toml, lib_rs, local_inputs))
}

fn compute_pack_fingerprint(
    meta: &PackMeta,
    cargo_toml: &str,
    lib_rs: &str,
    local_inputs: &str,
) -> Result<String> {
    let tc = resolve_toolchain(Path::new(".boiler_cache"))?;
    // Asked once per process: it costs about 20 ms, and a new compiler also brings a new prelude.
    static RUSTC: OnceLock<(PathBuf, String)> = OnceLock::new();
    let (bin, ver) =
        RUSTC.get_or_init(|| (tc.rustc_bin.clone(), rustc_version_string(&tc.rustc_bin)));
    let rustc_ver = if *bin == tc.rustc_bin {
        ver.clone()
    } else {
        rustc_version_string(&tc.rustc_bin)
    };
    let prelude_fp = prelude_fingerprint(&tc.prelude_dir);
    let raw = format!(
        "{rustc_ver}\n{prelude_fp}\n{cargo_toml}\n{lib_rs}\n{local_inputs}\n{}",
        meta.name
    );
    Ok(fnv1a_64(raw.as_bytes()))
}

/// What `fingerprint.txt` holds for a pack built or installed on this machine: the fingerprint
/// plus the machine-local salt, so a committed `.boiler_cache/packs/` is never taken as built.
fn built_stamp(fingerprint: &str) -> String {
    let salt = resolve_toolchain(Path::new(".boiler_cache"))
        .map(|tc| crate::runner::local_cache_salt(&tc.prelude_dir))
        .unwrap_or_default();
    format!("{fingerprint} {salt}")
}

fn pack_cache_dir(meta: &PackMeta) -> Result<PathBuf> {
    Ok(meta.scope.cache_root()?.join(&meta.name))
}

fn pack_is_built(meta: &PackMeta) -> bool {
    let Ok(cache_dir) = pack_cache_dir(meta) else {
        return false;
    };
    let Ok(saved_fp) = fs::read_to_string(cache_dir.join("fingerprint.txt")) else {
        return false;
    };
    let Ok((cargo_toml, lib_rs, local_inputs)) = generate_pack_files(meta) else {
        return false;
    };
    let Ok(cur_fp) = compute_pack_fingerprint(meta, &cargo_toml, &lib_rs, &local_inputs) else {
        return false;
    };
    let dylib_name = dylib_filename(&meta.crate_ident(), &cur_fp);
    let target_release = cache_dir.join("build/target/release");
    saved_fp.trim() == built_stamp(&cur_fp).trim() && target_release.join(dylib_name).is_file()
}

pub fn build_pack(
    name: &str,
    scope_filter: Option<PackScope>,
    offline: bool,
) -> Result<ResolvedPack> {
    let scope = locate_pack(name, scope_filter)?.scope;
    let _lock = lock_pack(name, scope);
    build_locked(name, scope, offline)
}

/// The lock to change or build a pack, until the result is dropped. Runs that need the pack wait
/// for it: they must not see a part of a build, or helpers that do not compile. There is none for a
/// pack that is not active, and none in a folder without write access, where a built pack works.
fn lock_pack(name: &str, scope: PackScope) -> Option<fs::File> {
    if !pack_active(scope) {
        return None;
    }
    let cache_dir = scope.cache_root().ok()?.join(name);
    fs::create_dir_all(&cache_dir).ok()?;
    let lock = fs::File::create(cache_dir.join("build.lock")).ok()?;
    lock.lock().ok()?;
    Some(lock)
}

/// `build_pack` for a caller that has the lock.
fn build_locked(name: &str, scope: PackScope, offline: bool) -> Result<ResolvedPack> {
    let meta = locate_pack(name, Some(scope))?;
    let crate_ident = meta.crate_ident();
    let cache_dir = pack_cache_dir(&meta)?;
    let build_dir = cache_dir.join("build");
    let src_dir = build_dir.join("src");
    fs::create_dir_all(&src_dir)?;

    let (cargo_toml, lib_rs, local_inputs) = generate_pack_files(&meta)?;
    let fingerprint = compute_pack_fingerprint(&meta, &cargo_toml, &lib_rs, &local_inputs)?;
    let dylib_name = dylib_filename(&crate_ident, &fingerprint);

    let target_release = build_dir.join("target/release");
    let dylib_path = target_release.join(&dylib_name);
    let deps_dir = target_release.join("deps");
    let fp_file = cache_dir.join("fingerprint.txt");

    if dylib_path.is_file() {
        if let Ok(saved_fp) = fs::read_to_string(&fp_file) {
            if saved_fp.trim() == built_stamp(&fingerprint).trim() {
                return Ok(ResolvedPack {
                    exports: pack_exports(&meta),
                    name: meta.name,
                    crate_ident,
                    dylib_path: fs::canonicalize(&dylib_path).unwrap_or(dylib_path),
                    deps_dir: fs::canonicalize(&deps_dir).unwrap_or(deps_dir),
                    rpath_dir: fs::canonicalize(&target_release).unwrap_or(target_release),
                    fingerprint,
                });
            }
        }
    }

    let manifest_path = build_dir.join("Cargo.toml");
    fs::write(&manifest_path, &cargo_toml)?;
    fs::write(src_dir.join("lib.rs"), &lib_rs)?;

    let tc = resolve_toolchain(Path::new(".boiler_cache"))?;
    let mut rustflags = String::from("-C prefer-dynamic");
    if let Some(ref root) = tc.root_dir {
        rustflags.push_str(&format!(" --sysroot={}", root.display()));
    }
    if let Some(ref linker) = tc.linker_bin {
        rustflags.push_str(&format!(" -C linker={}", linker.display()));
    }

    let cargo_bin = env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let mut cmd = Command::new(&cargo_bin);
    // Cargo strips release builds with `rust-objcopy`, which the toolchain bundle does not ship.
    cmd.env("RUSTFLAGS", &rustflags)
        .env("CARGO_PROFILE_RELEASE_STRIP", "false")
        .env_remove("CARGO_TARGET_DIR");
    if tc.rustc_bin.as_os_str() != "rustc" {
        cmd.env("RUSTC", &tc.rustc_bin);
    }

    let offline_mode = offline || env::var("BOILER_OFFLINE").ok().as_deref() == Some("1");
    cmd.arg("rustc")
        .arg("--manifest-path")
        .arg(&manifest_path)
        .arg("--release")
        .arg("--message-format=json-render-diagnostics")
        .arg("--lib");
    if offline_mode {
        cmd.arg("--offline");
    }
    // What follows goes to the pack crate only, not to its dependencies.
    cmd.arg("--");
    if cfg!(target_os = "macos") {
        cmd.arg("-C")
            .arg(format!("link-arg=-Wl,-install_name,@rpath/{dylib_name}"));
    } else if cfg!(unix) {
        // rustc sets a soname without the fingerprint, and the loader takes a library it already
        // loaded for every later one with the same soname. The last `-soname` wins.
        cmd.arg("-C")
            .arg(format!("link-arg=-Wl,-soname,{dylib_name}"));
    }
    if lib_rs.lines().any(|l| l == USE_PRELUDE) {
        // Cargo runs rustc in the build directory, so the paths must be absolute.
        let prelude_dir =
            fs::canonicalize(&tc.prelude_dir).unwrap_or_else(|_| tc.prelude_dir.clone());
        crate::runner::link_prelude(&mut cmd, &prelude_dir, !meta.crates.contains_key("serde"));
    }

    let out = crate::runner::without_other_pipes(&mut cmd)
        .output()
        .with_context(|| format!("failed to run {cargo_bin} to build pack `{name}`"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!("failed to build pack `{name}`:\n{stderr}");
    }

    let json_stdout = String::from_utf8_lossy(&out.stdout);
    stage_cargo_json_artifacts(&json_stdout, &deps_dir, &crate_ident, &dylib_path)?;

    fix_macos_dylib_align(&dylib_path)?;
    if let Ok(entries) = fs::read_dir(&deps_dir) {
        let prefix = format!("lib{crate_ident}");
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) == Some("dylib")
                && p.file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|n| n.starts_with(&prefix))
            {
                fix_macos_dylib_align(&p)?;
            }
        }
    }

    fs::write(&fp_file, built_stamp(&fingerprint))?;
    remove_old_dylibs(&target_release, &crate_ident);
    Ok(ResolvedPack {
        exports: pack_exports(&meta),
        name: meta.name,
        crate_ident,
        dylib_path: fs::canonicalize(&dylib_path).unwrap_or(dylib_path),
        deps_dir: fs::canonicalize(&deps_dir).unwrap_or(deps_dir),
        rpath_dir: fs::canonicalize(&target_release).unwrap_or(target_release),
        fingerprint,
    })
}

#[allow(clippy::too_many_arguments)]
pub fn add_pack(
    name: &str,
    scope: PackScope,
    description: &str,
    tags: Vec<String>,
    crates: BTreeMap<String, CrateDepSpec>,
    helpers_code: Option<&str>,
    build_now: bool,
    offline: bool,
) -> Result<(PackMeta, Option<ResolvedPack>)> {
    validate_tool_name(name)?;
    let helpers_code = helpers_code.filter(|s| !s.trim().is_empty());
    if crates.is_empty() && helpers_code.is_none() {
        bail!("pack `{name}` must specify at least one crate (`--crates`) or helper module (`--helpers` / `--helpers-code`)");
    }

    let dir = scope.dir()?;
    fs::create_dir_all(&dir)?;
    let manifest_path = dir.join(format!("{name}.json"));
    let rs_path = dir.join(format!("{name}.rs"));
    let meta = PackMeta {
        name: name.to_string(),
        scope,
        description: description.to_string(),
        tags,
        crates,
        created_at_unix: now_unix(),
        manifest_path,
        helpers_path: helpers_code.map(|_| rs_path.clone()),
    };
    let lock = lock_pack(name, scope);
    match helpers_code {
        Some(src) => fs::write(&rs_path, src)?,
        None => drop(fs::remove_file(&rs_path)),
    }
    meta.write_manifest()?;
    drop(lock);

    let resolved = if build_now && pack_active(scope) {
        Some(build_pack(name, Some(scope), offline)?)
    } else {
        None
    };
    Ok((meta, resolved))
}

fn scan_pack_dir(dir: &Path, scope: PackScope) -> Vec<PackMeta> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("json") {
            if let Ok(meta) = PackMeta::load(&p, scope) {
                out.push(meta);
            }
        }
    }
    out
}

pub fn list_packs(scope_filter: Option<PackScope>) -> Result<Vec<(PackMeta, bool)>> {
    let mut all = Vec::new();
    let scopes = match scope_filter {
        Some(s) => vec![s],
        None => vec![PackScope::Project, PackScope::Global],
    };
    for s in scopes {
        if let Ok(dir) = s.dir() {
            for meta in scan_pack_dir(&dir, s) {
                let built = pack_is_built(&meta);
                all.push((meta, built));
            }
        }
    }
    all.sort_by(|a, b| {
        a.0.scope
            .cmp(&b.0.scope)
            .then_with(|| a.0.name.cmp(&b.0.name))
    });
    Ok(all)
}

pub fn show_pack(
    name: &str,
    scope_filter: Option<PackScope>,
) -> Result<(PackMeta, bool, Option<String>)> {
    let meta = locate_pack(name, scope_filter)?;
    let built = pack_is_built(&meta);
    let helpers = meta
        .helpers_path
        .as_ref()
        .and_then(|p| fs::read_to_string(p).ok());
    Ok((meta, built, helpers))
}

pub fn remove_pack(name: &str, scope_filter: Option<PackScope>) -> Result<PackScope> {
    let meta = locate_pack(name, scope_filter)?;
    let _ = fs::remove_file(&meta.manifest_path);
    if let Some(hp) = &meta.helpers_path {
        let _ = fs::remove_file(hp);
    }
    if let Ok(cache_dir) = pack_cache_dir(&meta) {
        if cache_dir.exists() {
            let _ = fs::remove_dir_all(cache_dir);
        }
    }
    Ok(meta.scope)
}

pub fn resolve_packs_for_run(pack_names: &[String], offline: bool) -> Result<Vec<ResolvedPack>> {
    let mut out = Vec::with_capacity(pack_names.len());
    for name in pack_names {
        out.push(build_pack(name, None, offline)?);
    }
    Ok(out)
}

pub fn pack_fingerprints_for_source(raw_code: &str, offline: bool) -> String {
    let names = extract_pack_directives(raw_code);
    if names.is_empty() {
        return String::new();
    }
    let mut parts = Vec::with_capacity(names.len());
    for name in names {
        if let Ok(rp) = build_pack(&name, None, offline) {
            parts.push(format!("{}:{}", rp.name, rp.fingerprint));
        } else {
            parts.push(format!("{name}:missing"));
        }
    }
    parts.join(",")
}

fn copy_dir_files(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let p = entry.path();
        if p.is_file() {
            fs::copy(&p, dst.join(entry.file_name()))?;
        }
    }
    Ok(())
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Export a built pack and its ABI manifest into a compressed `.tar.gz` binary wheel.
pub fn export_pack_wheel(
    name: &str,
    scope_filter: Option<PackScope>,
    out_path: &Path,
    offline: bool,
) -> Result<(PathBuf, String)> {
    let meta = locate_pack(name, scope_filter)?;
    let rp = build_pack(name, scope_filter, offline)?;
    let crate_ident = meta.crate_ident();
    let dylib_name = dylib_filename(&crate_ident, &rp.fingerprint);

    let staging = std::env::temp_dir().join(format!(
        "boiler_pack_export_{}_{}_{}",
        meta.name,
        std::process::id(),
        now_unix()
    ));
    let _guard = TempDirGuard(staging.clone());
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }
    let prebuilt_dir = staging.join("prebuilt");
    let prebuilt_deps = prebuilt_dir.join("deps");
    fs::create_dir_all(&prebuilt_deps)?;

    fs::copy(&meta.manifest_path, staging.join("pack.json"))?;
    if let Some(hp) = &meta.helpers_path {
        if hp.is_file() {
            fs::copy(hp, staging.join("helpers.rs"))?;
        }
    }
    fs::copy(&rp.dylib_path, prebuilt_dir.join(&dylib_name))?;
    if rp.deps_dir.is_dir() {
        copy_dir_files(&rp.deps_dir, &prebuilt_deps)?;
    }

    let tc = resolve_toolchain(Path::new(".boiler_cache"))?;
    let rustc_ver = rustc_version_string(&tc.rustc_bin);
    let prelude_fp = prelude_fingerprint(&tc.prelude_dir);
    let manifest = json!({
        "format_version": 1,
        "name": meta.name,
        "crate_ident": crate_ident,
        "rustc_version": rustc_ver,
        "target_os": std::env::consts::OS,
        "target_arch": std::env::consts::ARCH,
        "prelude_fingerprint": prelude_fp,
        "fingerprint": rp.fingerprint,
        "dylib_filename": dylib_name,
    });
    fs::write(
        staging.join("wheel_manifest.json"),
        serde_json::to_string_pretty(&manifest)?,
    )?;

    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let out = Command::new("tar")
        .arg("-czf")
        .arg(out_path)
        .arg("-C")
        .arg(&staging)
        .arg(".")
        .output()
        .context("failed to run `tar` while exporting pack wheel")?;
    if !out.status.success() {
        bail!(
            "tar failed exporting pack `{}`: {}",
            meta.name,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }

    let sha256 = crate::setup::sha256_bytes(&fs::read(out_path)?);
    Ok((out_path.to_path_buf(), sha256))
}

fn validate_tar_archive_entries(archive: &Path) -> Result<()> {
    let list_out = Command::new("tar")
        .arg("-tzf")
        .arg(archive)
        .output()
        .context("failed to inspect pack wheel archive with tar")?;
    if !list_out.status.success() {
        bail!(
            "invalid pack wheel archive {}: {}",
            archive.display(),
            String::from_utf8_lossy(&list_out.stderr).trim()
        );
    }
    for line in String::from_utf8_lossy(&list_out.stdout).lines() {
        let entry = line.trim();
        if entry.is_empty() {
            continue;
        }
        let p = Path::new(entry);
        if p.is_absolute()
            || entry.starts_with('/')
            || entry.starts_with('\\')
            || p.components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            bail!("unsafe path entry `{entry}` in pack wheel archive");
        }
    }
    Ok(())
}

/// Install a pack from a `.tar.gz` wheel (local file or HTTPS URL), reusing prebuilt binaries when ABI matches.
pub fn install_pack_wheel(
    source: &str,
    scope: PackScope,
    expected_sha256: Option<&str>,
    offline: bool,
) -> Result<(PackMeta, ResolvedPack, bool)> {
    let staging = std::env::temp_dir().join(format!(
        "boiler_pack_install_{}_{}",
        std::process::id(),
        now_unix()
    ));
    let _guard = TempDirGuard(staging.clone());
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }
    let extract_dir = staging.join("extract");
    fs::create_dir_all(&extract_dir)?;

    let archive_path = if source.starts_with("http://") || source.starts_with("https://") {
        if offline || env::var("BOILER_OFFLINE").ok().as_deref() == Some("1") {
            bail!("cannot download pack wheel URL `{source}` in offline mode");
        }
        let dl = staging.join("wheel.tar.gz");
        let out = Command::new("curl")
            .args(["-fsSL", source, "-o"])
            .arg(&dl)
            .output()
            .context("failed to invoke curl to fetch pack wheel")?;
        if !out.status.success() {
            bail!(
                "curl failed fetching `{source}`: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        dl
    } else {
        let p = PathBuf::from(source);
        if !p.is_file() {
            bail!("pack wheel file not found: {}", p.display());
        }
        p
    };

    if let Some(exp) = expected_sha256 {
        let actual = crate::setup::sha256_bytes(&fs::read(&archive_path)?);
        if !actual.eq_ignore_ascii_case(exp.trim()) {
            bail!(
                "SHA-256 mismatch for `{}`: expected {}, got {}",
                archive_path.display(),
                exp.trim(),
                actual
            );
        }
    }

    validate_tar_archive_entries(&archive_path)?;
    let ext_out = Command::new("tar")
        .arg("-xzf")
        .arg(&archive_path)
        .arg("-C")
        .arg(&extract_dir)
        .output()
        .context("failed to extract pack wheel archive")?;
    if !ext_out.status.success() {
        bail!(
            "tar extract failed: {}",
            String::from_utf8_lossy(&ext_out.stderr).trim()
        );
    }

    let wm_raw = fs::read_to_string(extract_dir.join("wheel_manifest.json"))
        .context("missing wheel_manifest.json in pack archive")?;
    let wm: Value = serde_json::from_str(&wm_raw).context("invalid wheel_manifest.json")?;
    let src_pack_json = extract_dir.join("pack.json");
    if !src_pack_json.is_file() {
        bail!("missing pack.json in pack archive");
    }

    let loaded = PackMeta::load(&src_pack_json, scope)?;
    validate_tool_name(&loaded.name)?;

    let scope_dir = scope.dir()?;
    fs::create_dir_all(&scope_dir)?;
    let dst_manifest = scope_dir.join(format!("{}.json", loaded.name));
    let dst_helpers = scope_dir.join(format!("{}.rs", loaded.name));
    let src_helpers = extract_dir.join("helpers.rs");
    let helpers_path = if src_helpers.is_file() {
        fs::copy(&src_helpers, &dst_helpers)?;
        Some(dst_helpers)
    } else {
        let _ = fs::remove_file(&dst_helpers);
        None
    };

    let meta = PackMeta {
        manifest_path: dst_manifest,
        helpers_path,
        ..loaded
    };
    meta.write_manifest()?;
    if !pack_active(scope) {
        return Err(untrusted_pack(&meta.name));
    }

    let (cargo_toml, lib_rs, local_inputs) = generate_pack_files(&meta)?;
    let local_fp = compute_pack_fingerprint(&meta, &cargo_toml, &lib_rs, &local_inputs)?;
    let tc = resolve_toolchain(Path::new(".boiler_cache"))?;
    let cur_rustc = rustc_version_string(&tc.rustc_bin);
    let cur_prelude_fp = prelude_fingerprint(&tc.prelude_dir);

    let wm_rustc = wm
        .get("rustc_version")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let wm_os = wm.get("target_os").and_then(|v| v.as_str()).unwrap_or("");
    let wm_arch = wm.get("target_arch").and_then(|v| v.as_str()).unwrap_or("");
    let wm_prelude = wm
        .get("prelude_fingerprint")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let wm_fp = wm.get("fingerprint").and_then(|v| v.as_str()).unwrap_or("");
    let dylib_name = dylib_filename(&meta.crate_ident(), &local_fp);
    let prebuilt_dylib = extract_dir.join("prebuilt").join(&dylib_name);
    let prebuilt_deps = extract_dir.join("prebuilt/deps");

    let abi_matches = wm_rustc == cur_rustc
        && wm_os == std::env::consts::OS
        && wm_arch == std::env::consts::ARCH
        && wm_prelude == cur_prelude_fp
        && wm_fp == local_fp
        && prebuilt_dylib.is_file();

    if abi_matches {
        let cache_dir = pack_cache_dir(&meta)?;
        let target_release = cache_dir.join("build/target/release");
        let dst_deps = target_release.join("deps");
        fs::create_dir_all(&dst_deps)?;
        let dst_dylib = target_release.join(&dylib_name);
        fs::copy(&prebuilt_dylib, &dst_dylib)?;
        if prebuilt_deps.is_dir() {
            copy_dir_files(&prebuilt_deps, &dst_deps)?;
        }
        fs::write(cache_dir.join("fingerprint.txt"), built_stamp(&local_fp))?;
        let resolved = ResolvedPack {
            exports: pack_exports(&meta),
            name: meta.name.clone(),
            crate_ident: meta.crate_ident(),
            dylib_path: fs::canonicalize(&dst_dylib).unwrap_or(dst_dylib),
            deps_dir: fs::canonicalize(&dst_deps).unwrap_or(dst_deps),
            rpath_dir: fs::canonicalize(&target_release).unwrap_or(target_release),
            fingerprint: local_fp,
        };
        return Ok((meta, resolved, true));
    }

    let resolved = build_pack(&meta.name, Some(scope), offline)?;
    Ok((meta, resolved, false))
}

#[allow(dead_code)]
pub fn parse_pack_tags(raw: &str) -> Vec<String> {
    parse_tags_csv(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replaced_library_stays_for_an_hour() {
        let dir = std::env::temp_dir().join(format!("boiler_old_libs_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        // Minutes since each one was built.
        let libs = [
            ("liba-1.so", 300),
            ("liba-2.so", 180),
            ("liba-3.so", 30),
            ("libb-1.so", 500),
        ];
        for (name, minutes) in libs {
            let built = SystemTime::now() - std::time::Duration::from_secs(minutes * 60);
            let file = fs::File::create(dir.join(name)).unwrap();
            file.set_modified(built).unwrap();
        }
        remove_old_dylibs(&dir, "a");
        let left = libs.map(|(name, _)| dir.join(name).exists());
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(left, [false, true, true, true]);
    }

    #[test]
    fn test_merge_helpers_replaces_by_name_and_keeps_the_rest() {
        let old = "//! Pack.\n\nuse std::fs;\n\n/// Doc } of a.\n#[inline]\npub fn a(x: [u8; 2]) -> u8 { x[0] }\n\npub const LIMIT: [u8; 2] = [1, 2];\n\npub struct P(u8);\nimpl P { pub fn get(&self) -> u8 { self.0 } }\n\n// keep\npub fn b() -> &'static str { \"fn a() {\" }\n";
        let new = "use std::fs;\n/// New a.\npub fn a() -> u8 { 1 }\npub fn c() {}\nimpl P { pub fn get(&self) -> u8 { 2 } }";
        let got = merge_helpers(old, new);
        for gone in ["Doc } of a", "#[inline]", "self.0"] {
            assert!(!got.contains(gone), "{gone} in:\n{got}");
        }
        for kept in [
            "//! Pack.",
            "LIMIT",
            "struct P(u8);",
            "// keep\npub fn b()",
            "pub fn c()",
        ] {
            assert!(got.contains(kept), "{kept} not in:\n{got}");
        }
        assert_eq!(got.matches("use std::fs;").count(), 1, "{got}");
        assert_eq!(got.matches("pub fn a(").count(), 1, "{got}");
        assert_eq!(merge_helpers("", "pub fn x() {}"), "pub fn x() {}\n");
        let names: Vec<_> = top_items(&got)
            .into_iter()
            .filter_map(|i| i.public_name)
            .collect();
        assert_eq!(names, ["LIMIT", "P", "b", "a", "c"]);
    }

    #[test]
    fn test_parse_crate_spec_and_directives() {
        let (n1, s1) = parse_crate_spec("sqlparser=0.53").unwrap();
        assert_eq!(n1, "sqlparser");
        assert_eq!(
            s1,
            CrateDepSpec::Registry {
                version: "0.53".into(),
                features: vec![],
                default_features: None,
            }
        );

        let (n2, s2) = parse_crate_spec("serde_qs=0.13[axum, actix]").unwrap();
        assert_eq!(n2, "serde_qs");
        assert_eq!(
            s2,
            CrateDepSpec::Registry {
                version: "0.13".into(),
                features: vec!["axum".into(), "actix".into()],
                default_features: None,
            }
        );

        let (n3, s3) = parse_crate_spec("my_mod=path:../my_mod[fast]").unwrap();
        assert_eq!(n3, "my_mod");
        assert!(!s3.is_external());
        assert_eq!(
            s3,
            CrateDepSpec::Path {
                path: "../my_mod".into(),
                features: vec!["fast".into()],
                default_features: None,
            }
        );

        let src = "#!/usr/bin/env boiler\n\n// helper comment\n// boiler:pack sql_kit, csv-extra\n// boiler:pack sql_kit auth\nprintln!(\"hi\");\n// boiler:pack ignored_after_code\n";
        assert_eq!(
            extract_pack_directives(src),
            vec!["sql_kit", "csv-extra", "auth"]
        );

        let merged = merge_pack_names(&["cli_one, sql_kit".into()], src).unwrap();
        assert_eq!(merged, vec!["cli_one", "sql_kit", "csv-extra", "auth"]);
    }

    #[test]
    fn test_stage_cargo_json_artifacts_handles_build_unit_layout() {
        let root = std::env::temp_dir().join(format!("boiler_stage_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let u1 = root.join("build-unit/aaaa1111/out");
        let u2 = root.join("build-unit/bbbb2222/out");
        let u3 = root.join("build-unit/cccc3333/out");
        fs::create_dir_all(&u1).unwrap();
        fs::create_dir_all(&u2).unwrap();
        fs::create_dir_all(&u3).unwrap();

        let dep_rlib = u1.join("libfoo_dep-1234.rlib");
        let macro_so = u2.join("libfoo_macro-5678.so");
        let pack_so = u3.join("libboiler_pack_demo-9999.so");
        fs::write(&dep_rlib, b"rlib-bytes").unwrap();
        fs::write(&macro_so, b"so-bytes").unwrap();
        fs::write(&pack_so, b"pack-bytes").unwrap();

        let target_rel = root.join("target/release");
        let deps_dir = target_rel.join("deps");
        let root_dylib = target_rel.join("libboiler_pack_demo.so");

        let json_lines = [
            serde_json::json!({
                "reason": "compiler-artifact",
                "target": { "name": "foo_dep", "kind": ["lib"] },
                "filenames": [dep_rlib, u1.join("libfoo_dep-1234.rmeta")]
            })
            .to_string(),
            serde_json::json!({
                "reason": "compiler-artifact",
                "target": { "name": "foo_macro", "kind": ["proc-macro"] },
                "filenames": [macro_so]
            })
            .to_string(),
            serde_json::json!({
                "reason": "compiler-artifact",
                "target": { "name": "boiler_pack_demo", "kind": ["dylib"] },
                "filenames": [pack_so]
            })
            .to_string(),
        ]
        .join("\n");

        let count =
            stage_cargo_json_artifacts(&json_lines, &deps_dir, "boiler_pack_demo", &root_dylib)
                .unwrap();
        assert_eq!(count, 3);
        assert_eq!(
            fs::read(deps_dir.join("libfoo_dep-1234.rlib")).unwrap(),
            b"rlib-bytes"
        );
        assert_eq!(
            fs::read(deps_dir.join("libfoo_macro-5678.so")).unwrap(),
            b"so-bytes"
        );
        assert_eq!(
            fs::read(deps_dir.join("libboiler_pack_demo-9999.so")).unwrap(),
            b"pack-bytes"
        );
        assert_eq!(fs::read(&root_dylib).unwrap(), b"pack-bytes");
        let _ = fs::remove_dir_all(&root);
    }
}
