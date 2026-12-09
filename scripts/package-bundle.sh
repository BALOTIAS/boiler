#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="${1:-$ROOT/dist}"
mkdir -p "$OUT_DIR"

SYSROOT="$(rustc --print sysroot)"
HOST="$(rustc -vV | awk '/^host:/{print $2}')"
RUSTC_VER="$(rustc --version)"
VER_TAG="$(rustc --version | awk '{print $2}')"
# The CLI refuses a bundle whose boiler_version differs from its own.
BOILER_VER="$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' "$ROOT/crates/boiler_cli/Cargo.toml" | head -n 1)"
[ -n "$BOILER_VER" ] || { echo "error: no version in crates/boiler_cli/Cargo.toml" >&2; exit 1; }

if [ ! -f "$ROOT/target/prelude/release/libboiler_prelude.dylib" ] && [ ! -f "$ROOT/target/prelude/release/libboiler_prelude.so" ]; then
  "$ROOT/scripts/build.sh"
fi

STAGING="$(mktemp -d)"
trap 'rm -rf "$STAGING"' EXIT

BUNDLE_NAME="boiler-toolchain-${VER_TAG}-${HOST}"
BUNDLE_DIR="$STAGING/$BUNDLE_NAME"
mkdir -p "$BUNDLE_DIR/bin" "$BUNDLE_DIR/lib/rustlib/$HOST/lib" "$BUNDLE_DIR/prelude/deps"

# 1. Copy only rustc binary + compiler shared libraries
cp "$SYSROOT/bin/rustc" "$BUNDLE_DIR/bin/rustc"
chmod +x "$BUNDLE_DIR/bin/rustc"

for lib in "$SYSROOT"/lib/lib*.dylib "$SYSROOT"/lib/lib*.so "$SYSROOT"/lib/lib*.so.*; do
  [ -e "$lib" ] && cp -a "$lib" "$BUNDLE_DIR/lib/"
done

if [ "$(uname -s)" = "Linux" ] && [ -f "$SYSROOT/lib/rustlib/$HOST/bin/rust-lld" ]; then
  mkdir -p "$BUNDLE_DIR/lib/rustlib/$HOST/bin/gcc-ld"
  cp -a "$SYSROOT/lib/rustlib/$HOST/bin/rust-lld" "$BUNDLE_DIR/lib/rustlib/$HOST/bin/"
  if [ -f "$SYSROOT/lib/rustlib/$HOST/bin/gcc-ld/ld.lld" ]; then
    cp -a "$SYSROOT/lib/rustlib/$HOST/bin/gcc-ld/ld.lld" "$BUNDLE_DIR/lib/rustlib/$HOST/bin/gcc-ld/"
  fi
fi

# 2. Copy target rustlib (libstd, alloc, core, compiler_builtins)
cp -a "$SYSROOT/lib/rustlib/$HOST/lib/"* "$BUNDLE_DIR/lib/rustlib/$HOST/lib/"

# 3. Copy prebuilt boiler_prelude dylib + rlib dependencies
for plib in "$ROOT"/target/prelude/release/libboiler_prelude.*; do
  [ -e "$plib" ] && cp -a "$plib" "$BUNDLE_DIR/prelude/"
done
for dep in "$ROOT"/target/prelude/release/deps/*.rlib "$ROOT"/target/prelude/release/deps/*.dylib "$ROOT"/target/prelude/release/deps/*.so; do
  [ -e "$dep" ] && cp -a "$dep" "$BUNDLE_DIR/prelude/deps/"
done

# 4. Copy boiler_worker: linked against this exact prelude + libstd, found via rpaths relative to bin/
if [ -f "$ROOT/target/release/boiler_worker" ]; then
  cp "$ROOT/target/release/boiler_worker" "$BUNDLE_DIR/bin/boiler_worker"
  chmod +x "$BUNDLE_DIR/bin/boiler_worker"
fi

# 5. Write manifest.json
cat > "$BUNDLE_DIR/manifest.json" <<EOF
{
  "version": "${VER_TAG}-${HOST}",
  "target": "${HOST}",
  "rustc_version": "${RUSTC_VER}",
  "boiler_version": "${BOILER_VER}",
  "linker": "system"
}
EOF

# 6. Self-check bundled rustc (and worker: stdin at EOF => clean exit 0) load their shared libs
"$BUNDLE_DIR/bin/rustc" --version >/dev/null
if [ -f "$BUNDLE_DIR/bin/boiler_worker" ]; then
  "$BUNDLE_DIR/bin/boiler_worker" </dev/null
fi

TARBALL="$OUT_DIR/${BUNDLE_NAME}.tar.gz"
tar -czf "$TARBALL" -C "$STAGING" "$BUNDLE_NAME"

if command -v shasum >/dev/null 2>&1; then
  shasum -a 256 "$TARBALL" | awk '{print $1}' > "${TARBALL}.sha256"
else
  sha256sum "$TARBALL" | awk '{print $1}' > "${TARBALL}.sha256"
fi

echo "Created bundle: $TARBALL ($(du -h "$TARBALL" | awk '{print $1}'))"
echo "SHA-256: $(cat "${TARBALL}.sha256")"
