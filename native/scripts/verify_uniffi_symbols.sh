#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -eq 0 ]; then
  echo "usage: $0 <library.so> [library.so ...]" >&2
  exit 2
fi

required_symbols=(
  uniffi_resonance_ffi_fn_constructor_resonancecore_open
  uniffi_resonance_ffi_fn_method_resonancecore_versions
  uniffi_resonance_ffi_fn_method_resonancecore_library_snapshot
  uniffi_resonance_ffi_fn_method_resonancecore_playback_snapshot
  uniffi_resonance_ffi_fn_method_resonancecore_audio_engine_handle_ptr
  uniffi_resonance_ffi_checksum_constructor_resonancecore_open
  uniffi_resonance_ffi_checksum_method_resonancecore_versions
  resonance_audio_render_f32
  resonance_audio_read_meters
)

for lib in "$@"; do
  if [ ! -f "$lib" ]; then
    echo "verify_uniffi_symbols: missing library: $lib" >&2
    exit 1
  fi
  exported="$(nm -D --defined-only "$lib")"
  for symbol in "${required_symbols[@]}"; do
    if ! grep -Eq "[[:space:]][Tt][[:space:]]${symbol}$" <<<"$exported"; then
      echo "verify_uniffi_symbols: $lib is missing exported symbol $symbol" >&2
      exit 1
    fi
  done
  echo "verified UniFFI + C ABI symbols in $lib"
done
