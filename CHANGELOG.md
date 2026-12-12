# Changelog

All notable changes to Boiler (`boiler` / `boil` / `bl`) are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Security
- **Safety rails are enforced by the OS sandbox on macOS and Linux:** `--read-only`, `--dry-run` and `--no-net` (and `read_only` / `dry_run` / `no_net` on MCP `boiler_run`) were a scan of the script's source plus checks in Boiler's helpers, so an aliased import (`use std::process::Command as C`) or a bundled crate that opens files (`rusqlite::Connection::open`) wrote to disk under `--read-only`. On macOS the compiled script now runs under `sandbox-exec` with a profile that denies file writes (`--read-only`, `--dry-run`) and sockets (`--no-net`) for the script and every process it starts, closes the routes to unsandboxed helpers (Mach services, Apple events, launchd jobs) and blocks injecting input into the terminal. On Linux Boiler re-executes itself as a wrapper that applies Landlock (no creating, writing, deleting, renaming or truncating files, except a few device files) and a seccomp filter (no metadata changes, Unix-domain sockets under `--read-only` / `--dry-run`, any socket under `--no-net`, io_uring, terminal input injection) to itself and then execs the script. Linux needs Landlock (5.13 or newer); if the restrictions cannot be applied the script does not run, and Boiler prints `cannot enforce --read-only/--dry-run/--no-net here: <cause>` and exits 126. `BOILER_RAILS=static` turns OS enforcement off and falls back to the scan and helper checks. The source scan stays as the first check. Windows has no OS sandbox and keeps the scan and helper checks only; `SECURITY.md` says so and lists the limits that remain on macOS and Linux.
- **Rails are refused for Python:** `boiler run --py` and MCP `boiler_run` with `lang: "python"` ignored the rails without saying so. They now stop with `not supported for Python runs`.

### Fixed
- **`boiler gain` no longer counts bytes read from files as saved:** for `run`, `mem` and plate calls, `raw_bytes` was the bytes the script read from disk, so a script that scanned a 300 MB log and printed one line counted as about 75 million tokens saved, and the summary showed savings near 100%. Savings now come only from output Boiler compacted: `boiler exec`, and the output that MCP `boiler_run`, `boiler_plate` and `boiler_mem` cut before returning it, recorded once per call. Bytes read from files are a separate `input_bytes` field, reported on their own line as "read N B from files, returned M B" and never as saved. Plate calls are reported as `plate`, not `tool`. Old records in `.boiler_cache/gain.jsonl` are still read: their `raw_bytes` for `run`, `mem` and `tool` counts as bytes read, not saved, and old `exec` records keep their savings. `--json` adds `input_bytes`, `local_calls` and `local_returned_bytes`, and `cache_hit_pct` is now over `run` / `mem` / plate calls only.
- **Packs build with the installed toolchain on macOS:** `boiler pack add` and every first use of a pack failed with `unable to run rust-objcopy`, because Cargo strips release builds with a tool the toolchain bundle does not ship. Pack builds no longer strip. Installs that use a rustup toolchain were not affected, which is why CI did not catch it.
- **The installer and `boiler setup` check the glibc version:** on a system older than glibc 2.34 (Ubuntu 20.04, for example) the installer downloaded the toolchain bundle and reported success, and every run then failed with `GLIBC_2.34 not found`. `boiler setup` now stops with `needs glibc 2.34 or newer; this system has glibc <version>`, and the installer prints the same note, installs the CLI and skips the toolchain download as it already did on Alpine. The requirement itself is unchanged and is now tested on Ubuntu 22.04 and 24.04, Debian 12 and Rocky Linux 9.
- **`scripts/build.sh` on Linux:** the `sqlite3_reset` export check could fail spuriously, because `grep -q` under `pipefail` made `nm` die with SIGPIPE. The check no longer fails when the symbol is present.
- **`boiler exec` and the Bash hook look through launchers:** the filter was chosen from the first word of the command, so `boiler exec -- uv run --with pytest pytest -v` returned pytest's output unchanged (the program was `uv`), and `git -C <dir> log` was treated as `git <dir>` and saved about 1% instead of the `git log` filter's 88%. The filter and the `boiler gain` label now come from the program behind `uv run [options]`, `uvx`, `python -m` / `python3 -m`, `poetry run`, `pipenv run`, `npx`, `pnpm exec`, `yarn`, `bun x` / `bunx` and `env VAR=value`, and skip `cargo +<toolchain>` and git's options before the subcommand (`-C <dir>`, `-c k=v`, `--no-pager`, `--git-dir`). A launcher Boiler does not know, or one that starts a program without a filter, is handled as before.
- **`boiler gain` no longer reports 0 B for output it did not see:** CLI `boiler run` on the cold path and CLI `boiler plate run` let the script write to the terminal directly, and recorded that as 0 bytes of output. These calls are now recorded with their output as not measured (`null` in `.boiler_cache/gain.jsonl`), counted in `output_unmeasured_calls` (in total and per kind and command in `--json`), shown as "output not measured" in the text summary, and left out of the output totals. What the script sees is unchanged: it still writes to the terminal, so it still detects a TTY and its stdout and stderr keep their order. Records written before this change still read as 0 B.
- **`boiler mem sql` and MCP `boiler_mem` return the rows of a batch:** SQL starting with `SELECT`, `WITH`, `PRAGMA`, `EXPLAIN` or `VALUES` ran as one statement, and anything else ran as a batch that printed only `affected=<n>`, so `CREATE TEMP TABLE t AS ...; SELECT * FROM t` lost its result and `SELECT 1; SELECT 2` failed. The statements now run in order, split by SQLite itself (a `;` inside a string literal, comment or trigger body stays in its statement), and the call returns the rows of the last statement that returns rows, or `affected=<n>` (rows changed by the whole batch) when none does.
- **`ATTACH` lasts for a CLI `boiler mem` session:** a named session (`--session <name>`), and the default session without the daemon, open a new SQLite connection on every call, so an attached database was gone on the next call. The session now stores each attachment's alias, absolute path and read-only flag next to its database and re-attaches them when it opens; `DETACH` and `boiler mem clear` forget them. A relative path resolves from the working directory of the call that runs `ATTACH`. A stored file that no longer exists is not attached (SQLite would create an empty one): the call names the alias and path in its error, or on stderr when it succeeds, and the session forgets it.
- **PowerPoint slides come in presentation order:** `pptx_slides`, `pptx_text` and the `pptx:` table ordered slides by the number in the part name (`ppt/slides/slide3.xml`), which is not the shown order once slides were moved in a tool that does not rename the parts. The order now comes from `ppt/presentation.xml` and its relationships; a file without them (a hand-built archive) still falls back to the part number.

### Changed
- **`git diff` compaction keeps one line of context:** a default diff has exactly 3 context lines, and only longer runs were collapsed, so a 51,402 B diff came back as 51,260 B. Every file header, hunk header and changed line is still kept; unchanged context is now trimmed to the one line next to each change (runs of more than 3 lines between two changes keep their first and last line and a `... (+N unchanged lines)` marker), `index` lines are dropped, and a file's rename, copy or mode lines become one line. Word diffs (`--word-diff`, `--color-words`) and combined merge diffs are left as they are. The full diff is archived under `.boiler_cache/outputs/` as before. On four diffs in this repository the saving is modest: 7% to 18%.
- **The helper reference lists every helper:** `mem_bytes_get`, `store`, `load` and `run_async` were exported and listed by `boiler docs`, but missing from the skill's `references/helpers.md`; they are now there. The other public prelude functions that no list names (`derive_sql_table_name`, `mem_inspect_path`, `mem_sql_list_tables`, `mem_sql_load_cached`, `mem_sql_load_cached_opts`, `mem_sql_run`, `mem_sql_run_queries`, `mem_sql_write_query`, `mem_sql_write_query_opts`) are called by Boiler's own generated code, are marked `#[doc(hidden)]`, and are not helpers. With `pptx_notes` the stated count is 171 helpers (165 functions and 6 types) everywhere it appears.

### Added
- **PowerPoint speaker notes:** `pptx_notes(path)` returns the notes of each slide, aligned with `pptx_slides` (an empty string for a slide without notes). `pptx_text` now puts a `--- Slide N notes ---` block after each slide that has notes, and the `pptx:` table in `boiler mem` has a `notes` column after `content` (`content` is still slide text only). A slide's notes part is found through the slide's relationships, so it need not have the slide's number, and only the notes body is read: the slide image and the slide number field on the notes page are left out. `pptx_slides` is unchanged and does not read notes. Tested on decks built in the test from hand-written XML.
- **`scripts/linux-test.sh`:** builds and runs `cargo test -p boiler_cli` inside a Linux Docker container without touching the host's `target/`, so Linux can be tested from a Mac.
- **FTS5 and `ATTACH` in `boiler mem` are documented and tested:** both already worked and were not mentioned anywhere. `boiler docs fts5` and `boiler docs attach`, the skill and the README now describe them, and two integration tests cover them: FTS5 `MATCH` with `bm25()` and `snippet()` over `text:` files, and attaching a SQLite file and joining it with a CSV table. `ATTACH` lasts for the session on MCP and on the CLI, and a multi-statement `sql` returns the rows of its last statement that returns rows (see Fixed).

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

