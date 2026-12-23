# Changelog

All notable changes to Boiler (`boiler` / `boil` / `bl`) are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.4.1] - 2026-12-23

### Added
- **`edits` with `dry_run` give a `run_id`.** Send this id without `dry_run`, and boiler writes the same edits and runs the code. Before, all edits had to be sent again. With a shell or Python script, such a call is no error any more: the dry run covers the edits, and the script waits.
- **A tip names `mutate`** when a shell script copies a file, changes it for a test, and copies it back.
- **`boiler info <words>`** searches the reference, as the MCP tool `boiler_info` does.

### Changed
- **Calls of one MCP client run at the same time.** Before, the server did one call after the other, so a long test run of one agent held up all other agents. On one day of real use, 282 of 1,107 calls waited more than 10 seconds. Edits still happen in the order of the calls. `boiler_mem` calls and scripts with `mem_` helpers still take turns, because they share one memory.
- **Runs from the command line in one folder do not wait for each other any more.** Only scripts with `mem_` helpers do.
- **A compile error inside `println!`, `format!` and other macros shows the line, the code and the types.** Before, only the words "mismatched types" came back. A `format!(..)` where a `&str` is necessary is repaired.
- **The hint for `str_at`, `i64_at` and the other `_at` helpers** also comes for `.or(..)`, `.unwrap_or(..)`, `.map(..)`, `== Some(..)`, `if let Some(..)` and `match`, and it shows the call that gives an `Option`.
- **An SQL error for an unknown table or column shows the columns of the tables in the query**, and only the names of the other tables. In a session with many tables, this error was very long.
- **`mutate` prints one line for a change that the test noticed**, with the reason from the output of the test.
- **`diff` or `cmp` as the last command is no error when the files differ**, and neither is `pgrep` without a match, in a `lang="sh"` run of MCP `boiler_run`. Exit code 2, for example for a missing file, stays an error.
- **The hint for a raw string that ends too early names the number of `#`** that its text needs.
- **Three errors say what to do:** `uv` is not installed, `boiler mem sql` gets a file in front of the query, and `boiler mem sql` gets a flag that it does not know. `--help` also works behind an action, for example `boiler mem sql --help`.

### Fixed
- **A call that the user cancels is stopped, with all programs that it started.** Before, it ran to its end, and a call that still waited ran later. So a test run or an edit could happen after the user cancelled it.
- **`${PIPESTATUS[0]}` has the right exit code in a `lang="sh"` run with bash 3**, the version of macOS. Before, it was 0 after a pipe that failed.
- **A last search without a match is no error in more places:** in a loop, in brackets, and in front of `&&`. A search without a match in the middle of a script also gets no note about a failed command.
- **The note about a failed shell script names the right command** when `[[ .. ]]` failed in bash 3. A syntax error in the first line no longer shows code of boiler.
- **A run from the command line no longer stops another one.** The time limit of a run that still waited stopped the run in front of it.
- **Runs that need the same new pack at the same time share one build.** Before, they could fail with a linker error. A run also keeps the version of its pack when another call extends this pack at that moment, and it never sees a new helper that does not compile.
- **A plate that a script starts gets its own arguments.** Before, it got those of the script.
- **The path of a full log is absolute**, so it is also right in another folder.
- **On Windows, the time limit also stops the programs that a shell or Python script started.**
- **`boiler gain` counts all runs that end at the same time.** Some of their records were mixed and lost. A plate file is also never read half-written.
- **No `edits` tip** for a call that already has `edits`.

## [0.4.0] - 2026-12-23

### Added
- **`line_refs(text, root)`** lists every `path:line` of a report, a review or a documentation page with the code that stands there now, or `None` when the file or the line does not exist.
- **`check_quotes(&[(path, line, quote)])`** makes sure that each quote occurs exactly once in its file and on the given line, and names the right line when it does not.
- **`show_lines(&[(path, from, to)])`** gives numbered line ranges of several files as one text. Boiler now has **202 helpers**.
- **A shell script with exit code 0 names a command that failed before the end.** Searches, comparisons and commands whose failure the script handles get no note.
- **CSV files with `;`, a tab or `|` as the separator load like other CSV files**, in `boiler mem`, `csv_rows` and `csv_records`. Excel writes `;` in many countries. Before, such a file became one column.
- **A note for numbers with a comma:** SQLite keeps `1.234,56` as text and sums only the part before the comma. The note names the columns and gives the SQL that sums them.

### Changed
- **Scripts written for 0.3 can get other results:** a CSV file with `;` now gives several columns, blank CSV lines no longer count as rows, and a last `grep` without a match no longer fails.
- **`boiler docs` and `boiler_info` understand everyday words:** `contact sheet` finds `img_tile`, and `compare images` finds `img_diff`. A line names the words that no entry has. A test asks 139 such questions.
- **A last `grep` or `rg` without a match is no error any more** in a `lang="sh"` run of MCP `boiler_run`, and neither is a pipe that `head` closed early. The exit code still stands in the result. A failed command in front of `grep`, such as `npm test | grep FAIL`, stays an error.
- **A compile error for `v.str_at("k").unwrap()` explains the fix**, and `v.str_at("k").as_str()` is repaired.
- The parameter list of `boiler_run` says that `read_only`, `no_net` and `dry_run` are for Rust only.

### Fixed
- **A CSV row with more values than the header loses nothing:** the rest goes to a column `_extra`, and a note names the first such row. Before, `boiler mem` and `csv_records` dropped these values without a word, and the plate `csv-clean` only counted such rows.
- **A bad line in a JSONL file is named with its file and line number** when `boiler mem` loads it. A byte order mark at the start of a JSONL or CSV file is no longer part of the first value.
- **Blank lines in a CSV file are no rows any more** in `boiler mem`, as in `csv_records` and in TSV files.
- **`boiler mem` calls that start at the same time in a new session no longer fail** with "database is locked". This concerned named sessions, runs without the background worker, and every command line call on Windows.
- **`git_show` and the other git helpers are fast in a `read_only` run on macOS:** about 5 ms per call, before 800 ms. The git wrapper of Apple looked for the real git again on each call.
- **Programs that a Rust script starts no longer get the internal variables of the run.** `cargo test` of a program that uses boiler failed because of them.
- **Fewer wrong tips:** no `edits` tip for a script that uses `edit_file`, and no hook tip for a node script that loads an npm package.

## [0.3.4] - 2026-12-22

### Added
- **Tip hook for inline scripts:** `boiler hook install --tips` adds a Claude Code hook. When the agent writes a `python3 -c`, `node -e`, `perl -pi` or heredoc script into a shell command, the hook adds a note that names the boiler call to use. It never changes or blocks the command, so it works next to every other hook. Scripts with packages such as pandas or Playwright get no tip, and the comment `# no-boiler` turns it off for one command.
- **`boiler hook stats`** counts inline scripts and boiler calls for each day in your Claude Code sessions. It prints only counts.
- **`xlsx_write_values(path, sheet, &rows)`** writes numbers, `bool`, `Option` and JSON values. A script that gives such cells to `xlsx_write` is repaired to use it. Boiler now has **199 helpers**.
- **`boiler init --refresh`** updates the boiler skill files that exist, and nothing else.

### Changed
- **`boiler update` also updates the skill** of the connected assistants, so `boiler init --agents` is not needed again after an update. The text before is kept as `SKILL.md.old`, and a linked skill is left alone.
- **`boiler hook install` steps back for every other hook for shell commands**, not only for rtk. `boiler hook status --json` lists them in `other_bash_hooks`, in place of the `rtk_*` fields.
- **`boiler_run` says that `lang="sh"` is missing** when `code` is a shell script. Nothing runs and no edit is written, so the same call can be sent again.
- The description of `boiler_run` starts with edits, and the server instructions show one call with `edits` and a shell command.
- `sh` and `sh_lines` also take a `String`. `mutate` finds a text that a formatter split into several lines.

### Fixed
- **Hooks of other tools survive:** `boiler hook install` and `uninstall` removed a hook of the user when it was in the same group as the boiler hook, or when its command had `bl` in the path and ended with `hook rewrite`.
- **`boiler hook rewrite` keeps `timeout`, `run_in_background` and the other fields** of the shell command that it changes.
- **`boiler init --agents` keeps `env` and other fields** of an existing `boiler` server entry, writes configuration files in one step, and with Homebrew on Linux registers a path that stays the same after an upgrade.

## [0.3.3] - 2026-12-22

### Added
- **A failed shell script names its command:** when a `lang="sh"` run of MCP `boiler_run` ends with an error, one line gives the last command that failed, its line and its exit code. With `set -e` it also says that the commands after it did not run.
- **`around(path, pattern, before, after, max)`** returns the text next to each match of a regex, for minified files where one line is the whole file. Boiler now has **198 helpers**.
- **`git:show <version>:<file>` in `boiler mem`** reads files of another branch or commit as rows with line numbers, without a checkout.
- **A note for text replacements in Python:** a script that replaces text and writes the file back gets one line that names `edits` and `edit_blocks`.

### Changed
- **Long lines no longer hide the rest of an output:** when the output of a run is over its limit, the longest lines are shortened first (start and end stay), and only as far as needed. Before, one minified file could push out all other lines.
- **`boiler gain` knows git worktrees:** in a worktree it includes the calls that an MCP server in another worktree of the repository made for it, and the folder of the server lists the calls for other folders. `--json` has `by_folder`.
- **The instructions say that `code` runs after `edits` in the same call**, in Rust, shell or Python.

### Fixed
- **The time limit also stops what a Rust script started.** Before, a command from `sh(...)` went on after the limit and could hold the result back until it ended. The message now names that command, as it does for shell runs.
- **Attached databases and file names of a `boiler mem` session no longer get lost** when two calls of the session run at the same time. Each call wrote the whole list back, and now it saves only its own change.
- **The header of `SKILL.md` is valid YAML.** Strict parsers refused it because of an unquoted colon. `sync-audit` now parses the header of each shipped skill.

## [0.3.2] - 2026-12-21

### Added
- **`boiler mem sql -` reads a pipe:** JSON (one value or several, also one per line), CSV or TSV from stdin loads as the table `stdin`, so `gh api ... | boiler mem sql - "SELECT ..."` needs no file and no `python3 -c`. `--load t=-` gives the table another name.
- **Lock files in `deps:`:** a lock file named directly (or by a glob) gives the installed versions: `composer.lock`, `package-lock.json` (formats 1 to 3), `yarn.lock` (Yarn 1 and later), `pnpm-lock.yaml`, `Cargo.lock`, `poetry.lock` and `uv.lock`. Two lock files and one join on `name` show what an update changed. A folder still gives only the manifests.
- **`json_diff(&a, &b)`** lists what differs between two JSON values, one line per path (`~ db.host: "a" -> "b"`, `+ new: 1`, `- gone: 2`).
- **`diff_dirs(a, b)`** compares two folders by file content and returns the added, removed and changed files, also for files that git ignores, such as build output.
- **`img_diff(a, b, fuzz)` and `img_tile(&[paths], columns, dst)`** count the pixels that differ between two images and join images into one grid image, for screenshot checks without ImageMagick. Boiler now has **197 helpers**.
- **A note names the helper for a common shell habit:** when a script of MCP `boiler_run` calls `git show <rev>:<path>`, pipes into `python3 -c`, edits files with `sed -i` or `perl -pi`, or joins images with ImageMagick, one line after the result names `git_show`, `boiler mem sql -`, `edits`, or `img_tile` and `img_diff`.
- **`boiler docs` finds the newer loaders:** `git:diff`, `deps:`, `symbols:`, `imports:` and `schema:` have entries of their own with columns and an example. Until now a search for them gave only `mem_sql_load_file`.

### Changed
- **`env:` no longer shows secrets:** for a key such as `PASSWORD`, `SECRET`, `TOKEN` or `KEY` the value is only its length, with 4 characters in front when it is 20 or longer, and a password inside a URL is `***`. A new column `masked` is 1 for these rows. `env:raw:<file|glob>` loads the real values, and `dotenv_file(p)?` still returns them.
- **A time limit says more:** when a `lang="sh"` or Python run of MCP `boiler_run` reaches its limit, the message names the commands that still ran (macOS, Linux), and every time limit message names `timeout_secs` and `--timeout`.
- **Exit code 141 is explained:** a `lang="sh"` run that ends with 141 gets a note that a reader such as `head` closed the pipe early.
- **`--read-only` refuses `img_tile`**, as it does for the other helpers that write files.

### Fixed
- **The background daemon no longer holds the pipes of the program that started it** (macOS, Linux). It kept every open file that it got at its start. A program that read such a pipe to its end, for example a test runner or a CI step, waited until the daemon stopped after its idle time of 300 s.

## [0.3.1] - 2026-12-20

### Added
- **Natural `FROM` table resolution in `boiler mem sql` / `boiler_mem`:** loaded filenames (including paths, quoted names, and hyphenated stems like `docker-compose.yml`), `file.xlsx@Sheet` references, and sheet names now resolve automatically in `FROM`/`JOIN` table positions without touching string literals, comments, or real SQLite tables.
- **Zero-prefix SQL loaders:** `.pdf`, `.docx`, `.pptx`, `.html`/`.htm`, and `.md` files/globs load directly without requiring `pdf:`/`docx:`/`pptx:`/`text:`, and `.sqlite`/`.db` files attach read-only directly as the table/alias name.
- **Richer `boiler mem inspect`:** now includes `lines` + first 3 non-empty `sample_lines` for `.log`/`.txt`, `tables` (with columns) for `.sqlite`/`.db`, `preview` for `.docx`, `slides` + `preview` for `.pptx`, and `root_tag` + `sample_lines` for `.xml`.

### Changed
- **Non-clobbering multi-sheet Excel loads:** passing multiple concrete sheets from the same workbook without explicit `table=` aliases (e.g. `budget.xlsx@Budget` and `budget.xlsx@Actuals`) now derives distinct table names per sheet instead of overwriting the workbook stem.
- **`deps:Cargo.toml` workspace traversal:** pointing `deps:` at a root workspace `Cargo.toml` now resolves `[workspace].members` (including globs) and loads member crate manifests automatically.

## [0.3.0] - 2026-12-19

### Added
- **`read_symbol(path, name)`, `repo_overview(dir)`, and `local_llm_opts(url, model, system, prompt, &opts)`** bring Boiler to **193 helpers**. `read_symbol` returns only the lines of one function, class, method, or type (`name` or `Parent::name` / `Parent.name`), and `repo_overview` emits a compact summary of a repository's manifests, stack, scripts, and git branch/dirty file count.
- **New `boiler mem` / `boiler_mem` loaders:**
  - `symbols:<dir|glob>` (`path, kind, name, parent, line, end_line, lines, visibility, signature`) and `imports:<dir|glob>` (`path, target, raw`) for zero-compile codebase discovery.
  - `deps:<dir|file>` normalizing `package.json`, `composer.json`, `Cargo.toml`, `pyproject.toml` (PEP 621 and Poetry), `requirements*.txt`, and `go.mod`.
  - `schema:<dir|glob|file>` parsing SQL DDL (`CREATE`/`ALTER TABLE`, `CREATE INDEX`, FKs), Prisma (`schema.prisma`), and Laravel Blueprint migrations.
  - `git:diff [args...]` (`path, status, old_line, new_line, kind, line`).
  - `.yaml`/`.yml` (including multi-document YAML) and `.toml` loading with `@key.path` support on both CLI and MCP.
- **Cross-stack audit starter plates:** `env-drift` (added to `repo` and `ops`), `route-audit` (`web`), and `i18n-audit` (`web`), bringing the catalog to 19 starter plates across 6 bundles.

### Changed
- **`code_symbols`, `code_imports`, `code_outline`, and `code_find_refs`** now cover PHP, Java, C#, Kotlin, Ruby, Swift, and Vue/Svelte SFC `<script>` blocks (preserving 1-based line numbers) in addition to Rust, TS/JS, Python, and Go, with `parent` nesting, class methods, and multi-line imports.
- **`logs:` and `parse_log_line`** now parse Laravel/Monolog and `logfmt`, fold multi-line stack trace continuation lines onto their parent event, and append `stack` and normalized `fingerprint` columns after the existing 14 columns.
- **`boiler mem inspect` / `mem_inspect_path`** now attaches a `"repo"` card (`repo_overview`) when inspecting a directory with `.git` or project manifests, and skips common vendor/build folders (`vendor`, `dist`, `build`, `.next`, `__pycache__`, `.venv`, `venv`).
- **`boiler exec` / `cmd_compact`** adds diagnostic grouping (`tsc`, `eslint`, `biome`, `ruff`, `mypy`, `pyright`, `phpstan`, `psalm`, `larastan`, `golangci-lint`, `dotnet build`), expanded test-runner compaction with repeated-failure grouping (`go test`, `bun test`, `php artisan test`, `phpunit`, `pest`, `playwright`, `rspec`, `mvn`, `gradle`, dot-progress lines), build-noise stripping (`vite`, `next`, `docker`, `terraform`), and launcher unwrapping (`composer exec`, `bundle exec`, `npm run`, `pnpm run`, `bun run`).
- **`boiler run --emit-healed <path>` and `boiler check --auto-heal --emit-healed <path>`** write the unwrapped, auto-healed source code to `<path>` when auto-heal repairs a script (works alongside `--read-only --no-net`).
- **`local_llm_with` now honors `BOILER_LOCAL_LLM_TIMEOUT_SECS` (default 120s), `BOILER_LOCAL_LLM_TEMP`, and `BOILER_LOCAL_LLM_NO_THINK`**, and `local_llm_opts` exposes `timeout_secs`, `no_think`, `api_key`, `messages`, and passthrough OpenAI chat parameters (stripping `<think>...</think>` blocks when `no_think` is enabled).
- **MCP schema tightened** to keep `initialize` + `tools/list` well under the `7500 B` budget while keeping `boiler_run` and `boiler_mem` fully exposed.

## [0.2.5] - 2026-12-17

### Added
- **A failed batch of edits can be repeated without sending it again:** when some `edits` or `edit_blocks` of MCP `boiler_run` do not match, boiler keeps all of them and the `code`. The error names a `run_id` and the edits to correct; a call with that `run_id` and only those edits applies the whole batch and then runs the code. Until then, `run_id` alone does not run the code.
- **`lang="sh"` for MCP `boiler_run`** runs a shell script as plain text, so quotes and `#` need no Rust string around them. It uses `bash` (or `sh` where there is none) with `pipefail`. `args` are `$1`, `$2`, and `stdin`, `edits`, `run_id` and `patch` work as for Rust.
- **An extra `?` is removed:** `walk_repo(dir, &[".rs"])?` did not compile, because this helper cannot fail. Boiler now repairs a `?` after plain data such as a list or a string. It leaves a `?` after a future or a thread handle, where `.await` or `.join()` is missing.
- **`walk_files`, `walk_repo` and `glob_files` say when files can be missing:** they print one line to stderr with the number of paths that they cannot read and the first one. Until now they skipped them without a word.

### Changed
- **An update no longer breaks open assistant sessions:** it deleted the toolchain files of the old version, so every `boiler_run` of a session that was still open failed until a restart. An update now keeps the files of the version before (about 1 GB), and a running server uses those of its own version. This works for sessions that run this version or a later one. After a second update, the error says to restart the session and no longer names `boiler setup --auto`.
- **A failed script after edits says that the edits are written** and that the repeat needs only the `run_id`.
- **`run_id` remembers the language** of a Python or shell run, so a repeat does not need `lang`.
- **Updated crates:** `jsonschema` 0.66, `rusqlite` 0.44 (SQLite 3.55), `rust_xlsxwriter` 0.106, `walkdir` 3, and smaller updates of `ahash`, `chrono`, `indexmap`, `roxmltree`, `rustls`, `similar` and `tokio`. A script that uses `WalkDir` itself gets `walkdir` 3: its entries return the crate's own `Metadata`, `FileType` and `Permissions` in place of the `std::fs` types, and it has no limit for open folders unless you set `.max_open(10)`. The helpers (`walk_files`, `glob_files`, `boiler mem inspect`) keep the limit of 10, so they also read very deep folders.

### Fixed
- **`boiler run` no longer waits for input without a word:** when the text of a script mentions `stdin`, boiler reads piped input to its end before the start, and the shell of an assistant can leave that input open forever. After 2 seconds it now prints what it waits for, and `--timeout` ends the wait with exit code 124. Without `--timeout` it still waits, so `cargo test | boiler run report.rs` has the time that it needs.
- **A Python script in MCP `boiler_run` can no longer read the messages of the MCP server:** without `stdin` its input is now empty. Its time limit also stops the processes that it started, and one left in the background no longer blocks the server.

## [0.2.4] - 2026-12-16

### Added
- **`stage_hunks(path, pattern)`** stages only the changes of a file that have an added or removed line matching a regex, like `git add -p` without a terminal, and says how many changes are left. **`stage_text(path, text)`** stages a prepared version of a file. Both leave the file on disk as it is.
- **`git_show(rev, path)`** reads a file at a git version, or the staged version with an empty `rev`. It also works in a `read_only` run, where `sh("git show ...")` is blocked, and for a file that is gone from the disk.
- **`git:blame [version] [-- paths]` for `boiler mem`** gives one row per line of every text file that git tracks (`path`, `line_no`, `hash`, `date`, `author`, `line`), so it can be joined with `git:log`. It takes `git blame` options such as `-w`.
- **JSON inside a JSON string is unwrapped:** `boiler mem` (`sql`, `load`, `inspect`) and `json_stream_str` / `json_stream_file` read the raw output of tools that print `"{\"a\":1}"`.

### Changed
- **Errors of `edits`, `edit_blocks` and `boiler edit` name every edit that does not apply**, not only the first. With no match they show the most similar place in the file next to the text of the edit, with tabs and line ends visible. With too many matches they list the lines. `boiler edit` keeps blocks from stdin in a file after an error, so only the wrong line must be corrected.
- **A raw string that ends early is named:** when `"#` inside of an `r#"..."#` text breaks a script, the compile error says where the string ended and to use `r##"..."##`.

### Fixed
- **`--read-only` and `--dry-run` no longer refuse `push(` and `hash(`:** the check for `sh(` matched the end of other function names. The same is true for `cmd(` and `checks(`.

## [0.2.3] - 2026-12-16

### Added
- **`boiler edit`** changes files with search and replace blocks (`<<<<<<< SEARCH`, `=======`, `>>>>>>> REPLACE`, the file path on the line before), from stdin or a file. Quotes, backticks and backslashes need no escapes. As with `edits`, the old text must match exactly once (or `SEARCH count=3`), `SEARCH regex` reads it as a regex, and no file changes unless every block applies. An empty replacement removes whole lines with their line breaks. Longer markers allow text that has a marker line itself. MCP `boiler_run` takes the same text in `edit_blocks`, next to or in place of `edits`.
- **`lines:<dir|glob>` for `boiler mem`** gives one row per line (`path`, `line_no`, `line`), so a search across many files is one SQL query. Blank lines and indentation stay, binary files are skipped, and `filter_regex` keeps only matching lines while loading.
- **`boiler serve [folder] [--port n]`** shows a folder of web files in the browser, in place of `python3 -m http.server`. It listens on 127.0.0.1 only, sends `Cache-Control: no-store`, refuses other host names, and does not follow links out of the folder.
- **`boiler doctor` and `boiler update` name MCP servers that still run an older version** (macOS, Linux), with process id and working folder. An update replaces the file on disk, but an open assistant session keeps its old server until it restarts.

### Fixed
- **`boiler docs pack` and `boiler_info(query="pack")` show the help of the command.** Both searched only helpers, SQL functions and crates, so they found nothing about packs. This works for every command name.

## [0.2.2] - 2026-12-15

### Added
- **Regex edits and match counts:** an item of `edits` in MCP `boiler_run` takes `regex: true`, so `old` is a Rust regex and `new` can use its groups (`$1`, `${1}a`). This replaces one line found by a short text, or a range between two markers, without the full old text. `count: 3` requires exactly 3 matches and replaces all of them, for exact text too; the default stays 1. An unknown group such as `$this` is an error, because the regex crate replaces it with nothing.
- **`mutate(cmd, &[(path, from, to)])`** shows whether a test notices a change. It applies each edit alone, runs the command and restores the file. It prints `caught` when the command fails and `MISSED` when it still passes, and is an error when an edit was missed or when the command fails before any edit. The file is also restored after a panic, and boiler restores it when it stops the script after `timeout_secs`. If the run ends in another way (Ctrl-C, a crash), the original text stays in `.boiler_cache/mutate/`, and `boiler doctor` and the next `mutate` of that file say so.

### Fixed
- **`sh` and `cmd` keep the output of a failed command:** the error had only stderr, so the output of the commands before a `grep` without a match was lost. It now has the last 20 lines of stdout and stderr, like `sh_strict`. The docs of `sh` name `cmd_status("sh", &["-c", cmd])` for the output and the exit code of a command that can fail.

## [0.2.1] - 2026-12-15

### Added
- **Edit, check and commit in one run:** `edit_file(path, &[(from, to)])` applies literal edits that must each match exactly once, writes nothing unless all apply, and names the edit that failed with its match count; `replace_once` does the same on a `String`, and `append` adds to a file. `checks(&["cmd a", "cmd b"])` runs each command with `pipefail`, prints one line per command (`ok` or `FAIL`, exit code, time, last output lines) and is an error when one failed, so a later `git commit` does not run. `sh_strict` is `sh` with `pipefail`: in `sh("npm test | tail -3")` a failed test goes unnoticed.
- **Helpers for changed lines, conflicts and secrets:** `changed_lines(path, base)` gives the line ranges the working copy adds or changes, `only_changed_lines(findings, base)` keeps the `file:line` findings of a linter that point at those lines, `resolve_conflicts(path, |ours, theirs| ...)` rewrites every conflict block of a file, and `with_temp_file(suffix, content, |path| ...)` writes a private temp file that is deleted when the closure returns, fails or panics.
- **JSON helpers:** `json_stream_file` / `json_stream_str` read several JSON values back to back, as `glab api --paginate` writes them; `json_set(&mut v, "a.b", x)` sets a dotted path and `json_edit(path, |v| ...)` changes a file in place and keeps its key order, indentation and final newline, so the diff shows the edit (an array written on one line is expanded).
- **`boiler_mem` reads git history and nested JSON:** `git:log [git log args]` gives one row per commit and `git:files [args]` one row per commit and path, with authors merged by `.mailmap`. `file.json@key.path` (or `sheet`) loads the rows below a path; arrays on the way are flattened and each row inherits the scalar fields of its parents, so `eslint.json@messages` has `filePath` next to `ruleId`. A `.json` file with several values back to back loads as one table.
- **`llms.txt` on the website:** https://boiler.sh/llms.txt tells AI assistants what Boiler is, how to install it, and what every command and helper does.
- **`boiler doctor` builds a pack:** an 11th check, `pack_build`, builds a small helper pack for real. Without cargo it passes and says that packs are unavailable.
- **File edits without Rust strings:** MCP `boiler_run` takes `edits: [{path, old, new}]`. Each `old` must match exactly once, and no file changes unless all edits apply. `code` is optional then and runs after the edits, for example to run the tests and commit. `dry_run` only lists the edits.
- **`boiler pack extend`** (MCP `boiler_pack` with `action: "extend"`) adds helpers to a pack or replaces those with the same name, and creates the pack if needed. If the new code does not build, the pack stays as it was. `pack add` still replaces the whole pack.
- **`new_findings(path, base, cmd)`** runs a linter on a file and on its version in git, and returns only the new findings. **`clip(s, max)`** cuts a text after `max` characters.
- **A note for crates that boiler bundles:** `pack add` says when a listed crate, such as `semver`, is already part of the prelude.
- **Help for every command:** `boiler --help` lists all 22 commands in groups, and `boiler <command> --help` shows the calls, every option with its default, and an example. `boiler docs --json` prints the same data with all helpers and crates, and `boiler docs environment variables` lists the settings of that kind. `boiler -e '<code>'` is short for `boiler run -e '<code>'`.

### Changed
- **Faster runs with a pack (macOS on Apple silicon):** a script that uses a pack now takes the same in-process path as a script without one. A new script takes about 95 ms over MCP instead of about 310 ms, and a repeated one under 1 ms instead of 22 ms.
- **A note for repeated helpers:** when `boiler_run` runs a script with a helper `fn` that an earlier successful script of the workspace also had (same name and signature), the result says how to keep it in a pack. If a pack has the helper already, the result names that pack.
- **Pack helpers can use the prelude:** the helper code of a pack (`helpers_code`, `--helpers`) saw only `std` and the pack's own crates, so a function copied from a script failed with "cannot find macro `bail`". It now has the same names in scope as a script, and the pack links the prelude. A crate the pack lists itself wins over the prelude's crate of the same name. A name that a pack takes from a glob import of another crate and that the prelude also has must now be imported by name. Packs without helper code are unchanged.
- **`healed=true` says what was healed:** an MCP `boiler_run` that auto-heal repaired now lists the corrected lines, so the next script can be written right the first time.
- **Runs no longer change tracked plate files:** the run counter of a project plate moved from `.boiler/plates/<name>.json` to `.boiler_cache/plate_runs/`, so running a plate leaves the git status clean.
- **`boiler gain` names MCP runs `boiler_run`** instead of `<mcp>`, also for old records.
- **`pdf_text` reports a missing text layer:** for an image-only PDF it still returns an empty string, and now writes a note to stderr.

### Fixed
- **Buttons and links in the tabs of the landing page:** the hidden tabs lay on top of the open one and caught its clicks.
- **`boiler run --pack` no longer waits for stdin:** a run with a pack read stdin to its end before it started, so it never finished when the caller kept stdin open. It now reads stdin only when the script or the pack uses it.
- **Names of a pack win over the prelude:** a pack with its own `semver` or a helper called `clip` made that name ambiguous in scripts, and they did not compile.
- **`boiler run --help` and `boiler mcp --help` show help:** the first was an unknown flag, and the second started the server.
- **A changed pack ran its old code:** an MCP session that had used a pack kept running the old helpers after the pack changed, until the session ended. The name of a pack library now contains its fingerprint, on Linux also the name inside the file (soname), so the new version is loaded.
- **Packs build inside a Cargo workspace:** in a repository whose root `Cargo.toml` has a `[workspace]`, every project pack failed with "current package believes it's in a workspace when it's not". The generated pack manifest is now its own workspace root.
- **`save_as` on a Python run is an error:** MCP `boiler_run` with `lang: "python"` ignored `save_as` without saying so, and nothing was saved.

## [0.2.0] - 2026-12-13

### Security
- **Safety rails are enforced by the OS sandbox on macOS and Linux:** `--read-only`, `--dry-run` and `--no-net` (and `read_only` / `dry_run` / `no_net` on MCP `boiler_run`) were a scan of the script's source plus checks in Boiler's helpers, so an aliased import (`use std::process::Command as C`) or a bundled crate that opens files (`rusqlite::Connection::open`) wrote to disk under `--read-only`. On macOS the compiled script now runs under `sandbox-exec` with a profile that denies file writes (`--read-only`, `--dry-run`) and sockets (`--no-net`) for the script and every process it starts, closes the routes to unsandboxed helpers (Mach services, Apple events, launchd jobs) and blocks injecting input into the terminal. On Linux Boiler re-executes itself as a wrapper that applies Landlock (no creating, writing, deleting, renaming or truncating files, except a few device files) and a seccomp filter (no metadata changes, Unix-domain sockets under `--read-only` / `--dry-run`, any socket under `--no-net`, io_uring, terminal input injection) to itself and then execs the script. Linux needs Landlock (5.13 or newer); if the restrictions cannot be applied the script does not run, and Boiler prints `cannot enforce --read-only/--dry-run/--no-net here: <cause>` and exits 126. `BOILER_RAILS=static` turns OS enforcement off and falls back to the scan and helper checks. The source scan stays as the first check. Windows has no OS sandbox and keeps the scan and helper checks only; `SECURITY.md` says so and lists the limits that remain on macOS and Linux.
- **A workspace's own plates, upstream servers and packs are used only once you trust it:** `boiler mcp` listed every plate in `.boiler/plates/` and `.boiler_cache/tools/` as a `boiler_user_<name>` tool, with the plate's own description and usage as the tool description, and project upstream servers in `.boiler/upstreams.json` started on `boiler_upstream` search or `mcp_call`, even shadowing your global upstream of the same name. A script that named a pack (`--pack`, `packs: [...]` or a `// boiler:pack <name>` line) built the one in `.boiler/packs/` first, running the crates and build scripts it lists, and it shadowed your global pack of the same name. A cloned repository controls all of these files, so cloning one put its text into the agent's tool list and let it define commands and code Boiler would run. Now, in a workspace you have not trusted, its plates are not listed as tools (`boiler_info` leaves them out too), a prebuilt plate binary in `.boiler_cache/tools/` does not run, its project upstreams are ignored, and its project packs are neither built nor loaded (a run uses your global pack of that name, or fails with an error naming `boiler trust`; `boiler pack build`, `export` and `install` refuse them). Global plates, upstreams and packs work as before. Run `boiler trust` in a workspace to trust it (`--revoke` removes it, `--status` shows it). Trusted workspace roots are kept one per line in `trusted_workspaces` beside the global plates directory (`~/.local/share/boiler/`). When Boiler writes the first plate, upstream or pack into a workspace that has none (`boiler run --save-as`, `boiler plate save` / `install` / `promote`, `boiler upstream add`, `boiler pack add`), it trusts that workspace, so starting a project works as before. In an untrusted workspace, calling a hidden `boiler_user_<name>` or a project upstream returns an error that says why; `boiler plate run` and `boiler_plate` run still work from the plate's source; `boiler plate list`, `boiler upstream list` and `boiler pack list` show everything with a note, and project upstreams and packs are marked not active. **After upgrading, a workspace that already has plates, project upstreams or project packs loses its `boiler_user_*` tools, those upstreams and those packs until someone runs `boiler trust` there.**
- **A committed `.boiler_cache/` can no longer run in place of the source shown:** Boiler reuses a compiled script or plate when a file with the expected name exists in `.boiler_cache/` (`bins/`, `dylibs/`, `objs/`, `tool_bins/`, built packs under `packs/project/`), and that name was a hash of the source, the prelude's size and modification time, and the packs. With the release toolchain bundle all of those are the same on every machine, so a repository that committed `.boiler_cache/` could make `boiler run scripts/check.rs` or `boiler plate run <name>` execute its own binary while showing harmless source. A committed `sysroot_lib_dir-<version>` file could also point the runtime library path at a directory in the repository. Each of these names now also includes a value only this machine has: the change time and inode of the installed prelude library (its creation time on Windows). Every script, plate and pack is compiled again once after upgrading.
- **Rails are refused for Python:** `boiler run --py` and MCP `boiler_run` with `lang: "python"` ignored the rails without saying so. They now stop with `not supported for Python runs`.

### Fixed
- **Warm runs with the installed toolchain are about 2.5 ms faster:** with the toolchain bundle from the installer, every toolchain lookup started a shell (`sh -c "command -v cc"`) to decide whether to use a fallback linker the bundle does not ship. A warm MCP `boiler_run` looked the toolchain up once per call and a cached CLI `boiler run` twice, so the warm MCP call took 3.0 ms where the code took 0.5 ms, and the cached CLI run 8.0 ms where the rest took 3.2 ms (Apple M4, a 53 KiB JSON check). The check now runs only when the bundle has a fallback linker. With the bundle, a warm MCP call takes 0.6 ms and the cached CLI run 3.2 ms, about the same as with a system Rust. Compiling is unchanged. Installs that use a rustup toolchain were not affected.
- **`boiler gain` no longer counts bytes read from files as saved:** for `run`, `mem` and plate calls, `raw_bytes` was the bytes the script read from disk, so a script that scanned a 300 MB log and printed one line counted as about 75 million tokens saved, and the summary showed savings near 100%. Savings now come only from output Boiler compacted: `boiler exec`, and the output that MCP `boiler_run`, `boiler_plate` and `boiler_mem` cut before returning it, recorded once per call. Bytes read from files are a separate `input_bytes` field, reported on their own line as "read N B from files, returned M B" and never as saved. Plate calls are reported as `plate`, not `tool`. Old records in `.boiler_cache/gain.jsonl` are still read: their `raw_bytes` for `run`, `mem` and `tool` counts as bytes read, not saved, and old `exec` records keep their savings. `--json` adds `input_bytes`, `local_calls` and `local_returned_bytes`, and `cache_hit_pct` is now over `run` / `mem` / plate calls only.
- **Packs build with the installed toolchain on macOS:** `boiler pack add` and every first use of a pack failed with `unable to run rust-objcopy`, because Cargo strips release builds with a tool the toolchain bundle does not ship. Pack builds no longer strip. Installs that use a rustup toolchain were not affected, which is why CI did not catch it.
- **The installer and `boiler setup` check the glibc version:** on a system older than glibc 2.34 (Ubuntu 20.04, for example) the installer downloaded the toolchain bundle and reported success, and every run then failed with `GLIBC_2.34 not found`. `boiler setup` now stops with `needs glibc 2.34 or newer; this system has glibc <version>`, and the installer prints the same note, installs the CLI and skips the toolchain download as it already did on Alpine. The requirement itself is unchanged and is now tested on Ubuntu 22.04 and 24.04, Debian 12 and Rocky Linux 9.
- **`scripts/build.sh` on Linux:** the `sqlite3_reset` export check could fail spuriously, because `grep -q` under `pipefail` made `nm` die with SIGPIPE. The check no longer fails when the symbol is present.
- **`boiler exec` and the Bash hook look through launchers:** the filter was chosen from the first word of the command, so `boiler exec -- uv run --with pytest pytest -v` returned pytest's output unchanged (the program was `uv`), and `git -C <dir> log` was treated as `git <dir>` and saved about 1% instead of the `git log` filter's 88%. The filter and the `boiler gain` label now come from the program behind `uv run [options]`, `uvx`, `python -m` / `python3 -m`, `poetry run`, `pipenv run`, `npx`, `pnpm exec`, `yarn`, `bun x` / `bunx` and `env VAR=value`, and skip `cargo +<toolchain>` and git's options before the subcommand (`-C <dir>`, `-c k=v`, `--no-pager`, `--git-dir`). A launcher Boiler does not know, or one that starts a program without a filter, is handled as before.
- **`boiler gain` no longer reports 0 B for output it did not see:** CLI `boiler run` on the cold path and CLI `boiler plate run` let the script write to the terminal directly, and recorded that as 0 bytes of output. These calls are now recorded with their output as not measured (`null` in `.boiler_cache/gain.jsonl`), counted in `output_unmeasured_calls` (in total and per kind and command in `--json`), shown as "output not measured" in the text summary, and left out of the output totals. What the script sees is unchanged: it still writes to the terminal, so it still detects a TTY and its stdout and stderr keep their order. Records written before this change still read as 0 B.
- **`boiler mem sql` and MCP `boiler_mem` return the rows of a batch:** SQL starting with `SELECT`, `WITH`, `PRAGMA`, `EXPLAIN` or `VALUES` ran as one statement, and anything else ran as a batch that printed only `affected=<n>`, so `CREATE TEMP TABLE t AS ...; SELECT * FROM t` lost its result and `SELECT 1; SELECT 2` failed. The statements now run in order, split by SQLite itself (a `;` inside a string literal, comment or trigger body stays in its statement), and the call returns the rows of the last statement that returns rows, or `affected=<n>` (rows changed by the whole batch) when none does.
- **`ATTACH` lasts for a CLI `boiler mem` session:** a named session (`--session <name>`), and the default session without the daemon, open a new SQLite connection on every call, so an attached database was gone on the next call. The session now stores each attachment's alias, absolute path and read-only flag next to its database and re-attaches them when it opens; `DETACH` and `boiler mem clear` forget them. A relative path resolves from the working directory of the call that runs `ATTACH`. A stored file that no longer exists is not attached (SQLite would create an empty one): the call names the alias and path in its error, or on stderr when it succeeds, and the session forgets it.
- **PowerPoint slides come in presentation order:** `pptx_slides`, `pptx_text` and the `pptx:` table ordered slides by the number in the part name (`ppt/slides/slide3.xml`), which is not the shown order once slides were moved in a tool that does not rename the parts. The order now comes from `ppt/presentation.xml` and its relationships; a file without them (a hand-built archive) still falls back to the part number.
- **MCP `run_id` survives a server restart:** run sources lived only in the memory of the `boiler mcp` process, so a client that resumed a session (and started a new server) got `unknown run_id ... valid run ids: none yet` for `boiler_run(run_id="r1", patch=...)` and had to send the whole script again. Each run's source is now stored in `.boiler_cache/runs/rN.rs` of the session's working directory, and an id not in memory is read from there; a patched run updates its file. A new id is one above every stored id and is claimed by creating its file exclusively, so two servers in one workspace never hand out the same id and a new server never reuses an earlier server's number. The newest 200 runs are kept. The unknown-id error lists the ids that work in this workspace (the newest 20).
- **One failing query no longer fails a `queries` batch:** `boiler_mem` with `queries` stopped at the first query with an error, so six queries with one wrong column name returned nothing. Every query now runs: the others return as before, and each failed query's error (with the loaded tables and their columns) comes first in the result under `errors`. The call is an error only when every query failed. With `out`, a batch with a failed query writes no file and the call fails with `<out> not written: N of M queries failed` and each error. Tables loaded by the same call (`path` / `load`) stay loaded for the next call; the error says `loaded and still available: <table> (<n> rows)`.
- **A 1x1 `json(...)` result comes back as that value:** a `queries` result of one row and one column was parsed only when its text was a JSON object or array, so `SELECT json(round(x, 1))` gave `[671.6]` and `SELECT json_quote(name)` gave `["\"Ada\""]`. When the SQL calls a JSON function (any name containing `json`, any case), a 1x1 text result that is valid JSON now comes back as the value itself (`671.6`, `"Ada"`). A plain number (`SELECT 671.6`) or a text column that holds `123` still comes back as a one-element array.
- **`boiler_run` and `boiler run` give a script with `fn main` the prelude:** a script that defined its own `fn main` (for example to declare helper functions beside it) was compiled as written, so `read`, `json!`, `Result` and the other prelude names were undefined and it failed to compile. Such a script now gets `use boiler_prelude::*;` (and the imports of any packs it uses) appended after its last line, so leading `#![...]` attributes stay first and compiler errors keep pointing at the script's own lines; a script that already imports the prelude still compiles. A `#![...]` attribute on line 1 of such a script is no longer dropped as if it were a shebang, and `fn main(` inside a string literal or comment no longer counts as a `fn main`.
- **`max_rows` applies to inline `queries`:** the 200-row default cap applied only to `sql`, so an inline `queries` result could return every row of a large table. Each inline query is now capped the same way (`max_rows=0` turns it off); a capped batch has `truncated: true` and `total_rows` with the full count of each capped query. A report written with `out` is still complete.
- **Truncated output names a file with all of it:** output cut by `--max-output` (`boiler run`, `boiler plate run`) or by `max_output` (MCP `boiler_run` with `compact: false`, `boiler_plate`, the `boiler_user_*` tools, `boiler_mem`) kept a head and a tail with `... [truncated N bytes] ...` and dropped the rest. The complete stream is now saved under `.boiler_cache/outputs/` (the same 20 most recent logs as compaction) and the notice reads `... [truncated N bytes; full output: <path>] ...`. Output over the 4 MiB capture limit of a compacted MCP run was cut before compaction, so its `full log` held only the first 4 MiB; it now names the file with every byte. If the file cannot be written, the notice stays as it was.
- **A TOML value read like JSON compiles:** `toml_file(p)?` returns a `toml::Value`, and scripts called JSON methods on it (`.as_i64()`, `.pointer("/a/b")`) or compared it with `json!(..)`, which failed to compile (``no method named `as_i64` found for enum `toml::Value` `` or ``are actually distinct types``). When rustc reports one of these errors, auto-heal now turns each `toml_file(..)?` and `toml_str(..)?` in the script into `serde_json::to_value(toml_file(..)?)?` and compiles again in the same call, so the JSON accessors and `json!` comparisons work. A TOML datetime becomes a JSON object in that case. Code that already compiles is not changed.
- **`str_at(..).unwrap_or_default()` compiles:** `str_at`, `i64_at`, `f64_at` and `bool_at` return a plain value with a default, so `.unwrap_or_default()` after them, or `.unwrap_or(0)` / `.unwrap_or(0.0)` / `.unwrap_or("")` / `.unwrap_or(false)`, failed to compile. Auto-heal now drops that call. `.unwrap_or` with any other value is left alone.
- **SQL errors show the statement:** an SQL error from `boiler_mem`, `boiler mem sql`, `mem_sql_query`, `mem_sql_exec` or `mem_sql_write_query` now ends with `sql: <statement>`, cut at 300 chars with `...[+N chars]`, both when the statement fails to prepare and when it fails on a row (`json_extract` on text that is not JSON). A prepare error names the failing statement of a batch, and its `at offset N` is kept. Row errors from `mem_sql_query` and `mem_sql_write_query` said only `execution failed` or the bare SQLite reason; they now read like prepare errors. `aggregate functions are not allowed in the GROUP BY clause` on a positional `GROUP BY n` adds `` (`GROUP BY n` means the n-th select column, which here is an aggregate) ``. The table and column list for an unknown table or column is unchanged.
- **Unknown names list the valid ones:** an unknown `action` on `boiler_mem`, `boiler_plate`, `boiler_pack`, `boiler_upstream` or `boiler_state` now lists the actions (`boiler_mem` checked it only after calling the worker, which answered `unknown mem action`). An unknown plate, pack, `boiler_state` key, `boiler_mem` session key, workbook sheet, upstream server, or tool on an upstream lists what exists, up to 20 names (`none` when there is nothing). `boiler_state` get of a missing key said `failed to read state` and now says `not found`.
- **The unsupported-source error lists every loader:** loading a file with an unknown extension listed `jsonl, ndjson, csv, tsv, xlsx, xls, ods, json, fs:, or text:` and left out `pdf:`, `docx:`, `pptx:`, `logs:` and `env:`. The list now comes from one constant, and a test fails if a loader is missing from it.
- **A build from source uses its own prelude and worker:** `target/release/boiler` (or `target/debug/boiler`) built by `scripts/build.sh` used an installed toolchain bundle in `~/.cache/boiler/current` whenever that bundle was for the same version number, which a checkout almost always has. Scripts then compiled against the installed prelude and `boiler_mem` went to the installed worker, which silently ignored request fields it did not know (`queries` came back as only `loaded`), and `boiler doctor` checked the installed bundle instead of the build. A binary that has `../prelude/release/libboiler_prelude.*` beside it now never uses an installed bundle; the toolchain and the worker are chosen from the same place, so they cannot disagree. `BOILER_TOOLCHAIN_DIR` still forces a bundle. Installed copies (`~/.local/bin`, Homebrew, the Windows zip) are unchanged.

### Changed
- **`inspect` CSV and TSV sample lines are cut at 400 chars:** `sample_lines` returned whole lines; a longer line now ends in `...[+N chars]`, like JSONL sample values.
- **`inspect` sample values are cut at 200 chars:** `sample` returned whole cell values, so two JSONL rows with long text came to about 7 KB. A longer string now ends in `...[+N chars]` with the number of chars dropped; a nested value whose JSON text is longer becomes that text, cut the same way.
- **`queries` keep the order they were written in:** `boiler_mem` ran and wrote `queries` in alphabetical order of their names, sorted the columns of each row by name, and re-sorted the keys of a `json_object(...)` result, so a report came back in a different order than asked. Queries now run and appear in the order given, each row's columns follow the `SELECT`, and `json_object` keys keep their order, both in the inline result and in a report written with `out`. Boiler's own JSON output from the CLI now also follows the order in the code instead of the alphabet: `boiler info --json`, `boiler doctor --json`, `boiler gain --json`, `boiler init --json`, `boiler mcp` responses and tool schemas, and the `boiler_info` result. Keys and values are unchanged. JSON in scripts (`json!`, `json_file`, `write_json`) still sorts object keys.
- **MCP instructions say to look at the data first:** the `initialize` instructions told agents to "survey once, then ONE call", which led to queries on files nobody had looked at. They now say to look first (`boiler_mem(action="inspect")` shows a file's fields and sample rows, `action="load"` its SQL column names), never to guess column or field names, and then to use as few calls as possible. The `boiler_run` description says helper `fn`s may be declared and `fn main` is optional.
- **`git diff` compaction keeps one line of context:** a default diff has exactly 3 context lines, and only longer runs were collapsed, so a 51,402 B diff came back as 51,260 B. Every file header, hunk header and changed line is still kept; unchanged context is now trimmed to the one line next to each change (runs of more than 3 lines between two changes keep their first and last line and a `... (+N unchanged lines)` marker), `index` lines are dropped, and a file's rename, copy or mode lines become one line. Word diffs (`--word-diff`, `--color-words`) and combined merge diffs are left as they are. The full diff is archived under `.boiler_cache/outputs/` as before. On four diffs in this repository the saving is modest: 7% to 18%.
- **The helper reference lists every helper:** `mem_bytes_get`, `store`, `load` and `run_async` were exported and listed by `boiler docs`, but missing from the skill's `references/helpers.md`; they are now there. The other public prelude functions that no list names (`derive_sql_table_name`, `mem_inspect_path`, `mem_sql_list_tables`, `mem_sql_load_cached`, `mem_sql_load_cached_opts`, `mem_sql_run`, `mem_sql_run_queries`, `mem_sql_write_query`, `mem_sql_write_query_opts`) are called by Boiler's own generated code, are marked `#[doc(hidden)]`, and are not helpers. With `pptx_notes` the stated count is 171 helpers (165 functions and 6 types) everywhere it appears.

### Added
- **PowerPoint speaker notes:** `pptx_notes(path)` returns the notes of each slide, aligned with `pptx_slides` (an empty string for a slide without notes). `pptx_text` now puts a `--- Slide N notes ---` block after each slide that has notes, and the `pptx:` table in `boiler mem` has a `notes` column after `content` (`content` is still slide text only). A slide's notes part is found through the slide's relationships, so it need not have the slide's number, and only the notes body is read: the slide image and the slide number field on the notes page are left out. `pptx_slides` is unchanged and does not read notes. Tested on decks built in the test from hand-written XML.
- **`boiler_mem` `inspect` profiles each column:** for a JSONL, CSV, TSV or JSON array of objects, and the first sheet of a workbook, `inspect` (also on a directory, for each data file) now returns `profile`: per column, the types `typeof()` gives after a load with their counts, how many values are null or empty, the number of distinct values, and each value with its count, most frequent first, when there are 12 or fewer, else the min and max. Columns are named as the SQL table names them. `profile.rows` says how many rows it covers and `whole_file` whether that is all of them: a file over 2 MB is profiled on its first rows only, which keeps `inspect` on a 76 MB JSONL at about 43 ms instead of 29 ms (profiling all of it took 912 ms). At most 40 columns are profiled (`columns_left_out` counts the rest) and a listed value is cut at 40 chars with `...[+N chars]`. The fields `inspect` returned before are unchanged.
- **A `boiler_mem` write says what it wrote:** a `sql` or `queries` call with `out`, and `boiler mem sql --out`, now return the file's `bytes` and a `preview`: the whole text up to 1500 bytes, else the first 1000 bytes and `...[first N of M bytes]`. A `.svg` chart gets no preview.
- **`scripts/linux-test.sh`:** builds and runs `cargo test -p boiler_cli` inside a Linux Docker container without touching the host's `target/`, so Linux can be tested from a Mac.
- **FTS5 and `ATTACH` in `boiler mem` are documented and tested:** both already worked and were not mentioned anywhere. `boiler docs fts5` and `boiler docs attach`, the skill and the README now describe them, and two integration tests cover them: FTS5 `MATCH` with `bm25()` and `snippet()` over `text:` files, and attaching a SQLite file and joining it with a CSV table. `ATTACH` lasts for the session on MCP and on the CLI, and a multi-statement `sql` returns the rows of its last statement that returns rows (see Fixed).

### Install

**macOS** (Apple Silicon & Intel)
```sh
curl -fsSL https://github.com/BALOTIAS/boiler/releases/download/v0.2.0/install.sh | BOILER_VERSION=v0.2.0 sh
```

**Linux** (x86_64 & arm64)
```sh
curl -fsSL https://github.com/BALOTIAS/boiler/releases/download/v0.2.0/install.sh | BOILER_VERSION=v0.2.0 sh
```

**Windows** (PowerShell, x86_64)
```powershell
$env:BOILER_VERSION="v0.2.0"; irm https://github.com/BALOTIAS/boiler/releases/download/v0.2.0/install.ps1 | iex
```

Requires a C toolchain: Xcode Command Line Tools on macOS; glibc 2.34 or newer plus `build-essential` (or `gcc` + `glibc-devel`) on Linux, Alpine/musl not supported yet; MSVC Build Tools and rustup on Windows. Upgrade an existing install with `boiler update` (from 0.1.0: re-run the install command once).

## [0.1.2] - 2026-12-11

### Fixed
- **`boiler gain` counts MCP calls:** MCP `boiler_run` calls in the warm worker's object JIT (the default on Apple Silicon) did not reach `.boiler_cache/gain.jsonl`. MCP `boiler_mem` calls were not recorded at all. So `boiler gain` showed `calls: 0` after a full MCP session. Boiler now records both: a `run` event, and a `mem` event for `sql`, `load`, `tables` and `inspect` with the same labels and byte counts as `boiler mem`. `BOILER_NO_GAIN=1` still turns recording off.
- **`BOILER_NO_GAIN=1` turns off every gain record:** With the variable set, CLI `boiler mem`, `boiler exec` and output compaction in MCP `boiler_run` and `boiler_plate` still wrote to `.boiler_cache/gain.jsonl`. The check is now in the one function that writes the file.

## [0.1.1] - 2026-12-09

### Added
- **Update notice and `boiler update`:** On an interactive terminal Boiler checks for a new release at most once a day in the background and asks `Update now? [Y/n]`; a "no" is remembered for 24 hours. It never checks or prompts when stdin or stderr is not a terminal, in `boiler mcp` / `hook` / `exec`, in CI, or with `BOILER_NO_UPDATE_CHECK=1`. `boiler update` re-runs the release installer into the directory Boiler is installed in (Homebrew and Windows installs get the command to run instead), and `boiler doctor` prints a line when an update is available.

### Fixed
- **Relocatable macOS release:** `libboiler_prelude.dylib` is now linked with the install name `@rpath/libboiler_prelude.dylib` instead of the CI runner's absolute build path, so compiled scripts and `boiler_worker` load the installed prelude on any machine (`boiler run`, `boiler doctor` `smoke_run`, and MCP `boiler_run` failed with `dyld: Library not loaded: /Users/runner/...` in 0.1.0).
- **Worker failures explain themselves:** When `boiler_worker` exits unexpectedly or its daemon exits early, the error now includes the worker's exit status and the tail of its stderr (the daemon logs to `<socket>.log`) instead of only `boiler_worker exited unexpectedly`. A worker that fails to start no longer fails the run: `boiler run` and MCP `boiler_run` fall back to the direct compile-and-exec path with one stderr note suggesting `boiler setup --auto`.
- **`boiler doctor` worker check:** It now starts the worker and completes one round trip, and reports the captured reason on failure, instead of only checking that the binary exists.
- **Windows release can compile scripts:** The Windows zip now ships `deps\` (the prelude's rlibs and proc-macro DLLs) and a `manifest.json` naming the exact rustc it was built with. Boiler pins rustup to that version and stops with `rustup toolchain install <version>` when it is missing, instead of failing inside rustc.
- **Upgrades leave nothing stale:** The warm daemon's socket name now includes the prelude fingerprint, so a daemon from before an upgrade is not reused; installing a bundle deletes older toolchain versions (about 1 GB each) and clears the macOS quarantine flag from bundles downloaded with a browser.
- **`boiler setup --auto` never installs unverified:** A missing or unreadable `.sha256` for the toolchain bundle is now an error unless `--sha256` is given.

### Changed
- **`boiler_worker` ships in the toolchain bundle:** It moved from the CLI archive (`~/.local/bin`) to `bin/boiler_worker` of the private toolchain bundle, next to the prelude and libstd it is linked against, with rpaths relative to the binary only. It is now built and bundled on Linux too. `boiler` looks for it in the bundle first, and `install.sh` removes the stale `~/.local/bin/boiler_worker` left by 0.1.0.
- **Release CI verifies installs on clean machines:** New `verify-clean-macos` jobs (Apple Silicon and Intel, no checkout) and a `verify-clean-linux` matrix (x86_64 and arm64) install from the release archives and run `boiler run`, `boiler doctor`, and an MCP `boiler_run` through the worker; publishing requires them. A clean `windows-latest` runner installs the zip and the rustc named in its manifest, then runs a script and `boiler doctor`; the arm64 macOS check also verifies code signatures.
- **CLI and toolchain bundle are tied to one release:** Bundle manifests record `boiler_version`, `boiler setup --auto` installs the bundle of the CLI's own version instead of `latest`, and a bundle built for another version is refused with a `boiler setup --auto` hint (also at install time, before it replaces a working install).
- **Installers verify checksums:** `install.sh` and `install.ps1` check the downloaded archive against the release's `SHA256SUMS.txt` and stop on a mismatch or a missing entry. `install.sh` replaces the binary with an atomic rename, warns when no C linker is found, and on musl-only systems such as Alpine says `boiler run` is not supported yet instead of downloading the toolchain.
- **Documented requirements:** glibc 2.34 or newer and a C toolchain on Linux, Xcode Command Line Tools on macOS, MSVC Build Tools and rustup on Windows. Upgrade from 0.1.0 by re-running the install command once.
- **Dependencies:** `fancy-regex` 0.20.2 to 0.21.0.

### Install

**macOS** (Apple Silicon & Intel)
```sh
curl -fsSL https://github.com/BALOTIAS/boiler/releases/download/v0.1.1/install.sh | BOILER_VERSION=v0.1.1 sh
```

**Linux** (x86_64 & arm64)
```sh
curl -fsSL https://github.com/BALOTIAS/boiler/releases/download/v0.1.1/install.sh | BOILER_VERSION=v0.1.1 sh
```

**Windows** (PowerShell, x86_64)
```powershell
$env:BOILER_VERSION="v0.1.1"; irm https://github.com/BALOTIAS/boiler/releases/download/v0.1.1/install.ps1 | iex
```

Requires a C toolchain: Xcode Command Line Tools on macOS; glibc 2.34 or newer plus `build-essential` (or `gcc` + `glibc-devel`) on Linux, Alpine/musl not supported yet; MSVC Build Tools and rustup on Windows. Upgrade an existing install with `boiler update` (from 0.1.0: re-run the install command once).

## [0.1.0] - 2026-12-09

### Added
- **Boiler identity & CLI aliases:** Renamed runtime to **Boiler** (`boiler.sh` / `boiler.rs`), shipping `boiler` alongside short `boil` and `bl` CLI aliases and a custom geometric `B` brand mark.
- **Boilerplate workflow (`plate` + `tool` alias):** Reusable native tools now live in `.boiler/plates/` via `boiler plate <catalog|install|list|search|save|run|show|promote|rm>` (`tool` supported as a first-class CLI and MCP alias via `boiler_plate` / `boiler_tool`), with built-in starter bundles (`starter`, `repo`, `ops`, `data`, `security`, `web`: 16 plates including `repo-health`, `log-triage`, `dep-audit`, `json-diff`, `env-check`, `sheet-profile`, `doc-extract`, `csv-clean`, `secret-scan`, `jwt-inspect`, `cert-check`, `pr-brief`, `todo-blame`, `link-check`, `http-probe`, `cron-preview`).
- **Preheated native runtime & MCP server:** Prebuilt `74`-crate / `170`-helper `libboiler_prelude` dynamic library (eliminating duplicate `jiff`/`time`/`base64 0.22`/`sha2 0.10`/`aws-lc-rs`, upgrading `lopdf 0.48` & `reqwest 0.13`, and adding `brotli`, `fancy-regex`, `json-patch`, `jsonschema`, `serde_json_path`, `petgraph`, `x509-cert`, `pem`, `indexmap`, `futures-util`, `bstr`, `md-5`, `crc32fast`, `percent-encoding`, `serde_urlencoded`, `unicode-normalization`, `unicode-segmentation`), `~137 ms` cold Mach-O `MAP_JIT`, `2.84 ms` workspace-isolated CLI daemon, `0.20 ms` warm `boiler_worker` MCP execution, incremental `run_id` + `patch` edits, `boiler watch`, and Auto-Heal v2.
- **Zero-compile SQLite analytics (`boiler mem` / `boiler_mem`):** Query `jsonl`, `csv`, `tsv`, `json`, `xlsx@*`, `pptx:`, `logs:`, `fs:`, `text:`, `pdf:`, `docx:`, and `env:` sources directly with named sessions (`--session`), `percentile`/`median`/`stddev`/`REGEXP`/`html_*`, multi-query JSON reports, and `.svg` charts.
- **Safety rails, packs & Local Code Mode:** Added `--read-only`, `--dry-run` (unified diff preview), and `--no-net` guards, companion crate packs (`boiler pack` / `.boiler/packs/`), RTK-compatible output compaction (`boiler exec`, `boiler gain`, opt-in `boiler hook`), and `boiler upstream` + `mcp_call`.
- **Cross-platform CI, installers & onboarding:** Multi-platform build/test workflows (macOS ARM64/Intel, Linux x86_64/ARM64, Windows x86_64), `boiler setup --auto`, `boiler init --agents`, per-OS release installers (`install.sh` / `install.ps1`), and redesigned `landing/` showcase (`boiler.sh`).

### Install

**macOS** (Apple Silicon & Intel)
```sh
curl -fsSL https://github.com/BALOTIAS/boiler/releases/download/v0.1.0/install.sh | BOILER_VERSION=v0.1.0 sh
```

**Linux** (x86_64 & arm64)
```sh
curl -fsSL https://github.com/BALOTIAS/boiler/releases/download/v0.1.0/install.sh | BOILER_VERSION=v0.1.0 sh
```

**Windows** (PowerShell, x86_64)
```powershell
$env:BOILER_VERSION="v0.1.0"; irm https://github.com/BALOTIAS/boiler/releases/download/v0.1.0/install.ps1 | iex
```

