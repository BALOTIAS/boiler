//! The command reference: `boiler --help`, `boiler <command> --help` and, through
//! `boiler docs --json`, the "Commands" section of the landing page.

use serde_json::{json, Value};

pub struct CommandDoc {
    pub group: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
    /// One call form per line, without a leading `boiler`.
    pub usage: &'static [&'static str],
    /// `(flag or argument, what it does)`.
    pub params: &'static [(&'static str, &'static str)],
    pub example: &'static str,
}

const RUN: &str = "Run and build scripts";
const DATA: &str = "Ask data and shorten output";
const REUSE: &str = "Save and reuse";
const AGENTS: &str = "Connect your AI assistant";
const CARE: &str = "Set up and maintain";

pub const COMMANDS: &[CommandDoc] = &[
    CommandDoc {
        group: RUN,
        name: "run",
        summary: "Run a Rust or Python script from a file, from stdin, or from the command line. `boiler script.rs` is the short form.",
        usage: &[
            "<script.rs | script.py> [args...]",
            "run <script | - | -e code> [options] [args...]",
        ],
        params: &[
            ("-e, --eval <code>", "Run this code. `boiler -e <code>` works too."),
            ("--read-only", "Block every write to disk, also by programs the script starts."),
            ("--dry-run", "Show what the script would write as a diff, and write nothing."),
            ("--no-net", "Block network access."),
            ("--timeout <seconds>", "Stop the script after this time. Default: 30. A time that you set also limits the wait for piped input."),
            ("--max-output <bytes>", "Cut longer output and save the full text. Default: no limit."),
            ("--release", "Optimize with -O3. Worth it for more than about 50 MB of data."),
            ("--pack <name>", "Use a helper or crate pack. Repeat it for more packs."),
            ("--py", "Treat the code as Python. Files that end in .py need no flag."),
            ("--with <pkg,...>", "Python packages to install for this run, through uv."),
            ("--save-as <name>", "Keep the script as a plate. Goes with --scope, --desc, --tags and --usage."),
            ("--no-heal", "Do not repair common compile errors."),
            ("--emit-healed <path>", "When auto-heal repairs the script, write the repaired source to this file."),
            ("--no-cache", "Compile again, even when nothing changed."),
            ("--backend <name>", "Compiler backend: auto, llvm or cranelift. Default: auto."),
            ("--timing", "Print compile and run times as JSON on stderr."),
            ("-- <args...>", "Pass everything that follows to the script."),
        ],
        example: "boiler run --read-only -e 'println!(\"{}\", read(\"README.md\")?.lines().count());'",
    },
    CommandDoc {
        group: RUN,
        name: "check",
        summary: "Type check a script and do not run it. Line numbers match your file.",
        usage: &["check <script.rs | - | -e code> [options]"],
        params: &[
            ("-e, --eval <code>", "Check this code."),
            ("--auto-heal", "Apply the repairs that `run` would apply, then check."),
            ("--emit-healed <path>", "When auto-heal repairs the script, write the repaired source to this file."),
            ("--release", "Check with release settings."),
            ("--pack <name>", "Use a helper or crate pack."),
            ("--backend <name>", "Compiler backend: auto, llvm or cranelift."),
            ("--timing", "Print the compile time."),
        ],
        example: "boiler check audit.rs --auto-heal",
    },
    CommandDoc {
        group: RUN,
        name: "build",
        summary: "Build a native program from a script, optimized by default.",
        usage: &["build <script.rs | - | -e code> [-o path] [options]"],
        params: &[
            ("-e, --eval <code>", "Build this code."),
            ("-o, --output <path>", "Where to write the program."),
            ("--dev", "Build faster and do not optimize."),
            ("--no-heal", "Do not repair common compile errors."),
            ("--pack <name>", "Use a helper or crate pack."),
            ("--backend <name>", "Compiler backend: auto, llvm or cranelift."),
            ("--timing", "Print the compile time."),
        ],
        example: "boiler build audit.rs -o bin/audit",
    },
    CommandDoc {
        group: RUN,
        name: "watch",
        summary: "Run a script or a plate again each time a file changes.",
        usage: &["watch <script.rs | plate> [options] [-- args...]"],
        params: &[
            ("--on <glob>", "Watch these files. Repeat it for more patterns."),
            ("--debounce <ms>", "Wait this long after a change. Default: 150."),
            ("--clear", "Clear the screen before each run."),
            ("--once", "Run one time and stop."),
            ("--plate", "Read the name as a plate, not as a file."),
        ],
        example: "boiler watch audit.rs --on 'src/**/*.ts'",
    },
    CommandDoc {
        group: RUN,
        name: "edit",
        summary: "Change text in files with search and replace blocks. Quotes and backticks need no escapes. If one block does not match, no file changes.",
        usage: &["edit [blocks.txt | -] [--dry-run]"],
        params: &[
            ("blocks.txt | -", "File with the blocks. Without it, boiler reads stdin, and keeps that text in a file when a block fails."),
            ("--dry-run", "Say which files would change, and write nothing."),
            ("path line", "Write the file path on the line before a block. Later blocks without a path use the same file."),
            ("SEARCH regex", "Read the old text as a regular expression. The new text can use $1. (?s)start.*?end finds everything from one marker to another."),
            ("SEARCH count=<n>", "Number of matches that the old text must have. Default: 1."),
        ],
        example: "boiler edit <<'EOF'\nsrc/app.js\n<<<<<<< SEARCH\nconst port = 3000;\n=======\nconst port = 8080;\n>>>>>>> REPLACE\nEOF",
    },
    CommandDoc {
        group: RUN,
        name: "serve",
        summary: "Show a folder of web files in your browser. Only this computer can open it, and the browser keeps no old copies.",
        usage: &["serve [folder] [--port number]"],
        params: &[
            ("folder", "Folder to show. Default: the current folder."),
            ("--port <number>", "Use this port. Default: 8000, or a free port when 8000 is taken."),
        ],
        example: "boiler serve dist",
    },
    CommandDoc {
        group: DATA,
        name: "mem",
        summary: "Ask files questions in SQL, with no compile step. Tables stay loaded in a session.",
        usage: &[
            "mem inspect [path]",
            "mem sql [--load [table=]path]... [options] \"<SQL>\"",
            "mem load [table=]path...",
            "mem <tables | sessions | list | clear>",
            "mem <get key | set key json | rm key>",
        ],
        params: &[
            ("--session <name>", "Keep tables and values under this name. Goes before the action."),
            ("-l, --load [table=]path", "Load a file as a table first. Repeat it for more files."),
            ("-o, --out <file>", "Write the result as .json, .jsonl or .csv, or as an .svg chart."),
            ("--title <text>", "Title of the chart."),
            ("-, --load name=-", "For sql: read JSON, JSONL, CSV or TSV from a pipe. The table is stdin, or the name that you give."),
            ("path", "jsonl, csv, tsv, json/yaml/yml/toml (@key.path), xlsx (book.xlsx@Sheet, or @* for all sheets; multi-sheet loads keep separate sheet tables), pdf, docx, pptx, html, md, sqlite/db (attached read-only). Loaded filenames and sheet names also work directly in FROM."),
            ("path with a prefix", "fs:dir, text:glob, lines:glob, symbols:dir, imports:dir, deps:dir (or a lock file such as deps:yarn.lock, for the installed versions), schema:dir, pdf:, docx:, pptx:, logs: (folds stacks, logfmt, fingerprint), env: (secret values are masked), git:log|files|blame|diff, git:show version:file."),
        ],
        example: "boiler mem sql --load sales.csv \"SELECT region, SUM(total) FROM sales GROUP BY region\"",
    },
    CommandDoc {
        group: DATA,
        name: "exec",
        summary: "Run a shell command and print a short version of its output. The full log stays on disk.",
        usage: &["exec [options] [--] <command> [args...]"],
        params: &[
            ("--raw", "Print the output unchanged."),
            ("--max-output <bytes>", "Cut the output at this size. Default: 65536."),
            ("--", "Read everything that follows as the command."),
        ],
        example: "boiler exec -- cargo test",
    },
    CommandDoc {
        group: DATA,
        name: "gain",
        summary: "Show how much output the compaction saved, and how many bytes scripts read and returned. In a git worktree, this includes the calls that an MCP server in another worktree made for it.",
        usage: &["gain [--since time] [--json | --reset]"],
        params: &[
            ("--since <time>", "Count only this period, for example 30m, 24h or 7d."),
            ("--json", "Print JSON."),
            ("--reset", "Delete the records. Set BOILER_NO_GAIN=1 to keep none."),
        ],
        example: "boiler gain --since 7d",
    },
    CommandDoc {
        group: DATA,
        name: "state",
        summary: "Read and change small JSON values that stay between runs. Scripts use store() and load().",
        usage: &["state <list | clear>", "state <get key | set key json | rm key>"],
        params: &[
            ("list", "Show every key."),
            ("get <key>", "Print a value."),
            ("set <key> <json>", "Store a value."),
            ("rm <key>", "Delete one key."),
            ("clear", "Delete every key."),
        ],
        example: "boiler state set last_run '{\"ok\":true}'",
    },
    CommandDoc {
        group: REUSE,
        name: "plate",
        summary: "Save scripts as plates and run them by name. `tool` is an alias.",
        usage: &[
            "plate <name> [args...]",
            "plate run <name> [args...]",
            "plate save <name> <script.rs | - | -e code> [options]",
            "plate install <bundle | plate | file.rs | github:owner/repo/plate | url>",
            "plate <list | catalog | search words>",
            "plate <show | rm | promote> <name>",
        ],
        params: &[
            ("--scope <scope>", "project (shared in the repository), local (this copy only) or global (every project)."),
            ("--desc <text>", "With save: what the plate does."),
            ("--tags <a,b>", "With save: words to find it by."),
            ("--usage <text>", "With save: how to call it."),
            ("--dev", "With save: build without -O3."),
            ("--name <name>", "With install: save it under another name."),
            ("--to <scope>", "With promote: copy it to project or global."),
            ("--tag <tag>", "With search: only plates with this tag."),
            ("--timeout <seconds>", "With run: stop after this time."),
            ("--max-output <bytes>", "With run: cut longer output."),
            ("-v, --verbose", "With list: show descriptions too."),
            ("--json", "Print JSON."),
        ],
        example: "boiler plate save count-todos todos.rs --scope project --desc 'Count open TODOs'",
    },
    CommandDoc {
        group: REUSE,
        name: "pack",
        summary: "Share helper functions and extra crates between scripts. Helpers can use everything a script can.",
        usage: &[
            "pack extend <name> <--helpers file.rs | --helpers-code code>",
            "pack add <name> [--crates list] [--helpers file.rs]",
            "pack build <name | --all>",
            "pack export <name> [-o file.tar.gz]",
            "pack install <file.tar.gz | url>",
            "pack <list | show name | rm name>",
        ],
        params: &[
            ("extend", "Add helpers to a pack, or replace those with the same name. Creates the pack if needed."),
            ("add", "Create a pack. It replaces a pack of the same name."),
            ("--helpers <file.rs>", "File with the helper functions."),
            ("--helpers-code <code>", "The helper functions as text."),
            ("--crates <name=version,...>", "Crates to include, also name=version[feature] or name=path:../dir."),
            ("--scope <scope>", "project or global. Default: project."),
            ("--desc <text>", "What the pack is for. Goes with --tags."),
            ("--no-build", "With add: do not compile now."),
            ("--offline", "Use only crates that are already downloaded."),
            ("-o, --output <file>", "With export: where to write the archive."),
            ("--sha256 <hex>", "With install: stop if the checksum differs."),
            ("--json", "With list: print JSON."),
        ],
        example: "boiler pack extend helpers --helpers-code 'pub fn twice(n: u32) -> u32 { n * 2 }'",
    },
    CommandDoc {
        group: REUSE,
        name: "trust",
        summary: "Let boiler use the plates, packs and MCP servers that come with this project.",
        usage: &["trust [--status | --revoke]"],
        params: &[
            ("--status", "Say whether this project is trusted."),
            ("--revoke", "Take the trust back."),
        ],
        example: "boiler trust --status",
    },
    CommandDoc {
        group: AGENTS,
        name: "init",
        summary: "Create the .boiler folders of a project, or connect the AI assistants on this machine.",
        usage: &["init [--agents | --claude | --cursor | --codex | --antigravity | --gemini]", "init --refresh"],
        params: &[
            ("--agents", "Connect every assistant that boiler finds."),
            ("--claude, --cursor, --codex, --antigravity, --gemini", "Connect only this one."),
            ("--dry-run", "Show the changes and make none."),
            ("--json", "Print JSON."),
            ("--refresh", "Update the boiler skill files that exist, and nothing else. `boiler update` does this for you."),
        ],
        example: "boiler init --agents --dry-run",
    },
    CommandDoc {
        group: AGENTS,
        name: "mcp",
        summary: "Start the MCP server on stdin and stdout. Your assistant starts it for you. Several agents can use it at the same time.",
        usage: &["mcp"],
        params: &[],
        example: "claude mcp add boiler -- boiler mcp",
    },
    CommandDoc {
        group: AGENTS,
        name: "upstream",
        summary: "Register other MCP servers, so that scripts can call their tools with mcp_call().",
        usage: &[
            "upstream add <name> --command <program> [options] [-- args...]",
            "upstream add <name> --url <url> [options]",
            "upstream import [config files...]",
            "upstream search [words]",
            "upstream inspect <server> <tool>",
            "upstream <list | test name | rm name>",
        ],
        params: &[
            ("--command <program>", "Program that starts the server. Give its arguments with --arg or after `--`."),
            ("--env <KEY=value>", "Environment variable for the server. Repeat it for more."),
            ("--cwd <dir>", "Folder to start the server in."),
            ("--url <url>", "Address of an HTTP server."),
            ("--header <Name:value>", "HTTP header to send. Repeat it for more."),
            ("--allow <glob,...>", "Allow only these tools."),
            ("--deny <glob,...>", "Block these tools."),
            ("--max-calls <n>", "Most calls in one run."),
            ("--scope <scope>", "project or global. Default: project."),
            ("--server <name>", "With search: look only in this server."),
            ("--auto", "With import: read the configurations of the assistants on this machine."),
            ("--json", "With list and search: print JSON."),
        ],
        example: "boiler upstream add docs --url https://example.com/mcp",
    },
    CommandDoc {
        group: AGENTS,
        name: "hook",
        summary: "Claude Code hooks: one shortens the output of noisy shell commands, one gives a tip when the agent writes an inline script. Hooks of other tools stay as they are.",
        usage: &["hook <status | install | uninstall | stats>"],
        params: &[
            ("status", "Say which boiler hooks are installed, and name the other hooks for shell commands."),
            ("install", "Add the hook that sends noisy commands through `boiler exec`. It changes the command, so boiler does not add it when another tool has a hook for shell commands."),
            ("--force", "With install: add it although there is another hook."),
            ("--tips", "With install or uninstall: the hook that names the boiler call to use for an inline python3, node or perl script. It only adds a note, so it works next to every other hook. The comment `# no-boiler` in a command turns the tip off."),
            ("uninstall", "Remove the boiler hooks, and no other hook."),
            ("stats", "Count inline scripts and boiler calls for each day in your Claude Code sessions."),
            ("--since <time>", "With stats: count only this period, for example 24h or 30d. Default: 7d."),
            ("--json", "With status and stats: print JSON."),
            ("--settings <file>", "Use this settings file. Default: ~/.claude/settings.json."),
        ],
        example: "boiler hook install --tips",
    },
    CommandDoc {
        group: CARE,
        name: "setup",
        summary: "Download the compiler bundle of this version and check its SHA 256 checksum.",
        usage: &["setup [--auto | --status | --from-file file | --url url]"],
        params: &[
            ("--auto", "Download the bundle that fits this machine."),
            ("--status", "Show what is installed."),
            ("--from-file <file>", "Install from a .tar.gz file on disk."),
            ("--url <url>", "Download from this address."),
            ("--sha256 <hex>", "Stop if the checksum differs."),
            ("--repo <owner/repo>", "With --auto: take the release of another repository."),
            ("--version <tag>", "With --auto: take this release."),
        ],
        example: "boiler setup --status",
    },
    CommandDoc {
        group: CARE,
        name: "update",
        summary: "Install the latest release over this one. boiler also asks once a day in a terminal.",
        usage: &["update"],
        params: &[(
            "BOILER_NO_UPDATE_CHECK=1",
            "Environment variable that turns the daily question off.",
        )],
        example: "boiler update",
    },
    CommandDoc {
        group: CARE,
        name: "doctor",
        summary: "Check the compiler, the helpers, the worker, uv, a test run and a pack build. It also names files that a stopped mutate left changed, and MCP servers that still run an older version.",
        usage: &["doctor [--json]"],
        params: &[("--json", "Print JSON.")],
        example: "boiler doctor",
    },
    CommandDoc {
        group: CARE,
        name: "info",
        summary: "Show paths, crates, helpers, saved plates and cache sizes.",
        usage: &["info [words | --json]"],
        params: &[
            ("words", "Search like `boiler docs`."),
            ("--json", "Print JSON."),
        ],
        example: "boiler info",
    },
    CommandDoc {
        group: CARE,
        name: "docs",
        summary: "Search commands, helpers, crates and environment variables, with examples. A name works, and so do your own words.",
        usage: &["docs [words]", "docs --json"],
        params: &[
            ("words", "A name or a part of it, or what you need, such as `contact sheet`. Without words, list everything."),
            ("--json", "Print commands, helpers and crates as JSON."),
        ],
        example: "boiler docs xlsx",
    },
    CommandDoc {
        group: CARE,
        name: "cache",
        summary: "Show or delete compiled scripts.",
        usage: &["cache <status | clear [--all]>"],
        params: &[
            ("status", "Show sizes."),
            ("clear", "Delete compiled scripts."),
            ("--all", "With clear: delete built plates, built packs and session data too."),
        ],
        example: "boiler cache status",
    },
    CommandDoc {
        group: CARE,
        name: "daemon",
        summary: "Control the background worker that makes repeated runs fast. It starts on its own.",
        usage: &["daemon <status | start | stop>"],
        params: &[(
            "BOILER_NO_DAEMON=1",
            "Environment variable that turns the worker off for the command line.",
        )],
        example: "boiler daemon status",
    },
];

/// `boiler --help`: one line per command, in groups.
pub fn overview() -> String {
    let mut out = format!(
        "boiler {} (also `boil` and `bl`)\nRun Rust and Python scripts, ask files questions in SQL, and keep what works.\n\n  boiler <script.rs | script.py> [args...]\n  boiler -e '<code>'\n",
        crate::docs::VERSION
    );
    let mut group = "";
    for c in COMMANDS {
        if c.group != group {
            group = c.group;
            out.push_str(&format!("\n{group}:\n"));
        }
        let short = c.summary.split(". ").next().unwrap_or(c.summary);
        out.push_str(&format!(
            "  {:<10}{}\n",
            c.name,
            short.trim_end_matches('.')
        ));
    }
    out.push_str("\nboiler <command> --help   options and an example\nboiler docs <words>       helpers that scripts can call\nboiler --version\n");
    out
}

/// `boiler <command> --help`.
pub fn help_for(name: &str) -> Option<String> {
    let name = if name == "tool" { "plate" } else { name };
    let c = COMMANDS.iter().find(|c| c.name == name)?;
    let mut out = format!("{}\n\nUsage:\n", c.summary);
    for u in c.usage {
        out.push_str(&format!("  boiler {u}\n"));
    }
    if !c.params.is_empty() {
        out.push_str("\nOptions:\n");
        for (flag, text) in c.params {
            if flag.len() > 27 {
                out.push_str(&format!("  {flag}\n  {:<28}{text}\n", ""));
            } else {
                out.push_str(&format!("  {flag:<28}{text}\n"));
            }
        }
    }
    out.push_str(&format!("\nExample:\n  {}\n", c.example));
    Some(out)
}

pub fn to_json() -> Value {
    COMMANDS
        .iter()
        .map(|c| {
            let params: Vec<Value> = c
                .params
                .iter()
                .map(|(flag, text)| json!({"flag": flag, "text": text}))
                .collect();
            json!({"group": c.group, "name": c.name, "summary": c.summary, "usage": c.usage,
                "params": params, "example": c.example})
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCES: [&str; 6] = [
        include_str!("main.rs"),
        include_str!("edits.rs"),
        include_str!("serve.rs"),
        include_str!("setup.rs"),
        include_str!("hook.rs"),
        include_str!("inline.rs"),
    ];

    #[test]
    fn test_every_documented_flag_and_command_exists() {
        for c in COMMANDS {
            let arm = format!("\"{}\"", c.name);
            assert!(SOURCES[0].contains(&arm), "no command {}", c.name);
            for (flags, _) in c.params {
                for word in flags.split([' ', ',']).filter(|w| w.starts_with("--")) {
                    let quoted = format!("\"{word}\"");
                    assert!(
                        SOURCES.iter().any(|s| s.contains(&quoted)),
                        "boiler {}: {word} is documented and not parsed",
                        c.name
                    );
                }
            }
            assert!(help_for(c.name).unwrap().contains(c.example));
        }
        // Every command of the dispatch in `main` is documented.
        let main = SOURCES[0].split("fn main()").nth(1).unwrap();
        for line in main
            .lines()
            .filter(|l| l.contains("=> ") && l.contains("&args[1..]"))
        {
            let name = line.split('"').nth(1).unwrap();
            assert!(help_for(name).is_some(), "boiler {name} has no reference");
        }
    }
}
