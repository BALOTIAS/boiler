#!/usr/bin/env bash
set -euo pipefail

BOILER="${BOILER_BIN:-boiler}"
TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/boiler_example_pack.XXXXXX")"
trap 'rm -rf "$TMP_DIR"' EXIT

export BOILER_OFFLINE=1
export BOILER_GLOBAL_PLATES_DIR="$TMP_DIR/.global_plates"
export BOILER_GLOBAL_PACKS_DIR="$TMP_DIR/.global_packs"

cd "$TMP_DIR"

echo "1) Add a project-scoped pure helper pack (textkit)..."
"$BOILER" pack add textkit \
  --scope project \
  --desc "Reusable text formatting helpers for this repo" \
  --tags "text,cli" \
  --helpers-code 'pub fn shout(s: &str) -> String { format!("{}!", s.trim().to_uppercase()) }' \
  --offline

echo "2) Run snippet explicitly using --pack textkit..."
"$BOILER" run --pack textkit -e 'println!("{}", shout("boiler pack works"));'

echo "3) Save a git-committable project plate referencing // boiler:pack textkit..."
"$BOILER" plate save banner \
  --scope project \
  --desc "Render an uppercase banner from CLI args" \
  --tags "text,banner" \
  --usage "banner <message>" \
  -e $'// boiler:pack textkit\nlet msg = args().join(" ");\nprintln!("== {} ==", shout(&msg));'

echo "4) Search and run the saved project plate..."
"$BOILER" plate search "banner"
"$BOILER" plate run banner -- hello plates v2
