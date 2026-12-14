# SYNKRO — Session Context & Architecture Summary

This document captures all changes, fixes, builds, deployments, and verification results completed in this session.

---

## 1. Render Cloud Relay (`server/` & `render.yaml`)

- **Live Endpoint**: `https://synkro-i4ot.onrender.com` (`wss://synkro-i4ot.onrender.com`)
- **Health Check**: `GET /` and `GET /health` return JSON with `service`, `status`, `protocol: "ws-v2-signed"`, `activePeers`, and `uptimeSeconds`.
- **Root Blueprint**: [`render.yaml`](render.yaml) configures Render (`rootDir: server`, `buildFilter.paths: [server/**]`) so Render only builds and deploys changes inside `server/`.
- **Zero-Trust Binary Protocol** ([`server/index.js`](server/index.js)):
  - The relay only forwards opaque, end-to-end mTLS 1.3 encrypted QUIC datagrams (`PKT_DATA` `0x04` → `PKT_DELIVER` `0x05`).
  - **Ed25519 Signed Challenge-Response**: On WebSocket connect, the server sends `PKT_CHALLENGE` (`0x07` + 32-byte random nonce). Clients must reply within 10s with `PKT_REGISTER_SIGNED` (`0x08` + 32-byte `device_id` + 32-byte Ed25519 `pubkey` + 64-byte signature). The server verifies `sha256(pubkey) == device_id` and the Ed25519 signature, and enforces `sender_id == registeredId` on every `PKT_DATA` packet.
  - **Per-IP Rate Limiting**: Max 25 new WebSocket connections/min per IP, max 12 concurrent connections per IP, and a per-socket token bucket (250 packets/sec refill, 500 burst).
  - **Heartbeat & Pruning**: 25s WebSocket ping/pong heartbeat and 90s stale-peer pruning.

---

## 2. LAN ↔ Online ↔ LAN Connection, Reconnect & Pairing

- **WebSocket + UDP Relay Client** ([`crates/synkro-network/src/relay.rs`](crates/synkro-network/src/relay.rs)):
  - `RelayClient` supports both WebSocket relays (`wss://`, `ws://`, `https://`, `http://`, or bare hostnames) and legacy UDP `host:port` relays.
  - Signs `PKT_CHALLENGE` nonces using the node's `DeviceIdentity`.
  - Added `reset_connection()` to drop stale sockets on network transitions and `is_bridge_addr()` to distinguish relay bridge traffic (`127.0.0.1:<port>`) from direct LAN connections.
- **Default Built-In Relay & Seamless Switching** ([`crates/synkro-network/src/node.rs`](crates/synkro-network/src/node.rs)):
  - Set `DEFAULT_RELAY_URL = "https://synkro-i4ot.onrender.com"` so Linux, Android, and Windows nodes connect to the Render relay automatically out of the box (overridable via `set_relay_endpoint`).
  - Fixed `register_active_peer` and `pair_with_addr_mode` so local relay bridge addresses (`127.0.0.1:<port>`) never overwrite the peer's persisted LAN `last_addr` in SQLite.
  - Tracked `is_relay` on `ActivePeer` and added `is_peer_connected_via_relay()`: when a peer is discovered on LAN or reachable at `last_addr` while connected via relay, `connect_trusted_with_mode` and `run_reconnect_pass` upgrade the session to direct LAN and close the old relay connection.
  - Added `on_network_changed()` to reset the relay socket, probe active peers (1.5s timeout) to evict dead-interface connections immediately, and trigger an immediate reconnect pass.
  - Added `pair_via_relay()` to pair over the cloud relay by `DeviceId`.
- **QUIC Timeouts** ([`crates/synkro-network/src/tls.rs`](crates/synkro-network/src/tls.rs)):
  - `keep_alive_interval` set to 8s, `max_idle_timeout` set to 25s.
- **mDNS Refresh** ([`crates/synkro-discovery/src/lib.rs`](crates/synkro-discovery/src/lib.rs)):
  - Added `DiscoveryService::refresh()` to clear stale peers and re-advertise / re-browse after network changes.
- **IPC & FFI** ([`crates/synkro-ipc/src/lib.rs`](crates/synkro-ipc/src/lib.rs), [`crates/synkro-ffi/src/lib.rs`](crates/synkro-ffi/src/lib.rs)):
  - Exposed `on_network_changed` and `pair_via_relay`, and regenerated Kotlin UniFFI bindings ([`synkro_ffi.kt`](apps/android/app/src/main/java/uniffi/synkro_ffi/synkro_ffi.kt)).

---

## 3. Linux User-Mode Daemon & KDE Wayland Fixes

- **User Mode**: Configured `~/.config/systemd/user/synkro.service` with `~/.local/bin/synkro-node` listening on `/run/user/1000/synkro.sock`.
- **Primary IP Monitor** ([`apps/synkro-node/src/main.rs`](apps/synkro-node/src/main.rs)): Polls primary outbound IPv4 every 4s and calls `discovery.refresh()` + `node.on_network_changed()` on changes.
- **Wayland/X11 Input & Lazy Session Env** ([`apps/synkro-node/src/uinput.rs`](apps/synkro-node/src/uinput.rs), [`apps/synkro-node/src/main.rs`](apps/synkro-node/src/main.rs)):
  - Added `VirtualInput` creating separate `SYNKRO Virtual Mouse` and `SYNKRO Virtual Keyboard` `/dev/uinput` devices (`libinput` `seat0`) for `input.mouse_move`, `input.mouse_click`, `input.mouse_scroll`, `input.key_press`, `input.key_text`, and `XF86Audio*` media playback fallbacks (with `xdotool` fallback).
  - Lazily initializes `VirtualInput` and `ensure_session_env()` (`XDG_RUNTIME_DIR`, `DBUS_SESSION_BUS_ADDRESS`, `WAYLAND_DISPLAY`, `DISPLAY`, `XAUTHORITY`) on demand so `synkro.service` works even when started at boot before the Wayland session finishes initializing.
  - Added Arch Linux app launch fallbacks (`konsole`, `dolphin`, `firedragon`, `firefox`, `chromium`).
- **OS-Adaptive Linux UI** ([`apps/linux/ui/qml/ControlView.qml`](apps/linux/ui/qml/ControlView.qml)):
  - Detects target OS (`Android`, `Windows PC`, `Linux`) and adapts controls/labels accordingly.

---

## 4. Android App Fixes & APKs

- **Network Monitor & NSD Fix** ([`SynkroForegroundService.kt`](apps/android/app/src/main/java/dev/voidsynkro/synkro/service/SynkroForegroundService.kt), [`AndroidNsdDiscovery.kt`](apps/android/app/src/main/java/dev/voidsynkro/synkro/service/AndroidNsdDiscovery.kt)):
  - Added `ConnectivityManager.NetworkCallback` ignoring the initial `onAvailable` callback for the already-active network and waiting 450ms between `nsdDiscovery.stop()` and `start()` on real Wi-Fi transitions.
  - Added `info.hostAddresses` fallback for Android 14+ (API 34+).
- **OS-Adaptive Android UI** ([`ControlPageScreen.kt`](apps/android/app/src/main/java/dev/voidsynkro/synkro/ui/screens/ControlPageScreen.kt)):
  - Auto-detects target peer OS (`Android`, `Windows PC`, `Linux PC`), displays an OS chip and `UI Profile` banner, and adapts controls per OS.
- **APK Naming & Build** ([`apps/android/app/build.gradle.kts`](apps/android/app/build.gradle.kts)):
  - Outputs named `synkro-<arch>-<versionName>-<versionCode>-<release|debug>.apk` (currently `versionName = "0.1.0"`, `versionCode = 3`).
  - Latest built APKs are in `apps/android/app/build/outputs/apk/release/` and `apps/android/app/build/outputs/apk/debug/`.

---

## 5. Windows Desktop App & Win32 Executor

- **Win32 Control Executor** ([`apps/synkro-node/src/windows.rs`](apps/synkro-node/src/windows.rs)):
  - Implements `WindowsControlExecutor` using Win32 `SendInput`, `LockWorkStation()`, `shutdown`, `SetSuspendState`, WMI monitor brightness, `IAudioEndpointVolume`, `Ctrl+Win+Left/Right` virtual desktops, `Win+Shift+S` screenshot, and Windows app launching (`explorer.exe`, `wt.exe`/`cmd`, `calc.exe`, `notepad.exe`, `ms-settings:`).
- **Standalone Windows GUI** ([`apps/windows/src/main.rs`](apps/windows/src/main.rs), [`apps/windows/Cargo.toml`](apps/windows/Cargo.toml), [`apps/windows/build.ps1`](apps/windows/build.ps1), [`apps/windows/README.md`](apps/windows/README.md)):
  - Built with `egui` + `egui_software_backend` (`softbuffer` Win32 GDI) for zero-GPU/VM compatibility, embedding `NetworkNode`, `SynkroServices`, and `DiscoveryService` inside `rt.enter()`.
  - Includes Overview, Nearby (mDNS + IP + online Device ID pairing), Devices, OS-Adaptive Controls, Files & Sync, and Diagnostics tabs.
- **CI Workflow**: [`.github/workflows/windows-release.yml`](.github/workflows/windows-release.yml) builds `synkro-windows.exe` and `synkro-node.exe` on `windows-latest`.
- **Cross-Compilation & VM Deployment**:
  - Cross-compiled on Linux (`x86_64-pc-windows-gnu` with `mingw-w64-gcc`) to `target/x86_64-pc-windows-gnu/release/synkro-windows.exe` and `synkro-node.exe`, and copied to `C:\Users\monu0\Desktop\Synkro\` on the Windows 11 VM (`192.168.122.23`).

---

## 6. Verification & Git History

- **Tests**: `cargo test --workspace` passed all unit and integration tests, including `two_nodes_connect_and_ping_over_relay_with_mtls` and `two_nodes_pair_via_ws_relay_and_upgrade_to_direct_lan` (against `server/index.js`).
- **Recent Commits on `origin/main` (`https://github.com/MonuGurjar/Synkro.git`)**:
  - `2e4a6b6`: `feat: add Render WSS relay server, fix LAN-Online-LAN reconnect & Wayland uinput`
  - `79b7867`: `fix: default Render WSS relay in backend and fix Android NSD startup discovery`
  - `d797122`: `fix(linux): split uinput mouse/keyboard & lazily detect Wayland/X11 session env`
  - `e07b221`: `security: add Ed25519 signed relay challenge & per-IP rate limiting (apk build 2)`
  - `defcf1b`: `feat: add Windows app & Win32 executor, OS-adaptive UI in Linux & Android (apk build 3)`
  - `cf89dd0`: `fix(windows): gate LinuxControlExecutor & update socket2 for cross-compile`
  - `124b2ee`: `fix(windows): switch eframe renderer to wgpu (DX12/WARP) for VM & GPU compatibility`
  - `2f13949`: `fix(windows): use CPU software renderer (egui_software_backend + softbuffer)`
  - `f9058cd`: `fix(windows): enter Tokio runtime before starting mDNS discovery`
