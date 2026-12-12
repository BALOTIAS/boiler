<p align="center">
  <img src="landing/assets/logo.svg" alt="Boiler logo" width="72" height="72" />
</p>

<h1 align="center">Boiler (<code>boiler</code> / <code>boil</code> / <code>bl</code>)</h1>

<p align="center">
  Preheated local tools, direct SQL over files, and cleaner AI output, with no per-project package installs.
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

- **No per-project packages:** Open spreadsheets, PowerPoint, PDFs, Word docs, server logs, CSV/JSON/YAML, HTTP endpoints, and SQLite directly (`74` bundled crates, `170` helpers). Needs a C toolchain, see below.
- **Where it is faster, and where not:** bun, deno, node, Python and `uv run` start a new small script sooner (bun `6.9 ms`, Boiler `63 ms` for a hello snippet neither has seen). With its daemon running, Boiler runs fresh Rust with crates about 4 to 5 times sooner than `cargo -Zscript`, needs no download on a first run that uses a library (`133 ms`, against `345 ms` to `923 ms` for bun, deno and `uv run`), and with a cached `--release` build on every core was about 4 times quicker than bun on a 300 MiB log. A cached script takes `8.3 ms` through the CLI (bun: `7.6 ms`) and `3.0 ms` as a warm MCP call, where no process starts. Details in [Against Other Runtimes](#against-other-runtimes).
- **Measured on agent tasks:** in two paired rounds of five tasks on Fable (one run per arm per round), sessions with Boiler available took `8%` and `14%` less wall time; cost was `1%` and `6%` lower, which is within run-to-run noise. Two runs per arm are a first measurement, not an established saving; see [AI Agent Workflow](#ai-agent-workflow). Separately, `boiler exec` and MCP runs compact noisy output (coexists with [`rtk`](https://github.com/rtk-ai/rtk)), and `boiler gain` reports the output bytes that compaction saved, and separately the bytes that `run`, `mem`, and plates read from files and returned; bytes read from files are not counted as saved.
- **Safe & compounding:** Contain Rust scripts with `--read-only`, `--dry-run` (diff preview), or `--no-net` (enforced by the OS sandbox on macOS and Linux, by source and helper checks on Windows), and save reusable **plates** in `.boiler/plates/` (`boiler plate install starter`, or `boiler tool` alias).

## Quick Start

Install from the [latest release](https://github.com/BALOTIAS/boiler/releases/latest). On macOS and Linux the installer also fetches the private toolchain bundle (about 320 MB on Apple Silicon, 340 MB on Intel Macs, 390 MB on Linux x86_64, 360 MB on Linux arm64); the Windows archive is about 200 MB:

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
- **Linux:** glibc 2.34 or newer (tested on Ubuntu 24.04) and a C toolchain (`build-essential` on Debian/Ubuntu, `gcc` + `glibc-devel` on Fedora/RHEL). Alpine and other musl-only systems are not supported yet. The safety rails need Linux 5.13 or newer (Landlock).
- **Windows:** MSVC Build Tools ("Desktop development with C++") and [rustup](https://rustup.rs) with the Rust version named in `manifest.json` next to `boiler.exe` (the installer prints the `rustup toolchain install` command).

**Upgrading:** run `boiler update`; it re-runs the release installer into the folder boiler is installed in. From 0.1.0, re-run the install command above once instead (0.1.0 has no `boiler update`). On Windows, re-run the PowerShell install command (a running `.exe` cannot replace itself). On an interactive terminal boiler checks for a new release at most once a day in the background and asks `Update now? [Y/n]`; a "no" is remembered for 24 hours. It never checks or prompts outside a terminal, in `boiler mcp`, `boiler hook` or `boiler exec`, in CI, or with `BOILER_NO_UPDATE_CHECK=1`. `boiler setup --auto` installs the toolchain bundle matching the CLI's own version, and `boiler doctor` shows a line when an update is available.

Then connect your AI coding agents. With no flags it configures the Claude Code, Cursor, Codex, Antigravity, and Gemini CLI setups it finds (pass `--claude`, `--cursor`, `--codex`, `--antigravity`, or `--gemini` to pick); for Claude Code it also installs the `boiler hook` Bash hook unless `rtk` is present:

```bash
boiler init --agents
```

Or build from source (needs Rust, Python 3, and a C toolchain):

```bash
git clone https://github.com/BALOTIAS/boiler.git && cd boiler
./scripts/build.sh
./target/release/boiler init --agents
```

Every install provides all three CLI names (`boiler`, `boil`, `bl`). Run an inline snippet, query any spreadsheet/log with SQL, or install starter plates (`plate` is primary; `tool` works as an alias):

```bash
# 1. Inspect code/git safely with --read-only
boiler run --read-only -e 'println!("{:?}", git_hot_files(30, 5)?);'

# 2. Query files directly in named resident SQLite sessions (no compile)
boil mem --session logs sql --load 'data.xlsx@*' "SELECT _sheet, COUNT(*) FROM data GROUP BY _sheet"

# 3. Install built-in starter plates (repo-health, log-triage, dep-audit, json-diff, env-check)
bl plate install starter && bl plate repo-health
```

## Why Boiler?

| Without Boiler | With Boiler |
| :--- | :--- |
| A script can open Excel or PDF files only if the right packages are installed on that machine | The preheated core opens Excel, PDF, Word, logs, and configs with no per-project packages |
| Long test and build logs go into the conversation as input tokens | Trims noisy output in MCP runs and through `boiler exec`, keeping the 20 latest full logs on disk |
| Files are parsed again on every turn | Files load once into SQLite and stay queryable across turns |
| One-off scripts disappear after each session | Saved checks compound as plates in `.boiler/plates/` across your team |

## Benchmarks

*Runtime and compaction figures: Apple M4, 10 cores, macOS 27.2.1; Boiler 0.1.2 with its Rust 1.100.1 toolchain, bun 1.4.5, deno 2.9.7, node v22.14.0, Python 3.11.6, uv 0.11.23, cargo 1.102.0-nightly, pytest 9.2.0. The timing harness is not in this repository. Agent figures: headless Claude Code 2.1.337 on Fable, five multi-step tasks; the task fixtures are not in this repository.*

### AI Agent Workflow

Five multi-step tasks per session (monorepo i18n and route audit, incident log triage, Excel/PDF/CSV reconciliation, static site SEO and asset gate, config migration and anomaly stats) in headless Claude Code 2.1.337 with `claude-fable-5-2`. The "with Boiler" arm has the MCP server and skill available; the prompts never mention Boiler. One run per arm per round.

| Round and arm | Wall time | Output tokens | Session cost | With Boiler vs vanilla |
| :--- | :---: | :---: | :---: | :--- |
| Round 8, vanilla | `253.5 s` | `27,079` | `$2.72` | baseline |
| Round 8, with Boiler | `217.4 s` | `22,883` | `$2.54` | `14%` less time, `15%` fewer output tokens, `6%` lower cost |
| Round 9, vanilla | `234.9 s` | `26,065` | `$2.53` | baseline |
| Round 9, with Boiler | `215.6 s` | `22,622` | `$2.50` | `8%` less time, `13%` fewer output tokens, `1%` lower cost |
| Mean, vanilla | `244.2 s` | `26,572` | `$2.62` | baseline |
| Mean, with Boiler | `216.5 s` | `22,753` | `$2.52` | `11%` less time, `14%` fewer output tokens, `4%` lower cost |

Per task (mean of the two rounds), Boiler helped most on incident log triage (`62.6 s` / `$0.62` vanilla against `42.4 s` / `$0.47`) and the Excel/PDF/CSV reconciliation (`52.9 s` / `$0.54` against `36.5 s` / `$0.39`). It was slower and costlier on the static site task (`28.7 s` / `$0.31` against `39.8 s` / `$0.40`) and the config migration (`43.7 s` / `$0.44` against `45.9 s` / `$0.49`), and faster but costlier on the i18n audit (`56.3 s` / `$0.72` against `51.8 s` / `$0.77`).

How to read this: it is two runs per arm. The vanilla cost alone moved about `7%` between the two rounds, so the cost difference is within run-to-run noise; the time difference is more consistent but still rests on two runs. Both arms passed all 36 rubric checks under a lenient rule (a number written as a string counts); 26 of the 36 checks can still be rescored from saved outputs, and all of those pass. Costs are list-price equivalents from the session logs. The task fixtures are not in this repository. Three earlier paired rounds on older builds (rounds 3, 4 and 7) are excluded: Boiler was used in at most two of the five tasks and the vanilla arm loaded extra bundled skills, so they are not like-for-like. In the one Sonnet round the arm with Boiler available never called it, and vanilla Sonnet cost the same, so there is no Sonnet result.

### Runtime & Output Compaction

*Timings: median wall clock; the run count is in each row.*

| Workload | Without Boiler | With Boiler | Ratio |
| :--- | :--- | :--- | :--- |
| 53 KiB JSON check, new process each run (30 runs) | `16 ms` python3, `7.6 ms` bun | `8.3 ms` `boiler run` (cached, daemon running) | about `1.9×` faster than python3; bun is `0.7 ms` quicker |
| Same check as a warm MCP call (210 calls) | n/a | `3.0 ms` `boiler_run` round trip measured by the client; no process starts, and the tool reports `0.3 ms` of execution | not comparable |
| 50k-row CSV group-by, new process each query (30 runs) | `57 ms` python3, re-reading the CSV | `32 ms` `boiler mem --session` (CSV loaded once beforehand) | about `1.8×` |
| Same query as a warm MCP call (210 calls) | n/a | `18 ms` `boiler_mem`; the first call of a session, which loads the CSV, takes `36 ms` (10 runs) | not comparable |
| 500k-row JSONL anonymizer, 72.7 MiB (15 runs) | `2,561 ms` python3, `496 ms` bun | `134 ms` cached `--release` on every core; `716 ms` with compile included | cached: about `19×` vs python3, `3.7×` vs bun; with compile: about `3.5×` vs python3, and bun is quicker |

| Command | Raw output | With `boiler exec` | Less output |
| :--- | :---: | :---: | :---: |
| `cargo test -p boiler_cli --bin boiler` (56 passing tests) | `3,872 B` | `396 B` | `89.8%` |
| `git log -n 40` | `27,895 B` | `3,501 B` | `87.4%` |
| `pytest -v`: 121 tests, 1 failure, 60 warnings (`boiler exec` runs inside `uv run`; failure, assertion and summary kept) | `22,977 B` | `13,505 B` | `41.2%` |
| `git diff` between two fixed commits, default context | `51,402 B` | `51,260 B` | `0.3%` |
| `uv run --with pytest pytest -v` (`boiler exec` wraps `uv`, so no pytest filter applies) | `22,977 B` | `22,977 B` | nothing |

Each command ran three times with identical output. The full log is kept under `.boiler_cache/outputs/` when output is truncated or trimmed by 512 bytes or more (the 20 most recent logs).

### Against Other Runtimes

*Median wall clock of 20 runs for a snippet the runtime has never seen, with its dependencies already cached.*

| Runtime | Hello | Data task | With a third-party dependency |
| :--- | :---: | :---: | :---: |
| Boiler (daemon running) | `63 ms` | `116 ms` | `122 ms` |
| Boiler (`BOILER_NO_DAEMON=1`) | `289 ms` | `373 ms` | `380 ms` |
| bun | **`6.9 ms`** | **`8.9 ms`** | `93 ms` |
| bun, built-in `Bun.YAML` (no dependency) | n/a | n/a | **`12 ms`** |
| deno | `12 ms` | `24 ms` | `134 ms` |
| node | `22 ms` | `23 ms` | n/a |
| python3 | `15 ms` | `19 ms` | n/a |
| `uv run` | `44 ms` | `38 ms` | `79 ms` |
| `cargo +nightly -Zscript` | `316 ms` | `453 ms` | `518 ms` |

*First run that needs the dependency, nothing cached: median and range of 10 runs. Bun, deno, `uv run` and cargo download the dependency, so their times depend on the network.*

| Runtime | Median | Range |
| :--- | :---: | :---: |
| Boiler (daemon running) | `133 ms` | `132` to `136 ms` |
| Boiler (`BOILER_NO_DAEMON=1`) | `399 ms` | `359` to `475 ms` |
| bun, npm package | `345 ms` | `298` to `1,012 ms` |
| bun, built-in `Bun.YAML` | **`11 ms`** | `11` to `12 ms` |
| deno | `472 ms` | `396` to `563 ms` |
| `uv run` | `923 ms` | `751` to `1,477 ms` |
| `cargo +nightly -Zscript` | `5,567 ms` | `4,097` to `8,338 ms` |

*Large files: median of 15 runs. Boiler rows are cached builds unless noted.*

| Runtime | 53 KiB JSON | 300 MiB log | 500k-row JSONL | 5,000-file tree |
| :--- | :---: | :---: | :---: | :---: |
| Boiler, `--release`, every core | `8.2 ms` | **`47 ms`** | **`134 ms`** | **`48 ms`** |
| Boiler, default debug build | `9.3 ms` | `89 ms` | `609 ms` | `54 ms` |
| Boiler, `--release`, one thread, no daemon | `12 ms` | `141 ms` | `537 ms` | `75 ms` |
| Boiler, compile included (`--no-cache --release`) | `190 ms` | `453 ms` | `716 ms` | `512 ms` |
| bun | **`7.6 ms`** | `186 ms` | `496 ms` | `69 ms` |
| deno | `21 ms` | `546 ms` | `988 ms` | `192 ms` |
| python3 | `17 ms` | `375 ms` | `2,561 ms` | `105 ms` |

**Behind:** bun, deno, node, python3 and `uv run` all start a new snippet sooner; bun takes `6.9 ms` for hello against Boiler's `63 ms`. With a dependency, `uv run` (`79 ms`) and bun (`93 ms`) still beat Boiler (`122 ms`), and bun's built-in `Bun.YAML` needs `12 ms` with no package at all. Run again unchanged, bun is still quicker on hello (`6.4 ms` against `8.8 ms` for Boiler). **Ahead:** fresh Rust with crates runs about 4 to 5 times sooner than `cargo -Zscript`; a first run that needs a dependency takes `133 ms` and barely varies, against medians of `345 ms` to `923 ms` for bun with an npm package, deno and `uv run`; and a cached `--release` build on every core takes `47 ms` on the 300 MiB log and `134 ms` on the JSONL, about 4 and 3.7 times quicker than bun. **Caveats:** the snippet figures need Boiler's background daemon (without it a new snippet takes `289` to `380 ms`, only about 1.1 to 1.4 times ahead of cargo). The large-file lead needs a cached release build on every core: on one thread Boiler beats bun only on the log, the default debug build is slower than bun on the JSONL (`609 ms` against `496 ms`), and with compile time included bun is ahead on all four workloads. On the 53 KiB JSON bun is quicker than every Boiler row.

---

## Reference (Expand for Details)

<details>
<summary><strong>CLI Commands</strong> — <code>boiler run</code>, <code>boiler mem</code>, <code>boiler plate</code>, <code>boiler exec</code>, <code>boiler hook</code>, and more</summary>

| Command | Purpose |
| :--- | :--- |
| `boiler run [<file> \| - \| -e <code>]` | Compile, cache (in-memory `MAP_JIT` loading on macOS), auto-heal, and run Rust (`--read-only`, `--dry-run`, `--no-net`) or Python (`--py`) |
| `boiler mem [--session <name>] <sql \| inspect \| load \| sessions>` | Zero-compile SQLite analytics over `jsonl`, `csv`, `tsv`, `xlsx@*`, `pptx:`, `logs:`, `fs:`, `text:`, `pdf:`, `docx:`, `env:`; FTS5 `MATCH` |
| `boiler plate <catalog \| install \| list \| search \| save \| run>` | Install starter packs (`starter`, `repo`, `ops`, `data`, `security`, `web`) or manage reusable plates in `.boiler/plates/` (`tool` works as alias) |
| `boiler pack <list \| add \| build \| export \| install>` | Extend Boiler with opt-in companion crate packs & binary wheels |
| `boiler exec [--raw] [--] <cmd>` & `boiler gain [--since 24h]` | Strip noisy CLI output; report output bytes saved by compaction (with token estimates), and bytes read from files vs returned by `run`, `mem`, and plates |
| `boiler hook <status \| install \| uninstall \| rewrite>` | Claude Code Bash hook that routes noisy `git`, `cargo`, `npm`, test and `ls` commands through `boiler exec`; `boiler init --agents` installs it unless [`rtk`](https://github.com/rtk-ai/rtk) is found on `PATH` or in Claude Code / Antigravity hooks, in which case it leaves the hook to rtk |
| `boiler upstream <list \| search \| inspect \| add \| import>` | Bridge external stdio/HTTP MCP servers for in-Rust `mcp_call` loops |
| `boiler check [--auto-heal]` / `boiler build` / `boiler watch` | Type-check (healing with `--auto-heal`), build standalone `-O3` binaries, or re-run scripts/plates live on file save |
| `boiler mcp` | Start stdio MCP server backed by warm `boiler_worker` |
| `boiler doctor` / `boiler docs [query]` | Run 10 toolchain & smoke checks (plus a line when an update is available), or search built-in helpers |
| `boiler init [--agents] [--dry-run]` / `boiler setup [--auto]` | Connect detected AI agents (or pick with `--claude`, `--cursor`, `--codex`, `--antigravity`, `--gemini`); bare `boiler init` scaffolds `.boiler/`. `setup` installs the private toolchain bundle matching the CLI's version |
| `boiler update` | Re-run the release installer into boiler's install folder (macOS/Linux; on Windows re-run `install.ps1`); checks daily on a terminal, `BOILER_NO_UPDATE_CHECK=1` turns that off |

</details>

<details>
<summary><strong>AI Agent Integrations & MCP Tools</strong> — Claude Code, Cursor, Codex, Antigravity, Gemini CLI, OpenCode, Claude Desktop</summary>

Release installs use `boiler init --agents`, which configures **Claude Code**, **Cursor**, **Codex**, **Antigravity**, and **Gemini CLI** when it finds their config folders. From a source checkout, `./scripts/install-plugin.sh` (needs `python3`) installs the universal skills (`~/.agents/skills/`) and configures MCP servers for the detected **Antigravity**, **Claude Code**, **OpenAI Codex CLI/App**, **Cursor**, **OpenCode**, and **Claude Desktop** setups; it does not cover Gemini CLI.

**MCP tools exposed by `boiler mcp`:**
- `boiler_run` — Warm worker execution (about `3 ms` per warm call measured by the client, about `88 ms` for the first call of a session), `run_id` incremental patching, auto-heal v2, compact output (`compact: true`), and `save_as` plate creation.
- `boiler_mem` — Zero-compile SQLite inspector (`inspect`, `sql`, `queries` + `out="report.json"` or `.svg` charts), FTS5 `MATCH`, `ATTACH` of SQLite files, and live KV store.
- `boiler_plate` (alias: `boiler_tool`), `boiler_pack`, `boiler_upstream`, `boiler_state`, `boiler_info`, plus dynamic `boiler_user_*` tools from `.boiler/plates/`.

See the full [Plugin README](plugin/README.md) for per-client configuration paths and details.

</details>

<details>
<summary><strong>Bundled Capabilities (74 Crates, 170 Helpers) & Examples</strong></summary>

Every script can call built-in helpers or reference any bundled crate directly by path (`csv::`, `toml_edit::`, `chrono::`, `regex::`) without editing `Cargo.toml`:

- **Files & Office:** `read`, `write`, `write_text`, `files`, `glob_files`, `walk_repo`, `xlsx_rows`, `xlsx_write`, `pdf_text` (text only, no OCR), `docx_text` (body text), `pptx_slides`/`pptx_text` (slide text, not speaker notes), `img_info`/`img_resize`, `mmap_file`
- **Code & Git Analysis:** `code_symbols`, `code_imports`, `code_outline`, `code_find_refs`, `git_status`, `git_diff_files`, `git_log`, `git_blame_lines`, `git_hot_files`
- **Data, Logs & Security:** `json_file`, `summarize_json`, `jsonl_file`, `json_path`, `json_patch_diff`/`json_patch_apply`, `json_schema_validate`, `parse_log_line`, `yaml_to_json`, `toml_set`, `csv_records`, `xml_texts`, `dotenv_file`, `scan_secrets`, `redact_secrets`/`redact_pii`, `x509_inspect_pem`, `minijinja`
- **Stats, SQL & Text:** `par_read_files`, `regex_cached`, `fancy_regex_cached`, `grep`, `diff`, `table`, `counter`, `top_n`, `mean_std`, `percentile`, `strip_accents`, `graphemes`, `IndexMap`, `petgraph`, `sqlite_memory`, `svg_bar_chart`, `svg_line_chart`
- **Web, Net & Archive:** `fetch_md`, `html_to_md`, `html_tables`, `http_bench`, `port_open`, `dns_lookup`, `http_get`/`http_post_json`, `url_encode`/`url_decode`, `jwt_decode`, `sha256_hex`, `blake3_hex`, `md5_hex`, `crc32_u32`, `gzip_compress`, `brotli_compress`, `zstd_compress`
- **Polyglot & Interop:** `cmd_compact`, `mcp_call` (Local Code Mode), `py_run` / `py_json` (`uv` escape hatch for PyPI/ML), `local_llm`

Browse the complete helper index in [helpers.md](plugin/skills/boiler/references/helpers.md) or run the examples in [examples/README.md](examples/README.md).

</details>

---

[Website](https://boiler.sh/) · [Examples](examples/README.md) · [Plugin Docs](plugin/README.md) · [Helper Reference](plugin/skills/boiler/references/helpers.md) · [Roadmap](ROADMAP.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [MIT License](LICENSE)
