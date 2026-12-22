use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

fn claude_dir() -> PathBuf {
    let home = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE"));
    home.map_or_else(|| PathBuf::from("."), PathBuf::from)
        .join(".claude")
}

/// The path of this program to write into a configuration. Homebrew keeps each version in its own
/// `Cellar` folder and removes it at an upgrade, so its link in `bin` is used.
pub fn registered_exe() -> PathBuf {
    let exe = env::current_exe().unwrap_or_else(|_| PathBuf::from("boiler"));
    let link = brew_link(&exe).filter(|p| p.exists());
    link.unwrap_or(exe)
}

fn brew_link(exe: &Path) -> Option<PathBuf> {
    let cellar = exe
        .ancestors()
        .find(|a| a.file_name().is_some_and(|n| n == "Cellar"))?;
    Some(cellar.parent()?.join("bin").join(exe.file_name()?))
}

/// The hooks that boiler can add to Claude Code: the subcommand of `boiler hook` that each calls.
const REWRITE: &str = "rewrite";
const TIP: &str = "tip";

/// Which boiler hook a hook command is: `/path/to/boiler hook <subcommand>`, and nothing else, so
/// that a hook of the user is never taken for one of boiler.
fn boiler_hook_kind(cmd: &str) -> Option<&'static str> {
    let kind = [REWRITE, TIP]
        .into_iter()
        .find(|k| cmd.trim().ends_with(&format!(" hook {k}")))?;
    let exe = cmd
        .trim()
        .strip_suffix(kind)?
        .trim_end()
        .strip_suffix("hook")?;
    let exe = exe.trim().trim_matches(['\'', '"']);
    let name = exe.rsplit(['/', '\\']).next()?;
    let name = name.strip_suffix(".exe").unwrap_or(name);
    matches!(name, "boiler" | "boil" | "bl").then_some(kind)
}

fn read_settings_json(path: &Path) -> Result<Value> {
    if !path.is_file() {
        return Ok(json!({}));
    }
    let raw =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str(trimmed).with_context(|| format!("invalid JSON in {}", path.display()))
}

fn hook_commands(entry: &Value) -> impl Iterator<Item = &str> {
    let hooks = entry["hooks"].as_array().into_iter().flatten();
    hooks.map(|h| h["command"].as_str().unwrap_or("(no command)"))
}

/// What the settings have for shell commands: the boiler hooks, and the hooks of other tools.
fn bash_hooks(settings: &Value) -> (Vec<&'static str>, Vec<String>) {
    let (mut own, mut others) = (Vec::new(), Vec::new());
    let entries = settings["hooks"]["PreToolUse"].as_array();
    for entry in entries.into_iter().flatten() {
        let matcher = entry["matcher"].as_str().unwrap_or("");
        // A matcher that is no valid pattern counts, to be on the safe side.
        let sees_bash = matches!(matcher, "" | "*")
            || regex::Regex::new(&format!("^(?:{matcher})$"))
                .map_or(true, |re| re.is_match("Bash"));
        for cmd in hook_commands(entry) {
            match boiler_hook_kind(cmd) {
                Some(kind) => own.push(kind),
                None if sees_bash => others.push(cmd.to_string()),
                None => {}
            }
        }
    }
    (own, others)
}

/// The start of a hook command, for a message.
fn short(cmd: &str) -> String {
    let line = cmd.lines().next().unwrap_or("");
    let cut: String = line.chars().take(60).collect();
    if cut.len() < cmd.len() {
        format!("{cut}...")
    } else {
        cut
    }
}

fn shell_quote_exe(p: &Path) -> String {
    let s = p.to_string_lossy();
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-'))
    {
        s.into_owned()
    } else {
        format!("'{}'", s.replace('\'', "'\"'\"'"))
    }
}

fn should_rewrite_command(cmd: &str) -> bool {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.contains('\n')
        || trimmed.contains('|')
        || trimmed.contains("&&")
        || trimmed.contains("||")
        || trimmed.contains(';')
        || trimmed.contains('>')
        || trimmed.contains('<')
        || trimmed.contains('`')
        || trimmed.contains("$(")
    {
        return false;
    }

    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.is_empty() {
        return false;
    }
    let first_base = Path::new(parts[0])
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(parts[0]);
    if matches!(first_base, "rtk" | "boiler" | "boil" | "bl") {
        return false;
    }

    // Same program and subcommand `boiler exec` filters on, looking through `uv run`, `npx`, `git -C`...
    let argv: Vec<String> = parts.iter().map(|p| p.to_string()).collect();
    let inner = crate::compact::filter_argv(&argv);
    let base = crate::compact::basename(&inner[0]);
    let sub = crate::compact::subcommand(base, &inner[1..]);
    match base {
        "git" => matches!(sub, "status" | "diff" | "log"),
        "cargo" => matches!(sub, "test" | "build" | "check" | "clippy"),
        "npm" | "pnpm" => matches!(sub, "test" | "run"),
        "pytest" | "vitest" | "jest" | "ls" => true,
        _ => false,
    }
}

fn rewrite_pre_tool_use_payload(input: &str, boiler_exe: &Path) -> Option<String> {
    let v: Value = serde_json::from_str(input).ok()?;
    let tool = v.get("tool_name").and_then(|s| s.as_str()).unwrap_or("");
    if tool != "Bash" {
        return None;
    }
    let cmd = v
        .get("tool_input")
        .and_then(|ti| ti.get("command"))
        .and_then(|c| c.as_str())?
        .trim();
    if !should_rewrite_command(cmd) {
        return None;
    }
    // The answer replaces the whole input, so `timeout` and the other fields go back too.
    let mut updated = v["tool_input"].clone();
    updated["command"] = json!(format!("{} exec -- {cmd}", shell_quote_exe(boiler_exe)));
    let out = json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "updatedInput": updated
        }
    });
    serde_json::to_string(&out).ok()
}

#[derive(Default)]
struct HookFlags {
    json: bool,
    force: bool,
    tips: bool,
    settings: Option<PathBuf>,
    since: Option<u64>,
}

fn parse_hook_flags(args: &[String]) -> Result<HookFlags> {
    let mut flags = HookFlags::default();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = || {
            rest.next()
                .ok_or_else(|| anyhow!("missing value after {arg}"))
        };
        match arg.as_str() {
            "--json" => flags.json = true,
            "--force" => flags.force = true,
            "--tips" => flags.tips = true,
            "--settings" => flags.settings = Some(PathBuf::from(value()?)),
            "--since" => {
                flags.since = Some(crate::compact::parse_since_duration_secs(value()?)?);
            }
            other => bail!("Unknown flag for `boiler hook`: {other}"),
        }
    }
    Ok(flags)
}

/// Remove the boiler hooks of these kinds and nothing else: other hooks stay, also in the same
/// group. Says whether there was one.
fn remove_boiler_hooks(root: &mut Value, kinds: &[&str]) -> bool {
    let Some(entries) = root
        .get_mut("hooks")
        .and_then(|h| h.get_mut("PreToolUse"))
        .and_then(Value::as_array_mut)
    else {
        return false;
    };
    let mut removed = false;
    entries.retain_mut(|entry| {
        let Some(hooks) = entry.get_mut("hooks").and_then(Value::as_array_mut) else {
            return true;
        };
        let before = hooks.len();
        hooks.retain(|h| {
            let kind = h["command"].as_str().and_then(boiler_hook_kind);
            !kind.is_some_and(|k| kinds.contains(&k))
        });
        let changed = hooks.len() != before;
        removed |= changed;
        !(changed && hooks.is_empty())
    });
    removed
}

/// Replace a configuration file in one step, because a running assistant can read it at any time.
/// A link stays a link, and the permissions stay the same.
fn write_config(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut new = target.clone().into_os_string();
    new.push(format!(".boiler-{}", std::process::id()));
    let new = PathBuf::from(new);
    let write = || -> std::io::Result<()> {
        fs::write(&new, "")?;
        if let Ok(meta) = fs::metadata(&target) {
            fs::set_permissions(&new, meta.permissions())?;
        }
        fs::write(&new, text)?;
        fs::rename(&new, &target)
    };
    write().map_err(|e| {
        let _ = fs::remove_file(&new);
        anyhow!("failed to write {}: {e}", path.display())
    })
}

fn write_settings(path: &Path, root: &Value) -> Result<()> {
    write_config(path, &(serde_json::to_string_pretty(root)? + "\n"))
}

/// Add the boiler hook `kind`. The tip hook only adds text, so it works next to every other hook.
/// The rewrite hook changes the command: when another hook sees shell commands too, only one of
/// two changes can win, so boiler leaves the work to that hook unless `force` is set. The error
/// value of the inner result is the reason.
fn install_hook_into(
    settings_path: &Path,
    kind: &str,
    force: bool,
    exe: &Path,
) -> Result<std::result::Result<(), String>> {
    let mut root = read_settings_json(settings_path)?;
    let (_, others) = bash_hooks(&root);
    if kind == REWRITE && !force && !others.is_empty() {
        let names: Vec<String> = others.iter().map(|c| format!("`{}`", short(c))).collect();
        return Ok(Err(format!(
            "not installed: {} already handles shell commands, and two hooks that change the same command can clash. Nothing was changed. `boiler hook install --tips` works next to every hook. Pass --force to install this one anyway.",
            names.join(", ")
        )));
    }
    remove_boiler_hooks(&mut root, &[kind]);
    let root_obj = root
        .as_object_mut()
        .ok_or_else(|| anyhow!("{} root must be a JSON object", settings_path.display()))?;
    let hooks_val = root_obj.entry("hooks").or_insert_with(|| json!({}));
    let hooks_obj = hooks_val.as_object_mut().ok_or_else(|| {
        anyhow!(
            "`hooks` in {} must be a JSON object",
            settings_path.display()
        )
    })?;
    hooks_obj
        .entry("PreToolUse")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or_else(|| anyhow!("`hooks.PreToolUse` must be an array"))?
        .push(json!({
            "matcher": "Bash",
            "hooks": [{
                "type": "command",
                "command": format!("{} hook {kind}", shell_quote_exe(exe))
            }]
        }));
    write_settings(settings_path, &root)?;
    Ok(Ok(()))
}

fn uninstall_hook_from(settings_path: &Path, kinds: &[&str]) -> Result<bool> {
    if !settings_path.is_file() {
        return Ok(false);
    }
    let mut root = read_settings_json(settings_path)?;
    let removed = remove_boiler_hooks(&mut root, kinds);
    if removed {
        write_settings(settings_path, &root)?;
    }
    Ok(removed)
}

const EMBEDDED_SKILL_MD: &str = include_str!("../../../plugin/skills/boiler/SKILL.md");

fn merge_mcp_json(path: &Path, boiler_bin: &Path, dry_run: bool) -> Result<&'static str> {
    let mut root = read_settings_json(path)?;
    let old = &root["mcpServers"]["boiler"];
    // Only the program and its arguments are ours: `env` and other fields of the user stay.
    let mut entry = if old.is_object() {
        old.clone()
    } else {
        json!({})
    };
    entry["command"] = json!(boiler_bin.to_string_lossy());
    let is_server = |a: &Value| a.as_array().is_some_and(|a| a.contains(&json!("mcp")));
    if !is_server(&entry["args"]) {
        entry["args"] = json!(["mcp"]);
    }
    if *old == entry {
        return Ok("unchanged");
    }
    if dry_run {
        return Ok("would_update");
    }
    let root_obj = root
        .as_object_mut()
        .ok_or_else(|| anyhow!("{} root must be a JSON object", path.display()))?;
    let servers = root_obj
        .entry("mcpServers")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| anyhow!("`mcpServers` in {} must be a JSON object", path.display()))?;
    servers.insert("boiler".to_string(), entry);
    write_settings(path, &root)?;
    Ok("updated")
}

fn ensure_codex_mcp_toml(path: &Path, boiler_bin: &Path, dry_run: bool) -> Result<&'static str> {
    let existing = if path.is_file() {
        fs::read_to_string(path)?
    } else {
        String::new()
    };
    if existing.contains("[mcp_servers.boiler]") {
        return Ok("unchanged");
    }
    if dry_run {
        return Ok("would_update");
    }
    let mut next = existing;
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    if !next.is_empty() {
        next.push('\n');
    }
    let escaped_bin = boiler_bin
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    next.push_str(&format!(
        "[mcp_servers.boiler]\ncommand = \"{escaped_bin}\"\nargs = [\"mcp\"]\n"
    ));
    write_config(path, &next)?;
    Ok("updated")
}

/// Where `init --agents` and `scripts/install-plugin.sh` put the skill, below the home folder.
const SKILL_FILES: [&str; 6] = [
    ".claude/skills/boiler/SKILL.md",
    ".agents/skills/boiler/SKILL.md",
    ".cursor/skills/boiler/SKILL.md",
    ".codex/skills/boiler/SKILL.md",
    ".gemini/config/plugins/boiler/skills/boiler/SKILL.md",
    ".gemini/skills/boiler/SKILL.md",
];

/// Write the skill of this version. An older or edited text is kept as `SKILL.md.old`. A link is
/// left alone, because its target belongs to somebody else, for example a source checkout.
fn ensure_skill_file(path: &Path, dry_run: bool) -> Result<&'static str> {
    let old = fs::read_to_string(path).ok();
    if old.as_deref() == Some(EMBEDDED_SKILL_MD) {
        return Ok("unchanged");
    }
    if [Some(path), path.parent()]
        .into_iter()
        .flatten()
        .any(Path::is_symlink)
    {
        return Ok("linked");
    }
    if dry_run {
        return Ok(if old.is_some() {
            "would_update"
        } else {
            "would_create"
        });
    }
    if let Some(old) = &old {
        write_config(&path.with_file_name("SKILL.md.old"), old)?;
    }
    write_config(path, EMBEDDED_SKILL_MD)?;
    Ok(if old.is_some() { "updated" } else { "written" })
}

/// Bring the skill files that exist to this version, after an update. It adds nothing new and does
/// not touch a server entry or a hook: these name a path that stays the same.
pub fn refresh_skills(home: &Path) -> Vec<String> {
    SKILL_FILES
        .iter()
        .map(|f| home.join(f))
        .filter(|p| p.is_file())
        .map(|p| match ensure_skill_file(&p, false) {
            Ok("updated") => format!(
                "Updated {} (the text before is in SKILL.md.old)",
                p.display()
            ),
            Ok("linked") => format!("Left {} as it is: it is a link", p.display()),
            Ok(_) => format!("{} is up to date", p.display()),
            Err(e) => format!("Could not update {}: {e:#}", p.display()),
        })
        .collect()
}

/// Auto-detect (when `targets` is empty) or configure selected AI agents (`claude`, `cursor`, `codex`, `antigravity`, `gemini`).
pub fn init_agents_in(
    home: &Path,
    boiler_bin: &Path,
    targets: &[String],
    dry_run: bool,
) -> Result<Value> {
    let selected: Vec<&str> = if targets.is_empty() {
        let mut auto = Vec::new();
        if home.join(".claude").is_dir() || home.join(".claude.json").is_file() {
            auto.push("claude");
        }
        if home.join(".cursor").is_dir() {
            auto.push("cursor");
        }
        if home.join(".codex").is_dir() {
            auto.push("codex");
        }
        if home.join(".gemini/antigravity").is_dir() || home.join(".gemini/config").is_dir() {
            auto.push("antigravity");
        }
        if home.join(".gemini").is_dir() {
            auto.push("gemini");
        }
        auto
    } else {
        let mut out = Vec::new();
        for t in targets {
            let name = match t.trim().to_ascii_lowercase().as_str() {
                "claude" => "claude",
                "cursor" => "cursor",
                "codex" => "codex",
                "antigravity" => "antigravity",
                "gemini" => "gemini",
                other => bail!("unknown agent target `{other}` (expected claude, cursor, codex, antigravity, gemini)"),
            };
            if !out.contains(&name) {
                out.push(name);
            }
        }
        out
    };

    let mut actions = Vec::new();

    for agent in selected {
        match agent {
            "claude" => {
                let mcp_path = home.join(".claude.json");
                let skill_path = home.join(".claude/skills/boiler/SKILL.md");
                let settings_path = home.join(".claude/settings.json");
                let mcp_st = merge_mcp_json(&mcp_path, boiler_bin, dry_run)?;
                let skill_st = ensure_skill_file(&skill_path, dry_run)?;
                let settings = read_settings_json(&settings_path)?;
                let (own, others) = bash_hooks(&settings);
                let hook_st = if own.contains(&REWRITE) {
                    "unchanged"
                } else if !others.is_empty() {
                    "skipped_other_hook"
                } else if dry_run {
                    "would_install_hook"
                } else {
                    match install_hook_into(&settings_path, REWRITE, false, boiler_bin)? {
                        Ok(()) => "installed",
                        Err(_) => "skipped_other_hook",
                    }
                };
                actions.push(json!({
                    "agent": "claude",
                    "mcp_config": mcp_path.display().to_string(),
                    "mcp_status": mcp_st,
                    "skill_path": skill_path.display().to_string(),
                    "skill_status": skill_st,
                    "hook_status": hook_st,
                }));
            }
            "cursor" => {
                let mcp_path = home.join(".cursor/mcp.json");
                let skill_path = home.join(".cursor/skills/boiler/SKILL.md");
                actions.push(json!({
                    "agent": "cursor",
                    "mcp_config": mcp_path.display().to_string(),
                    "mcp_status": merge_mcp_json(&mcp_path, boiler_bin, dry_run)?,
                    "skill_path": skill_path.display().to_string(),
                    "skill_status": ensure_skill_file(&skill_path, dry_run)?,
                }));
            }
            "codex" => {
                let cfg_path = home.join(".codex/config.toml");
                let skill_path = home.join(".codex/skills/boiler/SKILL.md");
                actions.push(json!({
                    "agent": "codex",
                    "mcp_config": cfg_path.display().to_string(),
                    "mcp_status": ensure_codex_mcp_toml(&cfg_path, boiler_bin, dry_run)?,
                    "skill_path": skill_path.display().to_string(),
                    "skill_status": ensure_skill_file(&skill_path, dry_run)?,
                }));
            }
            "antigravity" => {
                let mcp_path = home.join(".gemini/antigravity/mcp_config.json");
                let skill_path = home.join(".gemini/config/plugins/boiler/skills/boiler/SKILL.md");
                actions.push(json!({
                    "agent": "antigravity",
                    "mcp_config": mcp_path.display().to_string(),
                    "mcp_status": merge_mcp_json(&mcp_path, boiler_bin, dry_run)?,
                    "skill_path": skill_path.display().to_string(),
                    "skill_status": ensure_skill_file(&skill_path, dry_run)?,
                }));
            }
            "gemini" => {
                let mcp_path = home.join(".gemini/settings.json");
                let skill_path = home.join(".gemini/skills/boiler/SKILL.md");
                actions.push(json!({
                    "agent": "gemini",
                    "mcp_config": mcp_path.display().to_string(),
                    "mcp_status": merge_mcp_json(&mcp_path, boiler_bin, dry_run)?,
                    "skill_path": skill_path.display().to_string(),
                    "skill_status": ensure_skill_file(&skill_path, dry_run)?,
                }));
            }
            _ => {}
        }
    }

    Ok(json!({
        "dry_run": dry_run,
        "boiler_bin": boiler_bin.display().to_string(),
        "agents": actions,
    }))
}

pub fn cmd_hook(args: &[String]) -> Result<()> {
    let sub = args.first().map(String::as_str).unwrap_or("status");
    if matches!(sub, REWRITE | TIP) {
        // Claude Code calls these. They answer or stay silent, and never fail.
        let mut buf = String::new();
        let _ = std::io::stdin().read_to_string(&mut buf);
        let exe = env::current_exe().unwrap_or_else(|_| PathBuf::from("boiler"));
        let answer = if sub == TIP {
            crate::inline::tip_payload(&buf)
        } else {
            rewrite_pre_tool_use_payload(&buf, &exe)
        };
        if let Some(json_out) = answer {
            println!("{json_out}");
        }
        return Ok(());
    }
    let flags = parse_hook_flags(args.get(1..).unwrap_or_default())?;
    let settings_path = flags
        .settings
        .clone()
        .unwrap_or_else(|| claude_dir().join("settings.json"));
    match sub {
        "status" => {
            let settings = read_settings_json(&settings_path)?;
            let (own, others) = bash_hooks(&settings);
            if flags.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "settings_path": settings_path.display().to_string(),
                        "boiler_hooked": own.contains(&REWRITE),
                        "tips_hooked": own.contains(&TIP),
                        "other_bash_hooks": others,
                    }))?
                );
            } else {
                println!(
                    "settings={} | boiler_hooked={} | tips_hooked={} | other_bash_hooks={}",
                    settings_path.display(),
                    own.contains(&REWRITE),
                    own.contains(&TIP),
                    others.len()
                );
                for cmd in &others {
                    println!("  {}", short(cmd));
                }
            }
        }
        "install" => {
            let kind = if flags.tips { TIP } else { REWRITE };
            match install_hook_into(&settings_path, kind, flags.force, &registered_exe())? {
                Ok(()) => println!(
                    "installed the Claude Code hook `boiler hook {kind}` in {}. New sessions use it.",
                    settings_path.display()
                ),
                Err(reason) => println!("{reason}"),
            }
        }
        "uninstall" => {
            let kinds: &[&str] = if flags.tips { &[TIP] } else { &[REWRITE, TIP] };
            if uninstall_hook_from(&settings_path, kinds)? {
                println!("removed Boiler hook from {}", settings_path.display());
            } else {
                println!("no Boiler hook present in {}", settings_path.display());
            }
        }
        "stats" => {
            let dir = env::var_os("CLAUDE_CONFIG_DIR")
                .map_or_else(claude_dir, PathBuf::from)
                .join("projects");
            let stats = crate::inline::session_stats(&dir, flags.since.unwrap_or(7 * 86_400))?;
            if flags.json {
                println!("{}", serde_json::to_string_pretty(&stats)?);
                return Ok(());
            }
            println!(
                "Claude Code sessions since {} UTC ({} files in {})",
                stats["since"].as_str().unwrap_or("?"),
                stats["files"],
                dir.display()
            );
            println!("day         inline scripts (python3/node/perl)  boiler calls  inline share");
            let mut total = stats["total"].clone();
            total["day"] = json!("total");
            for r in stats["by_day"].as_array().into_iter().flatten().chain([&total]) {
                let split = format!("({}/{}/{})", r["python3"], r["node"], r["perl"]);
                println!(
                    "{:<10}  {:>14} {:<20}  {:>12}  {:>11}%",
                    r["day"].as_str().unwrap_or("?"),
                    r["inline_scripts"].as_u64().unwrap_or(0),
                    split,
                    r["boiler_calls"].as_u64().unwrap_or(0),
                    r["inline_pct"].as_f64().unwrap_or(0.0),
                );
            }
            if stats["unread_files"] != 0 {
                println!("{} files could not be read", stats["unread_files"]);
            }
        }
        other => bail!(
            "Unknown hook subcommand: {other}. Expected status, install, uninstall, stats, rewrite or tip"
        ),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrite_skips_rtk_boiler_and_pipelines_and_rewrites_noisy_cmds() {
        let exe = Path::new("/usr/local/bin/boiler");
        let git_in = r#"{"tool_name":"Bash","tool_input":{"command":"git status -s"}}"#;
        let git_out = rewrite_pre_tool_use_payload(git_in, exe).unwrap();
        let v: Value = serde_json::from_str(&git_out).unwrap();
        assert_eq!(
            v["hookSpecificOutput"]["updatedInput"]["command"],
            "/usr/local/bin/boiler exec -- git status -s"
        );

        assert!(rewrite_pre_tool_use_payload(
            r#"{"tool_name":"Bash","tool_input":{"command":"rtk git status"}}"#,
            exe
        )
        .is_none());
        assert!(rewrite_pre_tool_use_payload(
            r#"{"tool_name":"Bash","tool_input":{"command":"boiler run script.rs"}}"#,
            exe
        )
        .is_none());
        assert!(rewrite_pre_tool_use_payload(
            r#"{"tool_name":"Bash","tool_input":{"command":"boil run script.rs"}}"#,
            exe
        )
        .is_none());
        assert!(rewrite_pre_tool_use_payload(
            r#"{"tool_name":"Bash","tool_input":{"command":"bl run script.rs"}}"#,
            exe
        )
        .is_none());
        assert!(rewrite_pre_tool_use_payload(
            r#"{"tool_name":"Bash","tool_input":{"command":"git diff | head -20"}}"#,
            exe
        )
        .is_none());
        assert!(rewrite_pre_tool_use_payload(
            r#"{"tool_name":"Bash","tool_input":{"command":"cargo test -p boiler_cli"}}"#,
            exe
        )
        .is_some());
        // Launchers and git global options are looked through to the real program.
        for cmd in [
            "uv run --with pytest pytest -v",
            "python3 -m pytest -q",
            "git -C ../repo log -n 5",
            "npx jest",
            "cargo +nightly test",
        ] {
            let payload = json!({"tool_name": "Bash", "tool_input": {"command": cmd}}).to_string();
            assert!(
                rewrite_pre_tool_use_payload(&payload, exe).is_some(),
                "{cmd}"
            );
        }
        assert!(rewrite_pre_tool_use_payload(
            r#"{"tool_name":"Bash","tool_input":{"command":"uv run python script.py"}}"#,
            exe
        )
        .is_none());
    }

    fn settings_file(name: &str, content: &Value) -> PathBuf {
        let dir = env::temp_dir().join(format!("boiler_hook_{name}_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        fs::write(&path, content.to_string()).unwrap();
        path
    }

    #[test]
    fn hooks_of_the_user_survive_install_and_uninstall() {
        let exe = Path::new("/bin/boiler");
        let hook = |cmd: &str| json!({"type": "command", "command": cmd});
        // One of them shares a group with a boiler hook, one has `bl` in its path.
        let before = json!({"model": "opus", "hooks": {
            "Stop": [{"hooks": [hook("stop.sh")]}],
            "PreToolUse": [
                {"matcher": "Bash", "hooks": [hook("guard.sh"), hook("/old/boil hook rewrite")]},
                {"matcher": "Bash", "hooks": [hook("/opt/public/rtk hook rewrite")]},
                {"matcher": "Edit", "hooks": []},
                {"matcher": "Edit", "hooks": [hook("'/a b/boiler' hook tip")]}
            ]
        }});
        let after = json!({"model": "opus", "hooks": {
            "Stop": [{"hooks": [hook("stop.sh")]}],
            "PreToolUse": [
                {"matcher": "Bash", "hooks": [hook("guard.sh")]},
                {"matcher": "Bash", "hooks": [hook("/opt/public/rtk hook rewrite")]},
                {"matcher": "Edit", "hooks": []}
            ]
        }});
        let path = settings_file("survive", &before);
        assert!(uninstall_hook_from(&path, &[REWRITE, TIP]).unwrap());
        assert_eq!(read_settings_json(&path).unwrap(), after);
        assert!(!uninstall_hook_from(&path, &[REWRITE, TIP]).unwrap());

        // Two installs add one hook, and the uninstall gives the same file again.
        for _ in 0..2 {
            install_hook_into(&path, TIP, false, exe).unwrap().unwrap();
        }
        let v = read_settings_json(&path).unwrap();
        assert_eq!(v["hooks"]["PreToolUse"].as_array().unwrap().len(), 4);
        assert_eq!(bash_hooks(&v).0, [TIP]);
        assert_eq!(
            bash_hooks(&v).1,
            ["guard.sh", "/opt/public/rtk hook rewrite"]
        );
        assert!(!uninstall_hook_from(&path, &[REWRITE]).unwrap());
        assert!(uninstall_hook_from(&path, &[TIP]).unwrap());
        assert_eq!(read_settings_json(&path).unwrap(), after);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn the_rewrite_hook_steps_back_for_any_other_bash_hook() {
        let exe = Path::new("/bin/boiler");
        for (matcher, clash) in [
            (json!("Bash"), true),
            (json!("Edit|Bash"), true),
            (json!("*"), true),
            (json!(""), true),
            (Value::Null, true),
            (json!("Ba(sh"), true),
            (json!("Edit"), false),
            (json!("BashOutput"), false),
        ] {
            let entry =
                json!({"matcher": matcher, "hooks": [{"type": "command", "command": "x.sh"}]});
            let before = json!({"hooks": {"PreToolUse": [entry]}});
            let path = settings_file("clash", &before);
            let done = install_hook_into(&path, REWRITE, false, exe).unwrap();
            assert_eq!(done.is_err(), clash, "{matcher}");
            if let Err(reason) = done {
                assert!(reason.contains("`x.sh`"), "{reason}");
                assert_eq!(read_settings_json(&path).unwrap(), before);
                install_hook_into(&path, REWRITE, true, exe)
                    .unwrap()
                    .unwrap();
            }
            let v = read_settings_json(&path).unwrap();
            assert_eq!(
                v["hooks"]["PreToolUse"][0],
                before["hooks"]["PreToolUse"][0]
            );
            assert_eq!(bash_hooks(&v).0, [REWRITE]);
            let _ = fs::remove_dir_all(path.parent().unwrap());
        }
    }

    #[test]
    fn only_a_call_of_boiler_is_a_boiler_hook() {
        for (cmd, kind) in [
            ("/usr/local/bin/boiler hook rewrite", Some(REWRITE)),
            ("bl hook tip", Some(TIP)),
            ("'/Users/a b/boiler' hook rewrite", Some(REWRITE)),
            (r"C:\bin\boiler.exe hook tip", Some(TIP)),
            ("rtk hook rewrite", None),
            ("/opt/public/rtk hook rewrite", None),
            ("/opt/boiler/other hook rewrite", None),
            ("boiler hook rewrite-mine", None),
            ("boiler exec -- x", None),
        ] {
            assert_eq!(boiler_hook_kind(cmd), kind, "{cmd}");
        }
    }

    #[test]
    fn init_keeps_what_the_user_wrote() {
        let home = env::temp_dir().join(format!("boiler_init_keep_{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join(".claude/skills/boiler")).unwrap();
        let (mcp, skill) = (home.join(".claude.json"), home.join(SKILL_FILES[0]));
        let server =
            json!({"type": "stdio", "command": "/old/boiler", "args": ["mcp"], "env": {"A": "1"}});
        fs::write(
            &mcp,
            json!({"n": 1, "mcpServers": {"boiler": server}}).to_string(),
        )
        .unwrap();
        fs::write(&skill, "my edit").unwrap();
        let guard = json!({"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "guard.sh"}]}]}});
        let settings = home.join(".claude/settings.json");
        fs::write(&settings, guard.to_string()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&mcp, fs::Permissions::from_mode(0o600)).unwrap();
        }

        let claude = ["claude".to_string()];
        let done = init_agents_in(&home, Path::new("/new/boiler"), &claude, false).unwrap();
        let agent = &done["agents"][0];
        assert_eq!(agent["mcp_status"], "updated");
        assert_eq!(agent["skill_status"], "updated");
        assert_eq!(agent["hook_status"], "skipped_other_hook");
        assert_eq!(read_settings_json(&settings).unwrap(), guard);
        assert_eq!(
            read_settings_json(&mcp).unwrap(),
            json!({"n": 1, "mcpServers": {"boiler":
                {"type": "stdio", "command": "/new/boiler", "args": ["mcp"], "env": {"A": "1"}}}})
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&mcp).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let old = skill.with_file_name("SKILL.md.old");
        assert_eq!(fs::read_to_string(&old).unwrap(), "my edit");
        // No temporary file stays.
        assert_eq!(fs::read_dir(&home).unwrap().count(), 2);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn refresh_updates_only_skills_that_exist() {
        let home = env::temp_dir().join(format!("boiler_refresh_{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join(".claude/skills/boiler")).unwrap();
        fs::create_dir_all(home.join(".cursor")).unwrap();
        assert!(refresh_skills(&home).is_empty());
        let skill = home.join(SKILL_FILES[0]);
        fs::write(&skill, "old version").unwrap();
        assert!(refresh_skills(&home)[0].starts_with("Updated"));
        assert_eq!(fs::read_to_string(&skill).unwrap(), EMBEDDED_SKILL_MD);
        assert!(refresh_skills(&home)[0].ends_with("is up to date"));
        assert!(!home.join(".cursor/skills").exists() && !home.join(".claude.json").exists());
        // The target of a link is not ours.
        #[cfg(unix)]
        for linked_dir in [false, true] {
            let source = home.join("checkout");
            fs::create_dir_all(&source).unwrap();
            fs::write(source.join("SKILL.md"), "source").unwrap();
            fs::remove_dir_all(skill.parent().unwrap()).unwrap();
            if linked_dir {
                std::os::unix::fs::symlink(&source, skill.parent().unwrap()).unwrap();
            } else {
                fs::create_dir_all(skill.parent().unwrap()).unwrap();
                std::os::unix::fs::symlink(source.join("SKILL.md"), &skill).unwrap();
            }
            assert!(refresh_skills(&home)[0].contains("it is a link"));
            assert_eq!(
                fs::read_to_string(source.join("SKILL.md")).unwrap(),
                "source"
            );
            assert_eq!(fs::read_dir(&source).unwrap().count(), 1);
            if linked_dir {
                fs::remove_file(skill.parent().unwrap()).unwrap();
            }
        }
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn homebrew_paths_have_no_version() {
        let link = brew_link(Path::new(
            "/home/linuxbrew/.linuxbrew/Cellar/boiler/0.3.3/bin/boiler",
        ));
        assert_eq!(
            link.unwrap(),
            Path::new("/home/linuxbrew/.linuxbrew/bin/boiler")
        );
        assert_eq!(brew_link(Path::new("/usr/local/bin/boiler")), None);
    }

    #[test]
    fn rewrite_keeps_the_other_fields_of_the_call() {
        let input = json!({"tool_name": "Bash", "tool_input":
            {"command": "git status", "timeout": 5000, "run_in_background": true}});
        let out = rewrite_pre_tool_use_payload(&input.to_string(), Path::new("/b/boiler")).unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(
            v["hookSpecificOutput"]["updatedInput"],
            json!({"command": "/b/boiler exec -- git status", "timeout": 5000, "run_in_background": true})
        );
    }

    #[test]
    fn init_agents_respects_dry_run_merges_mcp_and_is_idempotent() {
        let home = PathBuf::from(format!(
            "/tmp/boiler_init_agents_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join(".cursor")).unwrap();
        fs::create_dir_all(home.join(".codex")).unwrap();
        fs::write(
            home.join(".cursor/mcp.json"),
            r#"{"mcpServers":{"other":{"command":"other-bin"}}}"#,
        )
        .unwrap();

        let bin = Path::new("/usr/local/bin/boiler");
        let dry = init_agents_in(&home, bin, &[], true).unwrap();
        assert_eq!(dry["dry_run"], true);
        let dry_agents = dry["agents"].as_array().unwrap();
        assert_eq!(dry_agents.len(), 2);
        assert!(!home.join(".cursor/skills/boiler/SKILL.md").exists());

        let applied = init_agents_in(&home, bin, &[], false).unwrap();
        assert_eq!(applied["dry_run"], false);
        let cursor_cfg = read_settings_json(&home.join(".cursor/mcp.json")).unwrap();
        assert_eq!(cursor_cfg["mcpServers"]["other"]["command"], "other-bin");
        assert_eq!(
            cursor_cfg["mcpServers"]["boiler"]["command"],
            "/usr/local/bin/boiler"
        );
        assert!(home.join(".cursor/skills/boiler/SKILL.md").is_file());
        assert!(fs::read_to_string(home.join(".codex/config.toml"))
            .unwrap()
            .contains("[mcp_servers.boiler]"));

        // Second pass should be idempotent ("unchanged")
        let again = init_agents_in(&home, bin, &["cursor".to_string()], false).unwrap();
        assert_eq!(again["agents"][0]["mcp_status"], "unchanged");
        assert_eq!(again["agents"][0]["skill_status"], "unchanged");

        let _ = fs::remove_dir_all(&home);
    }
}
