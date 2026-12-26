# Resonance Native Android MVP

## Intent

Make the native-first path real. The Rust workspace under `native/` and the Android Compose shell become the canonical product path; the existing SvelteKit/Tauri app is frozen as a behavior reference until parity.

This batch delivers a working Android MVP walking skeleton and core offline-first playback features:

- Real UniFFI boundary and reproducible Android build loop
- Real versioned snapshot state in Android
- Server connect + paged library browsing
- Local and remote original-quality playback through Oboe + Media3
- Explicit seeking across local, range HTTP, and MP3 transcode
- Gapless preloading and queue controls
- ReplayGain, limiter, resampler, and Opus fidelity
- Offline downloads with offline-first playback
- Durable offline mutation outbox
- Simple EQ with route-based profiles

## Architectural Laws

- Core never owns UI, notifications, or OS audio lifecycle.
- Android owns Compose UI, permissions, Media3, Keystore, WorkManager, and Oboe stream lifecycle.
- Shared Rust owns domain truth, queue, SQLite WAL store, sync, decoding, DSP, and download/outbox state machines.
- Real-time audio pull uses the raw C ABI with zero heap allocation, locks, or syscalls.
- UI state arrives through immutable versioned snapshots; fast meters are read from atomic memory only while player UI is visible.
- Native shells call generated UniFFI types; no hand-mirrored snapshot DTOs or stringly typed state enums.
- Original quality is the default. MP3 transcode is an explicit bandwidth-saving mode with a real seek capability model.
- Every ticket must ship a verifiable end-to-end slice; no placeholder data presented as product behavior.

## Performance Gates

- Cached cold start to interactive: under 120 ms where measurable
- No audio underruns during scroll/sync playback
- No giant catalog lists loaded into Kotlin heap; keyset paging only
- Decoded image cache bounded and artwork downsampled to display dimensions
- P99 frame time target <= 8.3 ms on 120 Hz hardware

## Out of Scope For This Batch

- Apple SwiftUI shells (require macOS/Xcode verification)
- tvOS/watchOS/CarPlay/Android Auto
- Advanced 16-band parametric EQ and synced lyrics (V1 next batch)
- Live cross-device continuity relay (V1 next batch; OpenSubsonic playQueue baseline may be prepared later)

## Verification Baseline

The existing Rust workspace, Android Kotlin/CMake/APK build, and legacy `src-tauri` checks were verified before this batch. See `notes.md` for exact findings and toolchain constraints.
