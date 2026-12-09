## Summary

<!-- Describe what this PR changes and why. -->

## Verification Checklist

- [ ] `bash scripts/build.sh` builds with zero warnings
- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy -p boiler_cli -p boiler_worker --all-targets -- -D warnings` passes
- [ ] `cargo test -p boiler_cli` and `cargo test -p boiler_prelude` pass
- [ ] `./target/release/boiler doctor` passes
- [ ] `./target/release/boiler plate bundle-landing` passes (if `landing/` changed)
- [ ] Docs/skills/README/ROADMAP synced per `AGENTS.md` (if CLI, helpers, or crates changed)
