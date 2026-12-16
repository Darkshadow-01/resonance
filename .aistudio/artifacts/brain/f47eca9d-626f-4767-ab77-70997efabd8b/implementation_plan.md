# Resonance — Phase 1: Audio Integrity, Metadata Truth & Unified Self-Hosted Search

Phase 1 eliminates silent audio failures and blind quality guessing while turning `Cmd/Ctrl+K` into an instant, multi-category self-hosted music spotlight—laying a strictly typed, lightweight Rust + TypeScript + Svelte foundation ahead of desktop packaging (Phase 2), mobile rescue (Phase 3), and casting/exclusive DAC output (Phase 4).

---

## User Review & Critical Decisions

> [!IMPORTANT]
> **Phase 1 Scope & Confirmed Choices**
> All four clarifying decisions from Turn 1 govern this blueprint and require no extra sign-off unless you want adjustments before execution begins.

- **Confirmed Decision 1 (Phase 1 Boundary)**: Deliver native Opus decoding, surround downmixing and codec fallbacks, OpenSubsonic hi-res metadata truth, network-aware streaming defaults, and the unified self-hosted search spotlight first. Cross-platform Windows/macOS installers (`Phase 2`), Android/iOS mobile recovery (`Phase 3`), and casting/auto sample-rate switching (`Phase 4`) stay cleanly sequenced behind these core fixes.
- **Confirmed Decision 2 (Unified Self-Hosted Search Menu)**: Upgrade the existing `Cmd/Ctrl+K` palette into a fast, multi-category spotlight querying **only** your synced local SQLite FTS5 index and active Navidrome/Subsonic server (Tracks, Albums, Artists, Playlists, and Commands)—zero YouTube, cloud catalogs, or external trackers.
- **Confirmed Decision 3 (Surround / Atmos / Unsupported Format Policy)**: Replace hard channel rejections with ITU-R BS.775 multi-channel-to-stereo downmixing inside the Rust engine, transparently request a stereo server transcode when a container/codec cannot be decoded locally (e.g., E-AC-3 Atmos or DSD), and label the exact transform inside the Signal Path readout.
- **Confirmed Decision 4 (Matt Pocock TypeScript Discipline)**: Roll out strict TypeScript invariants—branded domain IDs, discriminated unions with `assertNever` exhaustiveness, explicit `Result`/error state modeling, and zero unsafe type assertions—across every Phase 1 module cleanly without breaking untouched Phase 2–4 surfaces.

> [!NOTE]
> **Multi-Phase Roadmap Context**
> - **Phase 1 (This Plan)**: Audio fallbacks (Opus + >2ch downmix + codec transcode recovery), OpenSubsonic `bitDepth`/`samplingRate`/`channelCount` truth, Wi-Fi vs. cellular streaming rules, unified `Cmd/Ctrl+K` spotlight, Phase 1 TypeScript hardening, and docs/ADR updates.
> - **Phase 2 (Next)**: Signed Windows & macOS desktop builds, OS media-key/SMTC/Now Playing integration, navigation & Settings cleanup, Subsonic Jukebox mode.
> - **Phase 3**: Android credential persistence, Media3 background service, AAudio buffer stability, iOS device validation.
> - **Phase 4**: Exclusive DAC sample-rate switching, Chromecast/AirPlay/DLNA casting, i18n, and optional store convenience distribution.

---

## 1. Overview & Core Concept

- **What It Does**:
  1. **Zero-Dead-End Playback**: Decodes Opus natively in Rust without server-side MP3 double-compression, downmixes 5.1/7.1 PCM streams cleanly to stereo when output hardware is 2-channel, and automatically recovers with a clearly labeled server transcode when encountering proprietary spatial/unsupported codecs (such as Dolby E-AC-3 or DSD).
  2. **Honest Pre-Play Quality Metadata**: Syncs and stores exact bit depth, sampling rate, channel count, and file suffix from OpenSubsonic servers so track lists, album headers, and lossless smart filters reflect real file properties *before* playback starts.
  3. **Instant Self-Hosted Spotlight (`Cmd/Ctrl+K`)**: Combines app actions with instant, keyboard-first multi-section results across Artists, Albums, Tracks, and Playlists—allowing one-keystroke jump, play-now, play-next, or add-to-queue across large libraries.
  4. **Network-Aware Streaming Policy**: Separates unmetered/Wi-Fi bitrate behavior from metered/cellular caps so users never burn data or force pointless transcodes at home.
- **Target Audience**: Self-hosted music listeners on Navidrome/OpenSubsonic servers who want Apple Music-grade speed and polish with Roon-level technical honesty—completely private and lightweight.
- **Key Value**: Every track plays reliably, every audio badge tells the truth, and finding or queuing anything in a 50,000-track library takes two keystrokes.

---

## 2. User Experience & Visual Design

### Key User Flows

1. **Unified Spotlight Search (`Cmd/Ctrl+K`)**:
   - **Empty / Initial State**: Pressing `Cmd/Ctrl+K` (or clicking the search trigger) opens the centered translucent spotlight overlay immediately with focus inside the input. Below the input sit recent searches and top quick-navigation/playback commands.
   - **Typing a Query (< 50ms Local FTS5 + Debounced Server Merge)**: As the user types, results stream cleanly into grouped sections: **Top Match**, **Tracks**, **Albums**, **Artists**, **Playlists**, and **Commands**, plus subtle quick-filter chips (`All`, `Tracks`, `Albums`, `Artists`, `Playlists`, `Lossless`, `Downloaded`) that act as real interactive filter buttons.
   - **Keyboard-First Actions**: `↑`/`↓` moves seamlessly across groups; `Enter` executes the primary action (plays track/album or opens artist/playlist or runs command); `Shift+Enter` or inline action buttons append to **Play Next** or **Add to Queue** without leaving the current page.
   - **Zero-Result / Offline State**: Displays a clean empty notice with a one-click pivot to switch to downloaded-only results when offline.

2. **Pre-Play Audio Metadata & Honest Signal Path**:
   - **Album & Search Rows**: Tracks and albums display clean, unboxed inline typographic metadata (e.g., `FLAC · 24-bit/96 kHz` or `5.1 FLAC · 24-bit/48 kHz`) using tabular monospace figures rather than cluttered pill capsules.
   - **During Playback**: Clicking the Signal Path indicator opens the `SignalPathPopover` showing three deterministic stages:
     - **Source**: Exact decoded or server-reported container, bit depth, rate, and channels (e.g., `FLAC · 24-bit/96 kHz · 5.1 Surround` or `Opus · 48 kHz · Stereo`).
     - **Processing**: Exact DSP applied—ITU Stereo Downmix, ReplayGain (`-4.2 dB`), 10-band EQ, Sinc Resampler, or Bit-Exact Passthrough.
     - **Output**: Device mode (`Shared OS Mixer · 48 kHz`) or transparent fallback notice (`Server stereo transcode · Unsupported E-AC-3 spatial codec`).

3. **Network-Aware Quality Control**:
   - Users choose distinct presets for **Unmetered / Wi-Fi** (default: Original / Lossless) and **Metered / Cellular** (e.g., `Opus / MP3 Cap`), with immediate visual confirmation in the Signal Path readout when a cap triggers transcoding.

### Visual Identity & Theme

- **Aesthetic Direction**: Warm, heirloom hi-fi component sanctuary—dark brushed charcoal surfaces paired with vacuum-tube amber illumination and editorial typography.
- **Color Palette & Mood**:
  - **60% Canvas**: Warm Charcoal (`#141210`) preventing OLED smear, stepped across Structural Surfaces (`#1C1A17`, `#252220`, `#2E2A26`).
  - **30% Hairlines & Muted Text**: Linen Cream (`#F0EDE8`) primary text, Muted Warm Gray (`#9A9490`) secondary text, subtle `1px` structural borders (`rgba(255, 255, 255, 0.08)`).
  - **10% Focused Accents**: Tube Amber (`#E8A43A`) reserved strictly for primary actions, active focus states, and active selections; Studio Teal (`#5B9A8B`) strictly for verified lossless/hi-res/offline completion readouts.
- **Typography & Hierarchy**:
  - **Display / Headings**: `Instrument Serif` for calm editorial section warmth.
  - **UI & Lists**: `DM Sans` (`14px` standard row text, single-line truncation, zero synthetic bolding).
  - **Technical Audio Specs & Shortcuts**: `JetBrains Mono` with `font-variant-numeric: tabular-nums` so bitrates, sample rates, and `⌘K` / `↵` key hints align cleanly.
- **Component & Spatial Restraint**:
  - Single-elevation spotlight dialog (`glass-strong` surface over `.scrim` backdrop) with hairline row separators rather than nested bordered cards.
  - Zero decorative status dots, zero code-comment headers (`//`), and zero static pill badges on metadata readouts (unboxed typographic separators `·` only; pill/segmented shapes strictly reserved for clickable filter controls).
  - Motion budget $\le 180\text{ms}$ using compositor-only transforms/opacity, honoring `prefers-reduced-motion` and `Reduce transparency`.

---

## 3. Key Product Decisions & Trade-Offs

- **Decision 1 — Isolated Safe Opus Decoder Crate Outside Domain Core**
  - *Chosen Approach*: Keep `resonance-core` strictly `#![forbid(unsafe_code)]` while wrapping an audited, OSI/F-Droid-clean `libopus` binding inside an isolated workspace decoder crate that implements `symphonia`'s `Decoder` trait, honoring `ADR-0013` lockstep capability advertisement (`"opus"` enabled in Rust, TypeScript, and landing specs atomically).
  - *Why*: Eliminates double-lossy server transcoding for Opus libraries and preserves memory-safety boundaries and future Android NDK static-linking compatibility.
  - *Alternatives Considered*: Putting `unsafe` FFI directly inside the domain core (violates core safety boundary) or leaving Opus server-transcoded (wastes bandwidth and CPU).

- **Decision 2 — Deterministic Surround Downmix + Stereo Transcode Fallback (Instead of Guessing or Fake Atmos)**
  - *Chosen Approach*: Implement layout-aware ITU-R BS.775 downmixing (`5.1 / 7.1 -> 2.0`, attenuating center/surround channels by `-3 dB` and preventing clipping) inside the Rust channel mixer when decoding surround PCM/FLAC/AAC/Opus to stereo hardware. When the stream codec itself has no open decoder (e.g., E-AC-3 JOC / AC-4 Atmos or DSD), fall back transparently to a server stereo transcode (`maxBitRate` or stereo target) with a crisp non-fatal toast and Signal Path stage note.
  - *Why*: Guarantees zero silent crashes on mixed-format libraries without promising fake spatial virtualization that Linux and Navidrome cannot physically deliver.
  - *Alternatives Considered*: Keeping `Unsupported` errors (breaks playback) or building an unlicensed spatial renderer (unrealistic legal/engineering dead end).

- **Decision 3 — Unified Spotlight over Dual Search Surfaces**
  - *Chosen Approach*: Upgrade the existing `Cmd/Ctrl+K` Command Palette into a hybrid Music + Command Spotlight backed by a fast local SQLite query command (plus optional online merge), while keeping the dedicated Search route for deep faceted browsing.
  - *Why*: Matches Discord/BitCord-style instant multi-category switching via keyboard without forcing users to leave their current album or queue view.
  - *Alternatives Considered*: Maintaining commands-only `Cmd/Ctrl+K` (wastes the fastest shortcut in the app) or building a second competing search modal (creates shortcut conflicts).

- **Decision 4 — Matt Pocock TypeScript Architecture & Incremental Enforcement**
  - *Chosen Approach*: Apply high-signal type safety patterns across Phase 1 TypeScript boundaries:
    - **Branded IDs**: Distinct nominal types (`TrackId`, `AlbumId`, `ArtistId`, `PlaylistId`, `ServerId`) so IDs cannot be swapped accidentally across queries or queue actions.
    - **Discriminated Unions + `assertNever`**: Model Spotlight result items (`track | album | artist | playlist | command`), Audio Signal Path states (`passthrough | downmixed | resampled | transcoded | unavailable`), and Playback Error categories as closed tagged unions checked exhaustively at compile time.
    - **Single-Source Schema Truth & Zero `as` Casting**: Validate IPC/API payloads cleanly at service boundaries rather than scattering optional fields or unsafe assertions.
  - *Why*: Eliminates whole classes of runtime UI bugs and undefined-state renders while letting Phases 2–4 adopt the exact same conventions cleanly.

- **Decision 5 — Clean Code Audit & Documentation Synchronization**
  - *Chosen Approach*: After Phase 1 features pass automated verification, decompose overloaded helper logic, remove dead legacy references, reconcile stale audit docs, and update ADRs (`ADR-0013`, `DESIGN.md`, developer docs) so codebase reality and docs match 1:1.

---

## 4. Technical Architecture & Data Strategy

### System Architecture & Data Flow

```
┌────────────────────────────────────────────────────────────────────────────┐
│                   Self-Hosted Navidrome / OpenSubsonic                     │
│  • Child metadata: bitDepth, samplingRate, channelCount, suffix            │
│  • Stream endpoint: format=raw (FLAC/ALAC/Opus/AAC) OR format=mp3/opus     │
└───────────────────────────────┬────────────────────────────────────────────┘
                                │ HTTPS / LAN Sync & Stream
                                ▼
┌────────────────────────────────────────────────────────────────────────────┐
│                Rust Domain Core (`#!forbid(unsafe_code)`)                  │
│                                                                            │
│  Sync Engine & SQLite FTS5             Audio Engine Pipeline               │
│  ┌──────────────────────────┐          ┌────────────────────────────────┐  │
│  │ • Persist bit_depth,     │          │ Decoder Registry               │  │
│  │   sampling_rate,         │          │ • Symphonia (FLAC/ALAC/AAC/MP3)│  │
│  │   channel_count, suffix  │          │ • Isolated Safe Opus Crate     │  │
│  │ • Multi-entity Spotlight │          └───────────────┬────────────────┘  │
│  │   FTS5 Query (top N/type)│                          ▼                   │
│  └────────────┬─────────────┘          ┌────────────────────────────────┐  │
│               │                        │ Channel Mixer (ITU BS.775)     │  │
│               │                        │ • 1↔2 unity/avg                │  │
│               │                        │ • 5.1/7.1 → 2.0 downmix        │  │
│               │                        │ • Unsupported codec → transcode│  │
│               │                        └───────────────┬────────────────┘  │
│               │                                        ▼                   │
│               │                        ┌────────────────────────────────┐  │
│               │                        │ Resampler + 10-Band EQ + RG    │  │
│               │                        │ • Emits exact SignalState DTO  │  │
│               │                        └───────────────┬────────────────┘  │
└───────────────┼────────────────────────────────────────┼───────────────────┘
                │ Typed Tauri IPC + Web Shim Boundary    │
                ▼                                        ▼
┌────────────────────────────────────────────────────────────────────────────┐
│              Svelte 5 + Strict TypeScript Frontend Layer                   │
│                                                                            │
│  ┌──────────────────────────────┐    ┌──────────────────────────────────┐  │
│  │ Strictly Typed Services      │    │ UI Surfaces (`DESIGN.md` Tokens) │  │
│  │ • Branded IDs & Discriminated│───▶│ • Unified `Cmd/Ctrl+K` Spotlight │  │
│  │   Unions (`assertNever`)     │    │ • Honest Pre-Play Quality Labels │  │
│  │ • Network Quality Resolver   │    │ • Enhanced `SignalPathPopover`   │  │
│  └──────────────────────────────┘    └──────────────────────────────────┘  │
└────────────────────────────────────────────────────────────────────────────┘
```

### Data Model & State Entities

- **Track Audio Metadata (SQLite + Typed DTO)**: Extends synced track records cleanly with nullable `bit_depth`, `sampling_rate`, `channel_count`, and normalized `codec_suffix` columns via idempotent schema migration, preserving backward compatibility for existing databases.
- **Spotlight Search Union (TypeScript)**:
  - `SpotlightEntry` discriminated by `kind: 'track' | 'album' | 'artist' | 'playlist' | 'command'`, carrying typed payloads, active-filter scoping (`all` or category/quality), and distinct primary (`open` / `play`) vs. secondary (`playNext` / `addToQueue`) keyboard actions.
- **Audio Signal State (Rust → TypeScript Union)**:
  - `AudioPipelineReport` captures decoded source specs, channel transform (`passthrough | monoToStereo | stereoToMono | surroundDownmix`), resampling delta, EQ/ReplayGain status, and fallback reason (`none | codecUnsupported | bandwidthCap`) so the UI never infers DSP behavior from stale assumptions.
- **Network Streaming Profile**:
  - Separates `wifiMaxBitRate` (default `0` = raw/original) from `meteredMaxBitRate` (configurable cap, e.g., `192` or `320` kbps), resolved dynamically via connection state before minting stream URLs.

### Interactive Component & State Mapping

- **Spotlight Input & Scope Filter**:
  - Typing triggers immediate debounced/cancelled FTS5 + playlist + command lookup (race-guarded by monotonic query generation ID so slow responses never overwrite newer keystrokes).
  - Clicking category/facet pills scopes the result list smoothly without resetting keyboard highlight invariants.
  - Selecting a track plays immediately (or queues next via `Shift+Enter`/action button) and updates recent search history without losing route state.
- **Playback Fallback State Machine**:
  - When opening a track stream fails due to an unsupported codec or surround layout mismatch, the player controller requests a stereo transcode URL automatically once per track (`retryCount` bounded to 1 to avoid infinite retry loops), surfaces an explicit fallback tag inside `SignalPathPopover`, and displays a clean non-blocking status toast only on true fallback or unrecoverable failure.
- **Pre-Play Quality & Smart Filter Evaluation**:
  - Album tracks, Downloads rows, Search rows, and the SQLite `losslessOnly` Smart Filter evaluate real synced `codec_suffix` + `bit_depth` + `sampling_rate` + `channel_count` metadata rather than relying solely on file path extensions.

### Verification & Cleanliness Gate (End of Phase 1)

- Lockstep Rust/TypeScript/format capability tests pass (`cargo test --all`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo fmt --check`, `cargo deny check`, `svelte-check`, `vitest`, `eslint`).
- Full Phase 1 readability review, dead-code sweep, ADR/architecture documentation sync, and browser/runtime verification before requesting Phase 2 planning.
