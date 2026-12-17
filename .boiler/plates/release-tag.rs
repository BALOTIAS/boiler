// Waits for CI of origin/main, pushes the tag vX.Y.Z, waits for the Release workflow, and makes
// sure that the release is public. The last line always starts with `released` or `not released`.
let mut version: Option<String> = None;
let mut apply = false;
for a in args() {
    match a.as_str() {
        "--apply" => apply = true,
        v if !v.starts_with('-') && version.is_none() => version = Some(v.trim_start_matches('v').to_string()),
        _ => bail!("Usage: boiler plate release-tag <X.Y.Z> [--apply] --timeout 7500"),
    }
}
let version = version.ok_or_else(|| anyhow!("Usage: boiler plate release-tag <X.Y.Z> [--apply] --timeout 7500"))?;
semver::Version::parse(&version).with_context(|| format!("invalid version `{version}`"))?;
let tag = format!("v{version}");
println!("This can wait for an hour or more: run it with --timeout 7500. If it stops early, run it again, it continues.");

/// Waits up to an hour until the newest run of the workflow `name` with `filter` (gh arguments)
/// is complete. An error when it did not pass.
fn finished_run(name: &str, filter: &[&str]) -> Result<()> {
    let start = Instant::now();
    let mut seen = String::new();
    loop {
        let mut argv = vec!["run", "list", "--workflow", name, "--limit", "1", "--json", "status,conclusion,url"];
        argv.extend(filter);
        // A network error is no result: try again until the time is over.
        let (code, out, err) = cmd_status("gh", &argv)?;
        let runs: Vec<Value> = if code == 0 { serde_json::from_str(&out)? } else { Vec::new() };
        let state = match runs.first() {
            Some(r) if r["status"] == "completed" => {
                let url = r["url"].as_str().unwrap_or("");
                if r["conclusion"] == "success" {
                    println!("{name}: success {url}");
                    return Ok(());
                }
                bail!("{name} ended with {}: {url}", r["conclusion"]);
            }
            Some(r) => r["status"].as_str().unwrap_or("").to_string(),
            None if code != 0 => format!("gh failed: {}", clip(err.trim(), 200)),
            None => "no run yet".to_string(),
        };
        if state != seen {
            println!("{name}: {state}");
            seen = state;
        }
        if start.elapsed() > Duration::from_secs(3600) {
            bail!("{name} did not finish in one hour ({seen})");
        }
        std::thread::sleep(Duration::from_secs(20));
    }
}

/// The URL and the number of files of a public release.
fn public_release(tag: &str) -> Result<Option<String>> {
    let (code, out, _) = cmd_status("gh", &["release", "view", tag, "--json", "isDraft,url,assets"])?;
    if code != 0 {
        return Ok(None);
    }
    let r: Value = serde_json::from_str(&out)?;
    let files = r["assets"].as_array().map_or(0, Vec::len);
    let url = r["url"].as_str().unwrap_or("");
    Ok((r["isDraft"] == false && files > 0).then(|| format!("{url} ({files} files)")))
}

let release = || -> Result<String> {
    cmd("git", &["fetch", "-q", "origin", "main"])?;
    let remote_tag = format!("refs/tags/{tag}");
    if cmd("git", &["ls-remote", "--tags", "origin", &remote_tag])?.trim().is_empty() {
        let head = cmd("git", &["rev-parse", "origin/main"])?.trim().to_string();
        for p in ["crates/boiler_cli/Cargo.toml", "crates/boiler_prelude/Cargo.toml", "crates/boiler_worker/Cargo.toml"] {
            let doc: toml_edit::DocumentMut = git_show("origin/main", p)?.parse()?;
            let found = doc["package"]["version"].as_str().unwrap_or("").to_string();
            if found != version {
                bail!("{p} on origin/main has version {found}; run release-prep, commit and push first");
            }
        }
        let heading = format!("## [{version}] - ");
        let log = git_show("origin/main", "CHANGELOG.md")?;
        let date = log
            .lines()
            .find_map(|l| l.strip_prefix(heading.as_str()))
            .ok_or_else(|| anyhow!("CHANGELOG.md on origin/main has no `{heading}` line"))?;
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        if date.trim() != today {
            println!("note: CHANGELOG.md says {date}, today is {today}");
        }
        finished_run("CI", &["--commit", &head, "--event", "push"])?;
        if !apply {
            bail!("dry run. With --apply: tag {tag} on {}", &head[..12]);
        }
        cmd("git", &["tag", "-a", &tag, "-m", &format!("Release {tag}"), &head])?;
        cmd("git", &["push", "origin", &remote_tag])?;
        println!("pushed {tag} on {}", &head[..12]);
    }
    if let Some(done) = public_release(&tag)? {
        return Ok(done);
    }
    finished_run("Release", &["--branch", &tag])?;
    public_release(&tag)?.ok_or_else(|| anyhow!("the Release workflow passed, but {tag} is not public"))
};
match release() {
    Ok(done) => println!("released {tag}: {done}"),
    Err(e) => {
        println!("not released {tag}: {e:#}");
        std::process::exit(1);
    }
}
