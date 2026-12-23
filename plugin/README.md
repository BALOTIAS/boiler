# Boiler Plugin

Packages the **Boiler (`boiler` / `boil` / `bl`)** MCP server (`boiler_mcp`) along with two complementary skills:
- `boiler` — Execute native multi-core scripts, zero-compile SQLite analytics, reusable plates (`.boiler/plates/`), and crate packs using the 74-crate / 198-helper prelude (about `3 ms` per warm MCP call with no process start, about `8 ms` for a cached script through the CLI, about `88 ms` for the first MCP call of a session, which compiles).
- `boiler-authoring` — Best practices and starter templates for designing reusable `.boiler/plates/`, companion `.boiler/packs/`, and Boiler-powered `SKILL.md` skills.

## When to Use Boiler

- **Default to `boiler` / `boiler_run`** for both quick repo checks/verifications (about `3 ms` per warm MCP call, about `8 ms` for a cached script through the CLI) and heavy multi-core workloads — large log/JSONL/CSV transforms, whole-repo parallel audits (`rayon`, `regex_cached`), repeated verification plates (`boiler plate` or `tool` alias / `boiler_user_*`), SIMD `zlib-rs` gzip compression, live SQLite (`boiler_mem` / `boiler mem`), or tasks needing Excel/Word/PDF, images, Jinja2 (`minijinja`), exact `Decimal` math, comment-preserving `toml_edit`, DOM XML, IANA timezones, `encoding_rs`, `aho-corasick`, HTTP+TLS, YAML, JSON5, HTML scraping, zstd, BLAKE3, HMAC, or optional `local_llm` calls without Python `venv`/`pip` setup (atomic multi-agent cache & workspace-isolated daemons).
- **Use shell builtins or Python (`boiler --py --with ...`) only** for trivial one-line shell lookups (`git status`, single `rg` query) or third-party PyPI / ML libraries (`numpy`, `pandas`, `torch`, `scipy`).

## Supported AI Agents & Install

Release installs use `boiler init --agents`, which configures the Claude Code, Cursor, Codex, Antigravity, and Gemini CLI setups it finds (for Claude Code it also installs the `boiler hook` Bash hook, unless another tool already has a hook for shell commands; `boiler hook install --tips` adds a hook that names the boiler call to use for an inline script, next to every other hook). From a source checkout, `scripts/install-plugin.sh` (needs `python3`) installs the universal skill (`~/.agents/skills/boiler/SKILL.md`) plus MCP & skill integrations for the detected agents listed below (it does not cover Gemini CLI):

```bash
# Quickest: install prebuilt release + configure agents
curl -fsSL https://boiler.sh/install.sh | sh   # Windows: irm https://boiler.sh/install.ps1 | iex
boiler init --agents

# Or build from source and install skills/MCP config
./scripts/build.sh
./scripts/install-plugin.sh
```

Requirements: macOS needs the Xcode Command Line Tools; Linux needs glibc 2.34 or newer (tested on Ubuntu 22.04 and 24.04, Debian 12 and Rocky Linux 9) and a C toolchain (`build-essential`, or `gcc` + `glibc-devel`); Windows needs the MSVC Build Tools and rustup. Alpine/musl is not supported yet. Upgrade with `boiler update` (from 0.1.0, or on Windows, re-run the install script); set `BOILER_NO_UPDATE_CHECK=1` to turn off the once-a-day update prompt on interactive terminals.

Supported targets (auto-detected by default, or selectable via `--all`, `--antigravity`, `--claude`, `--codex`, `--opencode`, `--cursor`, `--claude-desktop`):

- **Antigravity:** `~/.gemini/config/plugins/boiler/` (`boiler_mcp` + `boiler` skill)
- **Claude Code:** `~/.claude/skills/boiler` + user-scope `claude mcp add boiler`
- **OpenAI Codex (CLI / App):** `~/.codex/skills/boiler` + `[mcp_servers.boiler]` in `~/.codex/config.toml`
- **OpenCode:** `~/.agents/skills/boiler/SKILL.md` + `mcp.boiler` in `~/.config/opencode/opencode.json`
- **Cursor:** `~/.cursor/skills/boiler` + `mcpServers.boiler` in `~/.cursor/mcp.json`
- **Claude Desktop:** `mcpServers.boiler` in `claude_desktop_config.json`

> **Note on ChatGPT (web/desktop):** ChatGPT Developer Mode Connectors currently require a remote HTTPS MCP endpoint rather than a local stdio executable. For OpenAI coding workflows locally, use **Codex CLI / App** above.

## Tools Provided via `boiler mcp`

The `initialize` result also returns `instructions` (under 2,000 chars: use `boiler` instead of `python3`/`node`/`bash` scripts for any scripting task, snippet rules, relative paths, the core helper signatures, and the `boiler_mem` loaders plus `queries` + `out`) that clients add to the agent system prompt. `boiler_run` and `boiler_mem` declare `_meta["anthropic/alwaysLoad"]` so Claude Code loads them upfront instead of deferring them behind `ToolSearch`. Every bundled crate is nameable by path in snippets (`regex::Regex::new(..)`, `url::Url::parse(..)`), `#[derive(Serialize, Deserialize)]` works as-is, and args after the script pass through like `python3` (`boiler run triage.rs logs/app.jsonl --dry-run`; `--` forces the rest). `boiler --py ...` / `boiler --with numpy script.py` work as `boiler run ...`. A snippet panic prints its message with the snippet `file:line:col` and exits 101 in every path, and the warm worker keeps running.

- `boiler_run` — Compile (Mach-O `MAP_JIT` on macOS) and execute Rust natively via warm `boiler_worker` (speculatively pre-warmed on MCP `initialize`; about `88 ms` for the first call of a session, about `3 ms` per warm call measured by the client, about `8 ms` for a cached script through the CLI) with incremental `run_id` + `patch` edits (ids are stored per workspace in `.boiler_cache/runs/`, so they survive an MCP server restart), file `edits` before the code (exact or `regex`, with a required match `count`, all or none; `edit_blocks` takes the same edits as raw search and replace text; after a miss, `run_id` with only the corrected edits repeats the call), statements by default with helper `fn`s allowed and `fn main` optional (a whole program gets the prelude too), safety rails (`read_only`, `dry_run`, `no_net`), default noisy-output compaction (`compact: true`, archiving overflow to `.boiler_cache/outputs/` and compatible with `rtk`), auto-heal v2, `--save-as`, or `lang="python"` and `lang="sh"` dispatch (a shell script as plain text, with `pipefail`; a failed run names the command that failed and its line). The `code` after `edits` can be in any of the three languages. Calls of several agents run at the same time, and a call that the client cancels is stopped. (`boiler watch` reruns scripts/plates on file save.)
- `boiler_plate` — (Alias: `boiler_tool`) List, search, inspect source (`show`), save, promote across scopes (`project`/`local`/`global`), install built-in starter packs (`boiler plate install starter`), remove, or run saved native plates.
- `boiler_pack` — Manage, build, create and `extend` companion crate packs / helper modules (`project`/`.boiler/packs` or `global`; external crates.io gated cleanly unless `BOILER_ALLOW_MCP_PACK_ADD=1`).
- `boiler_upstream` — Local Code Mode discovery (`list`, `search`, `inspect`) across upstream stdio & HTTP MCP servers callable via `mcp_call()` inside `boiler_run`.
- `boiler_user_*` — Dynamic MCP tools auto-registered from your saved `project`, `local`, and `global` plates (`notifications/tools/list_changed`). A workspace's own plates (`.boiler/plates`, `.boiler_cache/tools`), project upstreams and project packs are used only in a workspace you trusted with `boiler trust`; a workspace where Boiler saved the first plate is trusted already. A `save_as` or `boiler_plate(action="save")` result also names the shell re-run command (`boiler plate run <name> [args]`), so a later turn needs no lookup.
- `boiler_mem` — Zero-compile SQLite analytics (`inspect` with a per-column profile, `path`/`load` incl. `fs:`, `text:`, `lines:`, `pptx:`, `logs:`, `pdf:`, `docx:`, `env:` (files scanned in parallel, secret values masked), `deps:` (manifests, or a lock file for the installed versions), `git:log` / `git:files` / `git:blame` / `git:diff` / `git:show <version>:<file>`, `file.json@key.path`, `filter_regex`, `index`, `queries` + `out="report.json"` (run and written in the given order; a failing query returns its error under `errors` while the rest still return, and with `out` nothing is written; inline results cap at `max_rows` per query; a 1-row 1-column JSON object/array, or any 1-row 1-column JSON value when the SQL calls a JSON function such as `json(x)`, is emitted as that value), `out` replies carry `bytes` and a text `preview`, `out="chart.svg"` + `title`, `percentile`, `median`, `stddev`, `REGEXP`, `sha256`, `html_*`, `tables`) and live in-RAM KV/named-session store returning compact JSON. A CSV can have `,`, `;`, a tab or `|` as the separator, and `loaded` has a `note` when rows have more values than the header (kept in the column `_extra`) or when numbers have a comma and stay text. A `sql` string may hold several statements: the rows of the last one that returns rows come back, else `affected`. `ATTACH` lasts for the session. SQL errors carry the SQLite reason, the columns of the tables in the query, and the names of the other tables. These calls and scripts with `mem_` helpers run one after the other, because they share one memory.
- `boiler_state` — Inspect or mutate persistent `.boiler_cache/state` JSON entries shared with `store()` / `load()`.
- `boiler_info` — With `query`: the help of a command with that name, then one line per matching helper signature, SQL function, or loader (up to 15) plus matching crate names. Without: active `rustc`, toolchain source, detected repo stack, relevant saved plates, cache usage, and bundled crates/helpers (compact JSON). A `query` in everyday words (`contact sheet`) gives the best 3 to 8 entries and names the words that no entry has.
