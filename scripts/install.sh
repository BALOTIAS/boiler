#!/usr/bin/env sh
set -eu

REPO="${BOILER_REPO:-BALOTIAS/boiler}"
INSTALL_DIR="${BOILER_INSTALL_DIR:-$HOME/.local/bin}"
VERSION="${BOILER_VERSION:-latest}"

OS="$(uname -s)"
ARCH="$(uname -m)"

case "${OS}/${ARCH}" in
  Darwin/arm64)  TARGET="aarch64-apple-darwin" ;;
  Darwin/x86_64) TARGET="x86_64-apple-darwin" ;;
  Linux/x86_64)  TARGET="x86_64-unknown-linux-musl" ;;
  Linux/aarch64) TARGET="aarch64-unknown-linux-musl" ;;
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

mkdir -p "$INSTALL_DIR"
tar -xzf "${TMP_DIR}/${BIN_ARCHIVE}" -C "$INSTALL_DIR"
chmod +x "${INSTALL_DIR}/boiler"
ln -sf boiler "${INSTALL_DIR}/boil"
ln -sf boiler "${INSTALL_DIR}/bl"
# 0.1.0 shipped boiler_worker here; it now lives in the toolchain bundle (`boiler setup`).
rm -f "${INSTALL_DIR}/boiler_worker"

echo "Installed boiler (aliases: boil, bl) to ${INSTALL_DIR}/boiler"

if [ "${BOILER_SKIP_TOOLCHAIN:-0}" != "1" ]; then
  echo "Setting up private Boiler toolchain bundle..."
  if [ "$VERSION" = "latest" ]; then
    "${INSTALL_DIR}/boiler" setup --auto --repo "$REPO" || echo "Note: run 'boiler setup --auto' later or install system rustc via rustup." >&2
  else
    "${INSTALL_DIR}/boiler" setup --auto --repo "$REPO" --version "$VERSION" || echo "Note: run 'boiler setup --auto --version ${VERSION}' later or install system rustc via rustup." >&2
  fi
fi

case ":${PATH}:" in
  *":${INSTALL_DIR}:"*)
    echo "Next: run 'boiler init --agents' to connect your AI coding agents."
    ;;
  *)
    echo "Add ${INSTALL_DIR} to your PATH, then run: boiler init --agents"
    ;;
esac
