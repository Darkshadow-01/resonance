# Resonance Native-First Foundation

Standalone Rust core + native SwiftUI (Apple) and Jetpack Compose (Android) shells.
Zero WebView, zero shared UI code, zero allocations/locks/syscalls on the real-time audio callback.

## Crate Split

| Crate | Purpose | Key Constraints |
|---|---|---|
| `resonance-domain` | Entities, queue + seeded shuffle, LRC/word lyrics, EQ rules, ReplayGain, seek planner, error taxonomy | Zero IO, zero async, `unsafe_code = "forbid"` |
| `resonance-audio` | Symphonia decode, optional Rubato resampler bypass, 16-band `f64` EQ + limiter, SPSC ring, dual-slot gapless worker, atomic meters | Zero HTTP, zero SQLite, zero `cpal` |
| `resonance-store` | SQLite WAL + FTS5 schema, single-writer actor, keyset pagination, ref-counted downloads, FIFO outbox | Readers never block on sync writes |
| `resonance-sync` | OpenSubsonic HTTP/2 client, `RangeHttpByteSource`, `TranscodeHttpByteSource`, batched delta sync, HLC continuity, atomic `.part` download worker | Per-host semaphores (2 stream, 4 metadata, 4 cover) |
| `resonance-ffi` | UniFFI snapshots/commands + raw C ABI (`resonance_audio_render_f32`, `resonance_audio_read_meters`) | 3 isolated state lanes |

## Build & Bindgen Commands

```bash
# Check & test pure Rust workspace (desktop host)
cd native
cargo check --workspace
cargo test --workspace

# Build Android arm64-v8a/x86_64 libraries (direct NDK, no cargo-ndk) + Kotlin bindings
./scripts/build_android.sh

# Build debug APK (also runs the native build task when inputs change)
cd platforms/android
ANDROID_HOME="$HOME/Android/Sdk" ./gradlew :app:assembleDebug

# Run the on-device UniFFI smoke test
ANDROID_HOME="$HOME/Android/Sdk" ./gradlew :app:connectedDebugAndroidTest

# Generate Swift bindings (Apple) via UniFFI proc-macro library metadata
cargo build -p resonance-ffi
cargo run -p uniffi-bindgen -- generate \
  --library target/debug/libresonance_ffi.dylib \
  --language swift \
  --out-dir platforms/ios/ResonanceApp/Generated
```

UniFFI exports live in Rust (`#[derive(uniffi::...)]` / `#[uniffi::export]`); there is no UDL file.
Generated Kotlin bindings, native libraries, and build output live under `platforms/android/app/build/`.

## Performance Budgets (CI Gates)

- Cold start to interactive from cached snapshot: **< 120 ms**
- Idle RSS: **< 55 MB (iOS) / < 75 MB (Android)**
- Audio underruns during scroll/sync: **0**
- P99 frame time: **<= 8.3 ms (120 Hz)**
