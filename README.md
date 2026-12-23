<p align="center">
  <img src="landing/assets/logo.svg" alt="Boiler logo" width="72" height="72" />
</p>

<h1 align="center">Boiler (<code>boiler</code> / <code>boil</code> / <code>bl</code>)</h1>

<p align="center">
  Local speed for everyday AI work.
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

- **No per-project packages:** Open spreadsheets, PowerPoint, PDFs, Word docs, server logs, CSV/JSON/YAML, HTTP endpoints, and SQLite directly (`74` bundled crates, `202` helpers). Needs a C toolchain, see below.
- **Where it is faster, and where not:** bun, deno, node, Python and `uv run` start a new small script sooner (bun `6.9 ms`, Boiler `63 ms` for a hello snippet neither has seen). With its daemon running, Boiler runs fresh Rust with crates about 4 to 5 times sooner than `cargo -Zscript`, needs no download on a first run that uses a library (`133 ms`, against `345 ms` to `923 ms` for bun, deno and `uv run`), and with a cached `--release` build on every core was about 4 times quicker than bun on a 300 MiB log. A cached script takes `8.3 ms` through the CLI (bun: `7.6 ms`) and `3.0 ms` as a warm MCP call, where no process starts. Details in [Against Other Runtimes](#against-other-runtimes).
- **Measured on agent tasks:** five runs per arm on Fable. Incident log triage took `31%` less wall time with Boiler available and cost `23%` less; an Excel/PDF/CSV reconciliation took `27%` less and cost `30%` less. Over the five tasks Boiler was developed against, sessions took `9%` less time on the median (`13%` on the mean) and cost `6.6%` less. On three tasks written afterwards that its skill had never seen, they took `13%` more time on the median (`16%` on the mean) and cost `10%` more. Over all eight tasks that is about `2%` less time at the same cost; see [AI Agent Workflow](#ai-agent-workflow). Separately, `boiler exec` and MCP runs compact noisy output (coexists with [`rtk`](https://github.com/rtk-ai/rtk)), and `boiler gain` reports the output bytes that compaction saved, and separately the bytes that `run`, `mem`, and plates read from files and returned; bytes read from files are not counted as saved.
- **Safe & compounding:** Contain Rust scripts with `--read-only`, `--dry-run` (diff preview), or `--no-net` (enforced by the OS sandbox on macOS and Linux, by source and helper checks on Windows), and save reusable **plates** in `.boiler/plates/` (`boiler plate install starter`, or `boiler tool` alias). A cloned repository's own plates, upstream servers and packs are used only after you run `boiler trust` in it, and a committed `.boiler_cache/` cannot swap in a prebuilt binary for the source you see.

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
- **Linux:** glibc 2.34 or newer (tested in arm64 containers of Ubuntu 22.04 and 24.04, Debian 12 and Rocky Linux 9) and a C toolchain (`build-essential` on Debian/Ubuntu, `gcc` + `glibc-devel` on Fedora/RHEL). On older glibc, such as Ubuntu 20.04 with 2.31, and on Alpine and other musl-only systems, the installer skips the toolchain and `boiler run` is not supported. The safety rails need Linux 5.13 or newer (Landlock).
- **Windows:** MSVC Build Tools ("Desktop development with C++") and [rustup](https://rustup.rs) with the Rust version named in `manifest.json` next to `boiler.exe` (the installer prints the `rustup toolchain install` command).

**Upgrading:** run `boiler update`; it re-runs the release installer into the folder boiler is installed in, and brings the boiler skill of your connected assistants to the new version. You do not need to run `boiler init --agents` again. Assistant sessions that are open during an update keep working with their old version until you restart them (from 0.2.5 on): the update keeps the toolchain files of the version before, about 1 GB, until the next update. From 0.1.0, re-run the install command above once instead (0.1.0 has no `boiler update`). On Windows, re-run the PowerShell install command (a running `.exe` cannot replace itself). On an interactive terminal boiler checks for a new release at most once a day in the background and asks `Update now? [Y/n]`; a "no" is remembered for 24 hours. It never checks or prompts outside a terminal, in `boiler mcp`, `boiler hook` or `boiler exec`, in CI, or with `BOILER_NO_UPDATE_CHECK=1`. `boiler setup --auto` installs the toolchain bundle matching the CLI's own version, and `boiler doctor` shows a line when an update is available.

Then connect your AI coding agents. With no flags it configures the Claude Code, Cursor, Codex, Antigravity, and Gemini CLI setups it finds (pass `--claude`, `--cursor`, `--codex`, `--antigravity`, or `--gemini` to pick); for Claude Code it also installs the `boiler hook` Bash hook, unless another tool already has a hook for shell commands:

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

*Runtime and compaction figures: Apple M4, 10 cores, macOS 27.2.1; Boiler 0.1.2 with its Rust 1.100.1 toolchain (compaction figures: this branch's CLI, 0.1.2 plus the unreleased fixes), bun 1.4.5, deno 2.9.7, node v22.14.0, Python 3.11.6, uv 0.11.23, cargo 1.102.0-nightly, pytest 9.2.0. The timing harness is not in this repository. Agent figures: headless Claude Code 2.1.346 on Fable, eight multi-step tasks; the task fixtures and the harness are not in this repository.*

### AI Agent Workflow

Eight multi-step tasks in headless Claude Code 2.1.346 with `claude-fable-5-2`, each run as its own session, five repetitions per arm with the arm order alternating. The "with Boiler" arm has the MCP server and the skill available; the vanilla arm has neither; the prompts never mention Boiler. Boiler was built from this branch (0.1.2 plus the unreleased fixes, commit `78bc5c8`) with the system Rust toolchain.

The tasks come in two sets, and the result differs between them:

- **Development set (five tasks):** monorepo i18n and route audit, incident log triage, Excel/PDF/CSV reconciliation, static site SEO and asset gate, config migration and anomaly stats. Boiler's skill was written while working on these, and it contains examples that resemble three of them.
- **Held-out set (three tasks):** database migration dependency audit, CI flaky test triage over 46 MB of test results (three turns), quarterly access review across CSV, JSON, XML, gzipped JSONL and INI. They were written after the skill, and no example in the skill matches them.

| Set and arm | Wall time, mean (median) | Output tokens | Cost, mean | With Boiler vs vanilla |
| :--- | :---: | :---: | :---: | :--- |
| Development set, vanilla | `255.8 s` (`245.1 s`) | `26,963` | `$2.76` | baseline |
| Development set, with Boiler | `221.8 s` (`223.6 s`) | `22,713` | `$2.58` | `13%` less time on the mean, `9%` on the median; `16%` fewer output tokens; `6.6%` lower cost |
| Held-out set, vanilla | `165.4 s` (`168.7 s`) | `17,831` | `$1.87` | baseline |
| Held-out set, with Boiler | `191.3 s` (`190.5 s`) | `20,190` | `$2.07` | `16%` more time on the mean, `13%` on the median; `13%` more output tokens; `10%` higher cost |
| All eight tasks, vanilla | `421.2 s` (`415.7 s`) | `44,794` | `$4.63` | baseline |
| All eight tasks, with Boiler | `413.2 s` (`416.9 s`) | `42,904` | `$4.65` | `2%` less time on the mean, the same on the median; `4%` fewer output tokens; same cost |

| Task (five runs per arm) | Vanilla time, median (mean) | With Boiler time, median (mean) | Median time | Mean cost, vanilla to Boiler | Boiler used |
| :--- | :---: | :---: | :---: | :---: | :---: |
| Incident log triage | `68.1 s` (`67.0 s`) | `46.7 s` (`47.7 s`) | `31%` less | `$0.69` to `$0.53`, `23%` lower | 5 of 5 |
| Excel/PDF/CSV reconciliation | `50.7 s` (`51.1 s`) | `36.8 s` (`37.0 s`) | `27%` less | `$0.54` to `$0.38`, `30%` lower | 5 of 5 |
| Monorepo i18n and route audit | `53.6 s` (`51.7 s`) | `54.0 s` (`50.6 s`) | `1%` more | `$0.68` to `$0.79`, `16%` higher | 1 of 5 |
| Config migration and anomaly stats | `49.6 s` (`60.2 s`) | `52.0 s` (`51.0 s`) | `5%` more | `$0.55` to `$0.52`, `7%` lower | 5 of 5 |
| Static site SEO and asset gate | `25.5 s` (`25.7 s`) | `34.9 s` (`35.5 s`) | `37%` more | `$0.30` to `$0.36`, `20%` higher | 5 of 5 |
| Held-out: migration dependency audit | `43.4 s` (`42.8 s`) | `43.6 s` (`45.7 s`) | same | `$0.63` to `$0.52`, `17%` lower | 5 of 5 |
| Held-out: quarterly access review | `57.3 s` (`57.0 s`) | `60.8 s` (`65.0 s`) | `6%` more | `$0.62` to `$0.72`, `17%` higher | 3 of 5 |
| Held-out: CI flaky test triage | `63.3 s` (`65.6 s`) | `79.2 s` (`80.7 s`) | `25%` more | `$0.62` to `$0.82`, `32%` higher | 5 of 5 |

How to read this:

- **Correctness did not differ.** Every run of both arms passed every rubric check: 36 of 36 on the development set, 24 of 24 on the held-out set.
- **Boiler clearly helped on two tasks and clearly hurt on two.** The log triage and the spreadsheet and PDF reconciliation were quicker and cheaper with it in all five paired repetitions; these are the tasks where SQL or a built-in file reader replaces code the model would otherwise write (in the log triage the model wrote `33%` fewer output tokens). The flaky test triage took `25%` longer and cost `32%` more: the sessions made twelve tool calls on average where the vanilla sessions made six. The static site check took `37%` longer: the model wrote more for the same job (`22%` more output tokens), and in three of five sessions it checked the result again with shell commands. On the other four tasks the median time is within `6%` either way.
- **The i18n audit says little about Boiler.** It was called in one of the five runs of that task.
- **Means and medians disagree where one run was unusual.** One vanilla session took `99 s` on the config migration, which makes that task `15%` faster with Boiler on the mean while the median is `5%` slower, and lifts the development set saving from `9%` (median) to `13%` (mean). In the access review, the three sessions that called Boiler took `69.4 s` on average and the two that did not took `58.3 s`.
- **Consistency.** On the development set Boiler was faster in all five paired repetitions (`3%` to `24%`) and cheaper in four of five. On the held-out set it was slower in all five (`7%` to `25%`) and costlier in four of five.
- **The largest cost saving depends on the machine.** Python here has no spreadsheet library, so the vanilla arm tried `openpyxl`, then unpacked the xlsx file by hand; it read the PDF with `pdftotext`.
- **The round before this one, and what changed in between.** The same harness on the build before the latest fixes (`run_id` kept across server restarts, per-query errors, ordered reports, "look at the data first" in the MCP instructions) gave `14%` less time on the median and `8.5%` lower cost on the development set, and `10%` more time on the median and `13%` higher cost on the held-out set. The fixes removed the failures they were aimed at: no query failed on a guessed column name (four of five flaky test sessions had one before), no patch failed on a lost `run_id` (three sessions patched across turns), and the spread of the held-out Boiler arm fell from `28 s` to `7 s` standard deviation. They did not close the gap on the held-out set: what remains is more tool calls and more text written per task, not failed calls. Both rounds together, ten runs per arm: `11%` less time on the median and `7.6%` lower cost on the development set, faster in nine of ten pairs and cheaper in nine of ten; `12%` more time and `12%` higher cost on the held-out set; `2%` less time at the same cost over all eight. The log triage and the reconciliation were faster with Boiler in both rounds (`17%` and `37%` less time in the earlier one).
- **Limits.** Five runs per arm is still a small sample, and a single task's figure rests on five sessions. All eight tasks were written by us, the held-out ones on the day of the first round. In this round the last repetition of the access review was run again for both arms after a network failure; in the earlier round two held-out repetitions were replaced because the test machine slept during them. After a one-run pilot, four checks of one held-out task (the access review) were changed to accept two readings of an ambiguous instruction; the change applies to both arms. The vanilla arm never called Boiler, and no session installed a package. Costs are list-price equivalents from the session logs.
- **Earlier figures.** Two earlier rounds with one run per arm on an older build showed `8%` and `14%` less time and `1%` and `6%` lower cost on the development set. There is no Sonnet result: in the one Sonnet round the arm with Boiler available never called it.

### Runtime & Output Compaction

*Timings: median wall clock; the run count is in each row.*

| Workload | Without Boiler | With Boiler | Ratio |
| :--- | :--- | :--- | :--- |
| 53 KiB JSON check, new process each run (30 runs) | `16 ms` python3, `7.6 ms` bun | `8.3 ms` `boiler run` (cached, daemon running) | about `1.9×` faster than python3; bun is `0.7 ms` quicker |
| Same check as a warm MCP call (210 calls) | n/a | `3.0 ms` `boiler_run` round trip measured by the client; no process starts, and the tool reports `0.3 ms` of execution | not comparable |
| 50k-row CSV group-by, new process each query (30 runs) | `57 ms` python3, re-reading the CSV | `32 ms` `boiler mem --session` (CSV loaded once beforehand) | about `1.8×` |
| Same query as a warm MCP call (210 calls) | n/a | `18 ms` `boiler_mem`; the first call of a session, which loads the CSV, takes `36 ms` (10 runs) | not comparable |
| 500k-row JSONL anonymizer, 72.7 MiB (15 runs) | `2,561 ms` python3, `496 ms` bun | `134 ms` cached `--release` on every core; `716 ms` with compile included | cached: about `19×` vs python3, `3.7×` vs bun; with compile: about `3.6×` vs python3, and bun is quicker |

| Command | Raw output | With `boiler exec` | Less output |
| :--- | :---: | :---: | :---: |
| `cargo test -p boiler_cli --bin boiler` (61 passing tests) | `4,309 B` | `396 B` | `90.8%` |
| `git log -n 40` | `31,470 B` | `3,739 B` | `88.1%` |
| `uv run --with pytest pytest -v`: 121 tests, 1 failure, 60 warnings (failure, assertion and summary kept) | `22,977 B` | `13,505 B` | `41.2%` |
| `git diff` between two fixed commits, default context (every changed line and header kept) | `51,402 B` | `47,560 B` | `7.5%` |
| `uv run --with pytest pytest`, the same tests without `-v` (no per-test lines to drop) | `13,357 B` | `13,357 B` | nothing |

Each command ran three times with identical output. The full log is kept under `.boiler_cache/outputs/` when output is truncated or trimmed by 512 bytes or more (the 20 most recent logs), and output cut by `--max-output` / `max_output` names that file: `... [truncated N bytes; full output: <path>] ...`.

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
| `boiler mem [--session <name>] <sql \| inspect \| load \| sessions>` | Zero-compile SQLite analytics over `jsonl`, `csv` (separator `,`, `;`, tab or `\|`), `tsv`, `xlsx@*` (multi-sheet loads keep separate sheet tables), `pdf`, `docx`, `pptx`, `html`, `md`, `sqlite`/`db` (read-only attach), `logs:`, `fs:`, `text:`, `lines:`, `env:` (secret values are masked), `git:log` / `git:files` / `git:blame` / `git:diff` / `git:show <version>:<file>`, `symbols:`, `imports:`, `deps:` (manifests including `Cargo.toml` workspace members, or a lock file such as `deps:yarn.lock` for the installed versions), `schema:`, piped JSON/CSV with `boiler mem sql -` (table `stdin`), nested JSON/YAML/TOML rows with `@key.path`; loaded filenames and sheet names work directly in `FROM`/`JOIN`; FTS5 `MATCH`; a `sql` batch returns the rows of its last statement that returns rows; `ATTACH` lasts for the session; `inspect` profiles structured columns and previews `.log`/`.txt`/`.docx`/`.pptx`/`.sqlite`/`.xml` files; `--out` returns `bytes` and a `preview` |
| `boiler plate <catalog \| install \| list \| search \| save \| run>` | Install starter packs (`starter`, `repo`, `ops`, `data`, `security`, `web`) or manage reusable plates in `.boiler/plates/` (`tool` works as alias) |
| `boiler pack <list \| extend \| add \| build \| export \| install>` | Extend Boiler with opt-in companion crate packs & binary wheels; `extend` adds single helpers to a pack |
| `boiler exec [--raw] [--] <cmd>` & `boiler gain [--since 24h]` | Strip noisy CLI output, picking the filter of the program behind `uv run`, `python -m`, `npx`, `env` or `git -C`; report output bytes saved by compaction (with token estimates), and bytes read from files vs returned by `run`, `mem`, and plates (output a CLI `run` or `plate run` prints straight to the terminal is reported as not measured). In a git worktree it includes the calls that an MCP server in another worktree made for it. `BOILER_NO_GAIN=1` records nothing |
| `boiler hook <status \| install [--tips] \| uninstall \| stats>` | Claude Code Bash hook that routes noisy `git`, `cargo`, `npm`, test and `ls` commands (also when started through `uv run`, `python -m`, `npx` and similar) through `boiler exec`; `boiler init --agents` installs it unless another tool, such as [`rtk`](https://github.com/rtk-ai/rtk), already has a hook for shell commands. `install --tips` adds a second hook, which works next to every other hook: when the agent writes an inline `python3`, `node` or `perl` script, it adds a note with the boiler call to use and changes nothing. `stats` counts inline scripts and boiler calls for each day. Boiler adds and removes only its own hooks |
| `boiler upstream <list \| search \| inspect \| add \| import>` | Bridge external stdio/HTTP MCP servers for in-Rust `mcp_call` loops |
| `boiler trust [--revoke \| --status]` | Trust this workspace, so its plates become `boiler_user_*` MCP tools, its upstream servers start and its packs build; saving the first plate, upstream or pack in a project trusts it, and global ones always work |
| `boiler check [--auto-heal]` / `boiler build` / `boiler watch` | Type-check (healing with `--auto-heal`), build standalone `-O3` binaries, or re-run scripts/plates live on file save |
| `boiler edit [<file> \| -] [--dry-run]` | Change files with `<<<<<<< SEARCH` / `=======` / `>>>>>>> REPLACE` blocks, with no escapes for quotes; each old text must match once (or `count=<n>`, or `regex`), all or none. An error names every block that does not apply and the most similar line, and keeps the blocks from stdin in a file |
| `boiler serve [<folder>] [--port <n>]` | Show a folder of web files in the browser, on 127.0.0.1 only and without caching |
| `boiler mcp` | Start stdio MCP server backed by warm `boiler_worker` |
| `boiler doctor` / `boiler docs [query]` | Run 11 toolchain, smoke and pack build checks (plus a line when an update is available or an MCP server still runs an older version), or search commands, built-in helpers and environment variables by name or in your own words, such as `boiler docs contact sheet` (`--json` for all of it). `boiler <command> --help` lists the options of a command |
| `boiler init [--agents] [--dry-run]` / `boiler setup [--auto]` | Connect detected AI agents (or pick with `--claude`, `--cursor`, `--codex`, `--antigravity`, `--gemini`); bare `boiler init` scaffolds `.boiler/`. `setup` installs the private toolchain bundle matching the CLI's version |
| `boiler update` | Re-run the release installer into boiler's install folder (macOS/Linux; on Windows re-run `install.ps1`); checks daily on a terminal, `BOILER_NO_UPDATE_CHECK=1` turns that off |

</details>

<details>
<summary><strong>AI Agent Integrations & MCP Tools</strong> — Claude Code, Cursor, Codex, Antigravity, Gemini CLI, OpenCode, Claude Desktop</summary>

Release installs use `boiler init --agents`, which configures **Claude Code**, **Cursor**, **Codex**, **Antigravity**, and **Gemini CLI** when it finds their config folders. From a source checkout, `./scripts/install-plugin.sh` (needs `python3`) installs the universal skills (`~/.agents/skills/`) and configures MCP servers for the detected **Antigravity**, **Claude Code**, **OpenAI Codex CLI/App**, **Cursor**, **OpenCode**, and **Claude Desktop** setups; it does not cover Gemini CLI.

**MCP tools exposed by `boiler mcp`:**
- `boiler_run` — Warm worker execution (about `3 ms` per warm call measured by the client, about `88 ms` for the first call of a session), `run_id` incremental patching (ids survive an MCP server restart), auto-heal v2 (also a `toml_file` value read like JSON and a redundant `.unwrap_or_default()` after `str_at`), compact output (`compact: true`), `edits` (exact or `regex` file edits with a required match `count` before the code, all or none; `edit_blocks` takes them as raw text; after a miss, `run_id` with only the corrected edits repeats the call), `save_as` plate creation, and `lang="sh"` for a shell script as plain text (with `pipefail`, `args` as `$1`, and a time limit that includes child processes). Calls of several agents run at the same time, and a call that the client cancels is stopped.
- `boiler_mem` — Zero-compile SQLite inspector (`inspect` with a per-column profile, `sql`, `queries` + `out="report.json"` or `.svg` charts; queries keep their order, one failing query does not fail the batch, and a write returns the file's `bytes` and a `preview`), FTS5 `MATCH`, `ATTACH` of SQLite files, and live KV store.
- `boiler_plate` (alias: `boiler_tool`), `boiler_pack`, `boiler_upstream`, `boiler_state`, `boiler_info`, plus dynamic `boiler_user_*` tools from `.boiler/plates/`. A project's plates appear as `boiler_user_*` tools only in a workspace you trusted with `boiler trust`; global plates are listed as before, and `boiler_plate` can still run any plate from its source.

See the full [Plugin README](plugin/README.md) for per-client configuration paths and details.

</details>

<details>
<summary><strong>Bundled Capabilities (74 Crates, 202 Helpers) & Examples</strong></summary>

Every script can call built-in helpers or reference any bundled crate directly by path (`csv::`, `toml_edit::`, `chrono::`, `regex::`) without editing `Cargo.toml`:

- **Files & Office:** `read`, `write`, `write_text`, `files`, `glob_files`, `walk_repo`, `xlsx_rows`, `xlsx_write`, `xlsx_write_values`, `pdf_text` (text only, no OCR), `docx_text` (body text), `pptx_slides`/`pptx_notes`/`pptx_text` (slide text and speaker notes, in presentation order), `img_info`/`img_resize`, `mmap_file`, `show_lines` (numbered line ranges of several files)
- **Code & Git Analysis:** `code_symbols`, `code_imports`, `code_outline`, `code_find_refs`, `git_status`, `git_diff_files`, `git_log`, `git_blame_lines`, `git_hot_files`, `changed_lines`/`only_changed_lines` (lint findings on changed lines only), `new_findings` (findings the git version did not have), `git_show` (a file at a git version), `stage_hunks` (stages chosen changes of a file, `git add -p` without a terminal), `stage_text`, `resolve_conflicts`, `line_refs` (the code behind each `path:line` of a report), `check_quotes` (each quote stands once and on its line)
- **Edit, Check & Commit in One Run:** `edit_file` (literal edits that must match exactly once), `replace_once`, `append`, `checks` (runs commands with `pipefail`, prints exit code and last lines of each, fails if one failed), `mutate` (breaks the code on purpose to show whether a test notices, always restores it), `sh_strict`, `cmd_status`, `with_temp_file` (private file that is always deleted)
- **Data, Logs & Security:** `json_file`, `json_stream_file`, `json_set`/`json_edit`, `summarize_json`, `jsonl_file`, `json_path`, `json_patch_diff`/`json_patch_apply`, `json_schema_validate`, `parse_log_line`, `yaml_to_json`, `toml_set`, `csv_records`, `xml_texts`, `dotenv_file`, `scan_secrets`, `redact_secrets`/`redact_pii`, `x509_inspect_pem`, `minijinja`
- **Stats, SQL & Text:** `par_read_files`, `regex_cached`, `fancy_regex_cached`, `grep`, `diff`, `table`, `counter`, `top_n`, `mean_std`, `percentile`, `strip_accents`, `graphemes`, `IndexMap`, `petgraph`, `sqlite_memory`, `svg_bar_chart`, `svg_line_chart`
- **Web, Net & Archive:** `fetch_md`, `html_to_md`, `html_tables`, `http_bench`, `port_open`, `dns_lookup`, `http_get`/`http_post_json`, `url_encode`/`url_decode`, `jwt_decode`, `sha256_hex`, `blake3_hex`, `md5_hex`, `crc32_u32`, `gzip_compress`, `brotli_compress`, `zstd_compress`
- **Polyglot & Interop:** `cmd_compact`, `mcp_call` (Local Code Mode), `py_run` / `py_json` (`uv` escape hatch for PyPI/ML), `local_llm`

Browse the complete helper index in [helpers.md](plugin/skills/boiler/references/helpers.md) or run the examples in [examples/README.md](examples/README.md).

</details>

---

[Website](https://boiler.sh/) · [Examples](examples/README.md) · [Plugin Docs](plugin/README.md) · [Helper Reference](plugin/skills/boiler/references/helpers.md) · [Roadmap](ROADMAP.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [MIT License](LICENSE)
