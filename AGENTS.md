# Boiler (`boiler` / `boil` / `bl`) Project Guidelines

Read this first before making changes in this repository.

## 1. Dogfood Boiler First

- **Default to Boiler (`boiler` / `boil` / `bl` / `boiler_run` / `boiler plate`) over `python3` or custom bash loops** for repository maintenance, log analysis, file audits, and landing page verification.
- Check `.boiler/plates/` first (e.g., `./target/release/boiler plate bundle-landing` or `./target/release/boiler plate repo-health`).
- Reserve Python (`boiler --py --with ...`) strictly for third-party PyPI/ML packages (`numpy`, `pandas`, etc.).

## 2. File Change & Synchronization Matrix

When modifying one area of the repo, keep its companion files in sync:

| If you edit... | Also update & check... |
| :--- | :--- |
| **Prelude crates or helpers** (`crates/boiler_prelude/`) | `crates/boiler_cli/src/docs.rs` (`BUNDLED_HELPERS` and a `DOC_ENTRIES` entry), `crates/boiler_cli/src/mcp.rs` (`INSTRUCTIONS`), `plugin/skills/boiler/{SKILL.md,references/helpers.md}`, `README.md`, the landing page (see below) |
| **CLI commands, flags, MCP tools, or routing/speed** (`crates/boiler_cli/`, `crates/boiler_worker/`) | `crates/boiler_cli/src/commands.rs` (feeds `--help` and the landing page), `crates/boiler_cli/tests/integration.rs`, `plugin/README.md`, `README.md`, the landing page (see below) |
| **Landing page** (`landing/{index.html,styles.css,app.js,assets/}`) | Verify with `./target/release/boiler plate bundle-landing` (`0` external asset URLs, `0` prose dashes/dots, valid ARIA/popovers) |
| **Anything under `plugin/` or Rust binaries** | Run `bash scripts/build.sh` (which builds `boiler`, `boil`, `bl`, `boiler_worker`, `libboiler_prelude`) |

### Keep the landing page in sync

Every change that a user can see must also be on the landing page, in the same commit. This covers commands, flags, defaults, helpers, crates, counts, environment variables, examples and benchmark numbers.

- **Commands, helpers, environment variables:** Never edit the HTML between `<!-- commands:start -->` / `<!-- commands:end -->` and `<!-- helpers:start -->` / `<!-- helpers:end -->` by hand. Edit `commands.rs` or `DOC_ENTRIES` in `docs.rs`, build, then run `./target/release/boiler plate landing-reference`. For a new helper, also add one plain sentence to `HELPERS` in that plate: what it does, for a reader who does not write Rust, with no signature or type. The plate also updates the command and helper counts. `sync-audit` fails when the page is out of date.
- **Crates, examples, FAQ, benchmarks:** These are written by hand. Update them when the behavior or the measured number changes. A benchmark number stands in the chart (text and bar width), in the table under it, in the FAQ and in `README.md`.
- **`landing/llms.txt`:** The short version of the page for AI assistants. The plate writes its command and helper lists too; update the hand-written part (install, requirements, MCP tools, links) together with the page.
- **Code samples:** They are colored by `landing/app.js` as Rust. Put `data-lang="sh"` on `<code>` for shell. Look at the page in a browser after a change, also at phone width.

## 3. Verification Gate (Run Before Every Commit / Push)

1. **Build cleanly (0 warnings):** Run `bash scripts/build.sh`. After editing `Cargo.toml` dependencies, run `BOILER_CLEAN_PRELUDE=1 bash scripts/build.sh`.
2. **Run full tests:** Run `cargo test -p boiler_prelude` and `cargo test -p boiler_cli`, plus `cargo fmt --all -- --check` and `cargo clippy -p boiler_cli -p boiler_worker --all-targets -- -D warnings`.
3. **Run health check:** Run `./target/release/boiler doctor` (`11/11` checks passing) and confirm `boiler`, `boil`, and `bl` binaries work cleanly.
4. **Verify the landing page:** Run `./target/release/boiler plate sync-audit`. If `landing/` changed, also run `./target/release/boiler plate bundle-landing` and confirm `ok: true` (the last output line is a one-line summary; a run no longer changes the tracked plate file).
5. **Release (only when the user asks for one):** Run `./target/release/boiler plate release-prep X.Y.Z --apply`, run this gate, commit and push `main`. Then run `./target/release/boiler plate release-tag X.Y.Z --apply --timeout 7500`. It waits for CI, pushes the tag, and waits for the release. The release is done only when its last line starts with `released`.

## 4. Architecture Guardrails

- **MCP token budget:** `initialize` + `tools/list` in `crates/boiler_cli/src/mcp.rs` must stay lean (`< 7500 B`, asserted in `integration.rs`). Put concise signatures in `INSTRUCTIONS`; push full reference material into `plugin/skills/boiler/references/helpers.md` and `docs.rs`.
- **No external landing assets or JS/CSS URLs:** Keep `landing/` offline-safe and self-contained; place links (`https://github.com/BALOTIAS/boiler`, `https://boiler.sh`) only as `<a href>` / `data-cmd` in `landing/index.html`.
- **Multi-agent daemon isolation (`worker.rs`, `boiler_worker`):** Keep Unix sockets / PID files / memory state scoped per workspace root hash (`~/.cache/boiler/<workspace_hash>/` or `.boiler_cache/worker/`) so parallel agents never clobber each other.
- **CLI & subcommand aliases:** Preserve `boiler`, `boil`, and `bl` binary names, `plate` as primary (`tool` as alias), and `boiler_plate` + `boiler_tool` in MCP.
- **Git hygiene:** Commit `.boiler/plates/` and `.boiler/packs/`; keep `.boiler_cache/`, `target/`, and `.cargo_home/` gitignored.
