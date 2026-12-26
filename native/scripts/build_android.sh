#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

ANDROID_HOME="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}"
NDK_VERSION="${NDK_VERSION:-27.1.12297006}"
NDK_DIR="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-$ANDROID_HOME/ndk/$NDK_VERSION}}"
ANDROID_API_LEVEL="${ANDROID_API_LEVEL:-26}"
TOOLCHAIN="$NDK_DIR/toolchains/llvm/prebuilt/linux-x86_64/bin"

if [ ! -x "$TOOLCHAIN/llvm-ar" ]; then
  echo "Android NDK toolchain not found at $TOOLCHAIN" >&2
  exit 1
fi

APP_BUILD_DIR="$ROOT/platforms/android/app/build"
NATIVE_LIBS_DIR="$APP_BUILD_DIR/generated/jniLibs"
KOTLIN_BINDINGS_DIR="$APP_BUILD_DIR/generated/uniffi"

build_abi() {
  local abi="$1"
  local target="$2"
  local clang_prefix="$3"
  local cc="$TOOLCHAIN/${clang_prefix}${ANDROID_API_LEVEL}-clang"
  local cxx="$TOOLCHAIN/${clang_prefix}${ANDROID_API_LEVEL}-clang++"
  local ar="$TOOLCHAIN/llvm-ar"
  local target_env="${target//-/_}"
  local target_upper
  target_upper="$(tr '[:lower:]-' '[:upper:]_' <<<"$target")"

  if [ ! -x "$cc" ] || [ ! -x "$cxx" ]; then
    echo "NDK clang wrappers for $target (API $ANDROID_API_LEVEL) not found in $TOOLCHAIN" >&2
    exit 1
  fi

  echo "[build] $abi ($target)"
  env \
    "CC_${target_env}=$cc" \
    "CXX_${target_env}=$cxx" \
    "AR_${target_env}=$ar" \
    "RANLIB_${target_env}=$TOOLCHAIN/llvm-ranlib" \
    "CARGO_TARGET_${target_upper}_LINKER=$cc" \
    CARGO_TARGET_DIR="$ROOT/target" \
    cargo build --locked --release -p resonance-ffi --target "$target"

  mkdir -p "$NATIVE_LIBS_DIR/$abi"
  cp "$ROOT/target/$target/release/libresonance_ffi.so" "$NATIVE_LIBS_DIR/$abi/libresonance_ffi.so"
}

rm -rf "$NATIVE_LIBS_DIR" "$KOTLIN_BINDINGS_DIR"
mkdir -p "$NATIVE_LIBS_DIR" "$KOTLIN_BINDINGS_DIR"

build_abi "arm64-v8a" "aarch64-linux-android" "aarch64-linux-android"
build_abi "x86_64" "x86_64-linux-android" "x86_64-linux-android"

"$ROOT/scripts/verify_uniffi_symbols.sh" \
  "$NATIVE_LIBS_DIR/arm64-v8a/libresonance_ffi.so" \
  "$NATIVE_LIBS_DIR/x86_64/libresonance_ffi.so"

echo "[bindings] generating Kotlin UniFFI bindings"
HOST_LIB="$ROOT/target/debug/libresonance_ffi.so"
cargo build --locked -p resonance-ffi
cargo run --locked -p uniffi-bindgen -- generate \
  --library "$HOST_LIB" \
  --language kotlin \
  --out-dir "$KOTLIN_BINDINGS_DIR"

test -f "$KOTLIN_BINDINGS_DIR/uniffi/resonance/resonance.kt"
grep -q 'class ResonanceCore' "$KOTLIN_BINDINGS_DIR/uniffi/resonance/resonance.kt"

echo "Android native artifacts ready:"
echo "  libraries: $NATIVE_LIBS_DIR"
echo "  Kotlin:    $KOTLIN_BINDINGS_DIR"
echo "Run: cd platforms/android && ./gradlew assembleDebug"
