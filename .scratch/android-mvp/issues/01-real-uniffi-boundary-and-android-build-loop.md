# 01: Real UniFFI boundary and Android build loop

**What to build:** The Android app can be built and installed from a clean checkout and can construct a real Rust core through generated Kotlin bindings on the emulator.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent


- [ ] The Rust facade exports a real typed UniFFI object matching the generated Kotlin bindings; the broken UDL scaffolding path is removed or fully reconciled so no drift is possible.
- [ ] A build script produces arm64-v8a and x86_64 Rust shared libraries using the installed Android NDK without requiring `cargo-ndk`, generates Kotlin UniFFI bindings, stages native libraries, and works with the Gradle wrapper.
- [ ] `gradlew` is available in the Android project and `assembleDebug` succeeds.
- [ ] An instrumentation smoke test boots the app/core on `openmirror-api34`, constructs the real core, calls a real snapshot/version API, and fails if UniFFI native symbols are missing.
- [ ] Native workspace tests and clippy pass; no placeholder-only FFI smoke test remains.
