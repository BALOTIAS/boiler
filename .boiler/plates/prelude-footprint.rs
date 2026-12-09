let mut dylib_bytes: u64 = 0;
let mut dylib_path = String::new();
for candidate in [
    "target/prelude/release/libboiler_prelude.dylib",
    "target/prelude/release/libboiler_prelude.so",
    "target/prelude/release/boiler_prelude.dll",
] {
    if Path::new(candidate).is_file() {
        dylib_bytes = fs::metadata(candidate)?.len();
        dylib_path = candidate.to_string();
        break;
    }
}
if dylib_path.is_empty() {
    bail!("missing built boiler_prelude shared library in target/prelude/release/");
}

let mut rlibs: Vec<(u64, String)> = Vec::new();
let mut total_rlib_bytes: u64 = 0;
let deps_dir = Path::new("target/prelude/release/deps");
if deps_dir.is_dir() {
    for entry in fs::read_dir(deps_dir)? {
        let p = entry?.path();
        if p.extension().and_then(|s| s.to_str()) == Some("rlib") {
            let sz = fs::metadata(&p)?.len();
            total_rlib_bytes += sz;
            rlibs.push((
                sz,
                p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string(),
            ));
        }
    }
}
rlibs.sort_by(|a, b| b.0.cmp(&a.0));
let top_rlibs: Vec<Value> = rlibs
    .iter()
    .take(15)
    .map(|(sz, name)| json!({ "file": name, "mb": ((*sz as f64 / (1024.0 * 1024.0)) * 100.0).round() / 100.0 }))
    .collect();

// Check Cargo.lock duplicates
let lock_txt = read("Cargo.lock")?;
let pkg_re = regex_cached(r#"(?ms)^\[\[package\]\]\nname = "([^"]+)"\nversion = "([^"]+)""#)?;
let mut pkg_vers: BTreeMap<String, Vec<String>> = BTreeMap::new();
for cap in pkg_re.captures_iter(&lock_txt) {
    pkg_vers.entry(cap[1].to_string()).or_default().push(cap[2].to_string());
}
let dupes: Vec<Value> = pkg_vers
    .into_iter()
    .filter(|(_, vs)| vs.len() > 1)
    .map(|(name, vs)| json!({ "crate": name, "versions": vs }))
    .collect();

// Check cargo tree for forbidden crates
let mut cmd = Command::new("cargo");
cmd.args(["tree", "-p", "boiler_prelude", "--offline", "--prefix", "none"]);
if Path::new(".cargo_home/registry").is_dir() {
    cmd.env("CARGO_HOME", fs::canonicalize(".cargo_home")?);
}
let out = cmd.output()?;
if !out.status.success() {
    bail!("cargo tree failed: {}", String::from_utf8_lossy(&out.stderr));
}
let tree_txt = String::from_utf8_lossy(&out.stdout);
let mut forbidden_hits: Vec<String> = Vec::new();
for line in tree_txt.lines() {
    let crate_name = line.split_whitespace().next().unwrap_or("");
    if matches!(crate_name, "jiff" | "time" | "aws-lc-rs") && !forbidden_hits.contains(&crate_name.to_string()) {
        forbidden_hits.push(crate_name.to_string());
    }
}

let dylib_mb = ((dylib_bytes as f64 / (1024.0 * 1024.0)) * 100.0).round() / 100.0;
let deps_mb = ((total_rlib_bytes as f64 / (1024.0 * 1024.0)) * 100.0).round() / 100.0;
let ok = forbidden_hits.is_empty() && dylib_bytes <= 45 * 1024 * 1024;

println!(
    "{}",
    serde_json::to_string_pretty(&json!({
        "ok": ok,
        "dylib_path": dylib_path,
        "dylib_mb": dylib_mb,
        "rlib_count": rlibs.len(),
        "rlib_total_mb": deps_mb,
        "forbidden_crates": forbidden_hits,
        "lockfile_duplicate_crates": dupes.len(),
        "duplicates": dupes,
        "top_15_rlibs": top_rlibs,
    }))?
);

if !ok {
    bail!("prelude-footprint check failed: forbidden={forbidden_hits:?} dylib_mb={dylib_mb}");
}
