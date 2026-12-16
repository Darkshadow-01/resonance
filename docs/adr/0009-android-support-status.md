# ADR-0009: Android is a development target, not a supported platform

## Status

Accepted (2026-10-17).

Does not amend [ADR-0006](0006-android-media-session-service.md) — that ADR decides _how_
Android would play (a Media3 session service fed by the Rust core) and is unchanged. This one
decides _what may be claimed about Android today_, which was previously answered in five places
at once: `README.md` §Platforms, `src/lib/views/Landing.svelte`, `docs/evidence-matrix.md`,
`docs/memory.md`, and the PRD/TRD's "deferred to Phase 2" line.

## Context

Android was claimed in three incompatible ways at once:

- **The landing page** says `Linux desktop · Android in the works`.
- **`README.md`** says the mobile workflow "produces advisory debug builds … **no
  physical-device verification** has been performed."
- **`docs/PRD.md` / `docs/TRD.md`** say mobile is "deferred to Phase 2", while
  `docs/evidence-matrix.md` records a physical device used on 2026-10-14 and ticket 59
  recorded two more device passes on 2026-10-16.

The middle one became false: the engine has now been measured on a phone. What has _not_
happened is anything a user could rely on. Stated as evidence, in both directions:

**What exists (measured, on a physical device — Samsung SM-M526B, arm64-v8a, Android 13):**

- The APK installs, launches, and the engine thread no longer dies: `audio_engine_start`
  returns `{"sampleRate":44100,"channels":2}` where it previously returned
  `System("the audio engine is not running")` (ticket 59 phase 1, 2026-10-16). The NDK
  context is registered from Kotlin and the exported JNI symbol is present in the `.so`
  **inside the packaged APK**, not merely in the source.
- A real 60-second / 44.1 kHz FLAC — fetched through the app's own minted `stream://` URL
  from a live Navidrome over `adb reverse` — loads, plays, pauses, and resumes. The pause is
  _silent_ by measurement, not by assumption: the platform's own
  `AudioTrack stop(5968): called with 1025786 frames delivered` reconciles exactly with
  AAudio's playing windows (20.151 s + 3.009 s = 23.160 s × 44100 = 1 021 356) plus one
  4430-frame buffer, and the 4.05 s pause moved zero frames (ticket 59 phase 2).
- Server error classification was verified against the live server on the device: a track
  whose file the server has lost now returns the server's own words as a _retryable_ error
  instead of being misreported as an unsupported format (ticket 60).

**What does not exist:**

- **Android logins do not survive a restart.** `tauri-plugin-secure-storage` fails to
  initialise its Android store (`system keychain could not be written`), so the saved server
  list and the token fall back to memory and are lost on every cold start. Ticket 49, P0,
  still open. This is the difference between an app that remembers your library and one that
  asks for your password every launch.
- **No background playback, no notification, no lockscreen controls.** Ticket 59 phase 3
  (ADR-0006's ~10-day track) has landed exactly one host-claimable step, e-1, and `e-2`…`e-7`
  are explicitly waiting for the device cable.
- **No asserted test covers on-device execution**, so the evidence matrix's Android row stays
  `Not verified in this environment` by the repo's own sign-off rule. The device passes above
  are dated manual measurements, recorded in the ticket, not a gate.
- **No Android distribution path.** `release.yml` produces desktop bundles and a checksum
  file; nothing signs or publishes an Android artifact.
- **Nobody has listened to the phone.** Phase 2 measured underruns at a steady ~1.4/s
  (ticket 51 owns them, unattributed) and claims neither clean nor glitched audio, because
  the only listening would be a human with the device.

## Decision

**Android is a development target. Linux desktop is the only supported platform.**

1. `mobile.yml` stays **advisory** (`debug` builds; the iOS job stays `continue-on-error`), and
   Android continues to play through `tauri-plugin-native-audio-api` until ADR-0006's service
   lands — ADR-0006's ordering (retire the webview controller **last**, only once e-3…e-5 are
   device-confirmed) is unchanged.
2. **The public claim stays `Linux desktop · Android in the works`.** It is true — a build
   exists and runs on a phone — and it is the strongest sentence the evidence supports. It
   must not be upgraded past it while any of the four criteria below is unmet.
3. **Android may be described as supported when, and only when, all four hold**, each with the
   evidence its own ticket already demands:

   | #   | Criterion                                              | Evidence that closes it                                                                                                                                                                                          |
   | --- | ------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
   | 1   | **Ticket 49 fixed** — credentials survive a cold start | On-device: log in once, force-stop, relaunch → still signed in and the library loads without re-entering credentials; plus the fail-closed test extended to the Android path (never a cleartext fallback)        |
   | 2   | **Ticket 59 phase 3 device-confirmed** (e-3…e-5)       | On-device: playback continues with the app backgrounded, the notification survives, its transport actions work, audio focus interrupts and resumes                                                               |
   | 3   | **A verifiable evidence row**                          | `docs/evidence-matrix.md`'s Android row promoted off `Not verified in this environment` by either an asserted test or a dated, reproducible device run recorded the way ticket 59 recorded its phase 1–2 numbers |
   | 4   | **A distribution decision**                            | A signed Android artifact path, or an explicit recorded decision to distribute unsigned/`debug` builds (ADR-0006 names F-Droid-first) — decided _before_ any store listing claims a version                      |

4. **A quality claim about Android audio needs a human listening on the device.** Ticket 51's
   underrun rate is measured and unattributed; until someone listens, Android audio is
   "plays", never "clean".

## Consequences

- **The claim sites now have one source.** `README.md` §Platforms, the landing page,
  `docs/evidence-matrix.md` and `docs/memory.md` point at this ADR instead of each carrying a
  version of the truth; the ones that had gone stale (README's "no physical-device
  verification", memory's "remain unverified on physical devices") are corrected to say what
  was measured _and_ what is still unverified.
- **`docs-claims.test.ts` enforces both directions.** The ADR must exist and still say
  "development target"; the landing page must still carry `Android in the works`; and no
  README/doc may claim Android support, availability, or device verification of the _app_.
  Reintroducing an unsupported claim fails a test rather than waiting for a reader to notice.
- **Ticket 49 is the Android work with the highest user-visible value** — not phase 3. A
  session that dies on every cold start is a worse experience than a missing notification
  action, and criterion 1 is the only one of the four that neither ADR-0006 nor ticket 59
  is already building.
- **iOS gets no claim at all.** It is an advisory build with `continue-on-error` and no
  device pass, so it does not appear in the landing copy and is not covered by criteria 1–4.

## Phase 3 Update (Pending On-Device Verification)

- **Code implemented (awaiting physical-device verification to close Criteria 1 & 2):**
  - **Ticket 49**: Added the in-repo `tauri-plugin-android-vault` (`src-tauri/android-vault`) backed by `AndroidKeyStore` AES-256-GCM encryption and routed `src/lib/services/authVault.ts` on Android to fail closed rather than silently dropping logins on cold start.
  - **ADR-0006 (`19f-e-2..e-7`)**: Extended `src-tauri/media-session` with `ResonanceMediaSessionService`, `RustEnginePlayer`, audio-focus / becoming-noisy handling, and compact/expanded `ResonanceWidgetProvider` home widgets, wired to `src/lib/services/media_session.ts` and `player.svelte.ts`.
  - **Ticket 51 telemetry & stability controls**: Added `BufferProfile` (`standard` 750 ms / `high_stability` 1500 ms), `BufferHealth` ring/underrun/stream-error telemetry, and per-output-device EQ profiles (`deviceEq.ts`).
- **Posture unchanged**: Until physical-device sign-off closes Criteria 1–4 above, Android remains a **development target**, never a supported platform.
