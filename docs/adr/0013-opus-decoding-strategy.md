# ADR-0013: Opus decoding strategy, FFI isolation, and lockstep capability advertisement

## Status

Implemented in code — Phase 1 (2026-12-12; Rust `cargo test` verification pending local Cargo toolchain).

Amends [ADR-0005](0005-native-rust-audio-core.md) Amendment #2 (which recorded that `symphonia 0.5.5` has no Opus decoder and deferred native Opus support to a separate decision). Preserves [ADR-0011](0011-tauri-free-domain-core.md) (`resonance-core` owns audio decoding without UI coupling) and the licence enforcement in `deny.toml`.

## Context

`symphonia` (pinned at `0.5.5`) demuxes Ogg and Matroska containers cleanly, including Opus packet framing, metadata packets (`OpusHead` / `OpusTags`), and granule-position seeks, but provides no Opus audio decoder. Today:

- Opus streams in a Navidrome library fall back to server transcoding (`stream://…?transcode=1` requesting `format=mp3`), incurring avoidable server CPU load and double-lossy re-encoding.
- `DECODED_FORMATS` (`src-tauri/core/src/audio/decode.rs`) and its frontend mirror `ENGINE_DECODED_FORMATS` (`src/lib/services/formats.ts`) omit `"opus"`, enforced by `src/lib/services/__tests__/formats.test.ts` so the UI never advertises a codec the binary cannot decode.

Meanwhile, `src-tauri/core/Cargo.toml` enforces `[lints.rust] unsafe_code = "forbid"`, and `cargo deny` enforces permissive OSI/FSF licences (`deny.toml`) and clean static linking on Android NDK (`aarch64-linux-android`, ADR-0005 item 10 & Ticket 59).

## Decision

Native Opus playback will be added via an audited safe decoder wrapper behind `symphonia`'s `Decoder` trait (`symphonia::core::codecs::Decoder`, registered on `CodecRegistry` for `CODEC_TYPE_OPUS`), subject to strict FFI isolation, wrapper selection criteria, and atomic capability-constant sequencing.

### 1. FFI isolation and the `unsafe_code = "forbid"` boundary

- Direct C FFI calls (`extern "C"`, raw pointers to `libopus` structs) MUST NOT enter `resonance-core`. `unsafe_code = "forbid"` in `src-tauri/core/Cargo.toml` remains non-negotiable.
- Therefore, native Opus decoding must use either:
  1. A small dedicated safe wrapper crate outside `resonance-core` (for example `src-tauri/opus-decoder/`, parallel to `src-tauri/android-context/`), wrapping safe calls over an external `libopus` binding crate or vendor C source so `resonance-core` uses only safe Rust interfaces; or
  2. A crates.io safe-Rust wrapper/decoder crate that exposes a safe public API without forcing `unsafe` into `resonance-core`.

### 2. Wrapper-crate selection criteria

Any candidate wrapper or sys crate evaluated before implementation MUST satisfy all five gates:

1. **Licence compatibility (`deny.toml` / F-Droid clean).** Every transitive crate and bundled C source (`libopus` is BSD-3-Clause) must satisfy the allow-list in `deny.toml` (`cargo deny --manifest-path src-tauri/Cargo.toml check licenses bans sources`), with zero copyleft/LGPL-only terms and zero non-crates.io git dependencies unless explicitly justified.
2. **Android NDK cross-compile & static-link hygiene.** Cross-building `cargo build --target aarch64-linux-android --lib` must succeed cleanly with NDK `clang`/`ar` and produce `libresonance_lib.so` whose `NEEDED` entries stay system-only (no `libc++_shared.so` surprise and zero undefined C++ ABI `_Z*` symbols, matching Ticket 59 / ADR-0005 item 10). C compilation (`cc` / `cmake`) must honour `AR_aarch64_linux_android` / `CC_aarch64_linux_android` in CI (`mobile.yml`) without requiring system-installed `libopus-dev` on Android.
3. **`symphonia` 0.5.5 `Decoder` interoperability.** Output is 48 kHz interleaved or planar `f32` via `AudioBufferRef`, integrating cleanly into `CodecRegistry::register_all` alongside existing `symphonia` codecs so container probing (`OggReader`, `MkvReader`) works without a separate playback pipeline.
4. **RFC 7845 fidelity (`pre_skip` head trimming and seeking).** `OpusHead` declares `pre_skip` (samples at 48 kHz to discard at stream start, typically 312 samples / 6.5 ms) plus channel mapping / output gain:
   - Total decoded frames on an Opus fixture must match the true source length once `pre_skip` priming frames are trimmed (analogous to MP3 delay/padding trimming and MP4 `edts`/`elst` priming in ADR-0005 item 3 & Ticket 47).
   - Seeking must decode and discard encoder warm-up / pre-roll samples cleanly so a monotonic-ramp seek test lands sample-accurately without clicks or timing drift (ADR-0005 items 7–8).
5. **Reproducible workspace checks.** `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --all`, `cargo audit`, and `scripts/check-core-is-shell-free.sh` must all stay green.

### 3. Lockstep capability advertisement (do not advertise early)

Adding `"opus"` to any capability constant or test is **strictly forbidden** until the compiling, tested decoder lands:

- `DECODED_FORMATS` (`src-tauri/core/src/audio/decode.rs`), `ENGINE_DECODED_FORMATS`, `FORMAT_LABELS`, `ADVERTISED` (`src/lib/services/formats.ts`), and the lockstep assertions in `src/lib/services/__tests__/formats.test.ts` MUST be modified in the **same changeset** as the compiled, unit-tested Opus decoder (including RFC 7845 `pre_skip` trimming and seek fidelity tests).
- Until that changeset lands, Opus remains absent from `DECODED_FORMATS` and `ENGINE_DECODED_FORMATS`, so existing server-transcode playback stays intact and the product never claims native Opus playback prematurely.

## Consequences

- **Positive** — Preserves `#![forbid(unsafe_code)]` in `resonance-core`, F-Droid licence compliance, and Android NDK static-linking invariants as explicit engineering gates rather than afterthoughts.
- **Positive** — Prevents capability drift: `resonance-opus-decoder` (`src-tauri/opus-decoder/`), `DECODED_FORMATS`, `ENGINE_DECODED_FORMATS`, and `formats.test.ts` switch from server transcoding to native stereo Opus decoding (48 kHz, with RFC 7845 `pre_skip` head trimming and explicit `>2ch` rejection back to server transcode fallback) in one lockstep Phase 1 pass.
- **Pure-Rust implementation (`resonance-opus-decoder`)** — Uses `symphonia` + pure-Rust Opus decoding wrapped behind `symphonia::core::codecs::Decoder`, avoiding C `cc`/`cmake` cross-compilation overhead and keeping `unsafe_code = "forbid"` intact in `resonance-core`.
- **Follow-up** — Run `cargo test --all` and `scripts/audio-fixtures.sh` in CI / a Rust-enabled environment to execute the Rust decoder and seek-fidelity tests end-to-end.
