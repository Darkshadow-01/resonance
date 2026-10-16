# 54 — The engine can equalise and apply ReplayGain; the app cannot ask it to

Type: task
Status: ready-for-agent
Priority: P2
Owner: engineering-frontend-developer, engineering-senior-developer
Blocked by: 56 (19f-d — needs a `RustAudioController` to call)

## Problem

Slice 19f-c2-a landed both gains in the engine and left the **settings surface**
out on purpose. As of `de624c9` (which also brings the seam and the crossfade):

- `Engine::set_eq_band(band, db)`, `Engine::set_eq_bands(&[f32])` and
  `Engine::eq_bands()` exist and are measured (a +12 dB band lifts a 1 kHz sine by
  12 dB at the device on the next period).
- `Engine::load(auth, url, ReplayGainSettings)` resolves the track's ReplayGain at
  load and reports the applied value back in `TrackInfo::gain_db`
  (clip prevention included, measured).
- `src-tauri/src/subsonic_client.rs` already parses the server's `replayGain`
  (`track_gain`, `album_gain`, `track_peak`, `album_peak`, `base_gain`,
  `fallback_gain`) — so no server work is needed.

What does **not** exist is any way for a user to reach any of it: no preference
keys, no preset list, no "track / album / off" ReplayGain mode, no preamp slider,
no readout, and no TypeScript that constructs a `ReplayGainSettings` from a song's
tags. The competitive matrix scores this (A2), so "the engine supports it" is not
the claim that matters to a user; the claim that matters is "there is a slider".

## Scope

1. **Preferences.** A preamp in dB, a clip-prevention toggle, and an EQ preset
   (flat default) plus the ten band gains. Follow the existing prefs module's
   pattern (typed keys, migration-free defaults, no `localStorage` access outside
   the prefs layer). **The ReplayGain *mode* pref already exists and must not be
   rebuilt** — `VALID_REPLAYGAIN_MODES`/`getReplayGainMode`/`setReplayGainMode`
   (`prefs.ts:192-264`, `off`/`track`/`album`, default **`track`**) landed earlier;
   this ticket wires it to the engine and adds the UI, it does not invent it.
   Whether the default of `track` is the right one now that nothing else reads the
   key is a question for this slice, recorded either way.
2. **The settings UI.** A ten-band EQ with a per-band reset, at least one named
   preset, and the ReplayGain controls with the resolved value shown from
   `TrackInfo::gain_db` rather than recomputed in TS — the clip-prevention ceiling
   depends on the peak the server supplied.
3. **The construction seam.** One function that turns a song's `ReplayGainData`
   plus the prefs into `ReplayGainSettings` (`album` mode reads `album_gain` /
   `album_peak`; missing tags fall back per the spec's `fallback_gain`, or to
   `ReplayGainSettings::NONE`). It belongs in one place so the readout, the engine
   call and any future "loudness-normalised" badge cannot disagree.
4. **A base-gain question.** `base_gain` is parsed and currently unused: decide
   whether it is the preamp's starting point (some servers send it as the
   reference level) and record the decision, rather than leaving a parsed field
   with no reader.

## Evidence required

1. Setting a band through the app changes the sound — measured, not by ear: the
   same fixture played with a +12 dB band and compared against flat, at the
   device, the way 19f-c2-a measures it.
2. A track with no ReplayGain tags plays unchanged (`gain_db == 0.0`), and one
   with tags reports the applied dB and plays at the expected level.
3. Toggling the mode mid-track is heard within one period — the same claim the
   volume slider makes, which is the reason the EQ is at the consumer at all.
4. Presets round-trip through persistence: set, restart, still set.

## Notes

This is deliberately **not** part of 19f-c2-a (the engine owns the arithmetic; the
app owning the controls is a separate deliverable with its own tests), and it
should land after **19f-d** gives it a controller to call. The Android service
(19f-e) inherits it unchanged, because it is a preference read, not a platform
capability.
