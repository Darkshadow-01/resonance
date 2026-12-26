# Audit Notes (Baseline Context)

## Confirmed Gaps

- `resonance-ffi` generates UDL scaffolding in `build.rs` but never includes it; `nm -D` on the Android `.so` found zero `uniffi_resonance_*` symbols.
- UDL declares `ResonanceCore` and `Ffi*` records/enums, while Rust exposes `ResonanceCoreFacade` and differently named snapshot/seek types. Generated Kotlin bindings therefore cannot work at runtime.
- Android `CoreClient` is TODO stubs; local state pretends controls work. `LibraryFeature` renders 12 placeholder cards. `EqFeature` slider is local-only. `PlatformServices` has TODOs.
- `ResonanceAudioNative.start()` is never called by the app. `ResonanceMediaService` uses placeholder media items.
- Native core TODOs: gapless `NeedGaplessNext`, Rubato resampler engagement, transcode seek restart, Opus decoder adapter, continuity relay calls. `next_track`/`previous_track` are not implemented in the Rust facade despite being in the UDL.
- `native/scripts/build_android.sh` requires missing `cargo-ndk`; manual NDK clang cross-build works for `aarch64-linux-android` and `x86_64-linux-android`.
- No Gradle wrapper in `native/platforms/android`; system Gradle 8.9 works. `gradle.properties` requires `android.useAndroidX=true`.
- Emulator AVD `openmirror-api34` exists but was not booted during audit.
- `ktlint` and `swiftformat` are absent; UniFFI generation still succeeds with warnings.

## Useful Commands

- `cd native && cargo test --workspace --locked`
- `cd native && cargo clippy --workspace --all-targets --locked -- -D warnings`
- NDK root: `$HOME/Android/Sdk/ndk/27.1.12297006`
- Android SDK root: `$HOME/Android/Sdk`
- Rust Android targets installed: `aarch64-linux-android`, `x86_64-linux-android`
- Android `ANDROID_HOME="$HOME/Android/Sdk" gradle -p native/platforms/android :app:assembleDebug --no-daemon --console=plain`

## Constraints

- Preserve existing user work and uncommitted frontend/native files; baseline is committed on the integration branch.
- Do not break the legacy SvelteKit/Tauri app; it remains a reference. Avoid touching its files unless a ticket explicitly requires it.
- Follow workspace lints: no `unsafe` outside isolated C ABI/ring buffer boundaries, no panics/unwraps in production Rust paths, clippy `-D warnings`.
- Tests are expected for non-trivial logic (Rust unit/integration tests, Android instrumentation/unit as appropriate).
