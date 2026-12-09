#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

usage() {
  cat <<'EOF'
Usage: scripts/release.sh <X.Y.Z[-prerelease]> [--push]

Bumps crate, plugin, and Homebrew formula versions, rotates CHANGELOG.md,
creates commit `release: v<version>` and annotated tag `v<version>`, and
optionally pushes `main` + tag to `origin`.
EOF
}

if [ $# -lt 1 ]; then
  usage >&2
  exit 1
fi

VERSION=""
DO_PUSH=0
for arg in "$@"; do
  case "$arg" in
    --push) DO_PUSH=1 ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      if [ -z "$VERSION" ]; then
        VERSION="$arg"
      else
        echo "Unexpected argument: $arg" >&2
        exit 1
      fi
      ;;
  esac
done

VERSION="${VERSION#v}"
if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "Invalid semver version: $VERSION (expected X.Y.Z or X.Y.Z-rc.1)" >&2
  exit 1
fi

if ! git diff --quiet || ! git diff --cached --quiet; then
  echo "Working tree has uncommitted changes; commit or stash first." >&2
  exit 1
fi

TAG="v${VERSION}"
if git rev-parse -q --verify "refs/tags/${TAG}" >/dev/null; then
  echo "Tag ${TAG} already exists." >&2
  exit 1
fi

TODAY="$(date -u +%Y-%m-%d)"
PREV_TAG="$(git describe --tags --abbrev=0 --match 'v*' 2>/dev/null || true)"
COMMIT_LOG=""
if [ -n "$PREV_TAG" ]; then
  COMMIT_LOG="$(git log --no-merges --pretty=format:'- %s (%h)' "${PREV_TAG}..HEAD" || true)"
else
  COMMIT_LOG="$(git log --no-merges --pretty=format:'- %s (%h)' -n 20 || true)"
fi

python3 - "$VERSION" "$TODAY" "$COMMIT_LOG" <<'PY'
import json
import pathlib
import re
import sys

version, today, commit_log = sys.argv[1:4]

# 1. Bump Cargo.toml files
for toml_rel in [
    "crates/boiler_cli/Cargo.toml",
    "crates/boiler_prelude/Cargo.toml",
    "crates/boiler_worker/Cargo.toml",
]:
    p = pathlib.Path(toml_rel)
    txt = p.read_text(encoding="utf-8")
    updated, n = re.subn(r'(?m)^version\s*=\s*"[^"]+"', f'version = "{version}"', txt, count=1)
    if n != 1:
        raise SystemExit(f"Failed to update version in {toml_rel}")
    p.write_text(updated, encoding="utf-8")

# 2. Bump plugin/plugin.json
pj = pathlib.Path("plugin/plugin.json")
if pj.is_file():
    data = json.loads(pj.read_text(encoding="utf-8"))
    data["version"] = version
    pj.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")

# 3. Update Formula/boiler.rb version and download URLs
rb = pathlib.Path("Formula/boiler.rb")
if rb.is_file():
    txt = rb.read_text(encoding="utf-8")
    txt = re.sub(r'(?m)^(\s*version\s+)"[^"]+"', rf'\1"{version}"', txt, count=1)
    txt = re.sub(r'/releases/download/v[^/]+/', f'/releases/download/v{version}/', txt)
    txt = re.sub(r'assert_match "boiler [^"]+"', f'assert_match "boiler {version}"', txt)
    rb.write_text(txt, encoding="utf-8")

# 4. Rotate CHANGELOG.md
cl = pathlib.Path("CHANGELOG.md")
if cl.is_file():
    txt = cl.read_text(encoding="utf-8")
    if re.search(rf'(?m)^## \[{re.escape(version)}\]', txt):
        raise SystemExit(f"CHANGELOG.md already contains a `## [{version}]` section; clean or bump version first.")
    marker = "## [Unreleased]"
    if marker in txt:
        before, rest = txt.split(marker, 1)
        m = re.search(r'(?m)^## \[', rest)
        unrel_body = (rest[:m.start()] if m else rest).strip()
        tail = rest[m.start():] if m else ""
        if not unrel_body:
            unrel_body = commit_log.strip() or "- Initial Boiler release."
        if "### Install" not in unrel_body:
            install_sec = (
                "### Install\n\n"
                "**macOS** (Apple Silicon & Intel)\n"
                "```sh\n"
                f"curl -fsSL https://github.com/BALOTIAS/boiler/releases/download/v{version}/install.sh | BOILER_VERSION=v{version} sh\n"
                "```\n\n"
                "**Linux** (x86_64 & arm64)\n"
                "```sh\n"
                f"curl -fsSL https://github.com/BALOTIAS/boiler/releases/download/v{version}/install.sh | BOILER_VERSION=v{version} sh\n"
                "```\n\n"
                "**Windows** (PowerShell, x86_64)\n"
                "```powershell\n"
                f'$env:BOILER_VERSION="v{version}"; irm https://github.com/BALOTIAS/boiler/releases/download/v{version}/install.ps1 | iex\n'
                "```"
                "\n\nRequires a C toolchain: Xcode Command Line Tools on macOS; glibc 2.34 or newer plus `build-essential` (or `gcc` + `glibc-devel`) on Linux, Alpine/musl not supported yet; MSVC Build Tools and rustup on Windows. Upgrade an existing install with `boiler update` (from 0.1.0: re-run the install command once)."
            )
            unrel_body = f"{unrel_body}\n\n{install_sec}"
        new_sec = f"## [{version}] - {today}\n\n{unrel_body}\n\n"
        cl.write_text(before + f"{marker}\n\n{new_sec}" + tail.lstrip("\n"), encoding="utf-8")
PY

if [ -d "$ROOT/.cargo_home/registry" ]; then
  CARGO_HOME="$ROOT/.cargo_home" cargo metadata --offline --format-version 1 >/dev/null
else
  cargo metadata --format-version 1 >/dev/null || true
fi

git add crates/boiler_cli/Cargo.toml crates/boiler_prelude/Cargo.toml crates/boiler_worker/Cargo.toml Cargo.lock plugin/plugin.json Formula/boiler.rb CHANGELOG.md
git commit -m "release: ${TAG}"
git tag -a "${TAG}" -m "Release ${TAG}"

echo "Created commit and tag ${TAG}."
if [ "$DO_PUSH" -eq 1 ]; then
  git push origin HEAD --follow-tags
else
  echo "Run to publish: git push origin HEAD --follow-tags"
fi
