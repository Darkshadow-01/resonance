# Reference recon: BitChord — Android build (APK + public source)

Clean-room: observations from a local, read-only inventory of the published release APK
(v1.8, arm64-v8a) plus the project's own public source. **No assets, drawables, layouts,
strings, fonts or code may ship.** These notes describe _patterns, numbers and structure_ in
our own words; the measured detail lives in `docs/design-references/extracted/bit-chord.md`.

Date: 2026-10-18 · Reconned for: the "glass belongs on bars" widening of ADR-0008's allow-list.
Companion to the set-B recons in this folder (`navibeat.md`, `ampsonic.md`, `mdvinyl-android.md`)
and to the design-language recon in `recon.md`.

## Source

| #   | source             | location                                                               | notes                                                                                       |
| --- | ------------------ | ---------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- |
| 1   | Published release  | `BitChord-v1.8_arm64-v8a.apk` (59,803,361 B, sha256 `9c4cdeae…2fe059`) | `com.music.bitchord`, versionName 1.8 / versionCode 26, minSdk 26 / targetSdk 36, v2-signed |
| 2   | Project repository | `github.com/kushagrasinghx/BitChord` (GPL-3.0)                         | Kotlin/Compose multi-target: `app/`, `wearos/`, `tv/`, `desktopApp/`, `web/`, `sharedUi/`   |
| 3   | Project README     | the repository's own front page                                        | the feature claims and the licence statement, read rather than inferred                     |

Tooling: `unzip`/Python `zipfile` for structure; a contained pure-Python AXML parser for the
binary manifest; the public source for Kotlin-level constants. **REA did not run** — its Android
providers need a caller-supplied `jadx`/`apktool` JAR and a JDK, neither present here, and REA
does not fetch them. Nothing in this recon is REA evidence, and it says so where it matters.

## Identity & platform

- Package `com.music.bitchord`; **minSdk 26**, **targetSdk 36**. Two dex files (~21.9 MB total)
  — a large, R8-processed app. Release **resource names are obfuscated** (flat `res/<2-char>`),
  so only counts survive at the resource level.
- **Kotlin + Jetpack Compose + Material 3**, with media3 for playback and a `libquickjs` runtime
  plus FFmpeg and two ONNX models in the APK. The desktop/web targets are separate codebases
  (Compose Multiplatform and a TypeScript web app), not this APK.
- The README describes the app as an "aesthetic YouTube Music client" and states the licence is
  **GPL-3.0** — which is the whole reason only _principles_ transfer.

## Core feel (one sentence)

A **monochrome shell whose only colour is the album art**, with the artwork's palette bleeding
into the chrome, and every bar — top and bottom, floating or docked — cut from one frosted
material that fades out as it leaves the screen edge.

## Why it is in the set

The set had no reference with **glass on a bar**. MD Vinyl puts blur on widgets and pills, Apple
Music Web uses one isolated translucent pill, NaviBeat and AmpSonic are opaque — so ADR-0008's
allow-list ("overlays only; never the content plane; exactly one bar, the now-playing one") had
no shipped counterexample to argue against. BitChord is that counterexample, and it is a good one
because it is not a screenshot: the values are readable.

It is also the set's clearest **negative** reference, next to `mdvinyl-android.md`: the permission
list and the telemetry/Cast surface are what our own Android posture is defined against.

## What is worth taking

1. **Glass on bars, with a fade.** Not a full-height frosted pane — a blur that is full at the
   edge the bar sits on and ramps to nothing over a short run, with a wash laid _over_ the blur
   rather than under it (under it, the blurred content paints on top and the wash does nothing).
   That is the shape of the change if ADR-0008's allow-list is widened to navigation.
2. **Blur resolution as a knob.** They process the effect at a third of resolution because a
   large blur hides the upscale. We cannot downscale a `backdrop-filter`, but it reframes "how
   expensive is bar glass?" as a tunable rather than a yes/no — which is precisely what
   `glass-probe.spec.ts` exists to answer.
3. **Artwork-derived theming as a mechanism, not a vibe.** A quantised palette with a selection
   rule that rewards colour that is _both_ vibrant and actually present, plus a chroma floor that
   throws away greys, and a fade between tracks. This is the concrete version of "artwork as the
   only colour" that our canon asserts but has not built.
4. **Retiring a brand accent.** Their signature red survives in exactly one badge; the accent is
   the artwork. Relevant to our own amber-vs-artwork tension — as an example of choosing, not as
   an argument to drop amber.

## What we do not build

- **Anything from the source.** GPL-3.0 into an MIT repo is not available, and no file is copied.
- **SF Pro Display**, which the reference bundles — licensed to Apple, not redistributable. The
  transferable idea is "bundle a display face with a deliberate weight subset", not the face.
- **The permission set** — self-update, phone state and legacy external-storage grants — and the
  ad/telemetry/Cast surface in the APK root.
- **The feature surface** — YouTube-Music sourcing, stem separation, beat-matched transitions,
  per-network quality ceilings — none of which is a Navidrome client's problem, and several of
  which exist in this APK only because it ships two ONNX models and an FFmpeg JNI.

## The limit this recon found

The thing that makes BitChord's glass read as **liquid** is a **refraction lens at the edges** —
the backdrop is displaced, not merely blurred. CSS `backdrop-filter` has blur and saturation and
no displacement, so any port we build is an approximation that fakes the rim with a hairline and
a directional highlight. That must be stated wherever the result is described, and it is the
reason this entry is titled "bar-glass" rather than "liquid glass".

## Confidence

- **High** (measured from the artifact): package, SDK levels, signing, component and permission
  inventory, native-library and asset list, resource obfuscation.
- **High** (read from public source, values only): blur radius, tint alpha, saturation, lens
  terms, sampling scale, fade constants, palette values, palette-selection rule.
- **Explicitly not claimed:** anything about runtime behaviour on a device, frame cost, or how it
  _looks_ — no device was attached and no screenshot was taken. Those are owed to a probe in this
  repo, which is where a number that changes shipped UI has to come from anyway.
