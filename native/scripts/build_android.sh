#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

echo "[1/3] Running Rust workspace tests..."
cargo test --workspace

echo "[2/3] Building Android arm64-v8a & x86_64 native libraries..."
cargo ndk -t arm64-v8a -t x86_64 \
  -o platforms/android/app/src/main/jniLibs \
  build -p resonance-ffi --release

echo "[3/3] Generating Kotlin UniFFI bindings..."
cargo run -p uniffi-bindgen generate \
  crates/resonance-ffi/src/resonance.udl \
  --language kotlin \
  --out-dir platforms/android/app/src/main/kotlin/com/darkshadow/resonance/generated

echo "Android native artifacts ready. Open native/platforms/android in Android Studio or run ./gradlew assembleDebug."
