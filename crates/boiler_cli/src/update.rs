//! Update notice in the style of oh-my-zsh, and `boiler update`.
//!
//! At most once a day an interactive run spawns a detached `curl` that writes the latest release's
//! redirect URL to `<setup dest>/latest_release`; a later run reads it and, if it names a newer
//! version, asks once (a "no" is remembered for a day). Agents, pipelines and CI never see a prompt
//! or a network call: both need a terminal on stdin and stderr.

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::env;
use std::fs;
use std::io::{BufRead, IsTerminal};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const DAY: u64 = 24 * 60 * 60;
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const STATE_FILE: &str = "update_check.json";
const TAG_FILE: &str = "latest_release";
/// Agent/host entry points, the install path itself, and version/help never check or prompt.
const QUIET_SUBCOMMANDS: &[&str] = &[
    "mcp",
    "hook",
    "exec",
    "update",
    "setup",
    "--version",
    "-V",
    "--help",
    "-h",
    "help",
];

#[derive(Debug, Default, Clone, PartialEq)]
struct State {
    /// Unix seconds when the last background check was started.
    checked_at: u64,
    /// Latest release tag seen, e.g. `v0.1.2`.
    latest: Option<String>,
    /// Unix seconds when the user last answered no.
    declined_at: u64,
}

#[derive(Debug, PartialEq)]
enum Action {
    Nothing,
    StartCheck,
    Prompt(String),
}

fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim();
    let mut parts = s.strip_prefix('v').unwrap_or(s).split('.');
    let mut next = || parts.next()?.parse::<u64>().ok();
    let v = (next()?, next()?, next()?);
    parts.next().is_none().then_some(v)
}

pub fn is_newer(tag: &str, current: &str) -> bool {
    matches!((parse_version(tag), parse_version(current)), (Some(a), Some(b)) if a > b)
}

/// `https://github.com/<repo>/releases/tag/v1.2.3` -> `v1.2.3`.
fn tag_from_redirect(url: &str) -> Option<String> {
    let tag = url.trim().split_once("/releases/tag/")?.1;
    parse_version(tag).map(|_| tag.to_string())
}

fn allowed(sub: &str, terminal: bool, opted_out: bool, dev_build: bool) -> bool {
    terminal && !opted_out && !dev_build && !QUIET_SUBCOMMANDS.contains(&sub)
}

fn decide(st: &State, now: u64, current: &str, allowed: bool) -> Action {
    if !allowed {
        return Action::Nothing;
    }
    if let Some(tag) = &st.latest {
        if is_newer(tag, current) && now.abs_diff(st.declined_at) >= DAY {
            return Action::Prompt(tag.clone());
        }
    }
    if now.abs_diff(st.checked_at) >= DAY {
        Action::StartCheck
    } else {
        Action::Nothing
    }
}

fn load_state(dir: &Path) -> State {
    let v: Value = fs::read_to_string(dir.join(STATE_FILE))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let tag_file = fs::read_to_string(dir.join(TAG_FILE)).ok();
    State {
        checked_at: v["checked_at"].as_u64().unwrap_or(0),
        // The tag file is newer than the state when the last check finished.
        latest: tag_file
            .as_deref()
            .and_then(tag_from_redirect)
            .or_else(|| v["latest"].as_str().map(str::to_string)),
        declined_at: v["declined_at"].as_u64().unwrap_or(0),
    }
}

fn save_state(dir: &Path, st: &State) -> Result<()> {
    fs::create_dir_all(dir)?;
    let v =
        json!({"checked_at": st.checked_at, "latest": st.latest, "declined_at": st.declined_at});
    fs::write(dir.join(STATE_FILE), v.to_string())?;
    Ok(())
}

/// Fire and forget: curl writes the redirect URL to the tag file; the next run reads it.
fn spawn_check(dir: &Path) {
    let Ok(out) = fs::File::create(dir.join(TAG_FILE)) else {
        return;
    };
    let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let _ = Command::new("curl")
        .args([
            "-fsSI",
            "-o",
            null,
            "-w",
            "%{redirect_url}",
            "--max-time",
            "10",
        ])
        .arg(format!(
            "https://github.com/{}/releases/latest",
            crate::setup::release_repo()
        ))
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(Stdio::null())
        .spawn();
}

fn exe_path() -> Result<PathBuf> {
    let exe = env::current_exe().context("cannot locate the boiler executable")?;
    Ok(fs::canonicalize(&exe).unwrap_or(exe))
}

/// Inside a cargo `target/` directory (a `target` dir next to a `Cargo.toml`).
fn is_dev_build(exe: &Path) -> bool {
    exe.ancestors().any(|a| {
        a.file_name().is_some_and(|n| n == "target")
            && a.parent().is_some_and(|p| p.join("Cargo.toml").is_file())
    })
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Run before every command: maybe start the daily check, maybe ask to update.
pub fn maybe_prompt(args: &[String]) {
    let sub = args.first().map(String::as_str).unwrap_or("");
    let terminal = std::io::stdin().is_terminal() && std::io::stderr().is_terminal();
    let opted_out =
        env::var_os("CI").is_some() || env::var("BOILER_NO_UPDATE_CHECK").as_deref() == Ok("1");
    let dev = exe_path().map_or(true, |p| is_dev_build(&p));
    if !allowed(sub, terminal, opted_out, dev) {
        return;
    }
    let Ok(dir) = crate::setup::default_setup_dest() else {
        return;
    };
    let mut st = load_state(&dir);
    let now = now_secs();
    match decide(&st, now, CURRENT, true) {
        Action::Nothing => {}
        Action::StartCheck => {
            // Recorded before the spawn, so an offline machine does not retry on every run.
            st.checked_at = now;
            if save_state(&dir, &st).is_ok() {
                spawn_check(&dir);
            }
        }
        Action::Prompt(tag) => {
            eprint!(
                "boiler: update available {CURRENT} -> {}. Update now? [Y/n] ",
                tag.trim_start_matches('v')
            );
            let mut line = String::new();
            let read = std::io::stdin().lock().read_line(&mut line).unwrap_or(0);
            let yes =
                read > 0 && matches!(line.trim().to_ascii_lowercase().as_str(), "" | "y" | "yes");
            // Also remembered on "yes": a failed update does not ask again on the next run.
            st.declined_at = now;
            let _ = save_state(&dir, &st);
            if !yes {
                return;
            }
            let exe = env::current_exe();
            match self_update() {
                Ok(0) => reexec(exe, args),
                Ok(code) => eprintln!("boiler: update failed (installer exit {code}); continuing"),
                Err(e) => eprintln!("boiler: {e:#}"),
            }
        }
    }
}

/// Re-run the original command line with the freshly installed binary.
fn reexec(exe: std::io::Result<PathBuf>, args: &[String]) {
    #[cfg(unix)]
    if let Ok(exe) = exe {
        use std::os::unix::process::CommandExt;
        let err = Command::new(&exe)
            .args(args)
            .env("BOILER_NO_UPDATE_CHECK", "1")
            .exec();
        eprintln!("boiler: could not restart {}: {err}", exe.display());
    }
    #[cfg(not(unix))]
    let _ = (exe, args);
}

/// Install the latest release over this binary with the release installer; returns its exit code.
fn self_update() -> Result<i32> {
    let exe = exe_path()?;
    if is_dev_build(&exe) {
        bail!(
            "{} is a dev build; rebuild with `bash scripts/build.sh` instead of `boiler update`",
            exe.display()
        );
    }
    if cfg!(windows) {
        bail!("boiler cannot replace its own running .exe on Windows; update from PowerShell with: irm https://boiler.sh/install.ps1 | iex");
    }
    if exe.to_string_lossy().contains("/Cellar/") {
        bail!("boiler was installed with Homebrew; update with: brew upgrade boiler && boiler setup --auto");
    }
    let dir = exe
        .parent()
        .ok_or_else(|| anyhow!("no parent directory for {}", exe.display()))?;
    let repo = crate::setup::release_repo();
    let url = format!("https://github.com/{repo}/releases/latest/download/install.sh");
    let script = crate::setup::fetch_curl_text(&url, false)?;
    // `sh -c` keeps the terminal on stdin; the installer verifies the CLI and runs `setup --auto`.
    let status = Command::new("sh")
        .arg("-c")
        .arg(&script)
        .env("BOILER_INSTALL_DIR", dir)
        .env("BOILER_REPO", &repo)
        .status()
        .context("failed to run sh")?;
    Ok(status.code().unwrap_or(1))
}

pub fn cmd_update(args: &[String]) -> Result<()> {
    if let Some(a) = args.first() {
        bail!("Unknown argument for `boiler update`: {a}");
    }
    // Asked before the update: afterwards Linux calls the running file "boiler (deleted)".
    let exe = exe_path()?;
    match self_update()? {
        0 => {
            if let Some(notice) = old_servers(&exe) {
                println!("{notice}");
            }
            Ok(())
        }
        code => std::process::exit(code),
    }
}

/// One line for `boiler doctor` when the last check saw a newer release (never touches the network).
pub fn doctor_notice() -> Option<String> {
    let tag = load_state(&crate::setup::default_setup_dest().ok()?).latest?;
    is_newer(&tag, CURRENT).then(|| {
        format!(
            "update: boiler {} is available (this is {CURRENT}); run `boiler update`",
            tag.trim_start_matches('v')
        )
    })
}

/// `[[days-]hours:]minutes:seconds` of `ps -o etime`, in seconds.
#[cfg(unix)]
fn parse_etime(s: &str) -> Option<u64> {
    let (days, clock) = s.split_once('-').unwrap_or(("0", s));
    let secs = clock
        .split(':')
        .try_fold(0, |t, part| Some(t * 60 + part.parse::<u64>().ok()?))?;
    Some(days.parse::<u64>().ok()? * DAY + secs)
}

/// True when the command line `<program> mcp` starts a binary next to `exe`.
#[cfg(unix)]
fn is_server_of(command: &str, exe: &Path) -> bool {
    let Some(program) = command.trim_end().strip_suffix(" mcp") else {
        return false;
    };
    let named = |p: &Path| {
        matches!(
            p.file_name().and_then(|n| n.to_str()),
            Some("boiler" | "boil" | "bl")
        )
    };
    let program = Path::new(program);
    if !named(program) {
        return false;
    }
    let path = if program.is_absolute() {
        Some(program.to_path_buf())
    } else {
        env::var_os("PATH").and_then(|path| {
            env::split_paths(&path)
                .map(|d| d.join(program))
                .find(|p| p.is_file())
        })
    };
    path.and_then(|p| fs::canonicalize(p).ok())
        .is_some_and(|p| named(&p) && p.parent() == exe.parent())
}

#[cfg(unix)]
fn working_dir(pid: &str) -> Option<String> {
    if cfg!(target_os = "linux") {
        let dir = fs::read_link(format!("/proc/{pid}/cwd")).ok()?;
        return Some(dir.to_string_lossy().into_owned());
    }
    let out = Command::new("lsof")
        .args(["-a", "-p", pid, "-d", "cwd", "-Fn"])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix('n').map(str::to_string))
}

/// Names the `boiler mcp` servers that started before `exe` was installed: they keep the old
/// version until their assistant session restarts.
#[cfg(unix)]
pub fn old_servers(exe: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let exe = fs::canonicalize(exe).ok()?;
    // The change time, because a package manager can keep the build time as modification time.
    let installed = u64::try_from(fs::metadata(&exe).ok()?.ctime()).ok()?;
    let out = Command::new("ps")
        .args(["-axww", "-o", "pid=,etime=,args="])
        .output()
        .ok()?;
    let now = now_secs();
    let mut found = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Some((pid, rest)) = line.trim_start().split_once(' ') else {
            continue;
        };
        let Some((etime, command)) = rest.trim_start().split_once(' ') else {
            continue;
        };
        let old = parse_etime(etime).is_some_and(|age| now.saturating_sub(age) < installed);
        if old && is_server_of(command.trim_start(), &exe) {
            let dir = working_dir(pid).map_or(String::new(), |d| format!(" in {d}"));
            found.push(format!("\n  pid {pid}{dir}"));
        }
    }
    (!found.is_empty()).then(|| {
        format!(
            "mcp: these servers still run an older boiler. Restart the assistant session that uses them:{}",
            found.concat()
        )
    })
}

/// Windows does not let an installer replace a running .exe, so there is no old server to find.
#[cfg(not(unix))]
pub fn old_servers(_exe: &Path) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_version_and_tag_parsing() {
        assert_eq!(parse_version("v0.1.10"), Some((0, 1, 10)));
        assert_eq!(parse_version("0.1.1\n"), Some((0, 1, 1)));
        assert_eq!(parse_version("v0.2.0-rc1"), None);
        assert_eq!(parse_version("v1.2"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert!(is_newer("v0.1.10", "0.1.9"));
        assert!(!is_newer("v0.1.1", "0.1.1"));
        assert!(!is_newer("v0.1.0", "0.1.1"));
        assert!(!is_newer("nightly", "0.1.1"));
        assert_eq!(
            tag_from_redirect("https://github.com/o/r/releases/tag/v1.2.3"),
            Some("v1.2.3".to_string())
        );
        assert_eq!(tag_from_redirect(""), None);
        assert_eq!(tag_from_redirect("https://github.com/o/r/releases"), None);
        assert_eq!(
            tag_from_redirect("https://github.com/o/r/releases/tag/latest"),
            None
        );
    }

    #[cfg(unix)]
    #[test]
    fn test_parse_etime() {
        assert_eq!(parse_etime("00:07"), Some(7));
        assert_eq!(parse_etime("05:47:12"), Some(5 * 3600 + 47 * 60 + 12));
        assert_eq!(parse_etime("2-00:00:01"), Some(2 * DAY + 1));
        assert_eq!(parse_etime("ELAPSED"), None);
    }

    #[test]
    fn test_allowed() {
        assert!(allowed("run", true, false, false));
        assert!(!allowed("run", false, false, false));
        assert!(!allowed("run", true, true, false));
        assert!(!allowed("run", true, false, true));
        for sub in QUIET_SUBCOMMANDS {
            assert!(!allowed(sub, true, false, false), "{sub}");
        }
        assert!(is_dev_build(Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../target/release/boiler"
        ))));
        assert!(!is_dev_build(Path::new("/usr/local/bin/boiler")));
    }

    #[test]
    fn test_decide() {
        let now = 10 * DAY;
        let fresh = State {
            checked_at: now - 60,
            ..State::default()
        };
        assert_eq!(
            decide(&State::default(), now, "0.1.1", false),
            Action::Nothing
        );
        assert_eq!(
            decide(&State::default(), now, "0.1.1", true),
            Action::StartCheck
        );
        assert_eq!(decide(&fresh, now, "0.1.1", true), Action::Nothing);

        let newer = State {
            latest: Some("v0.2.0".to_string()),
            ..fresh.clone()
        };
        assert_eq!(
            decide(&newer, now, "0.1.1", true),
            Action::Prompt("v0.2.0".to_string())
        );
        assert_eq!(decide(&newer, now, "0.2.0", true), Action::Nothing);
        assert_eq!(decide(&newer, now, "0.1.1", false), Action::Nothing);

        let declined = State {
            declined_at: now - 60,
            ..newer.clone()
        };
        assert_eq!(decide(&declined, now, "0.1.1", true), Action::Nothing);
        assert_eq!(
            decide(&declined, now + DAY, "0.1.1", true),
            Action::Prompt("v0.2.0".to_string())
        );
        // Declined but the daily check is due: refresh the tag, do not ask.
        let declined_stale = State {
            checked_at: now - 2 * DAY,
            ..declined
        };
        assert_eq!(
            decide(&declined_stale, now, "0.1.1", true),
            Action::StartCheck
        );
    }
}
