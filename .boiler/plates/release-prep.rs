let argv = args();
let mut ver_opt: Option<String> = None;
let mut apply = false;
for a in argv {
    if a == "--apply" {
        apply = true;
    } else if !a.starts_with("--") && ver_opt.is_none() {
        ver_opt = Some(a.trim_start_matches('v').to_string());
    } else {
        bail!("Usage: boiler plate release-prep <X.Y.Z[-pre]> [--apply]");
    }
}
let version = ver_opt.ok_or_else(|| anyhow!("Usage: boiler plate release-prep <X.Y.Z[-pre]> [--apply]"))?;
let _parsed = semver::Version::parse(&version)
    .with_context(|| format!("invalid semver version `{version}`"))?;
let today = Utc::now().format("%Y-%m-%d").to_string();

let mut planned: Vec<(String, String, String)> = Vec::new();

// 1. Update workspace Cargo.toml files cleanly using toml_edit
for p in [
    "crates/boiler_cli/Cargo.toml",
    "crates/boiler_prelude/Cargo.toml",
    "crates/boiler_worker/Cargo.toml",
] {
    let old = read(p)?;
    let mut doc: toml_edit::DocumentMut = old.parse()?;
    doc["package"]["version"] = toml_edit::value(&version);
    planned.push((p.to_string(), old, doc.to_string()));
}

// 2. Update plugin/plugin.json (IndexMap preserves key order)
{
    let p = "plugin/plugin.json";
    let old = read(p)?;
    let mut val: IndexMap<String, Value> = serde_json::from_str(&old)?;
    val.insert("version".to_string(), json!(version));
    let new = format!("{}\n", serde_json::to_string_pretty(&val)?);
    planned.push((p.to_string(), old, new));
}

// 3. Update Formula/boiler.rb if present
if Path::new("Formula/boiler.rb").is_file() {
    let p = "Formula/boiler.rb";
    let old = read(p)?;
    let re_ver = regex_cached(r#"(?m)^(\s*version\s+)"[^"]+""#)?;
    let re_url = regex_cached(r"/releases/download/v[^/]+/")?;
    let re_assert = regex_cached(r#"assert_match "boiler [^"]+""#)?;
    let step1 = re_ver.replace(&old, format!("${{1}}\"{version}\"")).into_owned();
    let step2 = re_url.replace_all(&step1, format!("/releases/download/v{version}/")).into_owned();
    let new = re_assert.replace_all(&step2, format!("assert_match \"boiler {version}\"")).into_owned();
    planned.push((p.to_string(), old, new));
}

// 4. Rotate CHANGELOG.md
if Path::new("CHANGELOG.md").is_file() {
    let p = "CHANGELOG.md";
    let old = read(p)?;
    let heading = format!("## [{version}]");
    if old.contains(&heading) {
        bail!("CHANGELOG.md already contains `{heading}`");
    }
    let marker = "## [Unreleased]";
    if let Some((before, rest)) = old.split_once(marker) {
        let next_re = regex_cached(r"(?m)^## \[")?;
        let (unrel_raw, tail) = if let Some(m) = next_re.find(rest) {
            (&rest[..m.start()], &rest[m.start()..])
        } else {
            (rest, "")
        };
        let body = if unrel_raw.trim().is_empty() {
            "- Maintenance release.".to_string()
        } else {
            unrel_raw.trim().to_string()
        };
        let new = format!(
            "{before}{marker}\n\n## [{version}] - {today}\n\n{body}\n\n{}",
            tail.trim_start_matches('\n')
        );
        planned.push((p.to_string(), old, new));
    }
}

for (path, old, new) in &planned {
    if apply {
        write_text(path, new)?;
        println!("updated {path}");
    } else {
        println!("=== DRY-RUN {path} ===");
        println!("{}", diff_text(old, new));
    }
}
println!(
    "{}",
    serde_json::to_string_pretty(&json!({
        "ok": true,
        "mode": if apply { "applied" } else { "dry-run" },
        "version": version,
        "files": planned.iter().map(|(p, _, _)| p).collect::<Vec<_>>(),
    }))?
);
