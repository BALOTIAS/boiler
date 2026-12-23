mod commands;
mod compact;
mod docs;
mod edits;
mod heal;
mod hook;
mod inline;
mod mcp;
mod packs;
#[cfg(target_os = "linux")]
mod rails_linux;
mod runner;
mod serve;
mod setup;
mod tools;
mod update;
mod upstreams;
mod worker;

use anyhow::{anyhow, bail, Context, Result};
use packs::{
    add_pack, build_pack, export_pack_wheel, install_pack_wheel, list_packs, parse_crate_spec,
    remove_pack, show_pack, CrateDepSpec, PackScope,
};
use runner::{
    build_snippet, check_snippet, collect_info_json, dir_stats, run_python_snippet, run_snippet,
    run_snippet_warm, rustc_version_string, state_clear, state_delete, state_get, state_list,
    state_set, validate_tool_name, Backend, BuildOptions, CheckOptions, RunOptions,
    DEFAULT_TIMEOUT_SECS,
};
use serde_json::{json, Value};
use setup::{cmd_setup, resolve_toolchain, PRELUDE_LIB_NAME};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use tools::{
    list_tools_detailed, parse_tags_csv, promote_tool, remove_tool_scoped, run_tool, save_tool,
    search_tools, show_tool, ToolMeta, ToolScope,
};
use upstreams::{
    default_host_mcp_config_paths, import_upstreams_from_paths, load_all_upstreams,
    remove_upstream, save_upstream, UpstreamConfig, UpstreamManager, UpstreamScope,
    UpstreamTransport,
};

fn load_snippet_source(
    inline_code: Option<String>,
    snippet_path: Option<String>,
    usage: &str,
) -> Result<(String, String, Option<PathBuf>)> {
    if let Some(code) = inline_code {
        Ok((code, "<eval>".to_string(), None))
    } else if let Some(path) = snippet_path {
        if path == "-" {
            let mut buf = String::new();
            std::io::stdin()
                .read_to_string(&mut buf)
                .context("failed to read snippet from stdin")?;
            Ok((buf, "<stdin>".to_string(), None))
        } else {
            let text =
                fs::read_to_string(&path).with_context(|| format!("failed to read {path}"))?;
            Ok((text, path.clone(), Some(PathBuf::from(path))))
        }
    } else {
        bail!("{usage}");
    }
}

/// Read piped input to its end, and how long that took. After 2 seconds a line on stderr says what
/// boiler waits for: the shell of an assistant can leave the input open forever. Ends the process
/// with exit code 124 after `limit` seconds.
#[cfg(unix)]
fn read_piped_stdin(limit: Option<u64>) -> Result<(Vec<u8>, std::time::Duration)> {
    use std::sync::mpsc::RecvTimeoutError::Timeout;
    use std::time::{Duration, Instant};
    let start = Instant::now();
    let (buf, rx) = runner::read_in_background(std::io::stdin());
    let limit = limit.map(Duration::from_secs);
    let quiet = Duration::from_secs(2);
    let mut end = rx.recv_timeout(limit.map_or(quiet, |l| l.min(quiet)));
    if matches!(end, Err(Timeout)) {
        eprintln!(
            "boiler: the script mentions `stdin`, so boiler waits for the end of its piped input. If it needs none, add `</dev/null`."
        );
        end = match limit {
            Some(limit) => rx.recv_timeout(limit.saturating_sub(start.elapsed())),
            None => rx.recv().map_err(Into::into),
        };
    }
    if let (Err(Timeout), Some(limit)) = (&end, limit) {
        eprintln!(
            "boiler: timed out after {}s: the input is still open, so the script did not start",
            limit.as_secs()
        );
        std::process::exit(124);
    }
    end.context("failed to read piped stdin")?
        .context("failed to read piped stdin")?;
    let input = std::mem::take(&mut *buf.lock().unwrap());
    Ok((input, start.elapsed()))
}

fn cmd_run(args: &[String]) -> Result<()> {
    let mut snippet_path: Option<String> = None;
    let mut inline_code: Option<String> = None;
    let mut release = false;
    let mut no_cache = false;
    let mut auto_heal = true;
    let mut timing = false;
    let mut emit_healed: Option<PathBuf> = None;
    let mut timeout_secs = DEFAULT_TIMEOUT_SECS;
    let mut timeout_given = false;
    let mut max_output: usize = 0;
    let mut save_as: Option<String> = None;
    let mut save_scope: Option<ToolScope> = None;
    let mut save_desc: Option<String> = None;
    let mut save_tags: Vec<String> = Vec::new();
    let mut save_usage: Option<String> = None;
    let mut packs: Vec<String> = Vec::new();
    let mut backend_arg: Option<String> = None;
    let mut py_mode = false;
    let mut py_packages: Vec<String> = Vec::new();
    let mut read_only = false;
    let mut no_net = false;
    let mut dry_run = false;
    let mut pass_args: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--" {
            pass_args.extend(args[i + 1..].iter().cloned());
            break;
        } else if a == "--release" {
            release = true;
        } else if a == "--no-cache" {
            no_cache = true;
        } else if a == "--auto-heal" {
            auto_heal = true;
        } else if a == "--no-heal" {
            auto_heal = false;
        } else if a == "--timing" {
            timing = true;
        } else if a == "--emit-healed" {
            i += 1;
            let raw = args
                .get(i)
                .ok_or_else(|| anyhow!("missing path after --emit-healed"))?;
            emit_healed = Some(PathBuf::from(raw));
        } else if let Some(val) = a.strip_prefix("--emit-healed=") {
            if val.is_empty() {
                bail!("missing path after --emit-healed=");
            }
            emit_healed = Some(PathBuf::from(val));
        } else if a == "--read-only" {
            read_only = true;
        } else if a == "--no-net" {
            no_net = true;
        } else if a == "--dry-run" && snippet_path.is_none() {
            dry_run = true;
        } else if a == "--py" || a == "--python" {
            py_mode = true;
        } else if a == "--with" {
            i += 1;
            let raw = args
                .get(i)
                .ok_or_else(|| anyhow!("missing package spec after --with"))?;
            for pkg in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                py_packages.push(pkg.to_string());
            }
        } else if a == "-e" || a == "--eval" {
            i += 1;
            if i >= args.len() {
                bail!("missing code argument after {a}");
            }
            inline_code = Some(args[i].clone());
        } else if a == "--timeout" {
            i += 1;
            if i >= args.len() {
                bail!("missing seconds after --timeout");
            }
            timeout_secs = args[i].parse().context("invalid --timeout seconds")?;
            timeout_given = true;
        } else if a == "--max-output" {
            i += 1;
            if i >= args.len() {
                bail!("missing bytes after --max-output");
            }
            max_output = args[i].parse().context("invalid --max-output bytes")?;
        } else if a == "--save-as" {
            i += 1;
            if i >= args.len() {
                bail!("missing name after --save-as");
            }
            validate_tool_name(&args[i])?;
            save_as = Some(args[i].clone());
        } else if a == "--scope" {
            i += 1;
            let raw = args
                .get(i)
                .ok_or_else(|| anyhow!("missing scope after --scope"))?;
            save_scope = Some(ToolScope::from_str(raw)?);
        } else if a == "--desc" || a == "--description" {
            i += 1;
            save_desc = Some(
                args.get(i)
                    .ok_or_else(|| anyhow!("missing text after {a}"))?
                    .clone(),
            );
        } else if a == "--tags" {
            i += 1;
            let raw = args
                .get(i)
                .ok_or_else(|| anyhow!("missing comma-separated tags after --tags"))?;
            save_tags = parse_tags_csv(raw);
        } else if a == "--usage" {
            i += 1;
            save_usage = Some(
                args.get(i)
                    .ok_or_else(|| anyhow!("missing text after --usage"))?
                    .clone(),
            );
        } else if a == "--pack" {
            i += 1;
            let raw = args
                .get(i)
                .ok_or_else(|| anyhow!("missing pack name after --pack"))?;
            packs.push(raw.clone());
        } else if a == "--backend" {
            i += 1;
            if i >= args.len() {
                bail!("missing backend name after --backend");
            }
            backend_arg = Some(args[i].clone());
        } else if snippet_path.is_some() || inline_code.is_some() {
            // Like `python3 script.py a --flag`: once the script is known, anything boiler does not
            // recognise is the script's own argument, kept in order.
            pass_args.push(a.clone());
        } else if a == "-" {
            snippet_path = Some("-".to_string());
        } else if a.starts_with('-') {
            bail!("Unknown flag: {a}");
        } else {
            snippet_path = Some(a.clone());
        }
        i += 1;
    }

    let is_py = py_mode
        || !py_packages.is_empty()
        || snippet_path.as_deref().is_some_and(|p| p.ends_with(".py"));
    if is_py {
        if read_only || no_net || dry_run {
            bail!("--read-only, --no-net and --dry-run are not supported for Python runs");
        }
        let (code_or_file, is_inline, stdin_data) = if let Some(code) = inline_code {
            (code, true, None)
        } else if let Some(ref p) = snippet_path {
            if p == "-" {
                let mut buf = String::new();
                std::io::stdin()
                    .read_to_string(&mut buf)
                    .context("failed to read Python script from stdin")?;
                (buf, true, None)
            } else {
                if !Path::new(p).is_file() {
                    bail!("Python script not found: {p}");
                }
                (p.clone(), false, None)
            }
        } else {
            bail!("Usage: boiler run [--py] [--with pkg,...] [<script.py> | - | -e <code>] [-- <args...>]");
        };

        let res = run_python_snippet(
            &code_or_file,
            is_inline,
            &py_packages,
            &pass_args,
            timeout_secs,
            max_output,
            stdin_data,
            false,
        )?;
        if timing {
            eprintln!(
                "{{\"cache_hit\":false,\"healed\":false,\"compile_ms\":0.00,\"heal_ms\":0.00,\"exec_ms\":{:.2},\"total_ms\":{:.2}}}",
                res.exec_ms, res.total_ms
            );
        }
        if res.exit_code != 0 {
            std::process::exit(res.exit_code);
        }
        return Ok(());
    }

    let is_dash_source = snippet_path.as_deref() == Some("-");
    let (raw_code, display_name, _) = load_snippet_source(
        inline_code,
        snippet_path,
        "Usage: boiler run [<snippet.rs> | - | -e <code>] [options] [-- <args...>]",
    )?;

    let backend = Backend::from_env_or_str(backend_arg.as_deref())?;
    let daemon_sock = if save_as.is_none()
        && !read_only
        && !no_net
        && !dry_run
        && env::var("BOILER_NO_DAEMON").as_deref() != Ok("1")
        && env::var("BOILER_NO_WORKER").as_deref() != Ok("1")
        && worker::find_worker_bin().is_some()
    {
        let sock_path = resolve_toolchain(Path::new(".boiler_cache"))
            .map(|tc| worker::default_daemon_socket_path(&tc.prelude_dir))
            .unwrap_or_else(|_| worker::default_daemon_socket_path(Path::new(".")));
        if worker::daemon_available_or_spawn(&sock_path) {
            Some(sock_path)
        } else {
            None
        }
    } else {
        None
    };

    let saved_scope = save_as
        .as_ref()
        .map(|_| save_scope.unwrap_or(ToolScope::Local));
    let res = if let Some(sock_path) = daemon_sock {
        let mut piped_stdin: Option<Vec<u8>> = None;
        // Slurp stdin for the daemon only when the snippet can read it: agent shells hand us a
        // non-TTY stdin that may stay open forever, and waiting for its EOF hangs the run.
        // ponytail: text match on the source and on its packs' helpers; a snippet reading fd 0
        // by raw number gets empty stdin here. Pass the fd over the socket if that ever matters.
        let stdin_words = ["stdin", "/dev/fd/0"];
        let may_read_stdin = stdin_words.iter().any(|w| raw_code.contains(w))
            || packs::packs_may_use(&packs, &raw_code, &stdin_words);
        #[cfg(unix)]
        if !is_dash_source && may_read_stdin && unsafe { libc::isatty(0) == 0 } {
            // Only a limit that the user set counts here: `cargo test | boiler run x.rs` can
            // take longer than the default one.
            let limit = (timeout_given && timeout_secs > 0).then_some(timeout_secs);
            let (input, waited) = read_piped_stdin(limit)?;
            piped_stdin = Some(input);
            if limit.is_some() {
                timeout_secs = timeout_secs.saturating_sub(waited.as_secs()).max(1);
            }
        }
        let extra_env: Vec<(String, String)> = env::vars()
            .filter(|(k, _)| {
                k != "PWD" && k != "OLDPWD" && k != "_" && !k.starts_with("BOILER_WORKER_")
            })
            .collect();
        #[cfg(unix)]
        let mut daemon_worker = worker::WarmWorker::daemon(sock_path);
        #[cfg(not(unix))]
        let mut daemon_worker = worker::WarmWorker::new();

        #[cfg(not(unix))]
        let _ = timeout_given;

        match run_snippet_warm(
            RunOptions {
                code: raw_code,
                display_name,
                release,
                no_cache,
                auto_heal,
                timeout_secs,
                max_output,
                save_as,
                save_scope,
                save_desc,
                save_tags,
                save_usage,
                stdin_data: piped_stdin,
                capture_output: false,
                args: pass_args,
                packs,
                extra_env,
                backend,
                read_only,
                no_net,
                dry_run,
            },
            &mut daemon_worker,
        ) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    } else {
        match run_snippet(RunOptions {
            code: raw_code,
            display_name,
            release,
            no_cache,
            auto_heal,
            timeout_secs,
            max_output,
            save_as,
            save_scope,
            save_desc,
            save_tags,
            save_usage,
            stdin_data: None,
            capture_output: false,
            args: pass_args,
            packs,
            extra_env: Vec::new(),
            backend,
            read_only,
            no_net,
            dry_run,
        }) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    };
    if let Some(note) = saved_scope.and_then(tools::trust_note) {
        eprintln!("{note}");
    }

    if res.healed {
        if let (Some(dest), Some(code)) = (emit_healed.as_ref(), runner::take_healed_code()) {
            if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
                fs::create_dir_all(parent)?;
            }
            fs::write(dest, code)
                .with_context(|| format!("failed to write healed snippet to {}", dest.display()))?;
        }
    }

    if timing {
        eprintln!(
            "{{\"cache_hit\":{},\"healed\":{},\"compile_ms\":{:.2},\"heal_ms\":{:.2},\"exec_ms\":{:.2},\"total_ms\":{:.2}}}",
            res.cache_hit, res.healed, res.compile_ms, res.heal_ms, res.exec_ms, res.total_ms
        );
    }

    if res.exit_code != 0 {
        std::process::exit(res.exit_code);
    }
    Ok(())
}

fn cmd_check(args: &[String]) -> Result<()> {
    let mut snippet_path: Option<String> = None;
    let mut inline_code: Option<String> = None;
    let mut release = false;
    let mut auto_heal = false;
    let mut timing = false;
    let mut emit_healed: Option<PathBuf> = None;
    let mut packs: Vec<String> = Vec::new();
    let mut backend_arg: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--release" {
            release = true;
        } else if a == "--auto-heal" {
            auto_heal = true;
        } else if a == "--no-heal" {
            auto_heal = false;
        } else if a == "--timing" {
            timing = true;
        } else if a == "--emit-healed" {
            i += 1;
            let raw = args
                .get(i)
                .ok_or_else(|| anyhow!("missing path after --emit-healed"))?;
            emit_healed = Some(PathBuf::from(raw));
        } else if let Some(val) = a.strip_prefix("--emit-healed=") {
            if val.is_empty() {
                bail!("missing path after --emit-healed=");
            }
            emit_healed = Some(PathBuf::from(val));
        } else if a == "-e" || a == "--eval" {
            i += 1;
            inline_code = Some(
                args.get(i)
                    .ok_or_else(|| anyhow!("missing code argument after {a}"))?
                    .clone(),
            );
        } else if a == "--pack" {
            i += 1;
            let raw = args
                .get(i)
                .ok_or_else(|| anyhow!("missing pack name after --pack"))?;
            packs.push(raw.clone());
        } else if a == "--backend" {
            i += 1;
            backend_arg = Some(
                args.get(i)
                    .ok_or_else(|| anyhow!("missing backend name after --backend"))?
                    .clone(),
            );
        } else if a == "-" && snippet_path.is_none() && inline_code.is_none() {
            snippet_path = Some("-".to_string());
        } else if a.starts_with('-') {
            bail!("Unknown flag for `boiler check`: {a}");
        } else if snippet_path.is_none() && inline_code.is_none() {
            snippet_path = Some(a.clone());
        } else {
            bail!("Unexpected positional arg for `boiler check`: {a}");
        }
        i += 1;
    }

    let (raw_code, display_name, _) = load_snippet_source(
        inline_code,
        snippet_path,
        "Usage: boiler check [<snippet.rs> | - | -e <code>] [--release] [--auto-heal] [--timing]",
    )?;
    let backend = Backend::from_env_or_str(backend_arg.as_deref())?;
    let res = match check_snippet(CheckOptions {
        code: raw_code,
        display_name: display_name.clone(),
        release,
        auto_heal,
        packs,
        backend,
    }) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };

    if res.healed {
        if let (Some(dest), Some(code)) = (emit_healed.as_ref(), runner::take_healed_code()) {
            if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
                fs::create_dir_all(parent)?;
            }
            fs::write(dest, code)
                .with_context(|| format!("failed to write healed snippet to {}", dest.display()))?;
        }
    }

    if timing {
        eprintln!(
            "{{\"healed\":{},\"compile_ms\":{:.2},\"heal_ms\":{:.2}}}",
            res.healed, res.compile_ms, res.heal_ms
        );
    }
    println!("ok: {display_name} ({:.1} ms)", res.compile_ms);
    Ok(())
}

fn cmd_build(args: &[String]) -> Result<()> {
    let mut snippet_path: Option<String> = None;
    let mut inline_code: Option<String> = None;
    let mut out_path: Option<PathBuf> = None;
    let mut release = true;
    let mut auto_heal = true;
    let mut timing = false;
    let mut packs: Vec<String> = Vec::new();
    let mut backend_arg: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--release" {
            release = true;
        } else if a == "--dev" {
            release = false;
        } else if a == "--auto-heal" {
            auto_heal = true;
        } else if a == "--no-heal" {
            auto_heal = false;
        } else if a == "--timing" {
            timing = true;
        } else if a == "-o" || a == "--output" {
            i += 1;
            out_path = Some(PathBuf::from(
                args.get(i)
                    .ok_or_else(|| anyhow!("missing output path after {a}"))?,
            ));
        } else if a == "-e" || a == "--eval" {
            i += 1;
            inline_code = Some(
                args.get(i)
                    .ok_or_else(|| anyhow!("missing code argument after {a}"))?
                    .clone(),
            );
        } else if a == "--pack" {
            i += 1;
            let raw = args
                .get(i)
                .ok_or_else(|| anyhow!("missing pack name after --pack"))?;
            packs.push(raw.clone());
        } else if a == "--backend" {
            i += 1;
            backend_arg = Some(
                args.get(i)
                    .ok_or_else(|| anyhow!("missing backend name after --backend"))?
                    .clone(),
            );
        } else if a == "-" && snippet_path.is_none() && inline_code.is_none() {
            snippet_path = Some("-".to_string());
        } else if a.starts_with('-') {
            bail!("Unknown flag for `boiler build`: {a}");
        } else if snippet_path.is_none() && inline_code.is_none() {
            snippet_path = Some(a.clone());
        } else {
            bail!("Unexpected positional arg for `boiler build`: {a}");
        }
        i += 1;
    }

    let (raw_code, display_name, src_file) = load_snippet_source(
        inline_code,
        snippet_path,
        "Usage: boiler build [<snippet.rs> | - | -e <code>] [-o <path>] [--dev] [--no-heal] [--timing]",
    )?;

    let resolved_out = match out_path {
        Some(p) => p,
        None => {
            let Some(p) = src_file else {
                bail!("`boiler build` requires `-o <path>` when building from `-e` or stdin");
            };
            let stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or_else(|| anyhow!("could not derive binary name from {}", p.display()))?;
            if cfg!(windows) {
                PathBuf::from(format!("{stem}.exe"))
            } else {
                PathBuf::from(stem)
            }
        }
    };

    let backend = Backend::from_env_or_str(backend_arg.as_deref())?;
    let res = match build_snippet(BuildOptions {
        code: raw_code,
        display_name,
        out_path: resolved_out,
        release,
        auto_heal,
        packs,
        backend,
    }) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };

    if timing {
        eprintln!(
            "{{\"healed\":{},\"compile_ms\":{:.2},\"heal_ms\":{:.2}}}",
            res.healed, res.compile_ms, res.heal_ms
        );
    }
    println!(
        "built: {} ({:.1} ms)",
        res.out_path.display(),
        res.compile_ms
    );
    Ok(())
}

fn print_tool_line(t: &ToolMeta) {
    let tags = if t.tags.is_empty() {
        String::new()
    } else {
        format!(" [{}]", t.tags.join(","))
    };
    let desc = if t.description.is_empty() {
        "(no description)".to_string()
    } else {
        t.description.clone()
    };
    println!(
        "{:<22} [{:<7}] ({} runs) {desc}{tags}",
        t.name,
        t.scope.as_str(),
        t.run_count
    );
    if !t.usage.is_empty() {
        println!("  usage: {}", t.usage);
    }
}

fn cmd_tool(args: &[String]) -> Result<()> {
    if args.is_empty() {
        bail!("Usage: boiler plate <list | search | show | catalog | install | save | promote | rm | run | name> ... (alias: tool)");
    }
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    match args[0].as_str() {
        "catalog" => {
            let mut as_json = false;
            for a in &args[1..] {
                match a.as_str() {
                    "--json" => as_json = true,
                    other => bail!("Unknown flag for `boiler tool catalog`: {other}"),
                }
            }
            let cat = tools::catalog_json();
            if as_json {
                println!("{}", serde_json::to_string_pretty(&cat)?);
            } else {
                println!("Bundles:");
                if let Some(arr) = cat["bundles"].as_array() {
                    for b in arr {
                        let tools_list: Vec<&str> = b["tools"]
                            .as_array()
                            .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
                            .unwrap_or_default();
                        println!(
                            "  {:<10} {}",
                            b["name"].as_str().unwrap_or(""),
                            tools_list.join(", ")
                        );
                    }
                }
                println!("Starter Tools:");
                if let Some(arr) = cat["tools"].as_array() {
                    for t in arr {
                        println!(
                            "  {:<14} {}",
                            t["name"].as_str().unwrap_or(""),
                            t["description"].as_str().unwrap_or("")
                        );
                    }
                }
                println!("Install with: boiler tool install starter   (or any tool name, local .rs path, github:owner/repo/tool, or https://...rs)");
            }
            Ok(())
        }
        "install" => {
            let mut source: Option<String> = None;
            let mut name_override: Option<String> = None;
            let mut scope = ToolScope::Project;
            let mut as_json = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--name" => {
                        i += 1;
                        let n = args
                            .get(i)
                            .ok_or_else(|| anyhow!("missing name after --name"))?;
                        validate_tool_name(n)?;
                        name_override = Some(n.clone());
                    }
                    "--scope" => {
                        i += 1;
                        let s = args
                            .get(i)
                            .ok_or_else(|| anyhow!("missing scope after --scope"))?;
                        scope = ToolScope::from_str(s)?;
                    }
                    "--json" => as_json = true,
                    a if a.starts_with('-') => bail!("Unknown flag for `boiler tool install`: {a}"),
                    pos if source.is_none() => source = Some(pos.to_string()),
                    other => bail!("Unexpected positional arg for `boiler tool install`: {other}"),
                }
                i += 1;
            }
            let src = source.ok_or_else(|| {
                anyhow!("Usage: boiler tool install <starter | tool-name | file.rs | github:owner/repo/tool | url> [--name <n>] [--scope project|local|global] [--json]")
            })?;
            let installed = tools::install_tool_from_source(&src, name_override.as_deref(), scope)?;
            if as_json {
                let vals: Vec<Value> = installed.iter().map(ToolMeta::to_json_value).collect();
                println!("{}", serde_json::to_string_pretty(&vals)?);
            } else {
                for m in &installed {
                    println!(
                        "installed `{}` into {} scope ({})",
                        m.name,
                        m.scope.as_str(),
                        tools::rerun_hint(&m.name)
                    );
                }
            }
            if let Some(note) = tools::trust_note(scope) {
                eprintln!("{note}");
            }
            Ok(())
        }
        "list" => {
            let mut scope: Option<ToolScope> = None;
            let mut verbose = false;
            let mut as_json = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--scope" => {
                        i += 1;
                        let s = args
                            .get(i)
                            .ok_or_else(|| anyhow!("missing value after --scope"))?;
                        scope = if s == "all" {
                            None
                        } else {
                            Some(ToolScope::from_str(s)?)
                        };
                    }
                    "-v" | "--verbose" => verbose = true,
                    "--json" => as_json = true,
                    other => bail!("Unknown flag for `boiler tool list`: {other}"),
                }
                i += 1;
            }
            let items = list_tools_detailed(scope, &cwd)?;
            if as_json {
                let vals: Vec<Value> = items.iter().map(ToolMeta::to_json_value).collect();
                println!("{}", serde_json::to_string_pretty(&vals)?);
            } else if verbose {
                for t in &items {
                    print_tool_line(t);
                }
            } else {
                for t in &items {
                    println!("{}", t.name);
                }
            }
            if items.iter().any(|t| t.scope != ToolScope::Global) {
                if let Some(note) = tools::trust_note(ToolScope::Local) {
                    eprintln!("{note}");
                }
            }
            Ok(())
        }
        "search" => {
            let mut query: Option<String> = None;
            let mut tag: Option<String> = None;
            let mut as_json = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--tag" => {
                        i += 1;
                        tag = Some(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing value after --tag"))?
                                .clone(),
                        );
                    }
                    "--json" => as_json = true,
                    a if a.starts_with('-') => bail!("Unknown flag for `boiler tool search`: {a}"),
                    pos => {
                        query = Some(match query {
                            Some(prev) => format!("{prev} {pos}"),
                            None => pos.to_string(),
                        });
                    }
                }
                i += 1;
            }
            let items = search_tools(query.as_deref(), tag.as_deref(), &cwd)?;
            if as_json {
                let vals: Vec<Value> = items.iter().map(ToolMeta::to_json_value).collect();
                println!("{}", serde_json::to_string_pretty(&vals)?);
            } else if items.is_empty() {
                println!("(no matching tools)");
            } else {
                for t in &items {
                    print_tool_line(t);
                }
            }
            Ok(())
        }
        "show" => {
            let mut name: Option<String> = None;
            let mut scope: Option<ToolScope> = None;
            let mut as_json = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--scope" => {
                        i += 1;
                        let s = args
                            .get(i)
                            .ok_or_else(|| anyhow!("missing value after --scope"))?;
                        scope = Some(ToolScope::from_str(s)?);
                    }
                    "--json" => as_json = true,
                    a if a.starts_with('-') => bail!("Unknown flag for `boiler tool show`: {a}"),
                    pos if name.is_none() => name = Some(pos.to_string()),
                    other => bail!("Unexpected arg for `boiler tool show`: {other}"),
                }
                i += 1;
            }
            let tool_name =
                name.ok_or_else(|| anyhow!("Usage: boiler tool show <name> [--scope ...]"))?;
            let (meta, src) = show_tool(&tool_name, scope)?;
            if as_json {
                let mut v = meta.to_json_value();
                v["source"] = Value::String(src.unwrap_or_default());
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                println!("name:        {}", meta.name);
                println!("scope:       {}", meta.scope.as_str());
                println!("description: {}", meta.description);
                println!("tags:        {}", meta.tags.join(", "));
                println!("usage:       {}", meta.usage);
                println!("release:     {}", meta.release);
                println!("run_count:   {}", meta.run_count);
                if let Some(code) = src {
                    println!("--- source ---\n{}", code.trim_end());
                }
            }
            Ok(())
        }
        "save" => {
            let name = args.get(1).ok_or_else(|| {
                anyhow!("Usage: boiler tool save <name> [<file.rs> | - | -e <code>] [options]")
            })?;
            validate_tool_name(name)?;
            let mut snippet_path: Option<String> = None;
            let mut inline_code: Option<String> = None;
            let mut scope = ToolScope::Project;
            let mut desc: Option<String> = None;
            let mut tags: Vec<String> = Vec::new();
            let mut usage: Option<String> = None;
            let mut release = true;
            let mut i = 2;
            while i < args.len() {
                let a = &args[i];
                if a == "-e" || a == "--eval" {
                    i += 1;
                    inline_code = Some(
                        args.get(i)
                            .ok_or_else(|| anyhow!("missing code after {a}"))?
                            .clone(),
                    );
                } else if a == "--scope" {
                    i += 1;
                    let raw = args
                        .get(i)
                        .ok_or_else(|| anyhow!("missing scope after --scope"))?;
                    scope = ToolScope::from_str(raw)?;
                } else if a == "--desc" || a == "--description" {
                    i += 1;
                    desc = Some(
                        args.get(i)
                            .ok_or_else(|| anyhow!("missing text after {a}"))?
                            .clone(),
                    );
                } else if a == "--tags" {
                    i += 1;
                    let raw = args
                        .get(i)
                        .ok_or_else(|| anyhow!("missing tags after --tags"))?;
                    tags = parse_tags_csv(raw);
                } else if a == "--usage" {
                    i += 1;
                    usage = Some(
                        args.get(i)
                            .ok_or_else(|| anyhow!("missing text after --usage"))?
                            .clone(),
                    );
                } else if a == "--dev" {
                    release = false;
                } else if a == "--release" {
                    release = true;
                } else if a == "-" && snippet_path.is_none() && inline_code.is_none() {
                    snippet_path = Some("-".to_string());
                } else if a.starts_with('-') {
                    bail!("Unknown flag for `boiler tool save`: {a}");
                } else if snippet_path.is_none() && inline_code.is_none() {
                    snippet_path = Some(a.clone());
                } else {
                    bail!("Unexpected positional arg for `boiler tool save`: {a}");
                }
                i += 1;
            }
            let (raw_code, _, _) = load_snippet_source(
                inline_code,
                snippet_path,
                "Usage: boiler tool save <name> [<file.rs> | - | -e <code>] [--scope project|global|local] [--desc ...] [--tags a,b] [--usage ...]",
            )?;
            let saved = save_tool(
                name,
                scope,
                Some(&raw_code),
                desc.as_deref(),
                &tags,
                usage.as_deref(),
                release,
                None,
            )?;
            println!("saved `{}` in {} scope", saved.name, saved.scope.as_str());
            println!("{}", crate::tools::rerun_hint(&saved.name));
            if let Some(note) = tools::trust_note(scope) {
                eprintln!("{note}");
            }
            Ok(())
        }
        "promote" => {
            let name = args.get(1).ok_or_else(|| {
                anyhow!("Usage: boiler tool promote <name> [--to project|global] [--desc ...] [--tags ...] [--usage ...]")
            })?;
            let mut to = ToolScope::Global;
            let mut desc: Option<String> = None;
            let mut tags: Vec<String> = Vec::new();
            let mut usage: Option<String> = None;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--to" => {
                        i += 1;
                        let raw = args
                            .get(i)
                            .ok_or_else(|| anyhow!("missing scope after --to"))?;
                        to = ToolScope::from_str(raw)?;
                    }
                    "--desc" | "--description" => {
                        i += 1;
                        desc = Some(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing text after --desc"))?
                                .clone(),
                        );
                    }
                    "--tags" => {
                        i += 1;
                        let raw = args
                            .get(i)
                            .ok_or_else(|| anyhow!("missing tags after --tags"))?;
                        tags = parse_tags_csv(raw);
                    }
                    "--usage" => {
                        i += 1;
                        usage = Some(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing text after --usage"))?
                                .clone(),
                        );
                    }
                    other => bail!("Unknown flag for `boiler tool promote`: {other}"),
                }
                i += 1;
            }
            let promoted = promote_tool(name, to, desc.as_deref(), &tags, usage.as_deref())?;
            println!(
                "promoted `{}` to {} scope",
                promoted.name,
                promoted.scope.as_str()
            );
            if let Some(note) = tools::trust_note(to) {
                eprintln!("{note}");
            }
            Ok(())
        }
        "rm" => {
            let mut name: Option<String> = None;
            let mut scope: Option<ToolScope> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--scope" => {
                        i += 1;
                        let raw = args
                            .get(i)
                            .ok_or_else(|| anyhow!("missing scope after --scope"))?;
                        scope = Some(ToolScope::from_str(raw)?);
                    }
                    a if a.starts_with('-') => bail!("Unknown flag for `boiler tool rm`: {a}"),
                    pos if name.is_none() => name = Some(pos.to_string()),
                    other => bail!("Unexpected arg for `boiler tool rm`: {other}"),
                }
                i += 1;
            }
            let target =
                name.ok_or_else(|| anyhow!("Usage: boiler tool rm <name> [--scope ...]"))?;
            let removed_scope = remove_tool_scoped(&target, scope)?;
            println!("removed {target} ({})", removed_scope.as_str());
            Ok(())
        }
        sub => {
            let (name, rest) = if sub == "run" {
                let n = args
                    .get(1)
                    .ok_or_else(|| anyhow!("Usage: boiler tool run <name> [args...]"))?;
                (n.as_str(), &args[2..])
            } else {
                (sub, &args[1..])
            };
            let mut scope: Option<ToolScope> = None;
            let mut timeout_secs = DEFAULT_TIMEOUT_SECS;
            let mut max_output: usize = 0;
            let mut pass_args: Vec<String> = Vec::new();
            let mut i = 0;
            while i < rest.len() {
                let a = &rest[i];
                if a == "--" {
                    pass_args.extend(rest[i + 1..].iter().cloned());
                    break;
                } else if a == "--scope" && pass_args.is_empty() {
                    i += 1;
                    let raw = rest.get(i).ok_or_else(|| anyhow!("missing --scope"))?;
                    scope = Some(ToolScope::from_str(raw)?);
                } else if a == "--timeout" {
                    i += 1;
                    timeout_secs = rest
                        .get(i)
                        .ok_or_else(|| anyhow!("missing --timeout"))?
                        .parse()?;
                } else if a == "--max-output" {
                    i += 1;
                    max_output = rest
                        .get(i)
                        .ok_or_else(|| anyhow!("missing --max-output"))?
                        .parse()?;
                } else {
                    pass_args.push(a.clone());
                }
                i += 1;
            }
            let (code, _, _, _) = run_tool(
                name,
                scope,
                &pass_args,
                timeout_secs,
                max_output,
                None,
                false,
            )?;
            if code != 0 {
                std::process::exit(code);
            }
            Ok(())
        }
    }
}

fn cmd_state(args: &[String]) -> Result<()> {
    let sub = args.first().map(String::as_str).unwrap_or("list");
    match sub {
        "list" => {
            for k in state_list()? {
                println!("{k}");
            }
            Ok(())
        }
        "get" => {
            let key = args
                .get(1)
                .ok_or_else(|| anyhow!("Usage: boiler state get <key>"))?;
            let val = state_get(key)?;
            println!("{val}");
            Ok(())
        }
        "set" => {
            let key = args
                .get(1)
                .ok_or_else(|| anyhow!("Usage: boiler state set <key> <json>"))?;
            let raw = args
                .get(2)
                .ok_or_else(|| anyhow!("Usage: boiler state set <key> <json>"))?;
            let val: Value = serde_json::from_str(raw).context("invalid JSON value")?;
            let saved = state_set(key, &val)?;
            println!("stored {saved}");
            Ok(())
        }
        "rm" | "delete" => {
            let key = args
                .get(1)
                .ok_or_else(|| anyhow!("Usage: boiler state rm <key>"))?;
            let deleted = state_delete(key)?;
            println!("removed {deleted}");
            Ok(())
        }
        "clear" => {
            let removed = state_clear()?;
            println!("cleared {removed} state entries");
            Ok(())
        }
        other => bail!("Unknown state subcommand: {other}. Expected list, get, set, rm, or clear"),
    }
}

fn validate_mem_key_cli(key: &str) -> Result<String> {
    if key.is_empty()
        || key.contains("..")
        || !key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        bail!("invalid session memory key `{key}`");
    }
    Ok(key.to_string())
}

fn cli_mem_session_dir() -> PathBuf {
    env::var("BOILER_SESSION_DIR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(".boiler_cache/session"))
}

fn cli_daemon_worker() -> Option<worker::WarmWorker> {
    if env::var("BOILER_NO_DAEMON").as_deref() == Ok("1")
        || env::var("BOILER_NO_WORKER").as_deref() == Ok("1")
        || worker::find_worker_bin().is_none()
    {
        return None;
    }
    let sock = resolve_toolchain(Path::new(".boiler_cache"))
        .map(|tc| worker::default_daemon_socket_path(&tc.prelude_dir))
        .unwrap_or_else(|_| worker::default_daemon_socket_path(Path::new(".")));
    if !worker::daemon_available_or_spawn(&sock) {
        return None;
    }
    #[cfg(unix)]
    {
        Some(worker::WarmWorker::daemon(sock))
    }
    #[cfg(not(unix))]
    {
        let _ = sock;
        None
    }
}

fn parse_mem_load_spec(raw: &str) -> Value {
    let trimmed = raw.trim();
    let (table_opt, rest) = match trimmed.split_once('=') {
        // A table name is an identifier, so the `=` of `git:log --since=2026-01-01` is not one.
        Some((left, right))
            if !left.trim().is_empty()
                && left
                    .trim()
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_') =>
        {
            (Some(left.trim().to_string()), right.trim())
        }
        _ => (None, trimmed),
    };
    let (path, sheet_opt) = if let Some((left, right)) = rest.rsplit_once('@') {
        let low = left.to_ascii_lowercase();
        if (low.ends_with(".xlsx")
            || low.ends_with(".xls")
            || low.ends_with(".ods")
            || low.ends_with(".json")
            || low.ends_with(".yaml")
            || low.ends_with(".yml")
            || low.ends_with(".toml"))
            && !right.trim().is_empty()
        {
            (left.to_string(), Some(right.trim().to_string()))
        } else {
            (rest.to_string(), None)
        }
    } else {
        (rest.to_string(), None)
    };
    let mut obj = serde_json::Map::new();
    obj.insert("path".to_string(), json!(path));
    if let Some(t) = table_opt {
        obj.insert("table".to_string(), json!(t));
    }
    if let Some(s) = sheet_opt {
        obj.insert("sheet".to_string(), json!(s));
    }
    Value::Object(obj)
}

type ParsedMemSqlArgs = (Option<String>, Vec<Value>, Option<String>, Option<String>);

fn parse_mem_sql_args(args: &[String]) -> Result<ParsedMemSqlArgs> {
    let mut specs = Vec::new();
    let mut out: Option<String> = None;
    let mut title: Option<String> = None;
    let mut sql: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--load" || a == "-l" {
            i += 1;
            let raw = args
                .get(i)
                .ok_or_else(|| anyhow!("missing [table=]path after {a}"))?;
            specs.push(parse_mem_load_spec(raw));
        } else if let Some(val) = a.strip_prefix("--load=") {
            specs.push(parse_mem_load_spec(val));
        } else if a == "--out" || a == "-o" {
            i += 1;
            let raw = args
                .get(i)
                .ok_or_else(|| anyhow!("missing output path after {a}"))?;
            out = Some(raw.clone());
        } else if let Some(val) = a.strip_prefix("--out=") {
            out = Some(val.to_string());
        } else if a == "--title" {
            i += 1;
            let raw = args
                .get(i)
                .ok_or_else(|| anyhow!("missing chart title after {a}"))?;
            title = Some(raw.clone());
        } else if let Some(val) = a.strip_prefix("--title=") {
            title = Some(val.to_string());
        } else if a == "-" {
            specs.push(json!({"path": "-"}));
        } else if a.starts_with('-') {
            bail!("Unknown flag for `boiler mem sql`: {a}. `boiler mem --help` lists the flags");
        } else if let Some(first) = &sql {
            bail!(
                "`boiler mem sql` takes one query, and each file goes behind `--load`: boiler mem sql --load {first} \"{a}\""
            );
        } else {
            sql = Some(a.clone());
        }
        i += 1;
    }
    if sql.is_none() && specs.is_empty() {
        bail!("Usage: boiler mem sql [--load [table=]path[@sheet]] [--out file] [--title text] \"<query>\"");
    }
    load_piped_input(&mut specs)?;
    Ok((sql, specs, out, title))
}

/// The file with the piped input of `boiler mem sql -`, removed at the end of the command.
static PIPED_INPUT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

fn remove_piped_input() {
    if let Some(file) = PIPED_INPUT.get() {
        let _ = fs::remove_file(file);
    }
}

/// `-` as a path of `boiler mem sql` is the piped input: JSON (one value or several, also one per
/// line), CSV or TSV. It goes to a file, because the loaders and the daemon read files. The table
/// is `stdin` unless the spec names one.
fn load_piped_input(specs: &mut [Value]) -> Result<()> {
    use std::io::{IsTerminal, Read};
    let mut piped = specs.iter_mut().filter(|s| s["path"] == "-");
    let Some(spec) = piped.next() else {
        return Ok(());
    };
    if piped.next().is_some() {
        bail!("`-` (the piped input) can be loaded only once");
    }
    if std::io::stdin().is_terminal() {
        bail!("`-` reads the piped input, but nothing is piped in");
    }
    let mut input = Vec::new();
    std::io::stdin()
        .read_to_end(&mut input)
        .context("failed to read the piped input")?;
    let text = String::from_utf8_lossy(&input);
    let text = text.trim_start();
    let first_line = text.lines().next().unwrap_or("");
    let ext = if text.is_empty() {
        bail!("no input on stdin for `-`");
    } else if text.starts_with(['{', '[']) || text.starts_with("\"{") || text.starts_with("\"[") {
        "json"
    } else if first_line.contains('\t') && !first_line.contains(',') {
        "tsv"
    } else {
        "csv"
    };
    let dir = env::current_dir()?.join(".boiler_cache/piped");
    fs::create_dir_all(&dir)?;
    let file = dir.join(format!("{}.{ext}", std::process::id()));
    fs::write(&file, &input)?;
    spec["path"] = json!(file);
    if spec.get("table").is_none() {
        spec["table"] = json!("stdin");
    }
    let _ = PIPED_INPUT.set(file);
    Ok(())
}

fn print_mem_sql_response(res: &Value) -> Result<()> {
    let only_rows = res.get("rows").is_some() || res.get("affected").is_some();
    if only_rows && res.get("written_path").is_none() {
        // `loaded` with its notes is not printed then, and stdout must stay plain JSON.
        for l in res["loaded"].as_array().into_iter().flatten() {
            if let Some(note) = l["note"].as_str() {
                eprintln!(
                    "boiler: table `{}`: {note}",
                    l["table"].as_str().unwrap_or("")
                );
            }
        }
    }
    if res.get("written_path").is_some() {
        println!("{}", serde_json::to_string_pretty(res)?);
    } else if let Some(rows) = res.get("rows") {
        println!("{}", serde_json::to_string_pretty(rows)?);
    } else if let Some(n) = res.get("affected").and_then(|v| v.as_u64()) {
        println!("affected={n}");
    } else {
        println!("{}", serde_json::to_string_pretty(res)?);
    }
    Ok(())
}

fn specs_total_bytes(specs: &[Value]) -> usize {
    specs
        .iter()
        .filter_map(|s| s.get("path").and_then(|p| p.as_str()))
        .filter_map(|p| fs::metadata(p).ok())
        .filter(|m| m.is_file())
        .map(|m| m.len() as usize)
        .sum()
}

fn cmd_mem(args: &[String]) -> Result<()> {
    let res = run_mem(args);
    remove_piped_input();
    res
}

fn run_mem(args: &[String]) -> Result<()> {
    let mut session_name: Option<String> = None;
    let mut rest_idx = 0usize;
    while rest_idx < args.len() {
        let a = &args[rest_idx];
        if a == "--session" {
            rest_idx += 1;
            let raw = args
                .get(rest_idx)
                .ok_or_else(|| anyhow!("missing session name after --session"))?;
            validate_tool_name(raw)?;
            session_name = Some(raw.clone());
            rest_idx += 1;
        } else if let Some(val) = a.strip_prefix("--session=") {
            validate_tool_name(val)?;
            session_name = Some(val.to_string());
            rest_idx += 1;
        } else {
            break;
        }
    }

    let sub_args = &args[rest_idx..];
    let sub = sub_args.first().map(String::as_str).unwrap_or("list");
    let cache_root = PathBuf::from(".boiler_cache");

    if sub == "sessions" {
        let mut as_json = false;
        for a in sub_args.get(1..).unwrap_or(&[]) {
            match a.as_str() {
                "--json" => as_json = true,
                other => bail!("Unknown flag for `boiler mem sessions`: {other}"),
            }
        }
        let sessions_root = cache_root.join("mem/sessions");
        let mut entries = Vec::new();
        if sessions_root.is_dir() {
            for e in fs::read_dir(&sessions_root)?.flatten() {
                let p = e.path();
                if p.is_dir() {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let sqlite_bytes = fs::metadata(p.join("mem.db")).map(|m| m.len()).unwrap_or(0);
                    let kv_keys = fs::read_dir(p.join("kv"))
                        .ok()
                        .map(|rd| rd.flatten().count())
                        .unwrap_or(0);
                    entries.push(json!({
                        "session": name,
                        "path": p.display().to_string(),
                        "sqlite_bytes": sqlite_bytes,
                        "kv_keys": kv_keys,
                    }));
                }
            }
        }
        entries.sort_by(|a, b| {
            a["session"]
                .as_str()
                .unwrap_or("")
                .cmp(b["session"].as_str().unwrap_or(""))
        });
        if as_json {
            println!("{}", serde_json::to_string_pretty(&entries)?);
        } else if entries.is_empty() {
            println!("(no named memory sessions)");
        } else {
            for e in &entries {
                println!(
                    "{:<20} sqlite={} B  kv_keys={}",
                    e["session"].as_str().unwrap_or(""),
                    e["sqlite_bytes"],
                    e["kv_keys"]
                );
            }
        }
        return Ok(());
    }

    let session_dir = match &session_name {
        Some(name) => cache_root.join("mem/sessions").join(name),
        None => cli_mem_session_dir(),
    };
    let kv_dir = session_dir.join("kv");

    // Named `--session <name>` uses isolated disk-backed session storage instead of the shared daemon DB.
    if session_name.is_none() {
        if let Some(mut dw) = cli_daemon_worker() {
            let mem_start = std::time::Instant::now();
            match sub {
                "list" => {
                    let res = dw.call_mem("list", None, None, None)?;
                    if let Some(arr) = res.as_array() {
                        for k in arr.iter().filter_map(|v| v.as_str()) {
                            println!("{k}");
                        }
                    }
                    return Ok(());
                }
                "get" => {
                    let key = validate_mem_key_cli(
                        sub_args
                            .get(1)
                            .ok_or_else(|| anyhow!("Usage: boiler mem get <key>"))?,
                    )?;
                    let val = dw.call_mem("get", Some(&key), None, None)?;
                    println!("{}", serde_json::to_string(&val)?);
                    return Ok(());
                }
                "set" => {
                    let key = validate_mem_key_cli(
                        sub_args
                            .get(1)
                            .ok_or_else(|| anyhow!("Usage: boiler mem set <key> <json>"))?,
                    )?;
                    let raw = sub_args
                        .get(2)
                        .ok_or_else(|| anyhow!("Usage: boiler mem set <key> <json>"))?;
                    let val: Value = serde_json::from_str(raw).context("invalid JSON value")?;
                    dw.call_mem("set", Some(&key), Some(&val), None)?;
                    println!("stored {key}");
                    return Ok(());
                }
                "rm" | "delete" => {
                    let key = validate_mem_key_cli(
                        sub_args
                            .get(1)
                            .ok_or_else(|| anyhow!("Usage: boiler mem rm <key>"))?,
                    )?;
                    let res = dw.call_mem("rm", Some(&key), None, None)?;
                    if res.as_bool() == Some(true) {
                        println!("removed {key}");
                        return Ok(());
                    } else {
                        bail!("mem key `{key}` not found");
                    }
                }
                "clear" => {
                    dw.call_mem("clear", None, None, None)?;
                    if session_dir.exists() {
                        let _ = fs::remove_dir_all(&session_dir);
                    }
                    println!("cleared session memory ({})", session_dir.display());
                    return Ok(());
                }
                "tables" => {
                    let res = dw.call_mem_req("tables", None, None, None, None, None)?;
                    let rendered = serde_json::to_string_pretty(&res)?;
                    println!("{rendered}");
                    compact::record_gain_event(
                        &cache_root,
                        "mem",
                        "mem:tables",
                        0,
                        Some((rendered.len(), rendered.len())),
                        mem_start.elapsed().as_secs_f64() * 1000.0,
                        true,
                    );
                    return Ok(());
                }
                "inspect" => {
                    let path = sub_args.get(1).map(String::as_str).unwrap_or(".");
                    let mut extra = serde_json::Map::new();
                    extra.insert("path".to_string(), json!(path));
                    let res =
                        dw.call_mem_req_ext("inspect", None, None, None, None, None, Some(&extra))?;
                    let rendered = serde_json::to_string_pretty(&res)?;
                    println!("{rendered}");
                    let src_b = fs::metadata(path)
                        .ok()
                        .filter(|m| m.is_file())
                        .map_or(0, |m| m.len() as usize);
                    compact::record_gain_event(
                        &cache_root,
                        "mem",
                        "mem:inspect",
                        src_b,
                        Some((rendered.len(), rendered.len())),
                        mem_start.elapsed().as_secs_f64() * 1000.0,
                        true,
                    );
                    return Ok(());
                }
                "load" => {
                    if sub_args.len() < 2 {
                        bail!("Usage: boiler mem load [table=]path[@sheet]...");
                    }
                    let specs: Vec<Value> = sub_args[1..]
                        .iter()
                        .map(|s| parse_mem_load_spec(s))
                        .collect();
                    let src_b = specs_total_bytes(&specs);
                    let res = dw.call_mem_req("load", None, None, None, Some(&specs), None)?;
                    let rendered = serde_json::to_string_pretty(&res)?;
                    println!("{rendered}");
                    compact::record_gain_event(
                        &cache_root,
                        "mem",
                        "mem:load",
                        src_b,
                        Some((rendered.len(), rendered.len())),
                        mem_start.elapsed().as_secs_f64() * 1000.0,
                        true,
                    );
                    return Ok(());
                }
                "sql" => {
                    let (sql, specs, out, title) = parse_mem_sql_args(&sub_args[1..])?;
                    let src_b = specs_total_bytes(&specs);
                    let mut extra = serde_json::Map::new();
                    if let Some(t) = title.as_deref() {
                        extra.insert("title".to_string(), json!(t));
                    }
                    let res = dw.call_mem_req_ext(
                        "sql",
                        None,
                        None,
                        sql.as_deref(),
                        Some(&specs),
                        out.as_deref(),
                        (!extra.is_empty()).then_some(&extra),
                    )?;
                    let out_b = serde_json::to_string_pretty(&res)
                        .map(|s| s.len())
                        .unwrap_or(0);
                    compact::record_gain_event(
                        &cache_root,
                        "mem",
                        "mem:sql",
                        src_b,
                        Some((out_b, out_b)),
                        mem_start.elapsed().as_secs_f64() * 1000.0,
                        true,
                    );
                    return print_mem_sql_response(&res);
                }
                _ => {}
            }
        }
    }

    match sub {
        "list" => {
            let mut keys = Vec::new();
            if kv_dir.is_dir() {
                for e in fs::read_dir(&kv_dir)?.flatten() {
                    let p = e.path();
                    if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("bin") {
                        if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                            keys.push(stem.to_string());
                        }
                    }
                }
            }
            keys.sort();
            for k in keys {
                println!("{k}");
            }
            Ok(())
        }
        "get" => {
            let key = validate_mem_key_cli(
                sub_args
                    .get(1)
                    .ok_or_else(|| anyhow!("Usage: boiler mem get <key>"))?,
            )?;
            let raw = fs::read_to_string(kv_dir.join(format!("{key}.bin")))
                .with_context(|| format!("failed to read mem key `{key}`"))?;
            println!("{raw}");
            Ok(())
        }
        "set" => {
            let key = validate_mem_key_cli(
                sub_args
                    .get(1)
                    .ok_or_else(|| anyhow!("Usage: boiler mem set <key> <json>"))?,
            )?;
            let raw = sub_args
                .get(2)
                .ok_or_else(|| anyhow!("Usage: boiler mem set <key> <json>"))?;
            let val: Value = serde_json::from_str(raw).context("invalid JSON value")?;
            fs::create_dir_all(&kv_dir)?;
            fs::write(
                kv_dir.join(format!("{key}.bin")),
                serde_json::to_vec(&val)?,
            )?;
            println!("stored {key}");
            Ok(())
        }
        "rm" | "delete" => {
            let key = validate_mem_key_cli(
                sub_args
                    .get(1)
                    .ok_or_else(|| anyhow!("Usage: boiler mem rm <key>"))?,
            )?;
            let p = kv_dir.join(format!("{key}.bin"));
            if !p.exists() {
                bail!("mem key `{key}` not found");
            }
            fs::remove_file(p)?;
            println!("removed {key}");
            Ok(())
        }
        "clear" => {
            if session_dir.exists() {
                fs::remove_dir_all(&session_dir)?;
            }
            println!("cleared session memory ({})", session_dir.display());
            Ok(())
        }
        "tables" | "inspect" | "load" | "sql" => {
            let (sql_opt, specs, out_opt, title_opt, inspect_path) = match sub {
                "tables" => (None, Vec::new(), None, None, ".".to_string()),
                "inspect" => (
                    None,
                    Vec::new(),
                    None,
                    None,
                    sub_args.get(1).cloned().unwrap_or_else(|| ".".to_string()),
                ),
                "load" => {
                    if sub_args.len() < 2 {
                        bail!("Usage: boiler mem load [table=]path[@sheet]...");
                    }
                    (
                        None,
                        sub_args[1..]
                            .iter()
                            .map(|s| parse_mem_load_spec(s))
                            .collect(),
                        None,
                        None,
                        ".".to_string(),
                    )
                }
                _ => {
                    let (s, sp, o, t) = parse_mem_sql_args(&sub_args[1..])?;
                    (s, sp, o, t, ".".to_string())
                }
            };
            let snippet = r#"let action = env_var("BOILER_MEM_ACTION").unwrap_or_default();
if action == "tables" {
    println!("{}", serde_json::to_string_pretty(&json!({"tables": mem_sql_list_tables()?}))?);
    return Ok(());
}
if action == "inspect" {
    let p = env_var("BOILER_MEM_INSPECT_PATH").unwrap_or_else(|| ".".to_string());
    println!("{}", serde_json::to_string_pretty(&mem_inspect_path(&p)?)?);
    return Ok(());
}
let specs: Value = serde_json::from_str(&env_var("BOILER_MEM_LOAD_JSON").unwrap_or_else(|| "[]".to_string()))?;
let mut loaded = Vec::new();
if let Some(arr) = specs.as_array() {
    let derived = derive_sql_table_names(arr);
    for (spec, tbl) in arr.iter().zip(derived.into_iter()) {
        let p = spec.str_at("path");
        let sh_opt = spec.get("sheet").and_then(|v| v.as_str()).map(str::to_string);
        loaded.push(mem_sql_load_cached(&tbl, &p, sh_opt.as_deref())?);
    }
}
if action == "load" {
    println!("{}", serde_json::to_string_pretty(&json!({"loaded": loaded}))?);
    return Ok(());
}
let q = env_var("BOILER_MEM_SQL").unwrap_or_default();
if q.trim().is_empty() {
    println!("{}", serde_json::to_string_pretty(&json!({"loaded": loaded}))?);
    return Ok(());
}
if let Some(out_path) = env_var("BOILER_MEM_OUT").filter(|s| !s.trim().is_empty()) {
    let title = env_var("BOILER_MEM_TITLE");
    let n = mem_sql_write_query_opts(&q, &out_path, title.as_deref())?;
    let mut obj = serde_json::Map::new();
    if !loaded.is_empty() { obj.insert("loaded".to_string(), Value::Array(loaded)); }
    obj.insert("written_path".to_string(), json!(out_path));
    obj.insert("written_rows".to_string(), json!(n));
    obj.extend(mem_written_info(&out_path));
    println!("{}", serde_json::to_string_pretty(&Value::Object(obj))?);
    return Ok(());
}
for l in &loaded {
    if let Some(note) = l["note"].as_str() { eprintln!("boiler: table `{}`: {note}", l.str_at("table")); }
}
let res = mem_sql_run(&q)?;
match res.get("rows") {
    Some(rows) => println!("{}", serde_json::to_string_pretty(rows)?),
    None => println!("affected={}", res["affected"]),
}"#;
            let src_b = specs_total_bytes(&specs);
            let mut extra_env = vec![
                ("BOILER_MEM_ACTION".to_string(), sub.to_string()),
                ("BOILER_MEM_SQL".to_string(), sql_opt.unwrap_or_default()),
                (
                    "BOILER_MEM_LOAD_JSON".to_string(),
                    serde_json::to_string(&specs)?,
                ),
                ("BOILER_MEM_OUT".to_string(), out_opt.unwrap_or_default()),
                ("BOILER_MEM_TITLE".to_string(), title_opt.unwrap_or_default()),
                ("BOILER_MEM_INSPECT_PATH".to_string(), inspect_path),
            ];
            if session_name.is_some() {
                extra_env.push((
                    "BOILER_SESSION_DIR".to_string(),
                    session_dir.to_string_lossy().into_owned(),
                ));
            }
            let res = run_snippet(RunOptions {
                code: snippet.to_string(),
                display_name: "<mem-sql>".to_string(),
                release: false,
                no_cache: false,
                auto_heal: false,
                timeout_secs: DEFAULT_TIMEOUT_SECS,
                max_output: 0,
                save_as: None,
                save_scope: None,
                save_desc: None,
                save_tags: Vec::new(),
                save_usage: None,
                stdin_data: None,
                capture_output: true,
                args: Vec::new(),
                packs: Vec::new(),
                extra_env,
                backend: Backend::Auto,
                read_only: false,
                no_net: false,
                dry_run: false,
            })?;
            print!("{}", res.stdout);
            eprint!("{}", res.stderr);
            if res.exit_code == 0 {
                let out_b = res.stdout.len();
                compact::record_gain_event(
                    &cache_root,
                    "mem",
                    &format!("mem:{sub}"),
                    src_b,
                    Some((out_b, out_b)),
                    res.total_ms,
                    res.cache_hit,
                );
            }
            if res.exit_code != 0 {
                remove_piped_input();
                std::process::exit(res.exit_code);
            }
            Ok(())
        }
        other => bail!("Unknown mem subcommand: {other}. Expected list, get, set, rm, clear, tables, inspect, load, sql, or sessions"),
    }
}

fn cmd_pack(args: &[String]) -> Result<()> {
    let sub = args.first().map(String::as_str).unwrap_or("list");
    match sub {
        "list" => {
            let mut scope: Option<PackScope> = None;
            let mut as_json = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--scope" => {
                        i += 1;
                        let raw = args
                            .get(i)
                            .ok_or_else(|| anyhow!("missing scope after --scope"))?;
                        if raw != "all" {
                            scope = Some(PackScope::from_str(raw)?);
                        }
                    }
                    "--json" => as_json = true,
                    other => bail!("Unknown flag for `boiler pack list`: {other}"),
                }
                i += 1;
            }
            let items = list_packs(scope)?;
            let any_inactive = items.iter().any(|(m, _)| !packs::pack_active(m.scope));
            if as_json {
                let vals: Vec<Value> = items
                    .iter()
                    .map(|(m, built)| {
                        let mut v = m.to_json_value(*built);
                        v["active"] = Value::Bool(packs::pack_active(m.scope));
                        v
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&vals)?);
            } else if items.is_empty() {
                println!("(no packs declared; add one with `boiler pack add <name> ...`)");
            } else {
                for (m, built) in items {
                    let crates_list: Vec<String> = m.crates.keys().cloned().collect();
                    let crates_s = if crates_list.is_empty() {
                        "helpers-only".to_string()
                    } else {
                        crates_list.join(", ")
                    };
                    let status = if built { "built" } else { "unbuilt" };
                    let desc = if m.description.is_empty() {
                        String::new()
                    } else {
                        format!(" — {}", m.description)
                    };
                    println!(
                        "{:<20} [{:<7}] [{status:<7}] ({crates_s}){desc}{}",
                        m.name,
                        m.scope.as_str(),
                        if packs::pack_active(m.scope) {
                            ""
                        } else {
                            "  (not active)"
                        }
                    );
                }
            }
            if any_inactive {
                eprintln!("{}", tools::TRUST_NOTE);
            }
            Ok(())
        }
        "show" => {
            let name = args
                .get(1)
                .ok_or_else(|| anyhow!("Usage: boiler pack show <name> [--scope project|global]"))?;
            let mut scope: Option<PackScope> = None;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--scope" => {
                        i += 1;
                        scope = Some(PackScope::from_str(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing scope after --scope"))?,
                        )?);
                    }
                    other => bail!("Unknown flag for `boiler pack show`: {other}"),
                }
                i += 1;
            }
            let (meta, built, helpers) = show_pack(name, scope)?;
            println!("name: {} ({})", meta.name, meta.scope.as_str());
            println!("crate_ident: {}", meta.crate_ident());
            println!("built: {built}");
            if !meta.description.is_empty() {
                println!("description: {}", meta.description);
            }
            if !meta.tags.is_empty() {
                println!("tags: {}", meta.tags.join(", "));
            }
            let crates_json: Vec<String> = meta
                .crates
                .iter()
                .map(|(k, v)| format!("{k}={}", v.to_json_value()))
                .collect();
            println!("crates: {}", crates_json.join(", "));
            if let Some(src) = helpers {
                println!("--- helpers source ---\n{src}");
            }
            Ok(())
        }
        "add" => {
            let name = args.get(1).ok_or_else(|| {
                anyhow!(
                    "Usage: boiler pack add <name> [--crates name=ver,...] [--scope project|global] [--desc \"...\"] [--tags \"a,b\"] [--helpers file.rs | --helpers-code \"...\"] [--no-build] [--offline]"
                )
            })?;
            let mut scope = PackScope::Project;
            let mut desc = String::new();
            let mut tags: Vec<String> = Vec::new();
            let mut crates: BTreeMap<String, CrateDepSpec> = BTreeMap::new();
            let mut helpers_code: Option<String> = None;
            let mut build_now = true;
            let mut offline = false;

            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--scope" => {
                        i += 1;
                        scope = PackScope::from_str(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing scope after --scope"))?,
                        )?;
                    }
                    "--desc" | "--description" => {
                        i += 1;
                        desc = args
                            .get(i)
                            .ok_or_else(|| anyhow!("missing text after --desc"))?
                            .clone();
                    }
                    "--tags" => {
                        i += 1;
                        tags = parse_tags_csv(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing tags after --tags"))?,
                        );
                    }
                    "--crates" => {
                        i += 1;
                        let raw = args
                            .get(i)
                            .ok_or_else(|| anyhow!("missing crate list after --crates"))?;
                        let mut depth = 0usize;
                        let mut cur = String::new();
                        for ch in raw.chars() {
                            match ch {
                                '[' => {
                                    depth += 1;
                                    cur.push(ch);
                                }
                                ']' => {
                                    depth = depth.saturating_sub(1);
                                    cur.push(ch);
                                }
                                ',' if depth == 0 => {
                                    if !cur.trim().is_empty() {
                                        let (cn, cs) = parse_crate_spec(&cur)?;
                                        crates.insert(cn, cs);
                                    }
                                    cur.clear();
                                }
                                _ => cur.push(ch),
                            }
                        }
                        if !cur.trim().is_empty() {
                            let (cn, cs) = parse_crate_spec(&cur)?;
                            crates.insert(cn, cs);
                        }
                    }
                    "--crate" => {
                        i += 1;
                        let raw = args
                            .get(i)
                            .ok_or_else(|| anyhow!("missing crate spec after --crate"))?;
                        let (cn, cs) = parse_crate_spec(raw)?;
                        crates.insert(cn, cs);
                    }
                    "--helpers" => {
                        i += 1;
                        let path = args
                            .get(i)
                            .ok_or_else(|| anyhow!("missing file path after --helpers"))?;
                        helpers_code = Some(
                            fs::read_to_string(path)
                                .with_context(|| format!("failed to read helpers file {path}"))?,
                        );
                    }
                    "--helpers-code" => {
                        i += 1;
                        helpers_code = Some(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing code after --helpers-code"))?
                                .clone(),
                        );
                    }
                    "--no-build" => build_now = false,
                    "--offline" => offline = true,
                    other => bail!("Unknown flag for `boiler pack add`: {other}"),
                }
                i += 1;
            }

            if let Some(note) = packs::bundled_crates_note(&crates) {
                eprintln!("{note}");
            }
            let (meta, resolved) = add_pack(
                name,
                scope,
                &desc,
                tags,
                crates,
                helpers_code.as_deref(),
                build_now,
                offline,
            )?;
            if let Some(rp) = resolved {
                println!(
                    "added & built pack `{}` ({}) -> {}",
                    meta.name,
                    meta.scope.as_str(),
                    rp.dylib_path.display()
                );
            } else {
                println!("added pack `{}` ({})", meta.name, meta.scope.as_str());
            }
            if !packs::pack_active(meta.scope) {
                eprintln!("{}", tools::TRUST_NOTE);
            }
            Ok(())
        }
        "build" => {
            let mut target: Option<String> = None;
            let mut all = false;
            let mut scope: Option<PackScope> = None;
            let mut offline = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--all" => all = true,
                    "--offline" => offline = true,
                    "--scope" => {
                        i += 1;
                        scope = Some(PackScope::from_str(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing scope after --scope"))?,
                        )?);
                    }
                    s if s.starts_with('-') => bail!("Unknown flag for `boiler pack build`: {s}"),
                    s if target.is_none() => target = Some(s.to_string()),
                    other => bail!("Unexpected arg for `boiler pack build`: {other}"),
                }
                i += 1;
            }
            if all {
                let items = list_packs(scope)?;
                for (m, _) in items {
                    let rp = build_pack(&m.name, Some(m.scope), offline)?;
                    println!(
                        "built `{}` ({}) -> {}",
                        rp.name,
                        m.scope.as_str(),
                        rp.dylib_path.display()
                    );
                }
                Ok(())
            } else {
                let name = target.ok_or_else(|| {
                    anyhow!("Usage: boiler pack build <name | --all> [--scope project|global] [--offline]")
                })?;
                let rp = build_pack(&name, scope, offline)?;
                println!("built `{}` -> {}", rp.name, rp.dylib_path.display());
                Ok(())
            }
        }
        "export" => {
            let name = args.get(1).ok_or_else(|| {
                anyhow!("Usage: boiler pack export <name> [-o <out.tar.gz>] [--scope project|global] [--offline]")
            })?;
            let mut scope: Option<PackScope> = None;
            let mut out_path = PathBuf::from(format!("{name}-pack.tar.gz"));
            let mut offline = false;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "-o" | "--output" => {
                        i += 1;
                        out_path = PathBuf::from(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing path after -o"))?,
                        );
                    }
                    "--scope" => {
                        i += 1;
                        scope = Some(PackScope::from_str(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing scope after --scope"))?,
                        )?);
                    }
                    "--offline" => offline = true,
                    other => bail!("Unknown flag for `boiler pack export`: {other}"),
                }
                i += 1;
            }
            let (written, sha256) = export_pack_wheel(name, scope, &out_path, offline)?;
            println!(
                "exported pack `{name}` -> {} (sha256: {sha256})",
                written.display()
            );
            Ok(())
        }
        "install" => {
            let source = args.get(1).ok_or_else(|| {
                anyhow!("Usage: boiler pack install <file.tar.gz|url> [--scope project|global] [--sha256 <hex>] [--offline]")
            })?;
            let mut scope = PackScope::Project;
            let mut sha256: Option<String> = None;
            let mut offline = false;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--scope" => {
                        i += 1;
                        scope = PackScope::from_str(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing scope after --scope"))?,
                        )?;
                    }
                    "--sha256" => {
                        i += 1;
                        sha256 = Some(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing hex digest after --sha256"))?
                                .clone(),
                        );
                    }
                    "--offline" => offline = true,
                    other => bail!("Unknown flag for `boiler pack install`: {other}"),
                }
                i += 1;
            }
            let (meta, rp, prebuilt) =
                install_pack_wheel(source, scope, sha256.as_deref(), offline)?;
            let mode = if prebuilt {
                "prebuilt"
            } else {
                "rebuilt-for-local-abi"
            };
            println!(
                "installed pack `{}` ({}, {mode}) -> {}",
                meta.name,
                meta.scope.as_str(),
                rp.dylib_path.display()
            );
            Ok(())
        }
        "rm" | "remove" => {
            let name = args
                .get(1)
                .ok_or_else(|| anyhow!("Usage: boiler pack rm <name> [--scope project|global]"))?;
            let mut scope: Option<PackScope> = None;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--scope" => {
                        i += 1;
                        scope = Some(PackScope::from_str(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing scope after --scope"))?,
                        )?);
                    }
                    other => bail!("Unknown flag for `boiler pack rm`: {other}"),
                }
                i += 1;
            }
            let removed_from = remove_pack(name, scope)?;
            println!("removed pack `{name}` from `{}` scope", removed_from.as_str());
            Ok(())
        }
        "extend" => {
            let usage = "Usage: boiler pack extend <name> <--helpers file.rs | --helpers-code \"...\"> [--scope project|global] [--offline]";
            let name = args.get(1).ok_or_else(|| anyhow!("{usage}"))?;
            let mut scope: Option<PackScope> = None;
            let mut code = String::new();
            let mut offline = false;
            let mut rest = args[2..].iter();
            while let Some(flag) = rest.next() {
                let mut value = || {
                    rest.next()
                        .ok_or_else(|| anyhow!("missing value after {flag}"))
                };
                match flag.as_str() {
                    "--scope" => scope = Some(PackScope::from_str(value()?)?),
                    "--helpers-code" => code = value()?.clone(),
                    "--helpers" => {
                        let path = value()?;
                        code = fs::read_to_string(path)
                            .with_context(|| format!("failed to read helpers file {path}"))?;
                    }
                    "--offline" => offline = true,
                    other => bail!("Unknown flag for `boiler pack extend`: {other}\n{usage}"),
                }
            }
            let (meta, _) = packs::extend_pack(name, scope, &code, offline)?;
            println!("extended pack `{}` ({})", meta.name, meta.scope.as_str());
            if !packs::pack_active(meta.scope) {
                eprintln!("{}", tools::TRUST_NOTE);
            }
            Ok(())
        }
        other => bail!("Unknown pack subcommand: {other}. Expected list, show, add, extend, build, export, install, or rm"),
    }
}

fn cmd_upstream(args: &[String]) -> Result<()> {
    let sub = args.first().map(String::as_str).unwrap_or("list");
    match sub {
        "list" => {
            let mut scope: Option<UpstreamScope> = None;
            let mut as_json = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--scope" => {
                        i += 1;
                        scope = Some(UpstreamScope::from_str(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing scope after --scope"))?,
                        )?);
                    }
                    "--json" => as_json = true,
                    other => bail!("Unknown flag for `boiler upstream list`: {other}"),
                }
                i += 1;
            }
            let inactive = upstreams::inactive_project_upstreams();
            let items: Vec<UpstreamConfig> = load_all_upstreams()
                .into_values()
                .chain(inactive.iter().cloned())
                .filter(|c| scope.map(|s| c.scope == s).unwrap_or(true))
                .collect();
            let is_inactive = |c: &UpstreamConfig| {
                c.scope == UpstreamScope::Project && inactive.iter().any(|i| i.name == c.name)
            };
            if as_json {
                let vals: Vec<Value> = items
                    .iter()
                    .map(|c| {
                        let mut v = c.to_summary_json();
                        v["active"] = Value::Bool(!is_inactive(c));
                        v
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&vals)?);
            } else if items.is_empty() {
                println!(
                    "(no upstreams configured; use `boiler upstream add ...` or `boiler upstream import --auto`)"
                );
            } else {
                for c in &items {
                    let s = c.to_summary_json();
                    println!(
                        "{:<18} [{:<7}] [{:<5}] {}{}",
                        c.name,
                        c.scope.as_str(),
                        c.transport_kind(),
                        s["target"].as_str().unwrap_or(""),
                        if is_inactive(c) { "  (not active)" } else { "" }
                    );
                }
            }
            if !inactive.is_empty() {
                eprintln!("{}", tools::TRUST_NOTE);
            }
            Ok(())
        }
        "search" => {
            let mut server: Option<String> = None;
            let mut query_parts: Vec<String> = Vec::new();
            let mut as_json = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--server" => {
                        i += 1;
                        server = Some(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing server after --server"))?
                                .clone(),
                        );
                    }
                    "--json" => as_json = true,
                    s if s.starts_with('-') => bail!("Unknown flag for `boiler upstream search`: {s}"),
                    s => query_parts.push(s.to_string()),
                }
                i += 1;
            }
            let query = if query_parts.is_empty() {
                None
            } else {
                Some(query_parts.join(" "))
            };
            let mut mgr = UpstreamManager::from_env();
            let items = mgr.search_tools(server.as_deref(), query.as_deref())?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&items)?);
            } else if items.is_empty() {
                println!("(no matching upstream tools)");
            } else {
                for t in items {
                    println!(
                        "{}.{} — {}",
                        t["server"].as_str().unwrap_or(""),
                        t["name"].as_str().unwrap_or(""),
                        t["description"].as_str().unwrap_or("")
                    );
                }
            }
            Ok(())
        }
        "inspect" => {
            let server = args
                .get(1)
                .ok_or_else(|| anyhow!("Usage: boiler upstream inspect <server> <tool>"))?;
            let tool = args
                .get(2)
                .ok_or_else(|| anyhow!("Usage: boiler upstream inspect <server> <tool>"))?;
            let mut mgr = UpstreamManager::from_env();
            let detail = mgr.inspect_tool(server, tool)?;
            println!("{}", serde_json::to_string_pretty(&detail)?);
            Ok(())
        }
        "test" => {
            let name = args
                .get(1)
                .ok_or_else(|| anyhow!("Usage: boiler upstream test <name>"))?;
            let mut mgr = UpstreamManager::from_env();
            let tools = mgr.list_tools(name)?;
            println!("ok: `{name}` reachable ({} tool(s))", tools.len());
            Ok(())
        }
        "add" => {
            let name = args.get(1).ok_or_else(|| {
                anyhow!(
                    "Usage: boiler upstream add <name> (--command <bin> [--arg ...] [--env K=V] [--cwd dir] | --url <url> [--header K=V]) [--scope project|global] [--allow glob] [--deny glob] [--max-calls N]"
                )
            })?;
            let mut scope = UpstreamScope::Project;
            let mut command: Option<String> = None;
            let mut cmd_args: Vec<String> = Vec::new();
            let mut env_map: BTreeMap<String, String> = BTreeMap::new();
            let mut cwd: Option<String> = None;
            let mut url: Option<String> = None;
            let mut headers: BTreeMap<String, String> = BTreeMap::new();
            let mut allow: Vec<String> = Vec::new();
            let mut deny: Vec<String> = Vec::new();
            let mut max_calls: Option<usize> = None;

            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--scope" => {
                        i += 1;
                        scope = UpstreamScope::from_str(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing scope after --scope"))?,
                        )?;
                    }
                    "--command" => {
                        i += 1;
                        command = Some(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing command after --command"))?
                                .clone(),
                        );
                    }
                    "--arg" => {
                        i += 1;
                        cmd_args.push(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing value after --arg"))?
                                .clone(),
                        );
                    }
                    "--env" => {
                        i += 1;
                        let kv = args
                            .get(i)
                            .ok_or_else(|| anyhow!("missing KEY=VAL after --env"))?;
                        let (k, v) = kv
                            .split_once('=')
                            .ok_or_else(|| anyhow!("expected KEY=VAL for --env, got `{kv}`"))?;
                        env_map.insert(k.to_string(), v.to_string());
                    }
                    "--cwd" => {
                        i += 1;
                        cwd = Some(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing path after --cwd"))?
                                .clone(),
                        );
                    }
                    "--url" => {
                        i += 1;
                        url = Some(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing URL after --url"))?
                                .clone(),
                        );
                    }
                    "--header" => {
                        i += 1;
                        let kv = args
                            .get(i)
                            .ok_or_else(|| anyhow!("missing Key:Val or Key=Val after --header"))?;
                        let (k, v) = kv
                            .split_once(':')
                            .or_else(|| kv.split_once('='))
                            .ok_or_else(|| anyhow!("expected Key=Val for --header, got `{kv}`"))?;
                        headers.insert(k.trim().to_string(), v.trim().to_string());
                    }
                    "--allow" => {
                        i += 1;
                        let raw = args
                            .get(i)
                            .ok_or_else(|| anyhow!("missing glob after --allow"))?;
                        allow.extend(parse_tags_csv(raw));
                    }
                    "--deny" => {
                        i += 1;
                        let raw = args
                            .get(i)
                            .ok_or_else(|| anyhow!("missing glob after --deny"))?;
                        deny.extend(parse_tags_csv(raw));
                    }
                    "--max-calls" => {
                        i += 1;
                        let raw = args
                            .get(i)
                            .ok_or_else(|| anyhow!("missing number after --max-calls"))?;
                        max_calls = Some(raw.parse().context("invalid --max-calls")?);
                    }
                    "--" => {
                        cmd_args.extend(args[i + 1..].iter().cloned());
                        break;
                    }
                    other => bail!("Unknown flag for `boiler upstream add`: {other}"),
                }
                i += 1;
            }

            let transport = match (url, command) {
                (Some(u), None) => UpstreamTransport::Http { url: u, headers },
                (None, Some(c)) => UpstreamTransport::Stdio {
                    command: c,
                    args: cmd_args,
                    env: env_map,
                    cwd,
                },
                (Some(_), Some(_)) => bail!("pass either `--command` or `--url`, not both"),
                (None, None) => bail!("missing `--command <bin>` or `--url <url>`"),
            };

            let cfg = UpstreamConfig {
                name: name.to_string(),
                scope,
                transport,
                allow,
                deny,
                max_calls_per_run: max_calls,
            };
            save_upstream(cfg)?;
            println!("added upstream `{name}` ({})", scope.as_str());
            if scope == UpstreamScope::Project && !tools::workspace_trusted(Path::new(".")) {
                eprintln!("{}", tools::TRUST_NOTE);
            }
            Ok(())
        }
        "import" => {
            let mut scope = UpstreamScope::Project;
            let mut auto = false;
            let mut explicit_paths: Vec<PathBuf> = Vec::new();
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--scope" => {
                        i += 1;
                        scope = UpstreamScope::from_str(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing scope after --scope"))?,
                        )?;
                    }
                    "--auto" => auto = true,
                    s if s.starts_with('-') => bail!("Unknown flag for `boiler upstream import`: {s}"),
                    p => explicit_paths.push(PathBuf::from(p)),
                }
                i += 1;
            }
            if !auto && explicit_paths.is_empty() {
                auto = true;
            }
            let scan_paths = if auto {
                let mut all = default_host_mcp_config_paths();
                all.extend(explicit_paths);
                all
            } else {
                explicit_paths
            };
            let (imported, skipped) = import_upstreams_from_paths(&scan_paths, scope)?;
            println!(
                "imported {} upstream(s) to {} scope: {:?} (skipped self: {:?})",
                imported.len(),
                scope.as_str(),
                imported,
                skipped
            );
            Ok(())
        }
        "export" => {
            let name = args.get(1).ok_or_else(|| {
                anyhow!("Usage: boiler pack export <name> [-o <out.tar.gz>] [--scope project|global] [--offline]")
            })?;
            let mut scope: Option<PackScope> = None;
            let mut out_path = PathBuf::from(format!("{name}-pack.tar.gz"));
            let mut offline = false;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "-o" | "--output" => {
                        i += 1;
                        out_path = PathBuf::from(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing path after -o"))?,
                        );
                    }
                    "--scope" => {
                        i += 1;
                        scope = Some(PackScope::from_str(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing scope after --scope"))?,
                        )?);
                    }
                    "--offline" => offline = true,
                    other => bail!("Unknown flag for `boiler pack export`: {other}"),
                }
                i += 1;
            }
            let (written, sha256) = export_pack_wheel(name, scope, &out_path, offline)?;
            println!(
                "exported pack `{name}` -> {} (sha256: {sha256})",
                written.display()
            );
            Ok(())
        }
        "install" => {
            let source = args.get(1).ok_or_else(|| {
                anyhow!("Usage: boiler pack install <file.tar.gz|url> [--scope project|global] [--sha256 <hex>] [--offline]")
            })?;
            let mut scope = PackScope::Project;
            let mut sha256: Option<String> = None;
            let mut offline = false;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--scope" => {
                        i += 1;
                        scope = PackScope::from_str(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing scope after --scope"))?,
                        )?;
                    }
                    "--sha256" => {
                        i += 1;
                        sha256 = Some(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing hex digest after --sha256"))?
                                .clone(),
                        );
                    }
                    "--offline" => offline = true,
                    other => bail!("Unknown flag for `boiler pack install`: {other}"),
                }
                i += 1;
            }
            let (meta, rp, prebuilt) =
                install_pack_wheel(source, scope, sha256.as_deref(), offline)?;
            let mode = if prebuilt {
                "prebuilt"
            } else {
                "rebuilt-for-local-abi"
            };
            println!(
                "installed pack `{}` ({}, {mode}) -> {}",
                meta.name,
                meta.scope.as_str(),
                rp.dylib_path.display()
            );
            Ok(())
        }
        "rm" | "remove" => {
            let name = args
                .get(1)
                .ok_or_else(|| anyhow!("Usage: boiler upstream rm <name> [--scope project|global]"))?;
            let mut scope: Option<UpstreamScope> = None;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--scope" => {
                        i += 1;
                        scope = Some(UpstreamScope::from_str(
                            args.get(i)
                                .ok_or_else(|| anyhow!("missing scope after --scope"))?,
                        )?);
                    }
                    other => bail!("Unknown flag for `boiler upstream rm`: {other}"),
                }
                i += 1;
            }
            let removed = remove_upstream(name, scope)?;
            println!("removed upstream `{name}` from `{}` scope", removed.as_str());
            Ok(())
        }
        other => bail!(
            "Unknown upstream subcommand: {other}. Expected list, search, inspect, add, import, rm, or test"
        ),
    }
}

fn dir_stats_recursive(dir: &Path) -> (usize, u64) {
    let mut count = 0usize;
    let mut bytes = 0u64;
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                let (c, b) = dir_stats_recursive(&p);
                count += c;
                bytes += b;
            } else if let Ok(m) = e.metadata() {
                if m.is_file() {
                    count += 1;
                    bytes += m.len();
                }
            }
        }
    }
    (count, bytes)
}

fn cmd_init(args: &[String]) -> Result<()> {
    if !args.is_empty() {
        let mut agents_mode = false;
        let mut dry_run = false;
        let mut refresh = false;
        let mut as_json = false;
        let mut targets: Vec<String> = Vec::new();
        for a in args {
            match a.as_str() {
                "--agents" => agents_mode = true,
                "--refresh" => {
                    agents_mode = true;
                    refresh = true;
                }
                "--claude" => {
                    agents_mode = true;
                    targets.push("claude".to_string());
                }
                "--cursor" => {
                    agents_mode = true;
                    targets.push("cursor".to_string());
                }
                "--codex" => {
                    agents_mode = true;
                    targets.push("codex".to_string());
                }
                "--antigravity" => {
                    agents_mode = true;
                    targets.push("antigravity".to_string());
                }
                "--gemini" => {
                    agents_mode = true;
                    targets.push("gemini".to_string());
                }
                "--dry-run" => {
                    agents_mode = true;
                    dry_run = true;
                }
                "--json" => {
                    agents_mode = true;
                    as_json = true;
                }
                other => bail!(
                    "Unknown argument for `boiler init`: {other}. Expected no args or --agents [--claude|--cursor|--codex|--antigravity|--gemini] [--dry-run] [--json], or --refresh"
                ),
            }
        }
        if agents_mode {
            let home = env::var("HOME")
                .or_else(|_| env::var("USERPROFILE"))
                .context("HOME/USERPROFILE environment variable not set")?;
            if refresh {
                for line in hook::refresh_skills(Path::new(&home)) {
                    println!("{line}");
                }
                return Ok(());
            }
            let boiler_bin = hook::registered_exe();
            let report = hook::init_agents_in(Path::new(&home), &boiler_bin, &targets, dry_run)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                let mode = if dry_run { " (dry-run)" } else { "" };
                println!(
                    "Boiler agent onboarding{mode} (boiler={}):",
                    report["boiler_bin"].as_str().unwrap_or("boiler")
                );
                if let Some(arr) = report["agents"].as_array() {
                    if arr.is_empty() {
                        println!("  no supported agent directories detected under {home}; pass --claude, --cursor, --codex, --antigravity, or --gemini explicitly.");
                    } else {
                        for item in arr {
                            let agent = item["agent"].as_str().unwrap_or("?");
                            let mcp_st = item["mcp_status"].as_str().unwrap_or("?");
                            let sk_st = item["skill_status"].as_str().unwrap_or("?");
                            let hk = item.get("hook_status").and_then(|v| v.as_str());
                            if let Some(hk_st) = hk {
                                println!(
                                    "  {:<12} mcp={:<12} skill={:<12} hook={}",
                                    agent, mcp_st, sk_st, hk_st
                                );
                            } else {
                                println!("  {:<12} mcp={:<12} skill={}", agent, mcp_st, sk_st);
                            }
                        }
                    }
                }
            }
            return Ok(());
        }
    }
    fs::create_dir_all(".boiler/plates")?;
    fs::create_dir_all(".boiler/packs")?;

    let gi_path = Path::new(".gitignore");
    let mut gi_status = "unchanged";
    if gi_path.is_file() {
        let existing = fs::read_to_string(gi_path)?;
        let has_entry = existing
            .lines()
            .any(|l| matches!(l.trim(), ".boiler_cache" | ".boiler_cache/"));
        if !has_entry {
            let mut next = existing;
            if !next.is_empty() && !next.ends_with('\n') {
                next.push('\n');
            }
            next.push_str(".boiler_cache/\n");
            fs::write(gi_path, next)?;
            gi_status = "appended .boiler_cache/";
        }
    } else {
        fs::write(gi_path, ".boiler_cache/\n")?;
        gi_status = "created with .boiler_cache/";
    }

    println!("initialized .boiler/plates/ and .boiler/packs/ (.gitignore: {gi_status})");
    Ok(())
}

fn cmd_cache(args: &[String]) -> Result<()> {
    let sub = args.first().map(String::as_str).unwrap_or("status");
    let cache_root = PathBuf::from(".boiler_cache");
    match sub {
        "status" => {
            let (bins, bin_bytes) = dir_stats(&cache_root.join("bins"));
            let (dylibs, dylib_bytes) = dir_stats(&cache_root.join("dylibs"));
            let (objs, obj_bytes) = dir_stats(&cache_root.join("objs"));
            let (srcs, src_bytes) = dir_stats(&cache_root.join("src"));
            let (tools, tool_bytes) = dir_stats(&cache_root.join("tools"));
            let (tool_bins, tool_bin_bytes) = dir_stats_recursive(&cache_root.join("tool_bins"));
            let (packs, pack_bytes) = dir_stats_recursive(&cache_root.join("packs"));
            let total_mb = (bin_bytes
                + dylib_bytes
                + obj_bytes
                + src_bytes
                + tool_bytes
                + tool_bin_bytes
                + pack_bytes) as f64
                / (1024.0 * 1024.0);
            println!("cache_dir: {}", cache_root.display());
            println!("bins: {bins} ({bin_bytes} bytes)");
            println!("dylibs: {dylibs} ({dylib_bytes} bytes)");
            println!("objs: {objs} ({obj_bytes} bytes)");
            println!("sources: {srcs} ({src_bytes} bytes)");
            println!("tools: {tools} ({tool_bytes} bytes)");
            println!("tool_bins: {tool_bins} ({tool_bin_bytes} bytes)");
            println!("packs: {packs} ({pack_bytes} bytes)");
            println!("total_mb: {total_mb:.2}");
            Ok(())
        }
        "clear" => {
            let mut clear_all = false;
            for a in args.iter().skip(1) {
                match a.as_str() {
                    "--all" => clear_all = true,
                    other => bail!("Unknown flag for `boiler cache clear`: {other}"),
                }
            }
            let dirs: &[&str] = if clear_all {
                &[
                    "bins",
                    "dylibs",
                    "objs",
                    "src",
                    "tool_bins",
                    "packs",
                    "session",
                ]
            } else {
                &["bins", "dylibs", "objs", "src"]
            };
            for sub_dir in dirs {
                let p = cache_root.join(sub_dir);
                if p.exists() {
                    fs::remove_dir_all(&p)?;
                }
            }
            if clear_all {
                println!(
                    "cleared .boiler_cache/bins, dylibs, objs, src, tool_bins, packs, and session"
                );
            } else {
                println!(
                    "cleared .boiler_cache/bins, .boiler_cache/dylibs, .boiler_cache/objs, and .boiler_cache/src"
                );
            }
            Ok(())
        }
        other => bail!("Unknown cache subcommand: {other}. Expected 'status' or 'clear'"),
    }
}

fn cmd_info(args: &[String]) -> Result<()> {
    // Words mean a search, as for the MCP tool `boiler_info`.
    if args.first().is_some_and(|a| !a.starts_with('-')) {
        return cmd_docs(args);
    }
    let mut as_json = false;
    for a in args {
        match a.as_str() {
            "--json" => as_json = true,
            other => bail!("Unknown flag for `boiler info`: {other}"),
        }
    }

    let cache_root = PathBuf::from(".boiler_cache");
    if as_json {
        let info = collect_info_json(&cache_root)?;
        println!("{}", serde_json::to_string_pretty(&info)?);
        return Ok(());
    }

    let tc = resolve_toolchain(&cache_root)?;
    let rustc_ver = rustc_version_string(&tc.rustc_bin);
    println!("boiler: {}", docs::VERSION);
    println!("toolchain_source: {}", tc.source);
    println!("rustc: {rustc_ver} ({})", tc.rustc_bin.display());
    println!("prelude_dir: {}", tc.prelude_dir.display());
    println!("sysroot_lib_dir: {}", tc.sysroot_lib_dir.display());
    println!("cache_dir: {}", cache_root.display());
    println!("crates: {}", docs::BUNDLED_CRATES.join(", "));
    println!("helpers: {}", docs::BUNDLED_HELPERS.join(", "));
    Ok(())
}

fn cmd_docs(args: &[String]) -> Result<()> {
    if args == ["--json"] {
        println!("{}", serde_json::to_string_pretty(&docs::to_json())?);
        return Ok(());
    }
    let query = if args.is_empty() {
        None
    } else {
        Some(args.join(" "))
    };
    print!("{}", docs::format_docs(query.as_deref()));
    Ok(())
}

struct DoctorCheck {
    name: &'static str,
    ok: bool,
    detail: String,
}

/// Build one small helper pack for real: packs go through cargo, so a toolchain that runs
/// scripts can still fail to build a pack. Without cargo the check passes and says that packs
/// are unavailable, because runs and plates do not need cargo.
fn doctor_pack_check(ready: bool, cache_root: &Path) -> DoctorCheck {
    let name = "pack_build";
    if !ready {
        return DoctorCheck {
            name,
            ok: false,
            detail: "skipped (toolchain or cache unavailable)".to_string(),
        };
    }
    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let has_cargo = Command::new(&cargo)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !has_cargo {
        return DoctorCheck {
            name,
            ok: true,
            detail: "cargo not found: packs are unavailable (runs and plates do not need cargo)"
                .to_string(),
        };
    }
    let dir = cache_root.join(format!("doctor_pack_{}", std::process::id()));
    let dir = env::current_dir().map(|c| c.join(&dir)).unwrap_or(dir);
    let prev = env::var_os("BOILER_GLOBAL_PACKS_DIR");
    env::set_var("BOILER_GLOBAL_PACKS_DIR", &dir);
    let start = std::time::Instant::now();
    let built = add_pack(
        "doctor-probe",
        PackScope::Global,
        "",
        Vec::new(),
        BTreeMap::new(),
        Some("pub fn doctor_probe() -> u32 {\n    7\n}\n"),
        true,
        true,
    );
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    match prev {
        Some(v) => env::set_var("BOILER_GLOBAL_PACKS_DIR", v),
        None => env::remove_var("BOILER_GLOBAL_PACKS_DIR"),
    }
    let _ = fs::remove_dir_all(&dir);
    match built {
        Ok((_, Some(_))) => DoctorCheck {
            name,
            ok: true,
            detail: format!("built a helper pack in {ms:.0} ms"),
        },
        Ok((_, None)) => DoctorCheck {
            name,
            ok: false,
            detail: "the probe pack was not built".to_string(),
        },
        Err(e) => {
            let msg = format!("{e:#}");
            let last = msg.lines().rev().find(|l| !l.trim().is_empty());
            DoctorCheck {
                name,
                ok: false,
                detail: format!(
                    "pack build failed: {}",
                    last.unwrap_or("unknown error").trim()
                ),
            }
        }
    }
}

fn cmd_doctor(args: &[String]) -> Result<()> {
    let mut as_json = false;
    for a in args {
        match a.as_str() {
            "--json" => as_json = true,
            other => bail!("Unknown flag for `boiler doctor`: {other}"),
        }
    }

    let cache_root = PathBuf::from(".boiler_cache");
    let mut checks: Vec<DoctorCheck> = Vec::with_capacity(7);

    let resolved = resolve_toolchain(&cache_root);
    match &resolved {
        Ok(tc) => checks.push(DoctorCheck {
            name: "toolchain",
            ok: true,
            detail: format!("source={} rustc={}", tc.source, tc.rustc_bin.display()),
        }),
        Err(e) => checks.push(DoctorCheck {
            name: "toolchain",
            ok: false,
            detail: format!("{e}"),
        }),
    }

    if let Ok(ref tc) = resolved {
        let ver_out = Command::new(&tc.rustc_bin).arg("--version").output();
        match ver_out {
            Ok(o) if o.status.success() => checks.push(DoctorCheck {
                name: "rustc",
                ok: true,
                detail: String::from_utf8_lossy(&o.stdout).trim().to_string(),
            }),
            Ok(o) => checks.push(DoctorCheck {
                name: "rustc",
                ok: false,
                detail: format!(
                    "{} exited {}: {}",
                    tc.rustc_bin.display(),
                    o.status,
                    String::from_utf8_lossy(&o.stderr).trim()
                ),
            }),
            Err(e) => checks.push(DoctorCheck {
                name: "rustc",
                ok: false,
                detail: format!("failed to run {}: {e}", tc.rustc_bin.display()),
            }),
        }

        let prelude_lib = tc.prelude_dir.join(PRELUDE_LIB_NAME);
        let deps_dir = tc.prelude_dir.join("deps");
        let rlib_count = fs::read_dir(&deps_dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("rlib"))
            .count();
        match fs::metadata(&prelude_lib) {
            Ok(meta) if meta.is_file() => checks.push(DoctorCheck {
                name: "prelude",
                ok: rlib_count > 0,
                detail: format!(
                    "{} ({:.1} MB, {} dep rlibs)",
                    prelude_lib.display(),
                    meta.len() as f64 / (1024.0 * 1024.0),
                    rlib_count
                ),
            }),
            Ok(_) | Err(_) => checks.push(DoctorCheck {
                name: "prelude",
                ok: false,
                detail: format!("missing {}", prelude_lib.display()),
            }),
        }

        let libstd_names: Vec<String> = fs::read_dir(&tc.sysroot_lib_dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let s = e.file_name().to_string_lossy().into_owned();
                if (s.starts_with("libstd-") || (cfg!(windows) && s.starts_with("std-")))
                    && (s.ends_with(".dylib") || s.ends_with(".so") || s.ends_with(".dll"))
                {
                    Some(s)
                } else {
                    None
                }
            })
            .collect();
        checks.push(DoctorCheck {
            name: "sysroot_libstd",
            ok: !libstd_names.is_empty(),
            detail: if let Some(first) = libstd_names.first() {
                format!("{} ({first})", tc.sysroot_lib_dir.display())
            } else {
                format!(
                    "missing libstd shared library in {}",
                    tc.sysroot_lib_dir.display()
                )
            },
        });

        if let Some(ref l) = tc.linker_bin {
            checks.push(DoctorCheck {
                name: "linker",
                ok: l.is_file(),
                detail: format!("bundled {}", l.display()),
            });
        } else if cfg!(windows) {
            let found = ["link.exe", "lld-link.exe", "gcc.exe"]
                .into_iter()
                .find_map(|tool| {
                    Command::new("where")
                        .arg(tool)
                        .output()
                        .ok()
                        .filter(|o| o.status.success() && !o.stdout.is_empty())
                        .map(|o| {
                            String::from_utf8_lossy(&o.stdout)
                                .lines()
                                .next()
                                .unwrap_or(tool)
                                .trim()
                                .to_string()
                        })
                });
            checks.push(DoctorCheck {
                name: "linker",
                ok: true,
                detail: found
                    .map(|p| format!("system {p}"))
                    .unwrap_or_else(|| "MSVC / rustc auto-detected".to_string()),
            });
        } else {
            let link_out = Command::new("sh")
                .arg("-c")
                .arg("command -v cc || command -v clang || command -v gcc")
                .output();
            match link_out {
                Ok(o) if o.status.success() && !o.stdout.is_empty() => checks.push(DoctorCheck {
                    name: "linker",
                    ok: true,
                    detail: format!("system {}", String::from_utf8_lossy(&o.stdout).trim()),
                }),
                _ => checks.push(DoctorCheck {
                    name: "linker",
                    ok: false,
                    detail: "no bundled linker or system cc/clang/gcc found in PATH".to_string(),
                }),
            }
        }
        if cfg!(windows) {
            checks.push(DoctorCheck {
                name: "worker",
                ok: true,
                detail: "direct binary mode (Unix daemon not used on Windows)".to_string(),
            });
        } else {
            // Start it for real (one ping round trip): a present binary can still fail to load.
            let (ok, detail) = match worker::find_worker_bin() {
                _ if env::var("BOILER_NO_WORKER").as_deref() == Ok("1") => {
                    (true, "disabled via BOILER_NO_WORKER=1".to_string())
                }
                Some(p) => match worker::WarmWorker::new().ensure_started() {
                    Ok(()) => (true, format!("ready ({})", p.display())),
                    Err(e) => (false, format!("{e:#}")),
                },
                None => (
                    false,
                    "missing boiler_worker binary (run `boiler setup --auto`, or scripts/build.sh in a checkout)"
                        .to_string(),
                ),
            };
            checks.push(DoctorCheck {
                name: "worker",
                ok,
                detail,
            });
        }

        let has_cranelift = Backend::cranelift_available(tc);
        checks.push(DoctorCheck {
            name: "backend",
            ok: true,
            detail: if has_cranelift {
                "llvm (active); cranelift=available".to_string()
            } else {
                "llvm (active); cranelift=not installed (nightly component)".to_string()
            },
        });

        let has_py = Command::new("sh")
            .arg("-c")
            .arg("command -v python3 >/dev/null 2>&1")
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        let has_uv = Command::new("sh")
            .arg("-c")
            .arg("command -v uv >/dev/null 2>&1")
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        checks.push(DoctorCheck {
            name: "polyglot",
            ok: true,
            detail: format!(
                "python3={}, uv={}",
                if has_py { "available" } else { "missing" },
                if has_uv { "available" } else { "missing" }
            ),
        });
    } else {
        for name in ["rustc", "prelude", "sysroot_libstd", "linker", "worker"] {
            checks.push(DoctorCheck {
                name,
                ok: false,
                detail: "skipped (toolchain resolution failed)".to_string(),
            });
        }
    }

    let probe = cache_root.join(format!(".doctor_probe_{}", std::process::id()));
    let writable = fs::create_dir_all(&cache_root).is_ok()
        && fs::write(&probe, b"ok").is_ok()
        && fs::remove_file(&probe).is_ok();
    let (bins, bin_bytes) = dir_stats(&cache_root.join("bins"));
    let (tools, tool_bytes) = dir_stats(&cache_root.join("tools"));
    let total_mb = (bin_bytes + tool_bytes) as f64 / (1024.0 * 1024.0);
    checks.push(DoctorCheck {
        name: "cache",
        ok: writable,
        detail: if writable {
            format!(
                "{} writable (bins={bins}, tools={tools}, {total_mb:.2} MB)",
                cache_root.display()
            )
        } else {
            format!("{} is not writable", cache_root.display())
        },
    });

    if resolved.is_ok() && writable {
        let smoke = run_snippet(RunOptions {
            code: r#"println!("doctor_ok:{}", &sha256_hex("boiler")[..8]);"#.to_string(),
            display_name: "<doctor>".to_string(),
            release: false,
            no_cache: true,
            auto_heal: false,
            timeout_secs: DEFAULT_TIMEOUT_SECS,
            max_output: 4096,
            save_as: None,
            save_scope: None,
            save_desc: None,
            save_tags: Vec::new(),
            save_usage: None,
            stdin_data: None,
            capture_output: true,
            args: Vec::new(),
            packs: Vec::new(),
            extra_env: Vec::new(),
            backend: Backend::from_env_or_str(None).unwrap_or(Backend::Llvm),
            read_only: false,
            no_net: false,
            dry_run: false,
        });
        let expected = format!("doctor_ok:{}", &setup::sha256_bytes(b"boiler")[..8]);
        match smoke {
            Ok(r) if r.exit_code == 0 && r.stdout.trim() == expected => {
                let mut detail = format!(
                    "compiled {:.1} ms, executed {:.1} ms",
                    r.compile_ms, r.exec_ms
                );
                if cfg!(target_os = "macos") && r.exec_ms > 80.0 {
                    detail.push_str(
                        " (macOS cold binary launch; a warm boiler_worker executes in under 1 ms)",
                    );
                }
                checks.push(DoctorCheck {
                    name: "smoke_run",
                    ok: true,
                    detail,
                });
            }
            Ok(r) => checks.push(DoctorCheck {
                name: "smoke_run",
                ok: false,
                detail: format!(
                    "exit={} stdout=`{}` stderr=`{}`",
                    r.exit_code,
                    r.stdout.trim(),
                    r.stderr.trim()
                ),
            }),
            Err(e) => checks.push(DoctorCheck {
                name: "smoke_run",
                ok: false,
                detail: format!("{e}"),
            }),
        }
    } else {
        checks.push(DoctorCheck {
            name: "smoke_run",
            ok: false,
            detail: "skipped (toolchain or cache unavailable)".to_string(),
        });
    }

    checks.push(doctor_pack_check(resolved.is_ok() && writable, &cache_root));

    // Only listed when there is something to report.
    for (path, journal) in runner::stopped_mutations() {
        checks.push(DoctorCheck {
            name: "mutate",
            ok: false,
            detail: format!(
                "a stopped run left {path} changed. Its original text is in {}: restore the file if needed, then delete that file",
                journal.display()
            ),
        });
    }

    let passed = checks.iter().filter(|c| c.ok).count();
    let total = checks.len();
    let all_ok = passed == total;

    if as_json {
        let checks_json: Vec<Value> = checks
            .iter()
            .map(|c| {
                json!({
                    "name": c.name,
                    "ok": c.ok,
                    "detail": c.detail,
                })
            })
            .collect();
        let report = json!({
            "ok": all_ok,
            "version": docs::VERSION,
            "passed": passed,
            "total": total,
            "checks": checks_json,
        });
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        for c in &checks {
            let tag = if c.ok { "ok" } else { "FAIL" };
            println!("[{tag:<4}] {:<14} {}", c.name, c.detail);
        }
        println!("doctor: {passed}/{total} checks passed");
        if let Some(notice) = update::doctor_notice() {
            println!("{notice}");
        }
        if let Some(notice) = env::current_exe()
            .ok()
            .and_then(|e| update::old_servers(&e))
        {
            println!("{notice}");
        }
    }

    if !all_ok {
        std::process::exit(1);
    }
    Ok(())
}

fn cmd_exec(args: &[String]) -> Result<()> {
    let mut raw_mode = false;
    let mut max_output: usize = 65_536;
    let mut cmd_parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--" {
            cmd_parts.extend(args[i + 1..].iter().cloned());
            break;
        } else if cmd_parts.is_empty() && a == "--raw" {
            raw_mode = true;
        } else if cmd_parts.is_empty() && a == "--max-output" {
            i += 1;
            let raw = args
                .get(i)
                .ok_or_else(|| anyhow!("missing bytes after --max-output"))?;
            max_output = raw.parse().context("invalid --max-output bytes")?;
        } else if cmd_parts.is_empty() && a.starts_with('-') {
            bail!("Unknown flag for `boiler exec`: {a}");
        } else {
            cmd_parts.extend(args[i..].iter().cloned());
            break;
        }
        i += 1;
    }

    if cmd_parts.is_empty() {
        bail!("Usage: boiler exec [--raw] [--max-output <bytes>] [--] <cmd> [args...]");
    }

    let prog = &cmd_parts[0];
    let prog_args = &cmd_parts[1..];
    let output = Command::new(prog)
        .args(prog_args)
        .output()
        .with_context(|| format!("failed to execute `{prog}`"))?;
    let code = output.status.code().unwrap_or(1);

    let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
    let err_str = String::from_utf8_lossy(&output.stderr);
    if !err_str.is_empty() {
        if !combined.is_empty() && !combined.ends_with('\n') {
            combined.push('\n');
        }
        combined.push_str(&err_str);
    }

    let final_text = if raw_mode {
        combined
    } else {
        compact::compact_command_output(
            prog,
            prog_args,
            &combined,
            code,
            max_output,
            Some(Path::new(".boiler_cache")),
        )
        .text
    };
    if !final_text.is_empty() {
        print!("{final_text}");
        if !final_text.ends_with('\n') {
            println!();
        }
    }
    if code != 0 {
        std::process::exit(code);
    }
    Ok(())
}

fn cmd_gain(args: &[String]) -> Result<()> {
    let mut as_json = false;
    let mut reset = false;
    let mut since_secs: Option<u64> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => as_json = true,
            "--reset" => reset = true,
            "--since" => {
                i += 1;
                let spec = args
                    .get(i)
                    .ok_or_else(|| anyhow!("missing duration after --since (e.g. 24h, 7d)"))?;
                since_secs = Some(compact::parse_since_duration_secs(spec)?);
            }
            other => bail!("Unknown flag for `boiler gain`: {other}"),
        }
        i += 1;
    }
    let cache_root = Path::new(".boiler_cache");
    if reset {
        compact::reset_gain(cache_root)?;
        if as_json {
            println!("{{\"reset\":true}}");
        } else {
            println!("Cleared Boiler gain telemetry (.boiler_cache/gain.jsonl).");
        }
        return Ok(());
    }
    let summary = compact::read_gain_summary_since(cache_root, since_secs)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&summary)?);
        return Ok(());
    }
    let f = |k: &str| summary[k].as_f64().unwrap_or(0.0);
    println!(
        "Output compaction: calls={} | raw={} B (~{} tok) | returned={} B (~{} tok) | saved={} B (~{} tok, {:.1}%)",
        summary["calls"],
        summary["raw_bytes"],
        summary["est_raw_tokens"],
        summary["compact_bytes"],
        summary["est_compact_tokens"],
        summary["saved_bytes"],
        summary["est_tokens_saved"],
        f("saved_pct")
    );
    println!(
        "Local processing (run/mem/plate, not counted as saved): calls={} | read {} B from files, returned {} B | cache_hit={:.1}% | {:.0} ms total",
        summary["local_calls"],
        summary["input_bytes"],
        summary["local_returned_bytes"],
        f("cache_hit_pct"),
        f("total_duration_ms")
    );
    if let Some(n) = summary["output_unmeasured_calls"]
        .as_u64()
        .filter(|n| *n > 0)
    {
        println!(
            "Output not measured: calls={n} (CLI run/plate printed straight to the terminal), left out of the output totals"
        );
    }
    if let Some(kinds) = summary["by_kind"].as_array().filter(|a| !a.is_empty()) {
        println!("By workflow:");
        for k in kinds {
            let calls = k["calls"].as_u64().unwrap_or(0);
            let unmeasured = k["output_unmeasured_calls"].as_u64().unwrap_or(0);
            let output = if unmeasured == calls {
                "output not measured (printed to the terminal)".to_string()
            } else {
                let mut s = format!(
                    "output {} B -> {} B (saved {:.1}%)",
                    k["raw_bytes"],
                    k["compact_bytes"],
                    k["saved_pct"].as_f64().unwrap_or(0.0)
                );
                if unmeasured > 0 {
                    s.push_str(&format!(", not measured: calls={unmeasured}"));
                }
                s
            };
            println!(
                "  {:<10} calls={:<4} read={} B | {output}",
                k["kind"].as_str().unwrap_or("?"),
                calls,
                k["input_bytes"],
            );
        }
    }
    if let Some(folders) = summary["by_folder"].as_array().filter(|a| !a.is_empty()) {
        println!("Calls for other folders:");
        for f in folders {
            println!(
                "  calls={:<4} {}",
                f["calls"].as_u64().unwrap_or(0),
                f["folder"].as_str().unwrap_or("?")
            );
        }
    }
    let top: Vec<&Value> = summary["by_command"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["saved_bytes"].as_u64().unwrap_or(0) > 0)
        .take(12)
        .collect();
    if !top.is_empty() {
        println!("Top commands by bytes saved:");
        for item in top {
            println!(
                "  {:<24} calls={:<4} saved={} B (~{} tok, {:.1}%)",
                item["cmd"].as_str().unwrap_or("?"),
                item["calls"].as_u64().unwrap_or(0),
                item["saved_bytes"],
                item["est_tokens_saved"],
                item["saved_pct"].as_f64().unwrap_or(0.0)
            );
        }
    }
    Ok(())
}

fn cmd_daemon(args: &[String]) -> Result<()> {
    let sub = args.first().map(String::as_str).unwrap_or("status");
    let sock = resolve_toolchain(Path::new(".boiler_cache"))
        .map(|tc| worker::default_daemon_socket_path(&tc.prelude_dir))
        .unwrap_or_else(|_| worker::default_daemon_socket_path(Path::new(".")));
    match sub {
        "status" => match worker::daemon_status(&sock)? {
            Some(pid) => {
                println!("running (pid={pid}, socket={})", sock.display());
                Ok(())
            }
            None => {
                println!("stopped (socket={})", sock.display());
                Ok(())
            }
        },
        "start" => {
            let pid = worker::daemon_start(&sock)?;
            println!("started (pid={pid}, socket={})", sock.display());
            Ok(())
        }
        "stop" => {
            if worker::daemon_stop(&sock)? {
                println!("stopped ({})", sock.display());
            } else {
                println!("not running ({})", sock.display());
            }
            Ok(())
        }
        other => bail!("Unknown daemon subcommand: {other}. Expected status, start, or stop"),
    }
}

fn watch_glob_match_bytes(pat: &[u8], s: &[u8]) -> bool {
    let (mut pi, mut si) = (0usize, 0usize);
    let mut star_p: Option<usize> = None;
    let mut star_s = 0usize;
    while si < s.len() {
        if pi < pat.len() && (pat[pi] == b'?' || pat[pi] == s[si]) {
            pi += 1;
            si += 1;
        } else if pi < pat.len() && pat[pi] == b'*' {
            star_p = Some(pi);
            star_s = si;
            pi += 1;
        } else if let Some(sp) = star_p {
            pi = sp + 1;
            star_s += 1;
            si = star_s;
        } else {
            return false;
        }
    }
    while pi < pat.len() && pat[pi] == b'*' {
        pi += 1;
    }
    pi == pat.len()
}

fn watch_matches_pattern(pat: &str, rel_path: &str, file_name: &str) -> bool {
    let p = pat.trim().replace('\\', "/");
    let p = p.strip_prefix("./").unwrap_or(&p);
    let norm = p.replace("**/", "*");
    let rel_norm = rel_path.replace('\\', "/");
    let rel_clean = rel_norm.strip_prefix("./").unwrap_or(&rel_norm);
    if !p.contains('/') {
        watch_glob_match_bytes(norm.as_bytes(), file_name.as_bytes())
            || watch_glob_match_bytes(norm.as_bytes(), rel_clean.as_bytes())
    } else {
        watch_glob_match_bytes(norm.as_bytes(), rel_clean.as_bytes())
    }
}

fn watch_collect_recursive(
    root: &Path,
    cur: &Path,
    filters: &[String],
    out: &mut Vec<(PathBuf, u64, u128)>,
) {
    let Ok(rd) = fs::read_dir(cur) else {
        return;
    };
    for entry in rd.flatten() {
        let name = entry.file_name();
        let name_s = name.to_string_lossy();
        let p = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_dir() {
            if matches!(
                name_s.as_ref(),
                ".git" | ".boiler_cache" | "target" | "node_modules" | ".venv" | "dist"
            ) {
                continue;
            }
            watch_collect_recursive(root, &p, filters, out);
        } else if ft.is_file() {
            let rel = p.strip_prefix(root).unwrap_or(&p);
            let rel_s = rel.to_string_lossy();
            let matches = filters.is_empty()
                || filters
                    .iter()
                    .any(|f| watch_matches_pattern(f, &rel_s, &name_s));
            if matches {
                if let Ok(meta) = entry.metadata() {
                    let mtime = meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_nanos())
                        .unwrap_or(0);
                    out.push((rel.to_path_buf(), meta.len(), mtime));
                }
            }
        }
    }
}

fn watch_snapshot(
    root: &Path,
    filters: &[String],
    target_script: Option<&Path>,
) -> Vec<(PathBuf, u64, u128)> {
    let mut out = Vec::new();
    watch_collect_recursive(root, root, filters, &mut out);
    if let Some(sp) = target_script {
        let full = if sp.is_absolute() {
            sp.to_path_buf()
        } else {
            root.join(sp)
        };
        if let Ok(meta) = fs::metadata(&full) {
            let rel = full.strip_prefix(root).unwrap_or(&full).to_path_buf();
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            if !out.iter().any(|(p, _, _)| p == &rel) {
                out.push((rel, meta.len(), mtime));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn watch_first_diff(
    prev: &[(PathBuf, u64, u128)],
    next: &[(PathBuf, u64, u128)],
) -> Option<String> {
    if prev == next {
        return None;
    }
    for (p, len, mt) in next {
        match prev.iter().find(|(pp, _, _)| pp == p) {
            None => return Some(format!("+ {}", p.display())),
            Some((_, plen, pmt)) if plen != len || pmt != mt => {
                return Some(format!("~ {}", p.display()))
            }
            _ => {}
        }
    }
    for (p, _, _) in prev {
        if !next.iter().any(|(np, _, _)| np == p) {
            return Some(format!("- {}", p.display()));
        }
    }
    Some("changed".to_string())
}

fn execute_watch_target(target: &str, use_tool: bool, pass_args: &[String]) -> Result<i32> {
    if use_tool {
        let (code, _, _, _) = run_tool(
            target,
            None,
            pass_args,
            DEFAULT_TIMEOUT_SECS,
            0,
            None,
            false,
        )?;
        return Ok(code);
    }
    let raw_code =
        fs::read_to_string(target).with_context(|| format!("failed to read {target}"))?;
    let backend = Backend::from_env_or_str(None).unwrap_or(Backend::Auto);
    let opts = RunOptions {
        code: raw_code,
        display_name: target.to_string(),
        release: false,
        no_cache: false,
        auto_heal: true,
        timeout_secs: DEFAULT_TIMEOUT_SECS,
        max_output: 0,
        save_as: None,
        save_scope: None,
        save_desc: None,
        save_tags: Vec::new(),
        save_usage: None,
        stdin_data: None,
        capture_output: false,
        args: pass_args.to_vec(),
        packs: Vec::new(),
        extra_env: Vec::new(),
        backend,
        read_only: false,
        no_net: false,
        dry_run: false,
    };
    let res = if env::var("BOILER_NO_DAEMON").as_deref() != Ok("1")
        && env::var("BOILER_NO_WORKER").as_deref() != Ok("1")
        && worker::find_worker_bin().is_some()
    {
        if let Some(mut dw) = cli_daemon_worker() {
            run_snippet_warm(opts, &mut dw)?
        } else {
            run_snippet(opts)?
        }
    } else {
        run_snippet(opts)?
    };
    Ok(res.exit_code)
}

fn cmd_watch(args: &[String]) -> Result<()> {
    let mut target: Option<String> = None;
    let mut filters: Vec<String> = Vec::new();
    let mut debounce_ms: u64 = 150;
    let mut once = false;
    let mut clear_screen = false;
    let mut force_tool = false;
    let mut pass_args: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--" {
            pass_args.extend(args[i + 1..].iter().cloned());
            break;
        } else if a == "--on" {
            i += 1;
            filters.push(
                args.get(i)
                    .ok_or_else(|| anyhow!("missing glob pattern after --on"))?
                    .clone(),
            );
        } else if let Some(val) = a.strip_prefix("--on=") {
            filters.push(val.to_string());
        } else if a == "--debounce" {
            i += 1;
            debounce_ms = args
                .get(i)
                .ok_or_else(|| anyhow!("missing ms after --debounce"))?
                .parse()
                .context("invalid --debounce ms")?;
        } else if a == "--once" {
            once = true;
        } else if a == "--clear" {
            clear_screen = true;
        } else if a == "--plate" || a == "--tool" {
            force_tool = true;
        } else if a.starts_with('-') && target.is_none() {
            bail!("Unknown flag for `boiler watch`: {a}");
        } else if target.is_none() {
            target = Some(a.clone());
        } else {
            pass_args.push(a.clone());
        }
        i += 1;
    }

    let tgt = target.ok_or_else(|| {
        anyhow!("Usage: boiler watch <script.rs | plate-name> [--on <glob>] [--debounce <ms>] [--once] [--clear] [--plate] [-- <args...>]")
    })?;
    let is_script = !force_tool && (Path::new(&tgt).is_file() || tgt.ends_with(".rs"));
    let use_tool = force_tool || !is_script;
    let root = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let script_ref = is_script.then(|| Path::new(&tgt));

    let code = execute_watch_target(&tgt, use_tool, &pass_args)?;
    if once {
        if code != 0 {
            std::process::exit(code);
        }
        return Ok(());
    }

    let mut prev = watch_snapshot(&root, &filters, script_ref);
    let interval = std::time::Duration::from_millis(debounce_ms.max(25));
    eprintln!(
        "[watch] watching {} files for `{}` (Ctrl-C to stop)",
        prev.len(),
        tgt
    );

    loop {
        std::thread::sleep(interval);
        let next = watch_snapshot(&root, &filters, script_ref);
        if let Some(desc) = watch_first_diff(&prev, &next) {
            prev = next;
            if clear_screen {
                print!("\x1b[2J\x1b[H");
            }
            eprintln!("[watch] change detected ({desc}), re-running `{tgt}`...");
            match execute_watch_target(&tgt, use_tool, &pass_args) {
                Ok(0) => {}
                Ok(c) => eprintln!("[watch] `{tgt}` exited with code {c}"),
                Err(e) => eprintln!("[watch] error: {e}"),
            }
        }
    }
}

fn cmd_trust(args: &[String]) -> Result<()> {
    let cwd = env::current_dir()?;
    match args.first().map(String::as_str) {
        None | Some("--revoke") => {
            let grant = args.is_empty();
            let (root, (plates, ups, packs)) = tools::set_workspace_trust(&cwd, grant)?;
            if grant {
                println!("trusted {}", root.display());
                println!("its {plates} plate(s) are listed as MCP tools, and its {ups} project upstream server(s) and {packs} project pack(s) are used");
            } else {
                println!("no longer trusted: {}", root.display());
                println!("its {plates} plate(s) are not listed as MCP tools, and its {ups} project upstream server(s) and {packs} project pack(s) are not used");
            }
        }
        Some("--status") => {
            let root = worker::resolve_workspace_root(&cwd);
            let state = if tools::workspace_trusted(&cwd) {
                "trusted"
            } else {
                "not trusted"
            };
            let (plates, ups, packs) = tools::workspace_counts(&root);
            println!("{}: {state}", root.display());
            println!(
                "{plates} plate(s), {ups} project upstream server(s), {packs} project pack(s)"
            );
        }
        Some(other) => bail!(
            "Unknown argument for `boiler trust`: {other}. Expected no args, --revoke or --status"
        ),
    }
    Ok(())
}

fn main() -> Result<()> {
    // When a script starts boiler, these belong to that script and not to what runs here.
    for name in ["MODE", "ARGS_JSON", "STDIN_FILE"] {
        env::remove_var(format!("BOILER_WORKER_{name}"));
    }
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        print!("{}", commands::overview());
        return Ok(());
    }
    // Internal: the runner's wrapper for rail-flagged runs. Before anything that might write.
    #[cfg(target_os = "linux")]
    if args[0] == "__rails-exec" {
        rails_linux::rails_exec(&args[1..]);
    }
    update::maybe_prompt(&args);
    // Only directly after the command or its action: later, the flag can belong to the script,
    // plate or program.
    let word = |at: usize| args.get(at).map_or("", String::as_str);
    let has_action = match word(0) {
        "mem" | "pack" | "upstream" | "state" | "hook" | "cache" | "daemon" => true,
        "plate" | "tool" => matches!(
            word(1),
            "run" | "save" | "install" | "list" | "catalog" | "search" | "show" | "rm" | "promote"
        ),
        _ => false,
    };
    let is_help = |at: usize| matches!(word(at), "-h" | "--help");
    match args[0].as_str() {
        "-h" | "--help" | "help" => {
            print!("{}", commands::overview());
            Ok(())
        }
        "-V" | "--version" | "version" => {
            println!("boiler {}", docs::VERSION);
            Ok(())
        }
        sub if (is_help(1) || has_action && is_help(2)) && commands::help_for(sub).is_some() => {
            print!("{}", commands::help_for(sub).unwrap_or_default());
            Ok(())
        }
        "run" => cmd_run(&args[1..]),
        // `boiler -e <code>` is `boiler run -e <code>`, as `python -c` and `node -e`
        "-e" => cmd_run(&args),
        // `boiler --py ...` / `boiler --with pkg ...` is `boiler run ...` with the same arguments
        "--py" | "--python" | "--with" => cmd_run(&args),
        "check" => cmd_check(&args[1..]),
        "build" => cmd_build(&args[1..]),
        "plate" | "tool" => cmd_tool(&args[1..]),
        "pack" => cmd_pack(&args[1..]),
        "upstream" => cmd_upstream(&args[1..]),
        "init" => cmd_init(&args[1..]),
        "trust" => cmd_trust(&args[1..]),
        "state" => cmd_state(&args[1..]),
        "mem" => cmd_mem(&args[1..]),
        "exec" => cmd_exec(&args[1..]),
        "gain" => cmd_gain(&args[1..]),
        "hook" => hook::cmd_hook(&args[1..]),
        "daemon" => cmd_daemon(&args[1..]),
        "watch" => cmd_watch(&args[1..]),
        "edit" => edits::cmd_edit(&args[1..]),
        "serve" => serve::cmd_serve(&args[1..]),
        "cache" => cmd_cache(&args[1..]),
        "docs" => cmd_docs(&args[1..]),
        "doctor" => cmd_doctor(&args[1..]),
        "info" => cmd_info(&args[1..]),
        "mcp" => mcp::cmd_mcp(),
        "setup" => cmd_setup(&args[1..], Path::new(".boiler_cache")),
        "update" => update::cmd_update(&args[1..]),
        first => {
            let p = Path::new(first);
            if p.is_file() || first.ends_with(".rs") || first.ends_with(".py") {
                let mut forwarded = Vec::with_capacity(args.len() + 1);
                forwarded.push(first.to_string());
                if args.len() > 1 {
                    forwarded.push("--".to_string());
                    forwarded.extend(args[1..].iter().cloned());
                }
                cmd_run(&forwarded)
            } else {
                bail!(
                    "Unknown subcommand or missing script: {first}. Run `boiler --help` for usage."
                );
            }
        }
    }
}
