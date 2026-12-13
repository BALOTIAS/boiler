use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

fn default_claude_settings_path() -> PathBuf {
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".claude").join("settings.json")
}

fn default_antigravity_rtk_hooks_path() -> PathBuf {
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".gemini")
        .join("config")
        .join("plugins")
        .join("rtk")
        .join("hooks.json")
}

fn find_binary_on_path(bin_name: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(bin_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn command_mentions_rtk(cmd: &str) -> bool {
    let trimmed = cmd.trim();
    trimmed == "rtk"
        || trimmed.starts_with("rtk ")
        || trimmed.contains("/rtk ")
        || trimmed.ends_with("/rtk")
        || trimmed.contains(" rtk ")
}

fn command_mentions_boiler_hook(cmd: &str) -> bool {
    cmd.contains("hook rewrite")
        && (cmd.contains("boiler") || cmd.contains("boil") || cmd.contains("bl"))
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

fn pre_tool_use_has_rtk(arr: &[Value]) -> bool {
    arr.iter().any(|entry| {
        entry
            .get("hooks")
            .and_then(|h| h.as_array())
            .is_some_and(|hs| {
                hs.iter().any(|h| {
                    h.get("command")
                        .and_then(|c| c.as_str())
                        .is_some_and(command_mentions_rtk)
                })
            })
    })
}

fn inspect_pre_tool_use(settings: &Value) -> (bool, bool) {
    let mut rtk_hooked = false;
    let mut boiler_hooked = false;
    if let Some(arr) = settings
        .get("hooks")
        .and_then(|h| h.get("PreToolUse"))
        .and_then(|p| p.as_array())
    {
        rtk_hooked = pre_tool_use_has_rtk(arr);
        for entry in arr {
            if let Some(hooks) = entry.get("hooks").and_then(|h| h.as_array()) {
                for hook in hooks {
                    if let Some(cmd) = hook.get("command").and_then(|c| c.as_str()) {
                        if command_mentions_boiler_hook(cmd) {
                            boiler_hooked = true;
                        }
                    }
                }
            }
        }
    }
    (rtk_hooked, boiler_hooked)
}

fn inspect_antigravity_rtk_hooks(hooks_json: &Value) -> bool {
    let Some(obj) = hooks_json.as_object() else {
        return false;
    };
    for entry in obj.values() {
        if entry.get("enabled").and_then(|b| b.as_bool()) == Some(false) {
            continue;
        }
        if entry
            .get("PreToolUse")
            .and_then(|p| p.as_array())
            .is_some_and(|arr| pre_tool_use_has_rtk(arr))
        {
            return true;
        }
    }
    false
}

/// Detect whether `rtk` is installed on PATH or registered as a Claude Code PreToolUse hook.
pub fn detect_rtk(settings_path: &Path) -> (bool, bool) {
    let on_path = find_binary_on_path("rtk").is_some();
    let rtk_hooked = read_settings_json(settings_path)
        .map(|v| inspect_pre_tool_use(&v).0)
        .unwrap_or(false);
    (on_path, rtk_hooked)
}

/// Detect whether Antigravity's `rtk` plugin hook is enabled in `hooks.json`.
pub fn detect_rtk_antigravity(hooks_path: &Path) -> bool {
    read_settings_json(hooks_path)
        .map(|v| inspect_antigravity_rtk_hooks(&v))
        .unwrap_or(false)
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

fn boiler_hook_command_string() -> String {
    let exe = env::current_exe().unwrap_or_else(|_| PathBuf::from("boiler"));
    format!("{} hook rewrite", shell_quote_exe(&exe))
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
    let updated = format!("{} exec -- {cmd}", shell_quote_exe(boiler_exe));
    let out = json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "updatedInput": {
                "command": updated
            }
        }
    });
    serde_json::to_string(&out).ok()
}

fn parse_hook_flags(args: &[String]) -> Result<(bool, bool, Option<PathBuf>)> {
    let mut as_json = false;
    let mut force = false;
    let mut settings: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => as_json = true,
            "--force" => force = true,
            "--settings" => {
                i += 1;
                let p = args
                    .get(i)
                    .ok_or_else(|| anyhow!("missing path after --settings"))?;
                settings = Some(PathBuf::from(p));
            }
            other => bail!("Unknown flag for `boiler hook`: {other}"),
        }
        i += 1;
    }
    Ok((as_json, force, settings))
}

fn install_hook_into(
    settings_path: &Path,
    antigravity_rtk_hooked: bool,
    force: bool,
    boiler_hook_cmd: &str,
) -> Result<bool> {
    let (on_path, rtk_hooked) = detect_rtk(settings_path);
    if (on_path || rtk_hooked || antigravity_rtk_hooked) && !force {
        println!(
            "rtk detected (path={on_path}, hook={rtk_hooked}, antigravity={antigravity_rtk_hooked}); deferring Bash hook to rtk. Boiler MCP output compaction stays active without conflict. Pass --force to install anyway."
        );
        return Ok(false);
    }

    let mut root = read_settings_json(settings_path)?;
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
    let pre_arr = hooks_obj
        .entry("PreToolUse")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or_else(|| anyhow!("`hooks.PreToolUse` must be an array"))?;

    // Remove stale boiler hook entries before appending cleanly
    pre_arr.retain(|entry| {
        !entry
            .get("hooks")
            .and_then(|h| h.as_array())
            .is_some_and(|hs| {
                hs.iter().any(|h| {
                    h.get("command")
                        .and_then(|c| c.as_str())
                        .is_some_and(command_mentions_boiler_hook)
                })
            })
    });

    pre_arr.push(json!({
        "matcher": "Bash",
        "hooks": [{
            "type": "command",
            "command": boiler_hook_cmd
        }]
    }));

    if let Some(parent) = settings_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(settings_path, serde_json::to_string_pretty(&root)? + "\n")?;
    Ok(true)
}

fn uninstall_hook_from(settings_path: &Path) -> Result<bool> {
    if !settings_path.is_file() {
        return Ok(false);
    }
    let mut root = read_settings_json(settings_path)?;
    let mut removed = false;
    if let Some(pre_arr) = root
        .get_mut("hooks")
        .and_then(|h| h.get_mut("PreToolUse"))
        .and_then(|p| p.as_array_mut())
    {
        let before = pre_arr.len();
        pre_arr.retain(|entry| {
            !entry
                .get("hooks")
                .and_then(|h| h.as_array())
                .is_some_and(|hs| {
                    hs.iter().any(|h| {
                        h.get("command")
                            .and_then(|c| c.as_str())
                            .is_some_and(command_mentions_boiler_hook)
                    })
                })
        });
        removed = pre_arr.len() != before;
    }
    if removed {
        fs::write(settings_path, serde_json::to_string_pretty(&root)? + "\n")?;
    }
    Ok(removed)
}

const EMBEDDED_SKILL_MD: &str = include_str!("../../../plugin/skills/boiler/SKILL.md");

fn merge_mcp_json(path: &Path, boiler_bin: &Path, dry_run: bool) -> Result<&'static str> {
    let mut root = read_settings_json(path)?;
    let bin_str = boiler_bin.to_string_lossy().into_owned();
    let desired = json!({
        "command": bin_str,
        "args": ["mcp"],
    });
    let already = root.get("mcpServers").and_then(|s| s.get("boiler")) == Some(&desired);
    if already {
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
    servers.insert("boiler".to_string(), desired);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, serde_json::to_string_pretty(&root)? + "\n")?;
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
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, next)?;
    Ok("updated")
}

fn ensure_skill_file(path: &Path, dry_run: bool) -> Result<&'static str> {
    if path.is_file() {
        if let Ok(cur) = fs::read_to_string(path) {
            if cur == EMBEDDED_SKILL_MD {
                return Ok("unchanged");
            }
        }
    }
    if dry_run {
        return Ok(if path.is_file() {
            "would_update"
        } else {
            "would_create"
        });
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, EMBEDDED_SKILL_MD)?;
    Ok("written")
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

    let antigravity_rtk =
        detect_rtk_antigravity(&home.join(".gemini/config/plugins/rtk/hooks.json"));
    let mut actions = Vec::new();

    for agent in selected {
        match agent {
            "claude" => {
                let mcp_path = home.join(".claude.json");
                let skill_path = home.join(".claude/skills/boiler/SKILL.md");
                let settings_path = home.join(".claude/settings.json");
                let mcp_st = merge_mcp_json(&mcp_path, boiler_bin, dry_run)?;
                let skill_st = ensure_skill_file(&skill_path, dry_run)?;
                let (rtk_path, rtk_hooked) = detect_rtk(&settings_path);
                let hook_st = if rtk_path || rtk_hooked || antigravity_rtk {
                    "skipped_rtk_detected"
                } else if read_settings_json(&settings_path)
                    .map(|v| inspect_pre_tool_use(&v).1)
                    .unwrap_or(false)
                {
                    "unchanged"
                } else if dry_run {
                    "would_install_hook"
                } else {
                    let cmd_str = format!("{} hook rewrite", shell_quote_exe(boiler_bin));
                    if install_hook_into(&settings_path, antigravity_rtk, false, &cmd_str)? {
                        "installed"
                    } else {
                        "unchanged"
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
    match sub {
        "status" => {
            let (as_json, _force, custom_path) = parse_hook_flags(&args[1..])?;
            let settings_path = custom_path.unwrap_or_else(default_claude_settings_path);
            let on_path = find_binary_on_path("rtk").is_some();
            let (rtk_hooked, boiler_hooked) = read_settings_json(&settings_path)
                .map(|v| inspect_pre_tool_use(&v))
                .unwrap_or((false, false));
            let rtk_antigravity_hooked =
                detect_rtk_antigravity(&default_antigravity_rtk_hooks_path());
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "settings_path": settings_path.display().to_string(),
                        "rtk_on_path": on_path,
                        "rtk_hooked": rtk_hooked,
                        "rtk_antigravity_hooked": rtk_antigravity_hooked,
                        "boiler_hooked": boiler_hooked,
                    }))?
                );
            } else {
                println!(
                    "settings={} | rtk_on_path={} | rtk_hooked={} | rtk_antigravity_hooked={} | boiler_hooked={}",
                    settings_path.display(),
                    on_path,
                    rtk_hooked,
                    rtk_antigravity_hooked,
                    boiler_hooked
                );
            }
            Ok(())
        }
        "install" => {
            let (_as_json, force, custom_path) = parse_hook_flags(&args[1..])?;
            let antigravity_rtk = if custom_path.is_none() {
                detect_rtk_antigravity(&default_antigravity_rtk_hooks_path())
            } else {
                false
            };
            let settings_path = custom_path.unwrap_or_else(default_claude_settings_path);
            let cmd_str = boiler_hook_command_string();
            if install_hook_into(&settings_path, antigravity_rtk, force, &cmd_str)? {
                println!(
                    "installed Claude Code PreToolUse Bash hook in {} -> `{cmd_str}`",
                    settings_path.display()
                );
            }
            Ok(())
        }
        "uninstall" => {
            let (_as_json, _force, custom_path) = parse_hook_flags(&args[1..])?;
            let settings_path = custom_path.unwrap_or_else(default_claude_settings_path);
            if uninstall_hook_from(&settings_path)? {
                println!("removed Boiler hook from {}", settings_path.display());
            } else {
                println!("no Boiler hook present in {}", settings_path.display());
            }
            Ok(())
        }
        "rewrite" => {
            let mut buf = String::new();
            let _ = std::io::stdin().read_to_string(&mut buf);
            let exe = env::current_exe().unwrap_or_else(|_| PathBuf::from("boiler"));
            if let Some(json_out) = rewrite_pre_tool_use_payload(&buf, &exe) {
                println!("{json_out}");
            }
            Ok(())
        }
        other => bail!(
            "Unknown hook subcommand: {other}. Expected status, install, uninstall, or rewrite"
        ),
    }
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

    #[test]
    fn install_defers_to_existing_rtk_hook_and_uninstall_preserves_it() {
        let dir = PathBuf::from(format!("/tmp/boiler_hook_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let settings = dir.join("settings.json");
        fs::write(
            &settings,
            serde_json::to_string_pretty(&json!({
                "hooks": {
                    "PreToolUse": [{
                        "matcher": "Bash",
                        "hooks": [{ "type": "command", "command": "rtk hook rewrite" }]
                    }]
                }
            }))
            .unwrap(),
        )
        .unwrap();

        // Without --force, install defers to rtk hook and does not add boiler
        assert!(!install_hook_into(&settings, false, false, "/bin/boiler hook rewrite").unwrap());
        let v = read_settings_json(&settings).unwrap();
        let (rtk_h, boiler_h) = inspect_pre_tool_use(&v);
        assert!(rtk_h && !boiler_h);

        // With --force, installs alongside rtk, and uninstall removes only boiler
        assert!(install_hook_into(&settings, false, true, "/bin/boiler hook rewrite").unwrap());
        let v2 = read_settings_json(&settings).unwrap();
        assert_eq!(inspect_pre_tool_use(&v2), (true, true));
        assert!(uninstall_hook_from(&settings).unwrap());
        let v3 = read_settings_json(&settings).unwrap();
        assert_eq!(inspect_pre_tool_use(&v3), (true, false));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_antigravity_rtk_hooks_enabled_and_disabled() {
        let enabled = json!({
            "rtk-rewrite": {
                "enabled": true,
                "PreToolUse": [{
                    "matcher": "run_command",
                    "hooks": [{ "type": "command", "command": "rtk hook antigravity" }]
                }]
            }
        });
        assert!(inspect_antigravity_rtk_hooks(&enabled));

        let disabled = json!({
            "rtk-rewrite": {
                "enabled": false,
                "PreToolUse": [{
                    "matcher": "run_command",
                    "hooks": [{ "type": "command", "command": "rtk hook antigravity" }]
                }]
            }
        });
        assert!(!inspect_antigravity_rtk_hooks(&disabled));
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
