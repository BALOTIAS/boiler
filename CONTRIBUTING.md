# Contributing to Boiler (`boiler` / `boil` / `bl`)

Thanks for your interest in contributing to Boiler (`boiler.sh`)!

## Prerequisites

- **Rust toolchain (stable):** Install via [rustup](https://rustup.rs/) (`rustc`, `cargo`, `rustfmt`, `clippy`).
- **C linker:** Standard system linker (`cc` / Xcode Command Line Tools on macOS, `gcc` / `libc6-dev` on Linux, Visual Studio C++ Build Tools on Windows).
- **Optional:** [`uv`](https://docs.astral.sh/uv/) if testing `--py` Python dispatch.

## Development Workflow

```bash
# 1. Build boiler_prelude (dylib), boiler / boil / bl (CLI), and boiler_worker
bash scripts/build.sh

# 2. Run health & smoke checks
./target/release/boiler doctor

# 3. Run unit & integration tests
cargo test -p boiler_cli
SYSROOT_LIB="$(rustc --print target-libdir)"
CARGO_TARGET_DIR="$PWD/target/prelude" \
  RUSTFLAGS="-C prefer-dynamic -C link-arg=-Wl,-rpath,$SYSROOT_LIB" \
  cargo test -p boiler_prelude

# To test Linux from a Mac (Docker, leaves the host's target/ alone)
bash scripts/linux-test.sh

# 4. Formatting & linting (must pass with 0 warnings)
cargo fmt --all -- --check
cargo clippy -p boiler_cli -p boiler_worker --all-targets -- -D warnings
```

After changing dependencies in any `Cargo.toml`, run `BOILER_CLEAN_PRELUDE=1 bash scripts/build.sh` so staged prelude artifacts stay clean.

## Landing Page & Documentation Sync

- If you edit files under `landing/`, run the built-in validator before committing:
  ```bash
  ./target/release/boiler plate bundle-landing
  ```
- When adding bundled crates/helpers or CLI flags, follow the synchronization checklist in [AGENTS.md](AGENTS.md) so `docs.rs`, integration tests, `plugin/`, `README.md`, and `landing/` stay aligned.

## Submitting Pull Requests

- Keep commits focused and run the build, tests, and formatting/lint checks above.
- Do not commit build caches (`.boiler_cache/`, `target/`, `.cargo_home/`) or local evaluation fixtures.
- Project plates and companion packs live in `.boiler/plates/` and `.boiler/packs/`.
