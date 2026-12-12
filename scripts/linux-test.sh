#!/usr/bin/env bash
# Build and test boiler inside a Linux container, as CI does on ubuntu.
#   bash scripts/linux-test.sh                      # full `cargo test -p boiler_cli`
#   bash scripts/linux-test.sh test_rails_ -- --nocapture
# Arguments are passed to `cargo test -p boiler_cli`. The checkout is mounted read-only and copied
# into the container, so the host's target/, .boiler_cache/ and .cargo_home/ are never touched.
# The cargo registry and the Linux target dir live in named volumes so reruns are incremental.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

exec docker run --rm --init \
  -v "$ROOT:/src:ro" \
  -v boiler-linux-cargo-registry:/usr/local/cargo/registry \
  -v boiler-linux-target:/work/target \
  -w /work \
  rust:1.96-bookworm \
  bash -euo pipefail -c '
    tar -C /src --exclude=./target --exclude=./.boiler_cache --exclude=./.cargo_home \
      -cf - . | tar -C /work -xf -
    bash scripts/build.sh
    cargo test -p boiler_cli "$@"
  ' linux-test "$@"
