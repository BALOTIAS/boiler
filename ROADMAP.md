# Boiler (`boiler` / `boil` / `bl`) Roadmap

**Boiler (`boiler` / `boil` / `bl`)** is a self-contained, multi-core single-file Rust runtime and MCP server (`boiler.sh`) — as easy to run as Python (`boiler script.rs`, `boil script.rs`, `bl script.rs`), with a preheated `74`-crate / `186`-helper standard library already compiled.

---

## Core Architecture

1. **Inline `libboiler_prelude` (`dylib`):**
   - Pre-compile all curated crates and helper modules **once** into a workspace `libboiler_prelude.dylib` / `.so` / `.dll`.
   - User scripts simply inject `use boiler_prelude::*;` implicitly or explicitly.
2. **Bypass `cargo`; Invoke `rustc` Directly + Pre-Compiled `libboiler_prelude`:**
   - Skipping `cargo`'s manifest/fingerprint overhead and linking dynamically (`rustc --edition 2021 -L ... -l dylib=boiler_prelude`) cuts cold compilation time while reusing cached hashes.
3. **Resident Warm Execution (`boiler_worker`) & Persistent State (`boiler mem`):**
   - Pre-warmed workspace-isolated worker loads `libboiler_prelude` once into memory so a warm MCP call returns in about 3 ms with no process start, and runs zero-compile SQLite/KV analytics across turns.
4. **Python-Terse Ergonomics (`boiler_prelude`):**
   - Provide `read`, `write_text`, `files`, `jsonl_file`, `yaml_to_json`, `toml_set`, `regex_cached`, `par_read_files`, `http_get`, `xlsx_rows`, `pdf_text`, `docx_text`, `pptx_slides`, `scan_secrets`, `code_symbols`, `git_hot_files`, and implicit `fn main() -> Result<()>` wrapping with `?` and `.await` support.

## Workspace Layout

```text
boiler/
├── Cargo.toml
├── .boiler/
│   ├── plates/                # Project boilerplate tools (git-tracked)
│   └── packs/                 # Shared companion crate packs
├── crates/
│   ├── boiler_prelude/        # Pre-compiled dylib "stdlib + web dev" batteries (74 crates, 199 helpers)
│   ├── boiler_worker/         # Warm resident worker process + Mach-O MAP_JIT runner
│   └── boiler_cli/            # Single CLI binary (`boiler` / `boil` / `bl`: run, mcp, setup, plate, pack, mem, exec, gain, hook, watch, edit, serve, doctor)
├── landing/                   # boiler.sh landing page & GitHub Pages site
├── plugin/                    # AI agent plugin bundle (Antigravity, Claude Code, Codex, Cursor, OpenCode)
│   ├── plugin.json
│   ├── mcp_config.json
│   └── skills/
│       ├── boiler/
│       └── boiler-authoring/
├── examples/                  # Runnable single-file scripts showing CLI & MCP patterns
└── naive_cargo/               # Benchmark baseline crate for cold vs. preheated timings
```

---

## Completed Milestones

### Phase 1 — Production CLI, Shebang & Plates (`boiler_cli` + `boiler_prelude`)
- [x] Workspace split (`crates/boiler_prelude`, `crates/boiler_worker`, `crates/boiler_cli`) with `boiler`, `boil`, and `bl` CLI entrypoints.
- [x] Shebang support (`#!/usr/bin/env boiler`), piped stdin (`boiler run -`), inline expressions (`-e`), and pass-through arguments (`args()`).
- [x] Boilerplate workflow (`--save-as <name>` + `boiler plate <catalog|install|list|search|save|run|show|promote|rm>`, with `tool` alias) backed by `.boiler/plates/` and starter bundles (`starter`, `repo`, `ops`, `data`, `security`, `web`).
- [x] Full `boiler_prelude` battery pack (**74 crates**, **199 helpers** covering Office/PDF/Word/PPTX, images, Jinja2, TOML comments, XML/HTML, JSONPath/JSON-Patch/JSON-Schema, X.509/PEM, SQLite, logs, secrets/PII, AST-light code/git queries, HTTP+TLS, crypto, Brotli/zstd/tar/zip archives, graphs, Unicode, and parallel Rayon iterators).

### Phase 2 — AI Agent MCP Server (`boiler mcp`) & Skill Bundle
- [x] Stdio JSON-RPC MCP server (`boiler mcp`) backed by warm `boiler_worker` (`boiler_run`, `boiler_mem`, `boiler_plate` / `boiler_tool`, `boiler_pack`, `boiler_upstream`, `boiler_state`, `boiler_info`, plus dynamic `boiler_user_*` plates).
- [x] Cross-agent plugin installer (`scripts/install-plugin.sh` & `boiler init --agents`) supporting Antigravity, Claude Code, Codex, OpenCode, Cursor, and Claude Desktop.

### Phase 3 — Self-Contained Installer, Safety Rails, Compaction & Telemetry
- [x] Self-contained private toolchain installer (`boiler setup --auto`) and multi-OS release installers (`install.sh` / `install.ps1` with `SHA256SUMS.txt`).
- [x] Safety rails (`--read-only`, `--dry-run`, `--no-net`): a source scan plus helper checks on every platform, and an OS sandbox around the script and every process it starts on macOS (Seatbelt) and Linux (Landlock + seccomp).
- [x] Zero-compile resident SQLite (`boiler mem` / `boiler_mem --session <name>`) with `fs:`, `text:`, `lines:`, `pptx:`, `logs:`, `pdf:`, `docx:`, `env:`, `xlsx@*`, multi-query JSON reports, and `.svg` charts.
- [x] RTK-compatible output compaction (`boiler exec`, `boiler gain`, and the `boiler hook` Bash hook, which `boiler init --agents` installs unless another tool has a hook for shell commands) and Local Code Mode (`boiler upstream` + `mcp_call`).

## Next / Future Exploration
- [ ] **OS-enforced safety rails on Windows:** to match the macOS and Linux sandboxes.
- [ ] **Remote HTTP/SSE MCP transport & workspace sandboxing:** Optional containerized profiles for multi-tenant plate execution.
- [ ] **Optional in-process `rustc_driver` + Cranelift JIT:** Replace per-edit `rustc` + `cc` process spawns with resident JIT once nightly `rustc_codegen_cranelift` toolchain bundling stabilizes.
- [ ] **Tool selection:** agents with Boiler available often do not call it (never in the one Sonnet round, 2 of 5 runs on two tasks). Get it picked on tasks the skill has no example for.
- [ ] **Fewer calls and less text per task:** on tasks the skill has no example for, sessions with Boiler make about twice the tool calls (flaky test triage: twelve against six, `25%` more time) and check results again with shell commands (static site check, three of five sessions). Failed calls are no longer the cause.
