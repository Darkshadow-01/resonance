# Resonance — Phase 3: Mobile & Android Rescue, Background Playback, Buffer Stability & Per-Device Acoustic Profiles

Phase 3 rescues Resonance's mobile experience by giving Android cold-start-proof encrypted credentials, real Media3 background playback with lockscreen/headphone/widget controls, and measurable AAudio buffer health—while elevating everyday listening across mobile and desktop with per-output-device EQ profiles and thumb-first touch ergonomics.

---

## User Review & Critical Decisions

> [!IMPORTANT]
> **Phase 3 Scope & Hardware Verification Boundary (Review Before Implementation)**
> Phase 3 focuses on making mobile playback reliable, private, and touch-ergonomic while preserving desktop parity. Please review and approve these four decisions—or reply with adjustments—before execution begins.

- **Decision Gate 1 — Android Persistent Keystore Without Breaking Desktop Pinning (Recommended Default: Android Keystore + EncryptedSharedPreferences Bridge)**:
  - Keep desktop OS keyring behavior untouched behind the audited and exact-pinned secure-storage crate (`ADR-0010`). On Android—where the upstream plugin currently fails to persist across cold starts (`Ticket 49`)—implement an F-Droid-clean Kotlin credential bridge backed by Android Keystore (`AES-256-GCM`) and Jetpack Security `EncryptedSharedPreferences` (`androidx.security:security-crypto`, Apache-2.0, zero Play Services), preserving strict fail-closed semantics (never falling back to plaintext storage).
- **Decision Gate 2 — Android Media3 Foreground Service & Plugin Retirement Order (Recommended Default: Adapter-Over-Core First, Retire Webview Native Audio Last)**:
  - Implement `ADR-0006` steps `e-2` through `e-7`: build a Media3 `Player` adapter in Kotlin bridged to the Rust audio engine, wire foreground `MediaSessionService` notification artwork (`cover://`), Bluetooth/lockscreen/car transport controls, Audio Focus duck/pause + becoming-noisy headphone-unplug behavior, and a two-size Amber-canon Home Screen Widget. Keep the legacy webview audio plugin switchable behind a verified controller guard until Media3 background playback passes device verification (`ADR-0009`).
- **Decision Gate 3 — AAudio Underrun Telemetry, Buffer Guard & Per-Device EQ Profiles (Recommended Default: Shared Core Telemetry + Automatic Device EQ Rules)**:
  - Surface ring-buffer fill levels, underrun counters, and selectable buffer margins (`Standard` vs `High Stability` for Bluetooth/mobile AAudio) inside `SignalPathPopover` (`Ticket 51`), and let `AcousticStore` / `AcousticComfortPopover` automatically save and recall distinct 10-band EQ + preamp profiles per audio output device ID.
- **Decision Gate 4 — Honest ADR-0009 & iOS Posture (Recommended Default: Code-Complete & Test-Verified Now, Hardware Claim Gated)**:
  - Because this workspace environment does not include Android physical hardware or Xcode runners, all Kotlin/Rust/TypeScript bridges, credential fail-closed suites, mobile touch viewports, and headless E2E checks will be verified strictly by automated tests and mobile CI compilation, while keeping public docs (`ADR-0009` claim guards) honest as `"Android in the works"` until physical-device criteria 1–4 are measured on hardware.

> [!NOTE]
> **Multi-Phase Roadmap Context**
> - **Phase 1 (Complete)**: Native stereo Opus decoding, ITU-R BS.775-3 surround downmix, network bitrate caps, OpenSubsonic hi-res metadata truth, unified `Cmd/Ctrl+K` Spotlight.
> - **Phase 2 (Complete)**: Windows/macOS packaging & CI, Windows SMTC + macOS Now Playing controls, modular Settings & unified Navigation shell, Subsonic Jukebox mode.
> - **Phase 3 (This Plan)**: Android persistent encrypted keystore, Media3 foreground service + notification + audio focus + widget, AAudio/engine underrun telemetry & buffer stability, per-output-device EQ profiles, mobile touch ergonomics, Phase 3 strict TypeScript rollout, and honest doc sync.
> - **Phase 4 (Next)**: Automatic DAC sample-rate switching (`ADR-0012` Stage A), Chromecast/AirPlay/DLNA casting, multi-language localization (`i18n`), iOS physical-device validation, and final beta distribution polish.

---

## 1. Overview & Core Concept

- **What It Does**:
  1. **Sessions That Survive Cold Starts on Android**: Users sign in once on Android and stay authenticated across app kills, reboots, and offline launches, with cryptographic storage tied to the device Keystore and zero cleartext fallback.
  2. **True Background & Lockscreen Playback**: Minimizing Resonance, locking the phone, unplugging wired headphones, taking a phone call, or pressing Bluetooth/car steering-wheel buttons works seamlessly through a foreground Media3 `MediaSessionService` driving the shared Rust engine, paired with a compact Home Screen Widget.
  3. **Measurable Glitch-Free Audio Output**: AAudio and desktop audio callbacks report live buffer headroom and underrun counts into the Signal Path readout, allowing listeners on unstable Bluetooth links or mobile chips to engage a higher-headroom buffer profile cleanly.
  4. **Per-Device Acoustic Memory & Thumb-First Mobile UX**: Switching from open-back desktop headphones to Bluetooth earbuds automatically recalls the EQ profile saved for that device, while mobile views keep primary transport and navigation actions comfortably inside the lower thumb zone without crowding the screen.
- **Target Audience**: Self-hosted listeners using Resonance across Android phones, tablets, and multi-device desktop setups who demand Apple Music-grade background reliability and Nori-caliber per-device audio intelligence without proprietary tracking SDKs.
- **Key Value**: Turns Android from an ephemeral foreground-only preview into a dependable daily driver while making desktop and mobile output switching noticeably smarter.

---

## 2. User Experience & Visual Design

### Key User Flows

1. **Android Cold-Start & Multi-Server Login Flow**:
   - User authenticates with their Navidrome/OpenSubsonic server once on Android, force-closes the app, and reopens it.
   - The Kotlin credential vault unlocks via Android Keystore, restores the server list and active session immediately, and surfaces the synced offline library without re-prompting for a password.
   - If the hardware keystore is unavailable or corrupted, the app fails closed with clear recovery copy—never silently wiping saved server entries or reverting to cleartext preferences.

2. **Background Playback, Audio Focus & Home Screen Widget Flow**:
   - Starting playback on Android launches the `mediaPlayback` foreground service and posts a styled media notification displaying cached album artwork, track/artist metadata, seek scrubbing, and Play/Pause/Previous/Next controls.
   - Unplugging headphones (`ACTION_AUDIO_BECOMING_NOISY`) pauses playback immediately; brief navigation prompts duck volume cleanly and restore level afterward; incoming calls pause and resume cleanly when audio focus returns.
   - Tapping the Home Screen Widget (compact art + play/pause, or expanded track title + transport controls) toggles or opens the active session cleanly.

3. **Mobile Thumb-Zone Navigation & Touch Gestures**:
   - On phone viewports (`390×844` baseline), fixed bottom chrome stays strictly compact (`<= 15%` aggregate height cap across bottom navigation and mini-player dock), leaving `>= 85%` of screen height open for scrollable albums, playlists, and track rows.
   - Interactive transport buttons, track quick-actions, and queue handles enforce `>= 44×44 px` touch hitboxes.
   - Opening the full-screen `NowPlaying` surface reveals clean one-handed scrubbers, lyrics toggle, queue drawer, and swipe-down dismissal.

4. **Per-Device EQ & Buffer Stability Flow**:
   - Opening `AcousticComfortPopover` or `Settings → Playback & Output` displays the currently active audio device (`Built-in Speakers`, `USB DAC`, `WH-1000XM5`) alongside an unobtrusive **"Auto-profile per device"** toggle and **Buffer Margin** selector (`Standard` / `High Stability`).
   - Adjusting a band or preset saves cleanly for that specific output device ID; switching hardware later applies that device's saved EQ + preamp automatically and shows a quiet confirmation in Signal Path.

### Visual Identity & Theme

- **Aesthetic Direction**: Warm, heirloom hi-fi sanctuary (`DESIGN.md` v3) unified with thumb-first mobile ergonomics—tactile surfaces without neon glow or glass bloat.
- **Color Palette & Tokens**:
  - **60% Neutral Canvas**: Warm Charcoal (`--background` / `--bg`: `#141210`) preventing OLED smear, paired with flat single-elevation surfaces (`--color-surface-1..3`).
  - **30% Structural Borders & Text**: Linen Cream (`--text-primary`), muted warm grays (`--text-secondary`, `--text-tertiary`), and `1px` structural hairlines (`--border`)—avoiding nested cards-inside-cards and thick left accent borders.
  - **10% Focused Accents**: Tube Amber (`--accent`: `#E8A43A`) for active Play CTAs, bottom-tab active indicators, Home Screen Widget primary accent, and active device EQ switches; Studio Teal strictly for verified lossless, offline-downloaded, and Jukebox/buffer-nominal states.
- **Typography & Tabular Discipline**:
  - `Instrument Serif` (`text-wrap: balance`) for editorial page headers, `DM Sans` (`14px+` floor on mobile/desktop UI labels for outdoor legibility) for rows and controls, and `JetBrains Mono` with `tabular-nums` for sample rates, underrun counters, dB offsets, and scrub timestamps.
- **Anti-Slop & Mobile Chrome Governance**:
  - Metadata remains unboxed inline text with `·` separators (zero static pill badges on cards or bitrate tags); segmented pills are strictly reserved for clickable filters/selectors (`Standard | High Stability`).
  - Aggregate sticky header/footer/player height on mobile (`390×844`) stays strictly under `126px` (`<= 15%`), motion settles within `180ms` using compositor-only transforms/opacity, and every reduced-motion preference is respected.

---

## 3. Key Product Decisions & Trade-Offs

- **Decision 1 — In-Repo Android Keystore Vault Rather Than Replacing Desktop Pinning**:
  - *Chosen Approach*: Keep `tauri-plugin-secure-storage` pinned at `=1.5.0` on desktop (`ADR-0010`) and route Android credential storage cleanly through a native Kotlin Android Keystore + `EncryptedSharedPreferences` command bridge inside the app's existing security plugin boundary.
  - *Why*: Desktop keychain integration across Linux Secret Service, macOS Keychain, and Windows Credential Manager is already audited and working; touching desktop credentials risks regressions while Android needs a Jetpack Security fix specifically.
  - *Alternatives Considered*: Replacing the desktop crate globally (unnecessary churn violating `ADR-0010` stability) or storing Android tokens in SQLite/localStorage (unacceptable plaintext credential exposure).

- **Decision 2 — Media3 as Session Adapter Over Rust Core (Not ExoPlayer Decode)**:
  - *Chosen Approach*: Keep all audio decoding, DSP, ReplayGain, 10-band EQ, Opus decoding, and ITU downmixing inside `resonance-core` (`#!forbid(unsafe_code)`), using Android `androidx.media3:media3-session` strictly as the foreground service, notification, lockscreen, Audio Focus, and widget contract backed by commands to the Rust engine.
  - *Why*: Guarantees identical playback behavior, Signal Path honesty, and DSP curves across Linux, Windows, macOS, and Android while remaining 100% Apache-2.0 / F-Droid-clean with zero proprietary Play Services dependencies.
  - *Alternatives Considered*: Running ExoPlayer on Android (splits audio feature parity and breaks Opus/EQ/ReplayGain consistency) or keeping playback trapped in the WebView (impossible background survival).

- **Decision 3 — Controller Transition Behind Runtime Session Verification**:
  - *Chosen Approach*: Keep `AudioController` modeled as a strict Matt Pocock discriminated union (`engine | media3_android | native_legacy | html`), defaulting Android to the Media3 + Rust controller only when the native session bridge initializes cleanly, with structured telemetry and a clean rollback flag until physical-device passes complete.
  - *Why*: Follows `ADR-0006` and `ADR-0009` to the letter—no single-point failure can strand mobile playback while hardware testing proceeds.

- **Decision 4 — Keyed Per-Device EQ Rules Using Canonical Normalized Device IDs**:
  - *Chosen Approach*: Reuse the deterministic `<host>:<normalized_name>` device IDs introduced in Phase 1/2 to store optional per-device EQ + preamp presets locally and via Rust command state, falling back smoothly to the user's global profile for unrecognized devices.
  - *Why*: Zero extra hardware probes needed; works seamlessly across USB DACs, Bluetooth headsets, and built-in laptop/phone speakers without overwriting manual global presets.

- **Decision 5 — Strict Matt Pocock TypeScript & Clean Codebase Review at Phase End**:
  - *Chosen Approach*: Model Phase 3 boundaries—credential bridge outcomes (`VaultReadState`), Media3 session lifecycle (`MediaSessionState`), engine buffer health (`BufferStabilityProfile` + underrun telemetry), and per-device EQ bindings (`DeviceEqMapping`)—using branded IDs, closed discriminated unions, exhaustive `assertNever` checks, and `sanitizeErrorMessage` redaction, followed by a dead-code/readability sweep and doc sync (`ADR-0006`, `ADR-0009`, `03-feature-matrix.md`, `CHANGELOG.md`).

---

## 4. Technical Architecture & Data Strategy

### Architecture & Component Diagram

```
┌────────────────────────────────────────────────────────────────────────────┐
│                  Android OS Platform Services (F-Droid Clean)              │
│                                                                            │
│  ┌───────────────────────────────┐    ┌──────────────────────────────────┐ │
│  │ Android Keystore + Jetpack    │    │ Media3 Foreground Service        │ │
│  │ EncryptedSharedPreferences    │    │ • MediaSession + Notification    │ │
│  │ • AES-256-GCM key wrapping    │    │ • Audio Focus & Becoming-Noisy   │ │
│  │ • Fail-closed read/write API  │    │ • Lockscreen/BT/Car + Widget     │ │
│  └──────────────┬────────────────┘    └────────────────┬─────────────────┘ │
└─────────────────┼──────────────────────────────────────┼───────────────────┘
                  │ Tauri Plugin / JNI Bridge            │ Player Adapter
                  ▼                                      ▼
┌────────────────────────────────────────────────────────────────────────────┐
│                Rust Domain Core (`#!forbid(unsafe_code)`)                  │
│                                                                            │
│  ┌──────────────────────────────┐     ┌──────────────────────────────────┐ │
│  │ Auth & Credential Boundary   │     │ Audio Engine Pipeline (`cpal`)   │ │
│  │ • Shared desktop keyring     │     │ • Ring-buffer fill & underruns   │ │
│  │ • Android vault routing      │     │ • Standard vs High-Stability buf │ │
│  │ • Zero raw secret logging    │     │ • Emits `BufferHealth` telemetry │ │
│  └──────────────┬───────────────┘     └────────────────┬─────────────────┘ │
└─────────────────┼──────────────────────────────────────┼───────────────────┘
                  │ Typed Tauri IPC + Web Shim Boundary  │
                  ▼                                      ▼
┌────────────────────────────────────────────────────────────────────────────┐
│              Svelte 5 + Strict TypeScript Frontend Layer                   │
│                                                                            │
│  ┌──────────────────────────────┐     ┌──────────────────────────────────┐ │
│  │ Strict Stores & Services     │     │ Mobile & Acoustic UI Surfaces    │ │
│  │ • AuthVaultResult union      │────▶│ • Touch-44px BottomNav + MiniBar │ │
│  │ • Controller & Buffer unions │     │ • Swipeable Full-Screen Player   │ │
│  │ • Per-device EQ profile map  │     │ • Device EQ + Buffer Health UI   │ │
│  └──────────────────────────────┘     └──────────────────────────────────┘ │
└────────────────────────────────────────────────────────────────────────────┘
```

### Data Model & State Entities

- **Credential Vault Outcome (`AuthVaultRead` Union)**:
  - Tagged result distinguishing `{ status: 'absent' } | { status: 'ok'; servers: StoredServer[] } | { status: 'malformed' } | { status: 'locked_or_unavailable' }`, ensuring Android keystore errors fail closed identically to desktop keychains without ever mimicking an empty server list.
- **Media3 Session Snapshot (`AndroidSessionState`)**:
  - Mirrors `resonance-core` playback status (`idle | buffering | playing | paused | error`), active `TrackId`, duration/position ms, artwork cache URI (`cover://`), and capability flags (`canSeek`, `canSkipNext`, `canSkipPrevious`) into the Kotlin `Player` adapter.
- **Engine Buffer & Underrun Telemetry (`BufferHealthSnapshot`)**:
  - `profile: 'standard' | 'high_stability'`, `ringCapacityFrames: number`, `ringOccupancyPct: number`, `underrunCount: number`, and `streamErrorCount: number` reported with low-frequency status ticks—zero noisy polling when paused.
- **Per-Device EQ Binding (`DeviceEqProfile`)**:
  - Maps canonical normalized `AudioDeviceId` (branded string) to `{ deviceLabel: string; autoApply: boolean; profile: EqProfileDto; preampDb: number; clipGuard: boolean }`, persisted cleanly across reloads.

### Interactive Component & State Mapping

- **Authentication Bootstrap (Android & Desktop)**:
  - On startup, auth initialization invokes the platform-appropriate credential backend; on Android, reads/writes flow through Android Keystore-backed `EncryptedSharedPreferences`. On failure, UI displays an actionable locked-storage prompt without erasing state.
- **Android Playback & Focus Lifecycle**:
  - Issuing `play` starts the Media3 foreground service, acquires audio focus, and starts `resonance-core` AAudio playback; `onAudioFocusChange` pauses/ducks cleanly and mirrors the updated state back to Svelte stores via typed session events so play/pause icons never desync.
- **Per-Device EQ Auto-Switch**:
  - Whenever `AcousticStore` detects an active device change (via startup or explicit output selection), it resolves whether auto-profile mode is enabled and whether a saved curve exists for that `AudioDeviceId`; if found, it applies bands + preamp atomically to the Rust EQ pipeline and updates `AcousticComfortPopover`.
- **Mobile Viewport & Gesture Ergonomics**:
  - On narrow touch viewports (`<= 767px`), `BottomNav` and the mobile `NowPlaying` dock adjust height and spacing so combined sticky overlays stay under `15%` of viewport height, every action meets `>= 44px` hitbox targets, and full-screen `NowPlaying` supports smooth drag-down dismissal respecting `prefers-reduced-motion`.

### Verification & Documentation Plan (End of Phase 3)

- **Automated Verification**: `prettier --check`, `svelte-check`, `eslint` (zero warnings/errors), full Vitest suite (covering Android bridge fallback/fail-closed logic, `BufferHealth` & `DeviceEqProfile` unions with `assertNever`, mobile sticky-height/touch assertions, and `docs-claims.test.ts`), production `vite build`, and live headless Chromium (`playwright-cli`) mobile (`390×844`) + desktop (`1440×900`) visual/interactive audits.
- **Mobile & Rust Build Hygiene**: Verify workspace lints/manifests and document clearly which Kotlin/Android NDK runtime behaviors require physical device execution on the Android CI/hardware target per `ADR-0009`.
- **Documentation Sync**: Update `ADR-0006` status notes, `ADR-0009` readiness table (honestly keeping physical-device verification gated until measured on hardware), `03-feature-matrix.md`, `TRD.md`, and `CHANGELOG.md`.
