# Changelog

All notable changes to Boiler (`boiler` / `boil` / `bl`) are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Fixed
- **Relocatable macOS release:** `libboiler_prelude.dylib` is now linked with the install name `@rpath/libboiler_prelude.dylib` instead of the CI runner's absolute build path, so compiled scripts and `boiler_worker` load the installed prelude on any machine (`boiler run`, `boiler doctor` `smoke_run`, and MCP `boiler_run` failed with `dyld: Library not loaded: /Users/runner/...` in 0.1.0).
- **Worker failures explain themselves:** When `boiler_worker` exits unexpectedly or its daemon exits early, the error now includes the worker's exit status and the tail of its stderr (the daemon logs to `<socket>.log`) instead of only `boiler_worker exited unexpectedly`. A worker that fails to start no longer fails the run: `boiler run` and MCP `boiler_run` fall back to the direct compile-and-exec path with one stderr note suggesting `boiler setup --auto`.
- **`boiler doctor` worker check:** It now starts the worker and completes one round trip, and reports the captured reason on failure, instead of only checking that the binary exists.

### Changed
- **`boiler_worker` ships in the toolchain bundle:** It moved from the CLI archive (`~/.local/bin`) to `bin/boiler_worker` of the private toolchain bundle, next to the prelude and libstd it is linked against, with rpaths relative to the binary only. It is now built and bundled on Linux too. `boiler` looks for it in the bundle first, and `install.sh` removes the stale `~/.local/bin/boiler_worker` left by 0.1.0.
- **Release CI verifies installs on clean machines:** New `verify-clean-macos` jobs (Apple Silicon and Intel, no checkout) and a `verify-clean-linux` matrix (x86_64 and arm64) install from the release archives and run `boiler run`, `boiler doctor`, and an MCP `boiler_run` through the worker; publishing requires them.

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

