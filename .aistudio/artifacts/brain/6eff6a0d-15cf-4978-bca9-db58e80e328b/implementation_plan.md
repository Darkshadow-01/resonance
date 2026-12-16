# Resonance — Phase 2: Cross-Platform Desktop Builds, Native Media Controls, Navigation/Settings Overhaul & Subsonic Jukebox

Phase 2 transforms Resonance from a Linux-only desktop release into a true cross-platform desktop client across Linux, macOS, and Windows—pairing signed multi-OS release pipelines and native OS transport controls (Windows SMTC, macOS Now Playing, Linux MPRIS) with a modular, scannable Settings and Navigation shell plus first-class Subsonic Jukebox remote control.

---

## User Review & Critical Decisions

> [!IMPORTANT]
> **Phase 2 Scope & Recommended Defaults (Review Before Implementation)**
> Phase 2 delivers four high-impact desktop and UX upgrades while keeping mobile deep-rescue (`Phase 3`) and exclusive DAC/Chromecast/AirPlay casting (`Phase 4`) cleanly separated. Please review and approve—or reply with adjustments—before execution begins.

- **Decision Gate 1 — Signed Desktop Matrix & Updater Targets (Recommended Default: Multi-OS Release Matrix)**:
  - Expand the desktop build configuration and release pipeline beyond Linux (`.deb`, `.AppImage`) to produce native **Windows** (`.exe` NSIS / `.msi`) and **macOS Universal or dual-arch** (`.dmg`, `.app.tar.gz`) installers, generating a unified multi-platform updater manifest alongside SHA-256 checksums. Code-signing secrets for Apple Notarization and Windows Authenticode remain cleanly gated via optional repository secrets so community builds never break when signing keys are absent.
- **Decision Gate 2 — Native OS Media Keys Architecture (Recommended Default: Preserve Linux MPRIS + Add Native Windows SMTC & macOS Now Playing)**:
  - Keep our proven D-Bus MPRIS implementation intact on Linux and wire native Windows SMTC (`SystemMediaTransportControls`) and macOS Control Center (`MPNowPlayingInfoCenter` / `MPRemoteCommandCenter`) via MIT-licensed platform bindings inside the Tauri shell behind one unified media-control state machine. Both platforms share the exact typed `reportPlayback` / `media-command` IPC boundary already validated in tests.
- **Decision Gate 3 — Navigation & Settings Architecture (Recommended Default: Sectioned Settings Navigation + Unified Nav Parity)**:
  - Break the monolithic Settings page into crisp, focused sub-sections with quick section-jump anchors (desktop) / scannable groups (`Server & Accounts`, `Playback & Audio`, `Output & Jukebox`, `Storage & Downloads`, `Appearance`, `Security & Updates`), strip legacy inline style debt in favor of semantic design tokens, and align Desktop Sidebar, Tablet TopNav, and Mobile BottomNav around shared route-matching rules and a single-row Top Bar Contract.
- **Decision Gate 4 — Subsonic Jukebox Mode Scope (Recommended Default: Explicit Dual-Target Player Mode)**:
  - Model playback routing with a strict Matt Pocock discriminated union (`LocalEngine` vs. `JukeboxServer`) so switching to Server Jukebox pauses local audio cleanly, routes transport controls (`Play`, `Pause`, `Skip`, `Queue`, `Volume/Gain`, `Clear`, `Shuffle`) to Navidrome's `jukeboxControl` endpoint, polls/syncs server status deterministically, and clearly surfaces capability/permission errors when the active Subsonic account lacks `jukeboxRole`.

> [!NOTE]
> **Sequencing Context**
> - **Phase 1 (Complete)**: Native stereo Opus decoding, ITU-R BS.775-3 surround downmix, network bitrate caps, OpenSubsonic hi-res metadata truth, unified `Cmd/Ctrl+K` Spotlight.
> - **Phase 2 (This Plan)**: Windows/macOS packaging & release matrix, Windows SMTC + macOS Now Playing media controls, Navigation & Settings cleanup, Subsonic Jukebox mode, Phase 2 strict TypeScript rollout, and documentation sync.
> - **Phase 3 (Next)**: Android credential persistence, Media3 foreground service, AAudio buffer stability, iOS device verification.
> - **Phase 4 (Later)**: Exclusive USB DAC sample-rate switching, Chromecast/AirPlay/DLNA casting, i18n, convenience distribution.

---

## 1. Overview & Core Concept

- **What It Does**:
  1. **First-Class Windows, macOS & Linux Releases**: Every tagged release compiles and packages native desktop installers across all three desktop OSes with Tauri updater signatures and unified updater JSON resolution, plus cross-OS CI compile checks so Windows or macOS regressions are caught on pull requests.
  2. **Unified OS Media Keys & Lock-Screen Controls**: Whether the user runs Linux (GNOME/KDE MPRIS), Windows 11 (SMTC flyout & keyboard media keys), or macOS (Now Playing menu bar & media keys), track metadata, cached cover art, elapsed progress, and play/pause/next/previous/seek stay synchronized even while audio is decoded inside Rust rather than the WebView.
  3. **Clean Navigation & De-Cluttered Settings**: Replaces the 1,700-line Settings scroll wall and redundant tablet top-nav strips with a modular category-anchored Settings layout and unified, single-line navigation chrome across desktop, tablet, and mobile viewports.
  4. **Subsonic Jukebox Control**: Turns Resonance into a zero-latency remote controller for speakers wired directly to your Navidrome/Subsonic server, complete with live server queue control, hardware gain slider, and unmistakable active-target labeling in the player dock and Signal Path readout.
- **Target Audience**: Multi-device self-hosted music listeners running macOS laptops, Windows workstations, Linux desktops, or headless Navidrome server stereos who expect cohesive OS integration and zero settings fatigue.
- **Key Value**: Parity with Apple Music and Nori on desktop OS presence, without losing Resonance's privacy-first, single-binary simplicity.

---

## 2. User Experience & Visual Design

### Key User Flows

1. **Multi-OS Media Control Flow (Linux / Windows / macOS)**:
   - User starts playback in Resonance and minimizes the window or switches workspaces.
   - Pressing hardware `Play/Pause`, `Next`, `Previous`, or dragging the OS flyout seek scrubber updates playback state immediately via Rust OS hooks, keeping elapsed time, cached artwork, and play state in lockstep with the mini-player and Signal Path.
2. **Modular Settings & Preference Flow**:
   - Opening `/settings` on desktop shows a structured **two-column editorial layout**: a sticky left section anchor rail (`Server`, `Playback`, `Audio & Output`, `Downloads`, `Appearance`, `Security & About`) and a clean single-elevation main pane containing focused sections separated by generous whitespace (`2rem`) and `1px` structural hairlines.
   - On mobile/tablet viewports, the section anchor collapses cleanly to a compact top segmented selector so users reach **Audio Output** or **Downloads** in one tap instead of scrolling past 15 controls.
3. **Subsonic Jukebox Playback Switching**:
   - In the `SignalPathPopover` / player output switcher (and `Settings → Output`), users see **This Device** (local Rust/Web engine) alongside **Server Jukebox** (when the active Subsonic server enables Jukebox playback).
   - Selecting **Server Jukebox** smoothly hands off transport control: local audio pauses cleanly, the active dock displays a crisp unboxed `Jukebox · Server Output` indicator (`Studio Teal`), play/next/previous/seek/queue/gain commands drive the server stereo directly, and an unmistakable **"Switch back to This Device"** action restores local playback in one click.
   - If the server rejects a command due to missing `jukeboxRole` permissions or network loss, a clear inline notice explains the cause and recovers safely without corrupting the local queue.
4. **Unified Navigation Shell**:
   - Desktop keeps the crisp `248px` left rail (`Home`, `Library`, `Albums`, `Artists`, `Browse`, `Pinned`, `Your Library`) with Spotlight (`⌘K`) promoted as a keyboard-hinted quick-jump trigger alongside `/search`.
   - Tablet (`768px–1099px`) adopts the clean three-zone Top Bar Contract (`Resonance` wordmark — concise single-line primary links with `whitespace-nowrap` — Search/Spotlight & Settings trigger), eliminating two-line link wrapping and stacked duplicate playlist bars.

### Visual Identity & Theme

- **Aesthetic Direction**: Warm, heirloom hi-fi component sanctuary (`DESIGN.md` v3) paired with structured SaaS dashboard scannability (`1px` hairline dividers, flat single-elevation cards, zero cards-inside-cards).
- **Color Palette & Tokens**:
  - **60% Neutral Canvas**: Deep Warm Charcoal (`--bg`: `#141210`) with flat stepped surfaces (`--color-surface-1..3`).
  - **30% Hairlines & Muted Typography**: Linen Cream (`--text-primary`) and Warm Gray (`--text-tertiary`) bounded by `1px` borders (`--border`), migrating remaining inline color attributes to semantic CSS variables.
  - **10% Focused Accents**: Tube Amber (`--accent`) strictly on active routes, primary Play CTAs, and active output radio rings; Studio Teal reserved strictly for active lossless / offline / Server Jukebox confirmation states.
- **Typography & Tabular Discipline**:
  - Display page headers in `Instrument Serif` (`text-wrap: balance`, normal weight), UI navigation & dense settings controls in `DM Sans` (`>= 14px` floor for body prose and labels), and bitrates, gain percentages, Jukebox indices, and keyboard shortcuts (`⌘K`) in `JetBrains Mono` with `tabular-nums`.
- **Component & Anti-Slop Restraint**:
  - Zero static metadata pills, zero stacked bordered boxes inside cards, zero decorative pulsing dots, zero mechanical comment headers (`//`), and smooth compositor-only motion (`<= 180ms`, `prefers-reduced-motion` compliant).

---

## 3. Key Product Decisions & Trade-Offs

- **Decision 1 — Split OS Media Integration Outside `resonance-core`**
  - *Chosen Approach*: Keep `resonance-core` strictly `#![forbid(unsafe_code)]` and free of OS window/UI handles. Implement a platform module inside the Tauri shell that routes playback snapshots and command events to Linux MPRIS (`mpris-server`) and Windows/macOS native OS controls (`souvlaki`, MIT-licensed, using the desktop window handle where required by Windows SMTC).
  - *Why*: Satisfies `cargo-deny` permissive license rules, keeps the shared domain core portable to mobile/headless targets, and avoids breaking Linux D-Bus behavior that is already verified.
  - *Alternatives Considered*: Replacing Linux `mpris-server` entirely with `souvlaki` (risks regressing tested Linux D-Bus artwork/seek signals) or leaving Windows/macOS dependent solely on WebView `navigator.mediaSession` (unreliable when Rust `cpal` owns the audio stream).

- **Decision 2 — Modular Section Components Over Multi-Page Settings Routing**
  - *Chosen Approach*: Keep `/settings` as a cohesive single route organized into modular, focused Svelte section components with desktop anchor-rail navigation and mobile section switching, reusing shared route-matching helpers across navigation shells.
  - *Why*: Preserves existing bookmark/deep-link behavior (`/settings`), makes the UI maintainable and fast to scan, and dramatically trims legacy inline styles without splitting user mental models across 6 disconnected routes.
  - *Alternatives Considered*: Splitting into 6 separate SvelteKit routes (complicates mobile back stacks and breaks deep links/shortcuts expecting `/settings`) or keeping the 1,700-line single file (unreadable and brittle).

- **Decision 3 — Discriminated-Union Output Target for Subsonic Jukebox**
  - *Chosen Approach*: Model active output state explicitly via a tagged TypeScript union (`{ mode: 'local'; ... } | { mode: 'jukebox'; status: JukeboxSnapshot }`) with exhaustive `assertNever` handling in queue, volume, and transport dispatchers—preventing split-brain states where both local hardware and server speakers play simultaneously.
  - *Why*: Makes remote Jukebox mode rock-solid under Matt Pocock strictness guarantees and guarantees clean transitions back to local playback.
  - *Alternatives Considered*: Overlaying Jukebox buttons as an ad-hoc modal disconnected from `player` state (causes confused pause/play controls and keyboard shortcut mismatches).

- **Decision 4 — Graceful Unsigned Community Releases Alongside Signed Production Hooks**
  - *Chosen Approach*: Configure multi-OS release builds in CI with conditional signing steps for Apple Developer ID / Notarization and Windows Authenticode certificates, always generating verified Tauri updater signatures (`.sig` via `TAURI_SIGNING_PRIVATE_KEY`) and a unified multi-platform updater JSON manifest.
  - *Why*: Enables out-of-the-box Windows and macOS binaries immediately while remaining ready for official Apple/Windows signing credentials when provisioned.

---

## 4. Technical Architecture & Data Strategy

### Architecture & Component Diagram

```
┌────────────────────────────────────────────────────────────────────────────┐
│                  Cross-Platform CI & Release Matrix                        │
│  • PR Gates: Linux + Windows + macOS Rust compile/clippy + Svelte/Vitest  │
│  • Release Artifacts: .deb/.AppImage (Linux), .dmg/.app (macOS),          │
│    .msi/.exe (Windows) + unified latest.json updater manifest + SHA256     │
└───────────────────────────────┬────────────────────────────────────────────┘
                                │ Ships Signed Desktop Binaries
                                ▼
┌────────────────────────────────────────────────────────────────────────────┐
│                        Tauri Desktop Shell (Rust)                          │
│                                                                            │
│  OS Media Control Bridge              Jukebox IPC Commands                 │
│  ┌──────────────────────────────┐     ┌──────────────────────────────────┐ │
│  │ Unified Media Bridge         │     │ Typed IPC (start/stop/set/add/   │ │
│  │ • Linux: MPRIS (D-Bus)       │     │ remove/clear/shuffle/skip/gain)  │ │
│  │ • Windows: SMTC (WinRT HWND) │     └────────────────┬─────────────────┘ │
│  │ • macOS: MPNowPlayingCenter  │                      │                   │
│  └──────────────┬───────────────┘                      ▼                   │
│                 │ Typed Events              ┌────────────────────────────┐ │
│                 │ `media-command`           │ Resonance Core (Safe Rust) │ │
│                 │                           │ • Subsonic `jukeboxControl`│ │
│                 │                           │   typed client & models    │ │
│                 │                           └────────────┬───────────────┘ │
└─────────────────┼────────────────────────────────────────┼─────────────────┘
                  │ Typed IPC + Web Shim                   │ HTTPS / LAN
                  ▼                                        ▼
┌────────────────────────────────────────────────────────────────────────────┐
│              Svelte 5 + Strict TypeScript Frontend Layer                   │
│                                                                            │
│  ┌───────────────────────────────┐    ┌──────────────────────────────────┐ │
│  │ Navigation & Player Routing   │    │ Modular `/settings` & Output UI  │ │
│  │ • Unified nav route helpers   │    │ • Sticky Section Rail + Sub-Views│ │
│  │ • Compact single-row TopNav   │───▶│ • Output Switcher: This Device   │ │
│  │ • OutputTarget discriminated  │    │   vs. Server Jukebox + Gain      │ │
│  │   union (`local` | `jukebox`) │    │ • Zero inline-style bloat        │ │
│  └───────────────────────────────┘    └──────────────────────────────────┘ │
└────────────────────────────────────────────────────────────────────────────┘
```

### Data Model & State Entities

- **Unified OS Media State (Rust Shell)**: Platform-neutral snapshot (`status`, `title`, `artist`, `album`, `duration_ms`, `position_ms`, cached `cover_path`, `can_seek`, `can_next`, `can_prev`) consumed identically by Linux D-Bus, Windows SMTC, and macOS `MPNowPlayingInfoCenter`, emitting a single `MediaCommand` enum back to the frontend.
- **Jukebox Snapshot (Rust Core + TypeScript Branded DTO)**: Typed `JukeboxStatus` (`playing: boolean`, `currentIndex: number`, `gain: number`, `positionSeconds: number`, `entries: TrackRow[]`) returned by `jukeboxControl` (`action=get` / `status` / mutators). Track identifiers remain branded `TrackId` values validated at the service boundary.
- **Active Output Target (TypeScript Discriminated Union)**:
  - `OutputTarget = { kind: 'local'; engine: 'engine' | 'native' | 'html' } | { kind: 'jukebox'; serverId: ServerId; status: JukeboxStatus }`, handled exhaustively across play/pause, skip, seek, queue reorder, and volume/gain actions via `assertNever`.
- **Navigation Route Descriptor**: Shared typed route-matching rules and section anchor metadata eliminating duplicated path-prefix logic between Desktop, Tablet, and Mobile navigation shells.

### Interactive Component & State Mapping

- **OS Transport Integration**:
  - Frontend pushes state transitions and 1 Hz position heartbeats through the existing media reporter; Rust dispatches property diffs to the active OS backend (`MPRIS` on Linux, native transport controller on Windows/macOS) and relays incoming hardware/lock-screen commands cleanly to `player`.
- **Settings Section Switching & Persistence**:
  - Clicking a category in the Settings anchor rail scrolls smoothly (respecting `prefers-reduced-motion`) or switches the active category cleanly on compact viewports without discarding unsaved input state or triggering redundant IPC reloads.
- **Jukebox Output Flow**:
  - Switching output target to **Server Jukebox** checks server connectivity, pauses local audio hardware cleanly, fetches the active `jukeboxControl?action=get` playlist, activates deterministic periodic polling while visible/playing, maps player transport controls (`play`, `pause`, `next`, `prev`, `seek`, `setGain`, `set`, `clear`, `shuffle`), and supports one-click handoff back to **This Device**.

### Verification & Documentation Plan (End of Phase 2)

- Automated frontend verification: `prettier --check`, `svelte-check`, `eslint`, `vitest` (covering shared nav helpers, modular Settings UI, Jukebox client/controller state machine, and `OutputTarget` exhaustive branching), production `vite build`, and live Chromium E2E inspection via `playwright-cli` across desktop (`1440×900`), tablet (`834×1194`), and mobile (`390×844`) viewports.
- Cross-OS CI verification: Update `ci.yml` and `release.yml` workflows and verify local Rust workspace formatting/tests where toolchains exist, transparently documenting remote runner checks for Windows/macOS.
- Documentation synchronization: Update architecture/operations docs, feature matrix (`A1`, `A6`, `A14`), `DESIGN.md`, and `CHANGELOG.md` after Phase 2 verification.
