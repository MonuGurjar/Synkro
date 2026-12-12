#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT_DIR="$ROOT_DIR/apps/android/app/src/main/java"

cargo build --manifest-path "$ROOT_DIR/Cargo.toml" -p synkro-ffi --release
LIB_PATH="$ROOT_DIR/target/release/libsynkro_ffi.so"
if [[ ! -f "$LIB_PATH" ]]; then
  LIB_PATH="$ROOT_DIR/target/release/libsynkro_ffi.dylib"
fi

cargo run --manifest-path "$ROOT_DIR/Cargo.toml" -p synkro-ffi --bin uniffi-bindgen -- \
  generate --library "$LIB_PATH" \
  --language kotlin \
  --out-dir "$OUT_DIR"

echo "Generated Kotlin UniFFI bindings into $OUT_DIR"
