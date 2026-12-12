#!/usr/bin/env bash
set -euo pipefail

RUNTIME_DIR="${XDG_RUNTIME_DIR:-/tmp}"
DATA_DIR="${SYNKRO_DATA_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/synkro}"
NODE_NAME="${SYNKRO_NAME:-$(hostname)}"
PORT="${SYNKRO_PORT:-51001}"
SOCKET_PATH="${SYNKRO_IPC_SOCKET:-$RUNTIME_DIR/synkro.sock}"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"

if command -v synkro-node >/dev/null 2>&1; then
  BIN="synkro-node"
else
  BIN="$ROOT_DIR/target/release/synkro-node"
  if [[ ! -x "$BIN" ]]; then
    BIN="$ROOT_DIR/target/debug/synkro-node"
  fi
  if [[ ! -x "$BIN" ]]; then
    echo "synkro-node binary not found. Building with cargo..."
    cargo build --manifest-path "$ROOT_DIR/Cargo.toml" -p synkro-node
  fi
fi

exec "$BIN" daemon \
  --data-dir "$DATA_DIR" \
  --name "$NODE_NAME" \
  --port "$PORT" \
  --ipc-socket "$SOCKET_PATH" \
  --headless
