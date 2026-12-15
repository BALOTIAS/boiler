---
name: boiler-authoring
description: Author reusable Boiler plates (.boiler/plates/), helper/crate packs (.boiler/packs/), and Boiler-powered agent skills. Use when building or generalizing reusable plates, packs, or skills (use `boiler` for one-off tasks).
---

# Authoring Reusable Plates, Packs & Skills with Boiler (`boiler` / `boil` / `bl`)

Turn repetitive scratchpad scripts into fast, self-documenting, cross-session assets instead of rewriting throwaway helpers.

## 1. Choose the Right Primitive

| Primitive | Storage | When to Build It | How Agents Invoke It |
| :--- | :--- | :--- | :--- |
| **Plate** | `.boiler/plates/` (project) or global | One runnable CLI/audit/transform you will call again | `boiler plate <name>` (`tool` alias), `boiler_plate(action="run")`, or dynamic `boiler_user_<name>` MCP tool (once the workspace is trusted, `boiler trust`) |
| **Pack** | `.boiler/packs/` (project) or global | Shared Rust helper functions or extra Cargo crates used across plates/scripts | `--pack <name>`, `packs: [...]`, or `// boiler:pack <name>` (project packs: once the workspace is trusted, `boiler trust`) |
| **Skill** | `SKILL.md` + optional scripts/plates | Domain instructions teaching agents *when* and *how* to orchestrate plates/workflows | Agent reads `SKILL.md` on trigger |

If unsure: start with a **Plate** (`--scope project`); extract a **Pack** only when two or more scripts share helper code or need a crate outside the 74 bundled in `boiler_prelude`.

---

## 2. Best Practices for Designing Plates

1. **Initialize the repo cleanly:** Run `boiler init` once so `.boiler/plates/`, `.boiler/packs/`, and `.boiler_cache/` in `.gitignore` exist.
2. **Never hardcode inputs:** Read arguments via `args()` (with sensible defaults; `std::env::args()` also works, index 0 being the program name) and optional piped input via `read_stdin()?`. Args and flags after the script pass straight through (`boiler run plate.rs data.csv --dry-run`, `boiler plate <name> data.csv --dry-run`); use `--` only before args that clash with boiler's own flags. Use `rel_path(p, base)` rather than brittle string slicing.
3. **Keep `stdout` clean and machine-readable:** Print structured JSON (`serde_json::to_string_pretty`), TSV/CSV, or `print_table(...)` to `stdout`. Send progress or warnings to `eprintln!(...)`, and fail loudly via `bail!(...)` or `?` so non-zero exit codes surface cleanly.
4. **Reuse the 74 bundled crates first:** Before adding any external dependency, check `boiler docs <query>` (`calamine`, `rust_xlsxwriter`, `lopdf`, `image`, `minijinja`, `toml_edit`, `rust_decimal`, `roxmltree`, `chrono-tz`, `encoding_rs`, `aho-corasick`, `memchr`, `ipnet`, `json5`, `rusqlite`, `scraper`, `reqwest`, `rayon`, etc.) — and for multi-MCP workflows configured in `boiler upstream`, call `mcp_call` / `mcp_call_text` directly inside saved plates.
5. **Write discoverable metadata (`--desc`, `--tags`, `--usage`):**
   - Pick stack tags matching `boiler_info`'s detector (`php`, `laravel`, `js`, `node`, `ts`, `nextjs`, `vite`, `rust`, `python`, `go`, `docker`) plus domain words (`routes`, `logs`, `i18n`, `invoice`, `migration`).
   - That boosts relevance ranking in `boiler_info` and keyword hits in `boiler plate search`.
6. **Pick the right scope & optimization:**
   - **Repo-specific** (Laravel routes, repo lints, schema checks) → `--scope project` (source + JSON committed in `.boiler/plates/`).
   - **Personal cross-repo utility** (log dedup, JWT inspector, UUID/CSV plate) → `--scope global` (or `boiler plate promote <name> --to global`).
   - **Draft / temporary** → `--scope local` (stays in `.boiler_cache/tools/`).
   - Default saved plates to **`--release`** (`-O3`); they compile once per machine, and a small cached script then reruns in about 8 ms through the CLI (about 3 ms as a warm MCP call).

### Template: Parameterized Project Plate

```rust
// Save: boiler plate save check-env --scope project --release \
//   --desc "Audit missing .env keys against .env.example" \
//   --tags "laravel,php,env,audit" --usage "check-env [env_file] [example_file]" ...
let cli = args();
let env_path = cli.first().map(String::as_str).unwrap_or(".env");
let ex_path = cli.get(1).map(String::as_str).unwrap_or(".env.example");

let actual = dotenv_file(env_path)?;
let expected = dotenv_file(ex_path)?;
let mut missing: Vec<String> = expected
    .keys()
    .filter(|k| !actual.contains_key(*k))
    .cloned()
    .collect();
missing.sort();

if missing.is_empty() {
    println!("ok: all {} keys present", expected.len());
} else {
    eprintln!("missing keys in {env_path}: {:?}", missing);
    bail!("{} missing environment key(s)", missing.len());
}
```

---

## 3. Best Practices for Companion Packs (`.boiler/packs/`)

- **Pure helper packs & local `path:` crates:** Share project structs, parsers, or formatters by running:
  ```bash
  boiler pack add textkit --scope project \
    --desc "Shared formatting helpers" --tags "text,cli" \
    --helpers-code 'pub fn shout(s: &str) -> String { format!("{}!", s.trim().to_uppercase()) }'
  ```
  *(Or via MCP `boiler_pack(action="add", ...)` — allowed directly without approval.)* Later, `extend` adds helpers to a pack or replaces those with the same name (`add` replaces the whole pack). Helper code has the prelude in scope, as a script does.
- **External crates.io packs & binary wheels:** Adding external registry crates via MCP is gated unless `BOILER_ALLOW_MCP_PACK_ADD=1`. Ask the user to approve and run `boiler pack add <name> --crates "sqlparser=0.53"`. Distribute compiled `.tar.gz` wheels across matching hosts with zero Cargo rebuild via `boiler pack export <name>` + `boiler pack install <file_or_url> --sha256 <hex>`.
- **Self-contained scripts/plates:** Put `// boiler:pack <name>` at the top of a saved `.rs` plate so `boiler plate run` links the pack automatically even after a lazy cross-machine rebuild. Use `mem_sql_load_csv` / `mem_sql_query` for multi-turn tables inside `boiler mcp`, and `py_run` / `py_json` if a plate needs PyPI ML libraries (`numpy`, `pandas`).

---

## 4. Authoring a Boiler-Powered Skill (`SKILL.md`)

When writing a domain skill that ships Boiler scripts/plates instead of heavy Python `venv` dependencies:

1. **Start with a crisp trigger description:** Say *what* the skill does and *when* to use / not use it inside the YAML `description`.
2. **Guard for `boiler` availability & degrade gracefully:**
   ```bash
   command -v boiler >/dev/null 2>&1 || { echo "Install Boiler (boiler) or fall back cleanly"; }
   ```
   Mention MCP tools (`boiler_run` / `boiler_plate` / `boiler_pack`) *plus* standalone CLI (`#!/usr/bin/env boiler`) so the skill works in any harness (Antigravity, Claude Code, Codex, Cursor, OpenCode).
3. **Keep scripts single-file & parameterized:** Bundle scripts inside `<skill-dir>/scripts/*.rs` with `#!/usr/bin/env boiler`, pass target repo paths as CLI args (`boiler scripts/audit.rs "$PWD"`), and keep output compact (`--max-output` or summarized tables/JSON).
4. **Don't duplicate the prelude reference:** Reference `boiler docs <query>` rather than copying all 74 crate docs into every domain skill.

### Minimal Skill Skeleton

```markdown
---
name: my-repo-auditor
description: Audit API routes and translations cleanly in seconds. Use when checking route coverage or i18n parity.
---

# My Repo Auditor

Requires Boiler (`boiler`). Check `boiler_info` (MCP) or `command -v boiler` first; if unavailable, fall back to built-in search (`rg`) with slower coverage.

1. Run `boiler scripts/audit_routes.rs .` (or invoke `boiler_user_audit_routes` if already saved in `.boiler/plates/`).
2. Fix any reported mismatches and re-run `boiler plate audit-routes` (cached, so no recompile).
```

---

## 5. Pre-Ship Verification Checklist

Before committing a new `.boiler/plates/` plate, `.boiler/packs/` pack, or Boiler skill:

1. Run `boiler check <file.rs>` to confirm clean compilation and remapped line checks.
2. Run `boiler plate show <name>` to verify description, stack tags, usage string, and clean parameterization.
3. Run `boiler plate search "<keyword>"` and confirm your plate ranks cleanly for your query.
4. Test edge cases: empty input, missing file (`bail!` non-zero exit), and custom CLI args.
5. Confirm `.boiler_cache/` and secrets (`.env`, tokens) are gitignored and untracked; commit `.boiler/plates/` and `.boiler/packs/`.
