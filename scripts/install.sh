#!/usr/bin/env sh
set -eu

REPO="${BOILER_REPO:-BALOTIAS/boiler}"
INSTALL_DIR="${BOILER_INSTALL_DIR:-$HOME/.local/bin}"
VERSION="${BOILER_VERSION:-latest}"
SKIP_TOOLCHAIN="${BOILER_SKIP_TOOLCHAIN:-0}"

OS="$(uname -s)"
ARCH="$(uname -m)"

die() {
  echo "error: $*" >&2
  exit 1
}

case "${OS}/${ARCH}" in
  Darwin/arm64)  TARGET="aarch64-apple-darwin" ;;
  Darwin/x86_64) TARGET="x86_64-apple-darwin" ;;
  Linux/x86_64)  TARGET="x86_64-unknown-linux-musl"; GLIBC_LOADER="/lib64/ld-linux-x86-64.so.2" ;;
  Linux/aarch64) TARGET="aarch64-unknown-linux-musl"; GLIBC_LOADER="/lib/ld-linux-aarch64.so.1" ;;
  *)
    echo "Unsupported platform: ${OS}/${ARCH}" >&2
    exit 1
    ;;
esac

if [ "$VERSION" = "latest" ]; then
  BASE_URL="https://github.com/${REPO}/releases/latest/download"
else
  BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

BIN_ARCHIVE="boiler-${TARGET}.tar.gz"
echo "Downloading ${BIN_ARCHIVE}..."
curl -fsSL "${BASE_URL}/${BIN_ARCHIVE}" -o "${TMP_DIR}/${BIN_ARCHIVE}"
curl -fsSL "${BASE_URL}/SHA256SUMS.txt" -o "${TMP_DIR}/SHA256SUMS.txt" ||
  die "could not download SHA256SUMS.txt from ${BASE_URL}"

# Verify before extracting anything.
EXPECTED="$(awk -v f="$BIN_ARCHIVE" '$2 == f || $2 == "*" f { print $1; exit }' "${TMP_DIR}/SHA256SUMS.txt")"
[ -n "$EXPECTED" ] || die "SHA256SUMS.txt has no entry for ${BIN_ARCHIVE}"
if command -v sha256sum >/dev/null 2>&1; then
  ACTUAL="$(sha256sum "${TMP_DIR}/${BIN_ARCHIVE}" | awk '{ print $1 }')"
elif command -v shasum >/dev/null 2>&1; then
  ACTUAL="$(shasum -a 256 "${TMP_DIR}/${BIN_ARCHIVE}" | awk '{ print $1 }')"
else
  die "need sha256sum or shasum to verify ${BIN_ARCHIVE}"
fi
[ "$ACTUAL" = "$EXPECTED" ] || die "checksum mismatch for ${BIN_ARCHIVE} (expected ${EXPECTED}, got ${ACTUAL})"
echo "Verified SHA-256 of ${BIN_ARCHIVE}"

mkdir -p "$TMP_DIR/bin" "$INSTALL_DIR"
tar -xzf "${TMP_DIR}/${BIN_ARCHIVE}" -C "$TMP_DIR/bin"
# Stage next to the target, then rename over it: replacing a running boiler (`boiler update`) is safe.
cp "$TMP_DIR/bin/boiler" "${INSTALL_DIR}/.boiler.new"
chmod +x "${INSTALL_DIR}/.boiler.new"
mv -f "${INSTALL_DIR}/.boiler.new" "${INSTALL_DIR}/boiler"
ln -sf boiler "${INSTALL_DIR}/boil"
ln -sf boiler "${INSTALL_DIR}/bl"
# 0.1.0 shipped boiler_worker here; it now lives in the toolchain bundle (`boiler setup`).
rm -f "${INSTALL_DIR}/boiler_worker"

echo "Installed boiler (aliases: boil, bl) to ${INSTALL_DIR}/boiler"

# `boiler run` links scripts with the system C toolchain against glibc.
LINKER_HINT=""
if [ "$OS" = "Linux" ]; then
  if [ ! -e "$GLIBC_LOADER" ]; then
    echo "Note: 'boiler run' needs glibc 2.34 or newer; musl-only systems such as Alpine are not supported yet." >&2
    echo "Skipping the toolchain bundle download." >&2
    SKIP_TOOLCHAIN=1
  elif GLIBC_VER="$(getconf GNU_LIBC_VERSION 2>/dev/null | awk '{print $2}')" && [ -n "$GLIBC_VER" ] &&
    [ "$(printf '%s\n' 2.34 "$GLIBC_VER" | sort -V | head -n 1)" != "2.34" ]; then
    echo "Note: 'boiler run' needs glibc 2.34 or newer; this system has glibc ${GLIBC_VER} (Ubuntu 22.04, Debian 12 and RHEL 9 are new enough)." >&2
    echo "Skipping the toolchain bundle download." >&2
    SKIP_TOOLCHAIN=1
  elif ! command -v cc >/dev/null 2>&1 && ! command -v gcc >/dev/null 2>&1; then
    LINKER_HINT="Note: 'boiler run' needs a C linker: sudo apt-get install build-essential (Debian/Ubuntu) or sudo dnf install gcc glibc-devel (Fedora/RHEL)."
  fi
elif ! xcode-select -p >/dev/null 2>&1; then
  LINKER_HINT="Note: 'boiler run' needs the Xcode Command Line Tools: xcode-select --install"
fi

if [ "$SKIP_TOOLCHAIN" != "1" ]; then
  echo "Setting up private Boiler toolchain bundle..."
  if [ "$VERSION" = "latest" ]; then
    "${INSTALL_DIR}/boiler" setup --auto --repo "$REPO" || echo "Note: run 'boiler setup --auto' later or install system rustc via rustup." >&2
  else
    "${INSTALL_DIR}/boiler" setup --auto --repo "$REPO" --version "$VERSION" || echo "Note: run 'boiler setup --auto --version ${VERSION}' later or install system rustc via rustup." >&2
  fi
fi

[ -z "$LINKER_HINT" ] || echo "$LINKER_HINT" >&2

# After an update, bring the skill text of the connected agents to this version. Adds nothing new.
REFRESHED="$("${INSTALL_DIR}/boiler" init --refresh 2>/dev/null || true)"
[ -z "$REFRESHED" ] || echo "$REFRESHED"

case ":${PATH}:" in
  *":${INSTALL_DIR}:"*)
    [ -n "$REFRESHED" ] || echo "Next: run 'boiler init --agents' to connect your AI coding agents."
    ;;
  *)
    echo "Add ${INSTALL_DIR} to your PATH, then run: boiler init --agents"
    ;;
esac
