# SYNKRO

> "Your devices. Your network. Your rules."

**SYNKRO** is a local-first & internet-ready, peer-to-peer device orchestration and automation ecosystem for **Linux** and **Android** — secured end-to-end with **QUIC + mutual TLS 1.3 (Ed25519 certificate pinning)**.

## Features

- **Same-Network & Internet Connect from Anywhere**:
  - **Automatic LAN Discovery** via mDNS/DNS-SD (`_synkro._udp.local.`)
  - **Automatic UPnP IGD Port Mapping** + **Custom Remote / DDNS / Tailscale Endpoints** per paired peer
  - **Self-Hostable `synkro-relay`** (`apps/synkro-relay`) for CGNAT / firewalled networks — forwards only opaque encrypted QUIC packets while preserving full end-to-end mTLS 1.3 security
- **File Sharing**: Chunked, SHA-256 verified file transfers with Dolphin right-click integration (`synkro-send`) and Android Share Sheet
- **Clipboard & Notification Sync**: Real-time bidirectional clipboard sync and notification mirroring
- **Remote Controls**: Media playback, volume, brightness, touchpad & keyboard, presentation slides, screen lock, power controls, Find My Phone ring/flash
- **Automation Flows**: Event-driven rules & one-tap workflows across devices
- **Live Telemetry & Boot Alerts**: Battery, charging state, network type, RTT, and PC boot notifications

---

## Installation

### Method 1: One-Line Copy-Paste Install (Linux)

Run this command in your terminal to install `synkro-node`, `synkro-relay`, `synkro-ui`, `synkro-send`, desktop integration, and enable the `synkro.service` user daemon:

```bash
curl -fsSL https://raw.githubusercontent.com/MonuGurjar/Synkro/main/install.sh | bash
```

### Method 2: Manual Download & Install (GitHub Releases)

Download the latest release assets from **[GitHub Releases](https://github.com/MonuGurjar/Synkro/releases/latest)**:

#### Arch Linux (`.pkg.tar.zst`)
```bash
sudo pacman -U synkro-0.1.0-1-x86_64.pkg.tar.zst
systemctl --user enable --now synkro.service
```

#### Generic Linux (`.tar.gz`)
```bash
tar -xzf synkro-linux-x86_64.tar.gz
cd synkro-linux-x86_64
./install-user.sh
```

#### Android (`.apk`)
1. Download `synkro-android-universal.apk` (or `synkro-android-arm64-v8a.apk`) from **[GitHub Releases](https://github.com/MonuGurjar/Synkro/releases/latest)**.
2. Open the APK on your Android device and allow installation from your browser/file manager.

---

## Internet Connect from Anywhere

All features (file transfers, clipboard sync, remote controls, notifications, telemetry) work identically over the internet with the same strict mTLS 1.3 pinning:

1. **Direct / UPnP / DDNS / Tailscale**:
   - SYNKRO automatically attempts UPnP UDP port mapping on startup (visible in **Settings & Node Info**).
   - On any paired device, open **Permissions / Device Details -> Internet Endpoint** and enter `your-host.duckdns.org:51001` (or your Tailscale IP `100.x.y.z:51001`).
2. **Self-Hosted Relay (`synkro-relay`) for CGNAT**:
   - On any VPS/server with a public IP, run:
     ```bash
     synkro-relay --bind 0.0.0.0:51005
     ```
   - Enter `your-server-ip:51005` under **Settings & Node Info -> Relay Server** on both Linux and Android.
   - All traffic remains end-to-end mTLS encrypted between your devices; the relay never has your keys and cannot decrypt anything.

---

## Build from Source

### Prerequisites
- Rust stable toolchain (`1.75+`) + `protoc`
- Qt 6 (`qt6-base`, `qt6-declarative`, `qt6-quickcontrols2`) for Linux UI
- Android SDK + NDK + `cargo-ndk` for Android APK

### Test & Build
```bash
cargo test --workspace
cargo build --release -p synkro-node -p synkro-relay

# Linux UI
cd apps/linux/ui && qmake6 && make -j"$(nproc)" && ./synkro-ui

# Android APK
./crates/synkro-ffi/generate-kotlin.sh
cargo ndk -t arm64-v8a -o apps/android/app/src/main/jniLibs build --release -p synkro-ffi
cd apps/android && ./gradlew :app:assembleRelease
```
