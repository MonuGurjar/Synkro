# SYNKRO Linux Packaging & systemd Service

## Install Daemon & User Service

1. Build the release daemon binary:

```bash
cargo build --release -p synkro-node
install -Dm755 target/release/synkro-node ~/.local/bin/synkro-node
```

2. Install and enable the `systemd --user` unit:

```bash
install -Dm644 apps/linux/packaging/synkro.service ~/.config/systemd/user/synkro.service
systemctl --user daemon-reload
systemctl --user enable --now synkro.service
```

3. Check daemon status & logs:

```bash
systemctl --user status synkro.service
journalctl --user -u synkro.service -f
```

The daemon exposes its Unix domain socket at `$XDG_RUNTIME_DIR/synkro.sock` (typically `/run/user/$UID/synkro.sock`), which `synkro-ui` connects to automatically.

## Install Desktop UI

```bash
cd apps/linux/ui
qmake6 && make -j"$(nproc)"
install -Dm755 synkro-ui ~/.local/bin/synkro-ui
install -Dm644 ../packaging/synkro-ui.desktop ~/.local/share/applications/synkro-ui.desktop
```
