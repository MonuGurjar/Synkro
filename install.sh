#!/usr/bin/env bash
set -euo pipefail

REPO="MonuGurjar/Synkro"
BIN_DIR="${HOME}/.local/bin"
APP_DIR="${HOME}/.local/share/applications"
ICON_DIR="${HOME}/.local/share/icons/hicolor/256x256/apps"
SERVICE_DIR="${HOME}/.config/systemd/user"
KIO_DIR="${HOME}/.local/share/kio/servicemenus"

echo "==> Installing SYNKRO from github.com/${REPO}..."

ARCH="$(uname -m)"
if [[ "$ARCH" != "x86_64" ]]; then
  echo "Unsupported architecture: $ARCH (currently prebuilt for x86_64). Please build from source."
  exit 1
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

TARBALL_URL="https://github.com/${REPO}/releases/latest/download/synkro-linux-x86_64.tar.gz"
echo "==> Downloading ${TARBALL_URL}..."
curl -fL --progress-bar "$TARBALL_URL" -o "${TMP_DIR}/synkro.tar.gz"

tar -xzf "${TMP_DIR}/synkro.tar.gz" -C "$TMP_DIR"
PKG_ROOT="$(find "$TMP_DIR" -maxdepth 1 -type d -name 'synkro-*' | head -n1)"
if [[ -z "$PKG_ROOT" ]]; then
  PKG_ROOT="$TMP_DIR"
fi

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR" "$SERVICE_DIR" "$KIO_DIR"

install -Dm755 "${PKG_ROOT}/bin/synkro-node" "${BIN_DIR}/synkro-node"
install -Dm755 "${PKG_ROOT}/bin/synkro-relay" "${BIN_DIR}/synkro-relay"
install -Dm755 "${PKG_ROOT}/bin/synkro-ui" "${BIN_DIR}/synkro-ui"
install -Dm755 "${PKG_ROOT}/bin/synkro-send" "${BIN_DIR}/synkro-send"

install -Dm644 "${PKG_ROOT}/share/synkro-ui.desktop" "${APP_DIR}/synkro-ui.desktop"
sed -i "s|^Exec=.*|Exec=${BIN_DIR}/synkro-ui|" "${APP_DIR}/synkro-ui.desktop"

install -Dm644 "${PKG_ROOT}/share/synkro.png" "${ICON_DIR}/synkro.png"
install -Dm644 "${PKG_ROOT}/share/synkro-servicemenu.desktop" "${KIO_DIR}/synkro-servicemenu.desktop"
install -Dm644 "${PKG_ROOT}/share/synkro.service" "${SERVICE_DIR}/synkro.service"

if command -v systemctl >/dev/null 2>&1; then
  systemctl --user daemon-reload || true
  systemctl --user enable --now synkro.service || true
fi

echo ""
echo "SYNKRO installed successfully!"
echo "Make sure ${BIN_DIR} is in your PATH, then launch 'synkro-ui' or open SYNKRO from your app menu."
