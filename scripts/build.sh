#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OFFLINE_FLAG=""
if [ -d "$ROOT/.cargo_home/registry" ]; then
  export CARGO_HOME="$ROOT/.cargo_home"
  OFFLINE_FLAG="--offline"
elif [ "${BOILER_OFFLINE:-0}" = "1" ]; then
  OFFLINE_FLAG="--offline"
fi

IS_DARWIN=0
IS_WINDOWS=0
PRELUDE_EXT="so"
case "$(uname -s)" in
  Darwin)
    IS_DARWIN=1
    PRELUDE_EXT="dylib"
    ;;
  MINGW*|MSYS*|CYGWIN*)
    IS_WINDOWS=1
    PRELUDE_EXT="dll"
    ;;
esac

echo "Building boiler_prelude (dylib)..."
if [ "${BOILER_CLEAN_PRELUDE:-0}" = "1" ]; then
  rm -rf "$ROOT/target/prelude/release"
fi
if [ "$IS_DARWIN" = "1" ]; then
  CARGO_TARGET_DIR="$ROOT/target/prelude" \
  RUSTFLAGS="-C prefer-dynamic" \
  cargo rustc --manifest-path "$ROOT/Cargo.toml" -p boiler_prelude --release $OFFLINE_FLAG --message-format=json-render-diagnostics --lib -- \
    -C link-arg=-Wl,-exported_symbol,_sqlite3_* \
    -C link-arg=-Wl,-exported_symbol,_ZSTD_* \
    -C link-arg=-Wl,-exported_symbol,_ring_core_* \
    -C link-arg=-Wl,-exported_symbol,_blake3_* \
    -C link-arg=-Wl,-install_name,@rpath/libboiler_prelude.dylib | \
    python3 "$ROOT/scripts/stage-cargo-deps.py" "$ROOT/target/prelude/release/deps" --root-pkg boiler_prelude --root-dylib "$ROOT/target/prelude/release/libboiler_prelude.$PRELUDE_EXT"
  python3 "$ROOT/scripts/fix-macos-dylib-align.py" "$ROOT/target/prelude/release/libboiler_prelude.dylib"
  for f in "$ROOT/target/prelude/release/deps/libboiler_prelude"*.dylib; do
    [ -f "$f" ] && python3 "$ROOT/scripts/fix-macos-dylib-align.py" "$f"
  done
elif [ "$IS_WINDOWS" = "1" ]; then
  CARGO_TARGET_DIR="$ROOT/target/prelude" \
  RUSTFLAGS="-C prefer-dynamic" \
  cargo build --manifest-path "$ROOT/Cargo.toml" -p boiler_prelude --release $OFFLINE_FLAG --message-format=json-render-diagnostics | \
    python3 "$ROOT/scripts/stage-cargo-deps.py" "$ROOT/target/prelude/release/deps" --root-pkg boiler_prelude --root-dylib "$ROOT/target/prelude/release/boiler_prelude.dll"
else
  chmod +x "$ROOT/scripts/linux-prelude-linker.py"
  CARGO_TARGET_DIR="$ROOT/target/prelude" \
  RUSTFLAGS="-C prefer-dynamic" \
  cargo rustc --manifest-path "$ROOT/Cargo.toml" -p boiler_prelude --release $OFFLINE_FLAG --message-format=json-render-diagnostics --lib -- \
    -C "linker=$ROOT/scripts/linux-prelude-linker.py" | \
    python3 "$ROOT/scripts/stage-cargo-deps.py" "$ROOT/target/prelude/release/deps" --root-pkg boiler_prelude --root-dylib "$ROOT/target/prelude/release/libboiler_prelude.$PRELUDE_EXT"
  if command -v nm >/dev/null 2>&1; then
    # Not `grep -q`: it exits on the first match, nm gets SIGPIPE, and pipefail fails the check.
    nm -D "$ROOT/target/prelude/release/libboiler_prelude.$PRELUDE_EXT" | grep ' T sqlite3_reset' >/dev/null || {
      echo "error: sqlite3_reset not dynamically exported from libboiler_prelude.$PRELUDE_EXT" >&2
      exit 1
    }
  fi
fi

echo "Building boiler_cli (static binary)..."
cargo build --manifest-path "$ROOT/Cargo.toml" -p boiler_cli --release $OFFLINE_FLAG

if [ "$IS_WINDOWS" = "1" ]; then
  cp "$ROOT/target/release/boiler.exe" "$ROOT/target/release/boil.exe"
  cp "$ROOT/target/release/boiler.exe" "$ROOT/target/release/bl.exe"
  echo "Skipping boiler_worker on Windows (CLI runs compiled snippets directly)."
  echo "Built: $ROOT/target/release/boiler.exe (aliases: boil.exe, bl.exe)"
  echo "Prelude: $ROOT/target/prelude/release"
else
  ln -sf boiler "$ROOT/target/release/boil"
  ln -sf boiler "$ROOT/target/release/bl"
  echo "Building boiler_worker (dynamic binary sharing libboiler_prelude)..."
  SYSROOT_LIBDIR="$(rustc --print target-libdir)"
  HOST="$(rustc -vV | awk '/^host:/{print $2}')"
  # Relative rpaths first: they resolve when package-bundle.sh copies this worker to <bundle>/bin.
  if [ "$IS_DARWIN" = "1" ]; then ORIGIN_DIR='@executable_path'; else ORIGIN_DIR='$ORIGIN'; fi
  mkdir -p "$ROOT/target/release"
  rustc --edition=2021 -O -C prefer-dynamic \
    -L "dependency=$ROOT/target/prelude/release/deps" \
    --extern "boiler_prelude=$ROOT/target/prelude/release/libboiler_prelude.$PRELUDE_EXT" \
    -C "link-arg=-Wl,-rpath,$ORIGIN_DIR/../prelude" \
    -C "link-arg=-Wl,-rpath,$ORIGIN_DIR/../lib/rustlib/$HOST/lib" \
    -C "link-arg=-Wl,-rpath,$ROOT/target/prelude/release" \
    -C "link-arg=-Wl,-rpath,$SYSROOT_LIBDIR" \
    "$ROOT/crates/boiler_worker/src/main.rs" \
    -o "$ROOT/target/release/boiler_worker"

  echo "Built: $ROOT/target/release/boiler (aliases: boil, bl)"
  echo "Worker: $ROOT/target/release/boiler_worker"
  echo "Prelude: $ROOT/target/prelude/release"
fi
