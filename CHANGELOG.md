# Changelog

All notable changes to Boiler (`boiler` / `boil` / `bl`) are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Security
- **Safety rails are enforced by the OS sandbox on macOS and Linux:** `--read-only`, `--dry-run` and `--no-net` (and `read_only` / `dry_run` / `no_net` on MCP `boiler_run`) were a scan of the script's source plus checks in Boiler's helpers, so an aliased import (`use std::process::Command as C`) or a bundled crate that opens files (`rusqlite::Connection::open`) wrote to disk under `--read-only`. On macOS the compiled script now runs under `sandbox-exec` with a profile that denies file writes (`--read-only`, `--dry-run`) and sockets (`--no-net`) for the script and every process it starts, closes the routes to unsandboxed helpers (Mach services, Apple events, launchd jobs) and blocks injecting input into the terminal. On Linux Boiler re-executes itself as a wrapper that applies Landlock (no creating, writing, deleting, renaming or truncating files, except a few device files) and a seccomp filter (no metadata changes, Unix-domain sockets under `--read-only` / `--dry-run`, any socket under `--no-net`, io_uring, terminal input injection) to itself and then execs the script. Linux needs Landlock (5.13 or newer); if the restrictions cannot be applied the script does not run, and Boiler prints `cannot enforce --read-only/--dry-run/--no-net here: <cause>` and exits 126. `BOILER_RAILS=static` turns OS enforcement off and falls back to the scan and helper checks. The source scan stays as the first check. Windows has no OS sandbox and keeps the scan and helper checks only; `SECURITY.md` says so and lists the limits that remain on macOS and Linux.
- **Rails are refused for Python:** `boiler run --py` and MCP `boiler_run` with `lang: "python"` ignored the rails without saying so. They now stop with `not supported for Python runs`.

### Fixed
- **`boiler gain` no longer counts bytes read from files as saved:** for `run`, `mem` and plate calls, `raw_bytes` was the bytes the script read from disk, so a script that scanned a 300 MB log and printed one line counted as about 75 million tokens saved, and the summary showed savings near 100%. Savings now come only from output Boiler compacted: `boiler exec`, and the output that MCP `boiler_run`, `boiler_plate` and `boiler_mem` cut before returning it, recorded once per call. Bytes read from files are a separate `input_bytes` field, reported on their own line as "read N B from files, returned M B" and never as saved. Plate calls are reported as `plate`, not `tool`. Old records in `.boiler_cache/gain.jsonl` are still read: their `raw_bytes` for `run`, `mem` and `tool` counts as bytes read, not saved, and old `exec` records keep their savings. `--json` adds `input_bytes`, `local_calls` and `local_returned_bytes`, and `cache_hit_pct` is now over `run` / `mem` / plate calls only.
- **`scripts/build.sh` on Linux:** the `sqlite3_reset` export check could fail spuriously, because `grep -q` under `pipefail` made `nm` die with SIGPIPE. The check no longer fails when the symbol is present.

### Changed
- **README and landing page figures are re-measured and include where Boiler is behind:** the snippet tables use 20 runs per cell (10 for first runs), the large file workloads 15 runs each, and the MCP figures 210 warm calls, and they now show the cases where another runtime is faster. The savings estimator, the Sonnet figures and two benchmark tabs without a reproducible source were removed. Agent evaluation results are stated as two paired rounds with one run per arm.

### Added
- **`scripts/linux-test.sh`:** builds and runs `cargo test -p boiler_cli` inside a Linux Docker container without touching the host's `target/`, so Linux can be tested from a Mac.
- **FTS5 and `ATTACH` in `boiler mem` are documented and tested:** both already worked and were not mentioned anywhere. `boiler docs fts5` and `boiler docs attach`, the skill and the README now describe them, and two integration tests cover them: FTS5 `MATCH` with `bm25()` and `snippet()` over `text:` files, and attaching a SQLite file and joining it with a CSV table. `ATTACH` persists across MCP `boiler_mem` calls but not across separate CLI `boiler mem sql` calls; multi-statement SQL returns `affected=<n>`, not rows.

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

