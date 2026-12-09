#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

MODE="auto"
DO_ANTIGRAVITY=0
DO_CLAUDE=0
DO_CODEX=0
DO_OPENCODE=0
DO_CURSOR=0
DO_CLAUDE_DESKTOP=0
ANTIGRAVITY_DEST="${ANTIGRAVITY_PLUGIN_DEST:-$HOME/.gemini/config/plugins/boiler}"

usage() {
  cat <<'EOF'
Usage: scripts/install-plugin.sh [options] [antigravity-plugin-dest]

Installs the Boiler (boiler / boil / bl) skill and MCP server across detected AI coding agents.

Options:
  --auto                    Auto-detect installed agents (default)
  --all                     Install configs for all supported agents
  --antigravity             Install Antigravity plugin (~/.gemini/config/plugins/boiler)
  --claude                  Install Claude Code skill + user-scope MCP server
  --codex                   Install OpenAI Codex skill + ~/.codex/config.toml MCP entry
  --opencode                Install OpenCode MCP entry (~/.config/opencode/opencode.json)
  --cursor                  Install Cursor skill + ~/.cursor/mcp.json MCP entry
  --claude-desktop          Install Claude Desktop MCP entry (claude_desktop_config.json)
  --antigravity-dir <path>  Override Antigravity plugin destination directory
  -h, --help                Show this help text
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --auto) MODE="auto" ;;
    --all) MODE="all" ;;
    --antigravity) MODE="select"; DO_ANTIGRAVITY=1 ;;
    --claude) MODE="select"; DO_CLAUDE=1 ;;
    --codex) MODE="select"; DO_CODEX=1 ;;
    --opencode) MODE="select"; DO_OPENCODE=1 ;;
    --cursor) MODE="select"; DO_CURSOR=1 ;;
    --claude-desktop) MODE="select"; DO_CLAUDE_DESKTOP=1 ;;
    --antigravity-dir)
      shift
      [ $# -gt 0 ] || { echo "missing path after --antigravity-dir" >&2; exit 1; }
      ANTIGRAVITY_DEST="$1"
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    -*)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 1
      ;;
    *)
      # Backward-compatible positional antigravity destination argument.
      ANTIGRAVITY_DEST="$1"
      ;;
  esac
  shift
done

if [ -x "$HOME/.local/bin/boiler" ]; then
  BOILER_BIN="$HOME/.local/bin/boiler"
elif [ -x "$ROOT/target/release/boiler" ]; then
  BOILER_BIN="$ROOT/target/release/boiler"
elif command -v boiler >/dev/null 2>&1; then
  BOILER_BIN="$(command -v boiler)"
else
  echo "boiler binary not found; run scripts/build.sh first" >&2
  exit 1
fi

case "$(uname -s)" in
  Darwin) CLAUDE_DESKTOP_DIR="$HOME/Library/Application Support/Claude" ;;
  *)      CLAUDE_DESKTOP_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/Claude" ;;
esac
OPENCODE_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/opencode"

if [ "$MODE" = "all" ]; then
  DO_ANTIGRAVITY=1
  DO_CLAUDE=1
  DO_CODEX=1
  DO_OPENCODE=1
  DO_CURSOR=1
  DO_CLAUDE_DESKTOP=1
elif [ "$MODE" = "auto" ]; then
  [ -d "$HOME/.gemini" ] && DO_ANTIGRAVITY=1
  { [ -d "$HOME/.claude" ] || command -v claude >/dev/null 2>&1; } && DO_CLAUDE=1
  { [ -d "$HOME/.codex" ] || command -v codex >/dev/null 2>&1; } && DO_CODEX=1
  { [ -d "$OPENCODE_DIR" ] || command -v opencode >/dev/null 2>&1; } && DO_OPENCODE=1
  { [ -d "$HOME/.cursor" ] || command -v cursor >/dev/null 2>&1; } && DO_CURSOR=1
  [ -d "$CLAUDE_DESKTOP_DIR" ] && DO_CLAUDE_DESKTOP=1
fi

SKILLS=()
for skill_dir in "$ROOT/plugin/skills"/*; do
  if [ -d "$skill_dir" ] && [ -f "$skill_dir/SKILL.md" ]; then
    SKILLS+=("$(basename "$skill_dir")")
  fi
done

link_shared_skills() {
  local target_dir="$1"
  mkdir -p "$target_dir"
  for skill in "${SKILLS[@]}"; do
    local link_path="$target_dir/$skill"
    if [ -d "$link_path" ] && [ ! -L "$link_path" ]; then
      cp -R "$ROOT/plugin/skills/$skill/." "$link_path/"
    else
      ln -sfn "../../.agents/skills/$skill" "$link_path"
    fi
  done
}

merge_json_mcp() {
  local json_path="$1"
  local top_key="$2"
  local format_kind="$3"
  local bin_path="$4"
  python3 - "$json_path" "$top_key" "$format_kind" "$bin_path" <<'PY'
import json
import os
import sys

path, top_key, kind, bin_path = sys.argv[1:5]
os.makedirs(os.path.dirname(path), exist_ok=True)

data = {}
if os.path.exists(path):
    raw = open(path, "r", encoding="utf-8").read().strip()
    if raw:
        try:
            data = json.loads(raw)
        except json.JSONDecodeError as e:
            print(f"Warning: skipping {path} (invalid JSON or JSONC comments: {e})", file=sys.stderr)
            sys.exit(2)

if not isinstance(data, dict):
    print(f"Warning: skipping {path} (root is not a JSON object)", file=sys.stderr)
    sys.exit(2)

section = data.setdefault(top_key, {})
if not isinstance(section, dict):
    print(f"Warning: skipping {path} (`{top_key}` is not a JSON object)", file=sys.stderr)
    sys.exit(2)

if kind == "opencode":
    section["boiler"] = {
        "type": "local",
        "command": [bin_path, "mcp"],
        "enabled": True,
    }
else:
    section["boiler"] = {
        "command": bin_path,
        "args": ["mcp"],
    }

with open(path, "w", encoding="utf-8") as f:
    json.dump(data, f, indent=2)
    f.write("\n")
PY
}

upsert_codex_toml() {
  local toml_path="$1"
  local bin_path="$2"
  python3 - "$toml_path" "$bin_path" <<'PY'
import os
import re
import sys

toml_path, bin_path = sys.argv[1:3]
os.makedirs(os.path.dirname(toml_path), exist_ok=True)

raw = open(toml_path, "r", encoding="utf-8").read() if os.path.exists(toml_path) else ""
escaped_bin = bin_path.replace("\\", "\\\\").replace('"', '\\"')
block = (
    "[mcp_servers.boiler]\n"
    f'command = "{escaped_bin}"\n'
    'args = [ "mcp" ]\n'
)

pattern = re.compile(r"(?ms)^\[mcp_servers\.boiler\]\s*\n.*?(?=^\[|\Z)")
if pattern.search(raw):
    updated = pattern.sub(block + "\n", raw, count=1).rstrip() + "\n"
else:
    sep = "" if not raw.strip() else ("\n" if raw.endswith("\n\n") else ("\n" if raw.endswith("\n") else "\n\n"))
    updated = raw + sep + block

with open(toml_path, "w", encoding="utf-8") as f:
    f.write(updated)
PY
}

# 1. Universal skills (~/.agents/skills/<skill>/)
for skill in "${SKILLS[@]}"; do
  mkdir -p "$HOME/.agents/skills/$skill"
  cp -R "$ROOT/plugin/skills/$skill/." "$HOME/.agents/skills/$skill/"
done
echo "Installed universal skills (${SKILLS[*]}) to $HOME/.agents/skills/"

# 2. Antigravity plugin
if [ "$DO_ANTIGRAVITY" -eq 1 ]; then
  AG_BIN="$ROOT/target/release/boiler"
  [ -x "$AG_BIN" ] || AG_BIN="$BOILER_BIN"
  mkdir -p "$ANTIGRAVITY_DEST/assets"
  cp "$ROOT/plugin/plugin.json" "$ANTIGRAVITY_DEST/plugin.json"
  cp "$ROOT/plugin/README.md" "$ANTIGRAVITY_DEST/README.md"
  cp "$ROOT/plugin/assets/logo.svg" "$ANTIGRAVITY_DEST/assets/logo.svg"
  for skill in "${SKILLS[@]}"; do
    mkdir -p "$ANTIGRAVITY_DEST/skills/$skill"
    cp -R "$ROOT/plugin/skills/$skill/." "$ANTIGRAVITY_DEST/skills/$skill/"
  done
  cat > "$ANTIGRAVITY_DEST/mcp_config.json" <<EOF
{
  "mcpServers": {
    "boiler_mcp": {
      "command": "${AG_BIN}",
      "args": ["mcp"]
    }
  }
}
EOF
  echo "Installed Antigravity plugin to $ANTIGRAVITY_DEST (skills: ${SKILLS[*]}, MCP binary: $AG_BIN)"
fi

# 3. Claude Code (~/.claude/skills/<skill> + user MCP server)
if [ "$DO_CLAUDE" -eq 1 ]; then
  link_shared_skills "$HOME/.claude/skills"
  echo "Linked Claude Code skills (${SKILLS[*]}) at $HOME/.claude/skills/"
  if command -v claude >/dev/null 2>&1; then
    claude mcp remove --scope user boiler >/dev/null 2>&1 || true
    claude mcp add --scope user boiler -- "$BOILER_BIN" mcp
    echo "Registered Claude Code user MCP server 'boiler' ($BOILER_BIN mcp)"
  else
    echo "Note: claude CLI not in PATH; run: claude mcp add --scope user boiler -- $BOILER_BIN mcp"
  fi
fi

# 4. OpenAI Codex (~/.codex/skills/<skill> + ~/.codex/config.toml)
if [ "$DO_CODEX" -eq 1 ]; then
  link_shared_skills "$HOME/.codex/skills"
  upsert_codex_toml "$HOME/.codex/config.toml" "$BOILER_BIN"
  echo "Installed Codex skills (${SKILLS[*]}) & MCP config at $HOME/.codex/config.toml ($BOILER_BIN mcp)"
fi

# 5. OpenCode (~/.config/opencode/opencode.json)
if [ "$DO_OPENCODE" -eq 1 ]; then
  if merge_json_mcp "$OPENCODE_DIR/opencode.json" "mcp" "opencode" "$BOILER_BIN"; then
    echo "Installed OpenCode MCP config at $OPENCODE_DIR/opencode.json"
  fi
fi

# 6. Cursor (~/.cursor/skills/<skill> + ~/.cursor/mcp.json)
if [ "$DO_CURSOR" -eq 1 ]; then
  link_shared_skills "$HOME/.cursor/skills"
  if merge_json_mcp "$HOME/.cursor/mcp.json" "mcpServers" "mcpServers" "$BOILER_BIN"; then
    echo "Installed Cursor skills (${SKILLS[*]}) & MCP config at $HOME/.cursor/mcp.json"
  fi
fi

# 7. Claude Desktop (claude_desktop_config.json)
if [ "$DO_CLAUDE_DESKTOP" -eq 1 ]; then
  if merge_json_mcp "$CLAUDE_DESKTOP_DIR/claude_desktop_config.json" "mcpServers" "mcpServers" "$BOILER_BIN"; then
    echo "Installed Claude Desktop MCP config at $CLAUDE_DESKTOP_DIR/claude_desktop_config.json"
  fi
fi
