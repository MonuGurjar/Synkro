# Development Setup

## Prerequisites

- **Rust**: Stable toolchain (`1.75` or newer) via `rustup`
- **Protobuf Compiler**: `protoc` (`protobuf` package on Arch/Ubuntu/macOS)
- **Git**

### Linux Desktop UI (Qt 6 / QML)

- **Qt 6**: `qt6-base`, `qt6-declarative` (`qt6-base-dev qt6-declarative-dev qmake6 g++` on Ubuntu/Debian, `qt6-base qt6-declarative` on Arch Linux)

### Android App (Kotlin / Jetpack Compose + UniFFI)

- **Android Studio** (or Android SDK 35 + NDK + JDK 17)
- **Rust Android targets**:
  ```bash
  rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
  ```
- **`cargo-ndk`**:
  ```bash
  cargo install cargo-ndk
  ```

## Rust Workspace Verification

```bash
# Check formatting
cargo fmt --all -- --check

# Run strict linter
cargo clippy --workspace --all-targets -- -D warnings

# Run all unit, security, and integration tests
cargo test --workspace
```

## Linux Daemon & Qt 6 Desktop UI

1. Start the daemon with the Unix domain IPC socket:
```bash
./apps/linux/daemon/run-daemon.sh
# Or directly:
cargo run -p synkro-node -- daemon --data-dir ~/.local/share/synkro --name "$(hostname)" --port 51001 --ipc-socket "${XDG_RUNTIME_DIR:-/tmp}/synkro.sock" --headless
```

2. Build and launch the Qt 6 / QML UI:
```bash
cd apps/linux/ui
qmake6 && make -j"$(nproc)"
./synkro-ui
```

For `systemd --user` installation, see [apps/linux/packaging/README.md](../../apps/linux/packaging/README.md).

## Android App Build

1. Compile `synkro-ffi` native libraries for Android ABIs:
```bash
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o apps/android/app/src/main/jniLibs build --release -p synkro-ffi
```

2. Generate UniFFI Kotlin bindings into `apps/android/app/src/main/java/`:
```bash
./crates/synkro-ffi/generate-kotlin.sh
```

3. Build the Debug APK or open `apps/android` in Android Studio:
```bash
cd apps/android
./gradlew :app:assembleDebug
```
