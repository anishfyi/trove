#!/usr/bin/env bash
# Trove installer — https://trove.velofy.co/
# Builds the Trove CLI from source with Cargo (https://github.com/anishfyi/trove)
# and optionally prints MCP setup for the Trove macOS app.
#
# Usage:
#   curl -fsSL https://trove.velofy.co/install.sh | bash
#   curl -fsSL https://trove.velofy.co/install.sh | bash -s -- --mcp
#
# The macOS app (local :7370 server and the trove-mcp binary) is a separate
# download: https://trove.velofy.co/mac/

set -euo pipefail

REPO_URL="${TROVE_REPO_URL:-https://github.com/anishfyi/trove.git}"
INSTALL_DIR="${TROVE_INSTALL_DIR:-$HOME/.local/bin}"
SRC_DIR="${TROVE_SRC_DIR:-$HOME/.trove/src}"
CONFIGURE_MCP=0

for arg in "$@"; do
  case "$arg" in
    --from-source|--cargo) ;;  # the only install path; accepted for older instructions
    --mcp) CONFIGURE_MCP=1 ;;
    -h|--help)
      cat <<'EOF'
Trove installer (MIT) — https://trove.velofy.co/

Builds and installs the `trove` CLI from source with Cargo (Rust required).
The macOS app is a separate download: https://trove.velofy.co/mac/

Options:
  --mcp           Print MCP configuration for the Trove macOS app after install
  -h, --help      Show this help message
EOF
      exit 0
      ;;
    *)
      printf 'Unknown option: %s\n' "$arg" >&2
      exit 1
      ;;
  esac
done

log() { printf '[trove] %s\n' "$*"; }
err() { printf '[trove] error: %s\n' "$*" >&2; exit 1; }

has() { command -v "$1" >/dev/null 2>&1; }

clone_or_update_repo() {
  mkdir -p "$(dirname "$SRC_DIR")"
  if [ -d "$SRC_DIR/.git" ]; then
    log "Updating source checkout in $SRC_DIR"
    git -C "$SRC_DIR" fetch --depth 1 origin main
    git -C "$SRC_DIR" reset --hard origin/main
  else
    log "Cloning $REPO_URL into $SRC_DIR"
    git clone --depth 1 "$REPO_URL" "$SRC_DIR"
  fi
}

install_via_cargo() {
  if ! has cargo; then
    err "Cargo (Rust toolchain) is required to build from source. Install Rust from https://rustup.rs and re-run."
  fi
  if ! has git; then
    err "git is required to clone $REPO_URL."
  fi
  clone_or_update_repo
  log "Building trove-cli (release)..."
  cargo install --path "$SRC_DIR/crates/trove-cli" --locked 2>/dev/null \
    || {
      (cd "$SRC_DIR" && cargo build --release -p trove-cli)
      mkdir -p "$INSTALL_DIR"
      cp "$SRC_DIR/target/release/trove" "$INSTALL_DIR/trove"
      chmod +x "$INSTALL_DIR/trove"
    }
}

print_mcp_setup() {
  cat <<'EOF'

MCP setup:
  The stdio MCP server ships inside the Trove macOS app:
    /Applications/Trove.app/Contents/MacOS/trove-mcp

  Trove.app can write this entry for Claude Code, Cursor, Codex and Dexter
  in one click. To add it by hand:

  Claude Code:
    claude mcp add trove -- /Applications/Trove.app/Contents/MacOS/trove-mcp

  Cursor (~/.cursor/mcp.json) and other JSON configs:
    {
      "mcpServers": {
        "trove": {
          "command": "/Applications/Trove.app/Contents/MacOS/trove-mcp",
          "args": []
        }
      }
    }

  While Trove.app is open it also serves http://127.0.0.1:7370, which the
  browser Studio at https://trove.velofy.co/app/ connects to.
EOF
}

OS="$(uname -s)"
ARCH="$(uname -m)"
log "Detected $OS ($ARCH)"

install_via_cargo

if has trove; then
  log "Installed: $(command -v trove)"
else
  log "Installed binary under $INSTALL_DIR or \$HOME/.cargo/bin — ensure it is on your PATH."
fi

log "Next steps:"
printf '  trove index                 # index the current repository into .trove/\n'
printf '  trove query "auth flow"     # progressive retrieval, architecture down to symbols\n'
printf '  trove ask "why WAL?"        # cited answer from troves, docs and the code index\n'

if [ "$CONFIGURE_MCP" -eq 1 ]; then
  print_mcp_setup
else
  printf '\nRun with --mcp to print MCP configuration, or visit https://trove.velofy.co/docs/\n'
fi
