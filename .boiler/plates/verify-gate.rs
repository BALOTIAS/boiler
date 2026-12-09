let run_tests = args().iter().any(|a| a == "--tests");
let cargo_home = Path::new(".cargo_home/registry")
    .is_dir()
    .then(|| fs::canonicalize(".cargo_home"))
    .transpose()?;
let boiler_bin = "./target/release/boiler";

let mut steps: Vec<(&str, &str, Vec<&str>, bool)> = vec![
    ("fmt", "cargo", vec!["fmt", "--all", "--", "--check"], true),
    (
        "clippy",
        "cargo",
        vec![
            "clippy",
            "-p",
            "boiler_cli",
            "-p",
            "boiler_worker",
            "--all-targets",
            "--offline",
            "--",
            "-D",
            "warnings",
        ],
        true,
    ),
    ("doctor", boiler_bin, vec!["doctor"], false),
    ("bundle-landing", boiler_bin, vec!["plate", "bundle-landing"], false),
    ("sync-audit", boiler_bin, vec!["plate", "sync-audit"], false),
    ("mcp-budget", boiler_bin, vec!["plate", "mcp-budget"], false),
    ("prelude-footprint", boiler_bin, vec!["plate", "prelude-footprint"], false),
];
if run_tests {
    steps.push(("test-cli", "cargo", vec!["test", "-p", "boiler_cli", "--offline"], true));
}

let mut results: Vec<Value> = Vec::new();
let mut failures = 0usize;

for (label, prog, argv, use_cargo_home) in steps {
    let t0 = Instant::now();
    let mut c = Command::new(prog);
    c.args(&argv);
    if use_cargo_home {
        if let Some(ref ch) = cargo_home {
            c.env("CARGO_HOME", ch);
        }
    }
    let out = c.output()?;
    let ms = ((t0.elapsed().as_secs_f64() * 1000.0) * 10.0).round() / 10.0;
    let ok = out.status.success();
    if !ok {
        failures += 1;
        eprintln!("--- FAILED: {label} ---");
        eprintln!("{}", String::from_utf8_lossy(&out.stderr));
    }
    results.push(json!({
        "step": label,
        "ok": ok,
        "ms": ms,
    }));
}

println!(
    "{}",
    serde_json::to_string_pretty(&json!({
        "ok": failures == 0,
        "failures": failures,
        "steps": results,
    }))?
);
if failures > 0 {
    bail!("{failures} verify-gate step(s) failed");
}
