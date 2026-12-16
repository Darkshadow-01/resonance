# ADR-0006: Android playback — a Media3 session service fed by the Rust core

## Status

Accepted (2026-10-15) — direction chosen by the project owner during Track A planning
(F-Droid-first distribution).

## Context

- Android currently plays through `tauri-plugin-native-audio-api` v1.0.5 inside the
  webview process. It exposes playback rate but no volume API, gives us no engine
  control, no DSP, and no platform integration.
- Background playback, a media notification, lockscreen/car/assistant controls, audio
  focus and a home-screen widget all require Android platform components — a foreground
  `Service`, a `MediaSession`, an `AppWidgetProvider` — none of which a webview can
  provide.
- The MD Vinyl APK inventory (`replica/mdvinyl-android.md`) shows what a real shipping
  player declares: `WAKE_LOCK`, `RECEIVE_BOOT_COMPLETED`, `POST_NOTIFICATIONS`,
  `REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`, and a `MediaBrowserService` query — plus a
  two-family widget matrix (11 layouts × 5 themes).
- "F-Droid first" forbids proprietary SDKs: no Play Services, no Play Billing, no
  Firebase, no AppsFlyer — all of which the reference APK ships and we must not.

Options considered:

1. **Keep `tauri-plugin-native-audio-api`** — rejected: external, narrow, no DSP, no
   session or widget control, and it cannot host ADR-0005's core.
2. **ExoPlayer/Media3 as the player** — rejected: a second decode/output engine beside
   the Rust core, so Android and Linux would drift apart.
3. **Hand-rolled `MediaSessionCompat` + a custom notification** — viable, but it
   re-implements a great deal of maintained platform-contract code (notification actions,
   car/assistant discovery, `MediaBrowserService`).
4. **Media3's session layer only, with our engine as the `Player`** — `MediaSessionService`
   provides the foreground service, notification, media session, focus and car/assistant
   contracts; a `Player` adapter is backed by the Rust core over the Tauri JNI bridge.
   Plus an in-repo `AppWidgetProvider`.

## Decision

Adopt option 4. One in-repo Tauri plugin (Kotlin) providing:

- a `MediaSessionService` (androidx.media3, Apache-2.0) whose `Player` is a thin adapter
  over the Rust engine — `play/pause/seek/next/prev` and the queue forwarded down,
  `PlaybackState`/`MediaMetadata` mirrored back up;
- audio-focus handling (transient duck/pause on focus loss, becoming-noisy on headphone
  unplug);
- the media notification with transport actions, artwork from the existing `cover://`
  pipeline;
- an `AppWidgetProvider` with **2–3 sizes** — small (art + play), medium (+ title and
  transport), large (+ up next) — against **one amber canon** with light/dark. Not MD
  Vinyl's 11 layouts × 5 themes: we have no paywall and no appetite for auditing five
  bespoke palettes.
- permissions: `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_MEDIA_PLAYBACK` (API 34+),
  `WAKE_LOCK`, `POST_NOTIFICATIONS`, optional `RECEIVE_BOOT_COMPLETED`;
  `REQUEST_IGNORE_BATTERY_OPTIMIZATIONS` only behind an explicit user action with copy
  explaining why. **Never `AD_ID`.**

## Consequences

- **Positive** — real background playback, lockscreen/car/assistant integration and a
  widget, with a single engine across platforms; F-Droid-clean (Media3 is Apache-2.0, no
  proprietary SDKs).
- **Cost** — the Kotlin↔Rust bridge, foreground-service lifecycle, widget state and size
  buckets. Track C, ~10 days.
- **Risk** — Doze and OEM battery killers. Mitigated by the standard foreground-service +
  `WAKE_LOCK` recipe observed in the reference APK; the battery-optimisation prompt stays
  opt-in and explained.
- **Removals** — `NativeAudioController` and `tauri-plugin-native-audio-api` are dropped
  once the service lands. `tauri-plugin-secure-storage` stays (its known Android keychain
  failure is a separate ticket: session-only logins on Android today).
- **Out of scope for the 60 days** — iOS playback and CarPlay equivalents; the existing
  iOS path is untouched.

## Implementation Status (Phase 3)

- **`src-tauri/media-session/`**: Implements `ResonanceMediaSessionService` (`androidx.media3.session.MediaSessionService`, pinned to 1.4.1), the `RustEnginePlayer` Media3 `SimpleBasePlayer` bridge forwarding play/pause/seek/next/previous actions back into `MediaSessionPlugin`, audio-focus ducking/pausing (`AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK`, `ACTION_AUDIO_BECOMING_NOISY`), and compact + expanded `ResonanceWidgetProvider` (`AppWidgetProvider`).
- **Frontend wiring**: `src/lib/services/media_session.ts` and `src/lib/stores/player.svelte.ts` sync track metadata, queue indices, duration/position, and playback state to the Android bridge while keeping `NativeAudioController` / Web Media Session fallbacks functional until on-device verification completes under [ADR-0009](0009-android-support-status.md).
