# Resonance Native-First Foundation

Standalone Rust core + native SwiftUI (Apple) and Jetpack Compose (Android) shells.
Zero WebView, zero shared UI code, zero allocations/locks/syscalls on the real-time audio callback.

## Crate Split

| Crate | Purpose | Key Constraints |
|---|---|---|
| `resonance-domain` | Entities, queue + seeded shuffle, LRC/word lyrics, EQ rules, ReplayGain, seek planner, error taxonomy | Zero IO, zero async, `unsafe_code = "forbid"` |
| `resonance-audio` | Symphonia decode, optional Rubato resampler bypass, 16-band `f64` EQ + limiter, SPSC ring, dual-slot gapless worker, atomic meters | Zero HTTP, zero SQLite, zero `cpal` |
| `resonance-store` | SQLite WAL + FTS5 schema, single-writer actor, keyset pagination, ref-counted downloads, FIFO outbox | Readers never block on sync writes |
| `resonance-sync` | OpenSubsonic client (explicit HTTP/2 adaptive window + keepalive, HTTP/1.1 fallback for deterministic fixtures), `RangeHttpByteSource`, `TranscodeHttpByteSource`, batched delta sync, HLC continuity, atomic `.part` download worker | Same-host redirects up to 3 hops with no HTTPS→HTTP downgrade; per-host semaphores (2 stream, 4 metadata, 4 cover) |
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

## Native Core Behavior & Limits

- **HTTPS policy:** public plain HTTP is refused. Loopback/LAN HTTP requires a per-server `allowInsecure` acknowledgement, persisted in SQLite for the native core and surfaced by the persistent `cleartext_http` indicator. Release Android builds use `network_security_config` with `cleartextTrafficPermitted="false"`; debug builds override for local testing.
- **Credentials:** Android stores the token/salt in Keystore-backed encrypted storage (`ServerCredentialStore`); read/restore failures are surfaced, never reported as signed out. Login lockout is 3 attempts then exponential backoff (30 s … 15 min cap), persisted in SharedPreferences.
- **Playback:** production queue is built from synced context tracks (`play_tracks`), persisted across restart, and supports next/previous/remove/reorder/shuffle/repeat with local, download, remote-original, and remote-MP3-transcode sources. Gapless preload works across remote/download sources. ReplayGain Off/Track/Album is applied live, including route-rule `replayGainMode`. Transcode quality defaults to Original and persists.
- **Downloads:** SQLite-persisted storage cap (default 10 GiB) with pinned-item protection and LRU eviction. Wi-Fi-only downloads, Require HTTPS, and scrobbling opt-in persist in core settings; Require HTTPS defaults on, Wi-Fi-only defaults on, and scrobbling defaults off. Downloads verify server metadata (byte size and SHA-256 when supplied) before atomic `.part` promotion; same-length corruption fails and removes the part file.
- **Cover art:** Rust fetches and caches artwork into `covers_dir` with same-host redirect refusal and returns a credential-free local `file://` URI; Kotlin/Coil never receives credentialed Subsonic URLs.
- **Outbox limitation:** standard Subsonic has no idempotency key. Idempotent mutations (star/unstar/setRating/scrobble) retry after transient failures; non-idempotent playlist mutations are not blindly retried after an ambiguous failure and are surfaced as failed for explicit review. Production flushes respect the persisted backoff (`next_retry_ms`).
- **Meters:** atomic meters are read only while player UI or an active track requires them.

## Performance Budgets (CI Gates)

- Cold start to interactive from cached snapshot: **< 120 ms**
- Idle RSS: **< 55 MB (iOS) / < 75 MB (Android)**
- Audio underruns during scroll/sync: **0**
- P99 frame time: **<= 8.3 ms (120 Hz)**
