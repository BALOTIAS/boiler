<p align="center">
  <img src="landing/assets/logo.svg" alt="Boiler logo" width="72" height="72" />
</p>

<h1 align="center">Boiler (<code>boiler</code> / <code>boil</code> / <code>bl</code>)</h1>

<p align="center">
  Preheated local tools, direct SQL over files, and cleaner AI output — with zero package setup.
</p>

<p align="center">
  <a href="https://github.com/BALOTIAS/boiler/actions/workflows/ci.yml"><img src="https://github.com/BALOTIAS/boiler/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/BALOTIAS/boiler/releases/latest"><img src="https://img.shields.io/github/v/release/BALOTIAS/boiler" alt="Latest Release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT" /></a>
</p>

<p align="center">
  <a href="https://boiler.sh/">Website &amp; Benchmarks</a> ·
  <a href="#quick-start">Quick Start</a> ·
  <a href="examples/README.md">Examples</a>
</p>

Boiler (`boiler`, `boil`, `bl`) gives CLI workflows and AI coding assistants preheated native tools out of the box, without virtual environments, throwaway Cargo manifests, or noisy logs burning your budget:

- **Zero setup:** Open spreadsheets, PowerPoint, PDFs, Word docs, server logs, CSV/JSON/YAML, HTTP endpoints, and SQLite directly (`74` bundled crates, `170` helpers).
- **Where it is faster, and where not:** fresh Rust with crates in about `4×` less time than `cargo -Zscript` (with the daemon running), no per-snippet installs (`3×` to `7×` ahead of bun, deno and `uv run` on a first run that needs a library), and every core on large files (up to `14.6×` faster than Python, cached build). Bun, deno, node and Python still start a small script sooner. A cached run is `9.3 ms` wall clock (`2.84 ms` inside the daemon, excluding CLI start), `0.20 ms` as a warm MCP call with no process start.
- **Lower AI bills:** Direct file SQL and automatic output compaction (coexists cleanly with [`rtk`](https://github.com/rtk-ai/rtk)) made a 5-task agent workflow `4%` to `16.4%` cheaper on the same model (Fable, `36 / 36` checks with and without Boiler). Separately, Sonnet with Boiler ran it for `$0.51` against `$3.30` for vanilla Fable (`-84.5%`, `33 / 36` checks). Most of that gap is the lower model price. Savings are tracked across `run`, `mem`, `plate`, and `exec` via `boiler gain`.
- **Safe & compounding:** Contain scripts with `--read-only`, `--dry-run` (diff preview), or `--no-net` (enforced by the OS sandbox on macOS and Linux, by source and helper checks on Windows), and save reusable **plates** in `.boiler/plates/` (`boiler plate install starter`, or `boiler tool` alias).

## Quick Start

Install from the [latest release](https://github.com/BALOTIAS/boiler/releases/latest) (macOS & Linux auto-fetch the private toolchain bundle):

**macOS** (Apple Silicon & Intel)
```bash
curl -fsSL https://boiler.sh/install.sh | sh
```

**Linux** (x86_64 & arm64)
```bash
curl -fsSL https://boiler.sh/install.sh | sh
```

**Windows** (PowerShell, x86_64)
```powershell
irm https://boiler.sh/install.ps1 | iex
```

The installers verify the download against the release's `SHA256SUMS.txt`. `boiler run` compiles and links scripts natively, so it needs a C toolchain:
- **macOS:** Xcode Command Line Tools (`xcode-select --install`).
- **Linux:** glibc 2.34 or newer and a C toolchain (`build-essential` on Debian/Ubuntu, `gcc` + `glibc-devel` on Fedora/RHEL). Alpine and other musl-only systems are not supported yet. The safety rails need Linux 5.13 or newer (Landlock).
- **Windows:** MSVC Build Tools ("Desktop development with C++") and [rustup](https://rustup.rs) with the Rust version named in `manifest.json` next to `boiler.exe` (the installer prints the `rustup toolchain install` command).

**Upgrading:** run `boiler update`; it re-runs the release installer into the folder boiler is installed in. From 0.1.0, re-run the install command above once instead (0.1.0 has no `boiler update`). On Windows, re-run the PowerShell install command (a running `.exe` cannot replace itself). On an interactive terminal boiler checks for a new release at most once a day in the background and asks `Update now? [Y/n]`; a "no" is remembered for 24 hours. It never checks or prompts outside a terminal, in `boiler mcp`, `boiler hook` or `boiler exec`, in CI, or with `BOILER_NO_UPDATE_CHECK=1`. `boiler setup --auto` installs the toolchain bundle matching the CLI's own version, and `boiler doctor` shows a line when an update is available.

Then connect your AI coding agents (Claude Code, Cursor, Codex, Antigravity, Gemini CLI):

```bash
boiler init --agents
```

Or build from source:

```bash
git clone git@github.com:BALOTIAS/boiler.git && cd boiler
./scripts/build.sh
./target/release/boiler init --agents
```

Every install provides all three CLI names (`boiler`, `boil`, `bl`). Run an inline snippet, query any spreadsheet/log with SQL, or install starter plates (`plate` is primary; `tool` works as an alias):

```bash
# 1. Inspect code/git safely with --read-only
boiler run --read-only -e 'println!("{:?}", git_hot_files(30, 5)?);'

# 2. Query files directly in named resident SQLite sessions (no compile)
boil mem --session logs sql --load data.xlsx@* "SELECT _sheet, COUNT(*) FROM data GROUP BY _sheet"

# 3. Install built-in starter plates (repo-health, log-triage, dep-audit, json-diff, env-check)
bl plate install starter && bl plate repo-health
```

## Why Boiler?

| Without Boiler | With Boiler |
| :--- | :--- |
| Spend turns installing `pip` packages or fixing virtualenvs | Preheated core opens Excel, PDF, Word, logs, and configs immediately |
| Repetitive test passes & diff context burn AI budget | Trims noisy output automatically while keeping full logs on disk |
| Large files stall or require flagship reasoning models | Built-in SQL & auto-heal let lighter models finish for far less |
| One-off scripts disappear after each session | Saved checks compound as plates in `.boiler/plates/` across your team |

## Benchmarks

*10-core Apple Silicon (`rustc 1.96.0`, Python 3.11) and headless Claude Code evaluations (`agent_evals/`, 5 multi-step tasks).*

### AI Agent Workflow (5 multi-step tasks)

| Setup | Wall time | Output tokens | Session bill | Accuracy |
| :--- | :---: | :---: | :---: | :---: |
| Vanilla Python & shell (Fable, Round 4) | `285.7 s` | `31,297` | `$3.30` | `36 / 36` |
| Boiler (Fable, Round 5) | `225.8 s` | `23,859` | `$2.76` (`-16.4%`) | `36 / 36` |
| Boiler (Sonnet, Round 6) | `120.9 s` | `16,578` | `$0.51` (`-84.5%` vs vanilla Fable) | `33 / 36` |

A second same-model pair on Fable, mean of 2 runs per arm: vanilla `244.2 s` and `$2.62`, Boiler `216.5 s` and `$2.52` (about `4%` cheaper), `36 / 36` checks in both. These are small samples (one or two runs per arm), so read them as a range, not a promise. There is no vanilla Sonnet run, and most of the Sonnet gap is the lower model price.

### Runtime & Output Compaction

| Workload | Baseline | Boiler | Gain |
| :--- | :---: | :---: | :---: |
| Cached repeat check (59 KB) | `20.6 ms` (Python) | `0.20 ms` (warm MCP call, no process start) | **`103×` faster** |
| 50k CSV group-by across turns | `49.6 ms` (reparse) | `9.55 ms` (`boiler_mem`) | **`5.2×` faster** |
| JSONL PII anonymizer (500k rows) | `2,625.4 ms` (Python) | `179.6 ms` (`boiler` parallel) | **`14.6×` faster** |
| `pytest` chatter compaction | `7,803 B` raw | `256 B` (`boiler exec`) | **`-96.7%` bytes** |

### Against Other Runtimes

*Median wall clock on a 10-core Apple Silicon Mac: boiler 0.1.2, bun 1.4.5, deno 2.9.7, node v22.14.0, Python 3.11.6, uv 0.11.23, cargo 1.102.0-nightly. A snippet the runtime has never seen, with its dependencies already cached (the case an agent hits every turn).*

| Runtime | Hello | Data task | With a third-party dependency |
| :--- | :---: | :---: | :---: |
| Boiler (daemon running) | `72 ms` | `115 ms` | `121 ms` |
| bun | **`8.1 ms`** | **`8.6 ms`** | `93 ms` |
| deno | `14 ms` | `24 ms` | `135 ms` |
| python3 | `18 ms` | `19 ms` | n/a |
| `uv run` | `47 ms` | `38 ms` | **`79 ms`** |
| `cargo +nightly -Zscript` | `323 ms` | `452 ms` | `538 ms` |

**Behind:** bun, deno, node and python3 all start a small new snippet sooner; bun takes `8.1 ms` for hello and `8.6 ms` for the data task against Boiler's `72 ms` and `115 ms` (about `9×` and `13×`), and with a dependency `uv run` (`79 ms`) and bun (`93 ms`) also beat Boiler (`121 ms`). **Ahead:** fresh Rust with crates runs about `4×` sooner than `cargo -Zscript` (`323` / `452` / `538 ms` above); a first run that needs a library, with nothing cached, takes `135 ms` against `416 ms` for bun with an npm package, `583 ms` for deno and `957 ms` for `uv run` (`3×` to `7×`); and a cached `--release` build across all cores handles 300 MB of logs in `47 ms` and a 500k-row JSONL anonymizer in `137 ms`, against `191 ms` / `514 ms` for bun (about `4×`) and `374 ms` / `2,591 ms` for python3 (`8×` to `19×`). **Caveats:** the never-seen figures need Boiler's background daemon (with `BOILER_NO_DAEMON=1` they are `302` / `370` / `387 ms`, only `1.1×` to `1.4×` ahead of cargo); bun's built-in `Bun.YAML` does the dependency task in `11 ms` with no package at all; and on one thread Boiler is roughly level with bun (`141 ms` / `537 ms`), while with compile time included bun is ahead (`454 ms` / `716 ms` for Boiler).

---

## Reference (Expand for Details)

<details>
<summary><strong>CLI Commands</strong> — <code>boiler run</code>, <code>boiler mem</code>, <code>boiler plate</code>, <code>boiler exec</code>, <code>boiler hook</code>, and more</summary>

| Command | Purpose |
| :--- | :--- |
| `boiler run [<file> \| - \| -e <code>]` | Compile (`MAP_JIT`), cache, auto-heal, and run Rust (`--read-only`, `--dry-run`, `--no-net`) or Python (`--py`) |
| `boiler mem [--session <name>] <sql \| inspect \| load \| sessions>` | Zero-compile SQLite analytics over `jsonl`, `csv`, `tsv`, `xlsx@*`, `pptx:`, `logs:`, `fs:`, `text:`, `pdf:`, `docx:`, `env:`; FTS5 `MATCH` |
| `boiler plate <catalog \| install \| list \| search \| save \| run>` | Install starter packs (`starter`, `repo`, `ops`, `data`, `security`, `web`) or manage reusable plates in `.boiler/plates/` (`tool` works as alias) |
| `boiler pack <list \| add \| build \| export \| install>` | Extend Boiler with opt-in companion crate packs & binary wheels |
| `boiler exec [--raw] [--] <cmd>` & `boiler gain [--since 24h]` | Strip noisy CLI output and track byte/token savings across `run`, `mem`, `plate`, and `exec` |
| `boiler hook <status \| install \| uninstall \| rewrite>` | Opt-in Claude Code Bash hook; auto-detects `PATH`, Claude Code, and Antigravity [`rtk`](https://github.com/rtk-ai/rtk) hooks |
| `boiler upstream <list \| search \| inspect \| add \| import>` | Bridge external stdio/HTTP MCP servers for in-Rust `mcp_call` loops |
| `boiler check` / `boiler build` / `boiler watch` | Type-check, build standalone `-O3` binaries, or re-run scripts/plates live on file save |
| `boiler mcp` | Start stdio MCP server backed by warm `boiler_worker` |
| `boiler doctor` / `boiler docs [query]` | Run 10 toolchain & smoke checks (plus a line when an update is available), or search built-in helpers |
| `boiler init [--agents] [--dry-run]` / `boiler setup [--auto]` | Connect AI agents (`--claude`, `--cursor`, `--codex`, `--antigravity`, `--gemini`) or install the private toolchain bundle matching the CLI's version |
| `boiler update` | Re-run the release installer into boiler's install folder (macOS/Linux; on Windows re-run `install.ps1`); checks daily on a terminal, `BOILER_NO_UPDATE_CHECK=1` turns that off |

</details>

<details>
<summary><strong>AI Agent Integrations & MCP Tools</strong> — Antigravity, Claude Code, Codex, Cursor, OpenCode, Claude Desktop</summary>

Running `./scripts/install-plugin.sh` installs the universal skills (`~/.agents/skills/`) and configures MCP servers for every detected agent on your machine (**Antigravity**, **Claude Code**, **OpenAI Codex CLI/App**, **Cursor**, **OpenCode**, and **Claude Desktop**).

**MCP tools exposed by `boiler mcp`:**
- `boiler_run` — Warm worker execution (`~0.20 ms` repeat), `run_id` incremental patching, auto-heal v2, compact output (`compact: true`), and `save_as` plate creation.
- `boiler_mem` — Zero-compile SQLite inspector (`inspect`, `sql`, `queries` + `out="report.json"` or `.svg` charts), FTS5 `MATCH`, `ATTACH` of SQLite files, and live KV store.
- `boiler_plate` (alias: `boiler_tool`), `boiler_pack`, `boiler_upstream`, `boiler_state`, `boiler_info`, plus dynamic `boiler_user_*` tools from `.boiler/plates/`.

See the full [Plugin README](plugin/README.md) for per-client configuration paths and details.

</details>

<details>
<summary><strong>Bundled Capabilities (74 Crates, 170 Helpers) & Examples</strong></summary>

Every script can call built-in helpers or reference any bundled crate directly by path (`csv::`, `toml_edit::`, `chrono::`, `regex::`) without editing `Cargo.toml`:

- **Files & Office:** `read`, `write`, `write_text`, `files`, `glob_files`, `walk_repo`, `xlsx_rows`, `xlsx_write`, `pdf_text`, `docx_text`, `pptx_slides`/`pptx_text`, `img_info`/`img_resize`, `mmap_file`
- **Code & Git Analysis:** `code_symbols`, `code_imports`, `code_outline`, `code_find_refs`, `git_status`, `git_diff_files`, `git_log`, `git_blame_lines`, `git_hot_files`
- **Data, Logs & Security:** `json_file`, `summarize_json`, `jsonl_file`, `json_path`, `json_patch_diff`/`json_patch_apply`, `json_schema_validate`, `parse_log_line`, `yaml_to_json`, `toml_set`, `csv_records`, `xml_texts`, `dotenv_file`, `scan_secrets`, `redact_secrets`/`redact_pii`, `x509_inspect_pem`, `minijinja`
- **Stats, SQL & Text:** `par_read_files`, `regex_cached`, `fancy_regex_cached`, `grep`, `diff`, `table`, `counter`, `top_n`, `mean_std`, `percentile`, `strip_accents`, `graphemes`, `IndexMap`, `petgraph`, `sqlite_memory`, `svg_bar_chart`, `svg_line_chart`
- **Web, Net & Archive:** `fetch_md`, `html_to_md`, `html_tables`, `http_bench`, `port_open`, `dns_lookup`, `http_get`/`http_post_json`, `url_encode`/`url_decode`, `jwt_decode`, `sha256_hex`, `blake3_hex`, `md5_hex`, `crc32_u32`, `gzip_compress`, `brotli_compress`, `zstd_compress`
- **Polyglot & Interop:** `cmd_compact`, `mcp_call` (Local Code Mode), `py_run` / `py_json` (`uv` escape hatch for PyPI/ML), `local_llm`

Browse the complete helper index in [helpers.md](plugin/skills/boiler/references/helpers.md) or run the examples in [examples/README.md](examples/README.md).

</details>

---

[Website](https://boiler.sh/) · [Examples](examples/README.md) · [Plugin Docs](plugin/README.md) · [Helper Reference](plugin/skills/boiler/references/helpers.md) · [Roadmap](ROADMAP.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [MIT License](LICENSE)
