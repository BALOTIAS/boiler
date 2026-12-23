let internal_exempt: HashSet<&str> = ["libc", "rustls"].into_iter().collect();

// 1. Parse crates/boiler_prelude/Cargo.toml [dependencies]
let prelude_toml = toml_file("crates/boiler_prelude/Cargo.toml")?;
let deps_tbl = prelude_toml
    .get("dependencies")
    .and_then(|v| v.as_table())
    .ok_or_else(|| anyhow!("missing [dependencies] in crates/boiler_prelude/Cargo.toml"))?;
let cargo_crates: BTreeSet<String> = deps_tbl
    .keys()
    .filter(|k| !internal_exempt.contains(k.as_str()))
    .map(|k| if k == "serde_yaml_ng" { "serde_yaml".to_string() } else { k.clone() })
    .collect();

// 2. Parse BUNDLED_CRATES & BUNDLED_HELPERS from crates/boiler_cli/src/docs.rs
let docs_rs = read("crates/boiler_cli/src/docs.rs")?;
let str_lit_re = regex_cached(r#""([^"]+)""#)?;
let crates_block = docs_rs
    .split("pub const BUNDLED_CRATES")
    .nth(1)
    .and_then(|s| s.split("];").next())
    .ok_or_else(|| anyhow!("missing BUNDLED_CRATES in docs.rs"))?;
let docs_crates: BTreeSet<String> = str_lit_re
    .captures_iter(crates_block)
    .map(|c| c[1].to_string())
    .collect();

let helpers_block = docs_rs
    .split("pub const BUNDLED_HELPERS")
    .nth(1)
    .and_then(|s| s.split("];").next())
    .ok_or_else(|| anyhow!("missing BUNDLED_HELPERS in docs.rs"))?;
let docs_helpers: Vec<String> = str_lit_re
    .captures_iter(helpers_block)
    .map(|c| c[1].to_string())
    .collect();

let expected_crates = docs_crates.len();
let expected_helpers = docs_helpers.len();

// 3. Parse landing/index.html <ul class="crates-list">
let landing_html = read("landing/index.html")?;
let doc = scraper::Html::parse_document(&landing_html);
let li_sel = scraper::Selector::parse("ul.crates-list li a code").map_err(|e| anyhow!("{e:?}"))?;
let landing_crates: BTreeSet<String> = doc
    .select(&li_sel)
    .map(|el| el.text().collect::<String>().trim().to_string())
    .collect();

let mut errors: Vec<String> = Vec::new();
if cargo_crates != docs_crates {
    let missing_in_docs: Vec<_> = cargo_crates.difference(&docs_crates).collect();
    let extra_in_docs: Vec<_> = docs_crates.difference(&cargo_crates).collect();
    errors.push(format!(
        "Cargo.toml vs docs.rs BUNDLED_CRATES mismatch: missing_in_docs={missing_in_docs:?}, extra_in_docs={extra_in_docs:?}"
    ));
}
if docs_crates != landing_crates {
    let missing_in_landing: Vec<_> = docs_crates.difference(&landing_crates).collect();
    let extra_in_landing: Vec<_> = landing_crates.difference(&docs_crates).collect();
    errors.push(format!(
        "docs.rs vs landing/index.html crates-list mismatch: missing_in_landing={missing_in_landing:?}, extra_in_landing={extra_in_landing:?}"
    ));
}

// 4. Verify crate & helper counts across docs and landing page
// The number can stand in code marks: `74` bundled crates.
let re_crates_n = regex_cached(r"(?i)\b(\d+)`?\s+(?:bundled\s+|precompiled\s+)?crates?\b")?;
let re_crates_paren = regex_cached(r"(?i)crates?\s*\((\d+)\)")?;
let re_helpers_n = regex_cached(r"(?i)\b(\d+)`?\s+(?:prelude\s+)?helpers?\b")?;

let count_files = [
    "README.md",
    "ROADMAP.md",
    "CHANGELOG.md",
    "examples/README.md",
    "plugin/README.md",
    "plugin/plugin.json",
    "plugin/skills/boiler/SKILL.md",
    "plugin/skills/boiler/references/helpers.md",
    "landing/index.html",
    "landing/llms.txt",
    "crates/boiler_cli/src/docs.rs",
];
for f in count_files {
    if !Path::new(f).is_file() {
        errors.push(format!("missing expected file: {f}"));
        continue;
    }
    let mut txt = read(f)?;
    if f == "CHANGELOG.md" {
        // Released sections keep the counts of their release: only check what is unreleased.
        let released = regex_cached(r"(?m)^## \[\d")?;
        if let Some(m) = released.find(&txt) {
            txt.truncate(m.start());
        }
    }
    for cap in re_crates_n.captures_iter(&txt) {
        let n: usize = cap[1].parse().unwrap_or(0);
        if n != expected_crates {
            errors.push(format!("{f}: stale crate count `{}` (expected {expected_crates})", &cap[0]));
        }
    }
    for cap in re_crates_paren.captures_iter(&txt) {
        let n: usize = cap[1].parse().unwrap_or(0);
        if n != expected_crates {
            errors.push(format!("{f}: stale crate count `{}` (expected {expected_crates})", &cap[0]));
        }
    }
    for cap in re_helpers_n.captures_iter(&txt) {
        let n: usize = cap[1].parse().unwrap_or(0);
        if n != expected_helpers {
            errors.push(format!("{f}: stale helper count `{}` (expected {expected_helpers})", &cap[0]));
        }
    }
}

// The command and helper sections of the landing page come from `boiler docs --json`.
let (code, _, err) = cmd_status("./target/release/boiler", &["plate", "landing-reference", "--check"])?;
if code != 0 {
    errors.push(format!("landing reference: {}", err.trim()));
}

// 5. Verify version parity across workspace Cargo.toml, plugin.json, and Formula/boiler.rb
let mut versions: BTreeMap<String, String> = BTreeMap::new();
for p in [
    "crates/boiler_cli/Cargo.toml",
    "crates/boiler_prelude/Cargo.toml",
    "crates/boiler_worker/Cargo.toml",
] {
    let t = toml_file(p)?;
    let v = t["package"]["version"].as_str().unwrap_or("").to_string();
    versions.insert(p.to_string(), v);
}
let pj = json_file("plugin/plugin.json")?;
versions.insert(
    "plugin/plugin.json".to_string(),
    pj["version"].as_str().unwrap_or("").to_string(),
);
if Path::new("Formula/boiler.rb").is_file() {
    let rb = read("Formula/boiler.rb")?;
    let rb_re = regex_cached(r#"(?m)^\s*version\s+"([^"]+)""#)?;
    if let Some(cap) = rb_re.captures(&rb) {
        versions.insert("Formula/boiler.rb".to_string(), cap[1].to_string());
    }
}
let unique_versions: BTreeSet<&String> = versions.values().collect();
if unique_versions.len() != 1 {
    errors.push(format!("version mismatch across manifests: {versions:?}"));
}

// 6. The header of each shipped skill must be strict YAML with the two fields that tools read.
for p in glob_files("plugin/skills/*/SKILL.md")? {
    let text = read(&p)?;
    let header = text.strip_prefix("---\n").and_then(|t| t.split_once("\n---\n"));
    let header = header.map(|(h, _)| serde_yaml::from_str::<Value>(h));
    match header {
        Some(Ok(h)) if h["name"].is_string() && h["description"].is_string() => {}
        Some(Ok(_)) => errors.push(format!("{}: the header needs name and description", p.display())),
        Some(Err(e)) => errors.push(format!("{}: the header is not valid YAML: {e}", p.display())),
        None => errors.push(format!("{}: no header between two --- lines", p.display())),
    }
}

if !errors.is_empty() {
    for e in &errors {
        eprintln!("sync-audit error: {e}");
    }
    bail!("{} sync audit failure(s)", errors.len());
}

println!(
    "{}",
    serde_json::to_string_pretty(&json!({
        "ok": true,
        "crates": expected_crates,
        "helpers": expected_helpers,
        "version": unique_versions.into_iter().next(),
        "landing_crates": landing_crates.len(),
        "files_checked": count_files.len(),
    }))?
);
