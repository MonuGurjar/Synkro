#!/usr/bin/env bash
set -euo pipefail

if [[ $EUID -ne 0 ]]; then
  echo "Please run as root: sudo $0"
  exit 1
fi

TARGET_USER="${SUDO_USER:-$USER}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../../.." && pwd)"

install -Dm755 "$ROOT_DIR/target/release/synkro-node" /usr/local/bin/synkro-node
install -Dm755 "$ROOT_DIR/apps/linux/ui/synkro-ui" /usr/local/bin/synkro-ui
install -Dm644 "$SCRIPT_DIR/synkro-ui.desktop" /usr/local/share/applications/synkro-ui.desktop
install -Dm644 "$SCRIPT_DIR/synkro.png" /usr/local/share/icons/hicolor/256x256/apps/synkro.png
sed -i 's|^Exec=synkro-ui$|Exec=/usr/local/bin/synkro-ui|' /usr/local/share/applications/synkro-ui.desktop
install -Dm644 "$SCRIPT_DIR/synkro@.service" /etc/systemd/system/synkro@.service

systemctl daemon-reload
systemctl enable --now "synkro@${TARGET_USER}.service"

echo "Installed SYNKRO system-wide and enabled synkro@${TARGET_USER}.service on boot."
