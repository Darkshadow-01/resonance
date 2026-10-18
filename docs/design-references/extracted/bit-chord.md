# extracted — BitChord, Android APK (the bar-glass reference)

## 1. Identity

**BitChord**, the Android build of a YouTube-Music client (Kotlin + Jetpack Compose). It is in
the set for one reason no other reference serves: **its navigation bars carry glass.** Every
reference so far puts blur on overlays only, which is what ADR-0008's allow-list encodes (the
now-playing bar and nothing else that is chrome). BitChord is the shipped example of the
opposite arrangement — frosted **bars** as the shell — and it is the evidence a widening of that
allow-list has to answer to. It is also a negative reference: it declares permissions this
project refuses, under a licence this project cannot take code from.

## 2. Coverage

Read-only inventory of the published release APK. **Nothing was extracted into the repo, and no
asset, drawable, layout, string or line of code is copied here** — the numbers below are
measurements of a shipped artifact plus constants read from the project's own public source.

| Signal   | Value                                                              |
| -------- | ------------------------------------------------------------------ |
| Artifact | `BitChord-v1.8_arm64-v8a.apk`, **59,803,361 B**                    |
| SHA-256  | `9c4cdeae14c5f68c5d557ca8689f4027bddd46392ae9450cb312b59b4a2fe059` |
| Package  | `com.music.bitchord`                                               |
| Version  | versionName **1.8**, versionCode **26**                            |
| SDK      | **minSdk 26**, **targetSdk 36**                                    |
| Signing  | APK Signature **v2 only** (no v1, no v3)                           |
| Dex      | 2 files (11.86 MB + 9.99 MB)                                       |
| Licence  | **GPL-3.0** — see §10                                              |

**Tooling, stated honestly.** The intended tool was REA, and it did not run: REA's Android family
(`inspect_android_package`, `search_android_classes`, `decode_android_resources`) needs a
caller-supplied `jadx-headless-mcp` JAR at `REA_JADX_MCP_JAR` (or an `apktool` launcher at
`REA_APKTOOL_COMMAND`) **plus a JDK**, and this box has no `java`, `jadx` or `apktool`; REA
deliberately does not install them. So **none of this is REA evidence.** What was actually used:

1. `unzip` / Python `zipfile` — structure, sizes, resource counts, native libraries, assets;
2. a contained pure-Python AXML parser (`pyaxmlparser`, venv under `/tmp`) — the binary
   manifest: package, SDK levels, permissions, components, `uses-feature`;
3. the project's **public source** on GitHub — the Kotlin-level material constants (blur radius,
   tint alphas, lens terms, palette). Reading parameter _values_ from public source is normal
   practice; copying its code is not, and none is copied.

**Resource names are obfuscated in the release build** — the shipped `res/` is flat
(`res/<2-char>.xml|.png`) with no `res/layout/`, `res/drawable/` families surviving, so
resource-level inference is limited to counts and the few families that kept their names. A
JADX pass on a debug build would be the way to recover more; that is not what this is.

## 3. Palette

The chrome is **monochrome, and the artwork supplies the colour** — the same posture as the Apple
Music Web reference, and the same posture we already ship. The values are Apple's iOS system
greys, essentially verbatim:

| Role             | Dark      | Light     |
| ---------------- | --------- | --------- |
| background       | `#000000` | `#FFFFFF` |
| surface          | `#0D0D0F` | `#F7F7F9` |
| surfaceVariant   | `#1C1C1E` | `#F2F2F7` |
| onSurfaceVariant | `#8E8E93` | `#6E6E73` |
| outline          | `#2C2C2E` | `#E5E5EA` |
| primary          | white     | black     |

A signature red `#FA2D48` is kept **only** for the one rank badge that wants it, and the source
says so explicitly — it is no longer the accent. That is the interesting decision: the reference
**retired its brand accent** in favour of artwork-driven colour, which is the direction our own
canon already points at ("artwork as the only colour").

## 4. Typography

**SF Pro Display** — Apple Music's own face — bundled, and only the weights the type scale
actually asks for (nothing is synthesised, so a missing weight would silently fall back). The
APK carries 5 `.otf` resources, names obfuscated.

**Do not take.** SF Pro is licensed to Apple and is not redistributable; this repo's fonts and
the 14px body floor are its own decision. The transferable part is only the _shape_ of the
decision — bundle a display face with a deliberate weight subset — not the face.

## 5. Shape and structure (counted)

| Signal           | Value                                                                                                                                                  |
| ---------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Native libraries | `libffmpegJNI`, `libonnxruntime` (+ `4j_jni`), `libquickjs`, `libbitchord_analysis`, `libbitchord_dsd`, `libbitchord_dst`, `libandroidx.graphics.path` |
| Model assets     | `beat_this_int8.onnx` (4.53 MB), `vocals_umxhq_int8.onnx` (9.05 MB)                                                                                    |
| Widget families  | 4 — `MediaWidgetSquare`, `MediaWidgetWide`, `MediaWidgetPill`, `MediaWidgetActions`                                                                    |
| Services         | `playback.PlaybackService`, `download.DownloadService`, + media3 `BluetoothValidationActivity`                                                         |
| Fonts            | 5 `.otf`                                                                                                                                               |
| Permissions      | 15 (below)                                                                                                                                             |

The two ONNX models plus an FFmpeg JNI and a QuickJS runtime are the whole "smart" half of the
feature list: **beat detection** (the Automix transitions) and **vocal separation** are shipped
models, not heuristics. QuickJS is the JavaScript engine for stream-extraction scripts. That is a
different architecture from ours, not a better one — and it is how the weight gets to 60 MB.

**Reject, with the reason.** Permissions include `REQUEST_INSTALL_PACKAGES` (self-update),
`READ_PHONE_STATE`, and `READ_/WRITE_EXTERNAL_STORAGE` — none of which this app has a use for.
`AD_ID` and the Firebase/Cast transport properties in the APK root are the telemetry surface
ADR-0006 already refuses. Our permission set is a small subset of this one by design, and this
entry is the contrast that keeps it that way.

## 6. The glass tier — the measured values

This is the section that matters. Our shipped envelope (ADR-0008) and BitChord's are **opposite
ends of the same dial**: we chose a dark, mostly-opaque fill and a large blur; BitChord chose a
lightly-tinted, much more transparent fill and a small blur, and recovers definition at the
edges with something CSS cannot do.

| Signal                     | BitChord                                      | Ours (ADR-0008)                    |
| -------------------------- | --------------------------------------------- | ---------------------------------- |
| Blur radius                | **8 dp**                                      | 20 px                              |
| Surface tint alpha         | **0.40**                                      | 0.82                               |
| Saturation                 | **150 %** (`1 + 0.5·vibrancy`)                | 180 %                              |
| Tint colour                | `#FAFAFA` / `#121212`                         | `--color-surface-1` @ 0.82         |
| Edge rim                   | 0.5 dp hairline, white @ 0.10                 | `--glass-border`                   |
| **Edge refraction (lens)** | **~24 dp displacement**                       | **none — see the limit**           |
| Backdrop sampling          | **0.33 ×** resolution                         | n/a (compositor-managed)           |
| Fallback                   | solid fill, + a "reduce dynamic blur" setting | solid fill + "Reduce transparency" |

Three findings, in order of consequence:

1. **The "liquid" part is a lens, and CSS cannot express it.** BitChord's glass displaces the
   backdrop at the edges — a refraction term (height and amount each 0.5 × a 48 dp maximum, so
   ~24 dp of displacement), which is what makes the surface read as a _pane of glass_ rather than
   a blur. `backdrop-filter` offers `blur()` and `saturate()` and no displacement. **A CSS port is
   therefore an approximation by construction**, and the rim has to be faked with a hairline plus
   a directional highlight — which is exactly the fallback path BitChord itself keeps for devices
   where the lens is unsupported. This is the single most important limitation in this entry.
2. **Their alpha is below ours on purpose, because a scrim does the contrast work.** At 0.40 the
   fill cannot carry text on its own; the readability comes from an explicit scrim/wash over the
   blur, a black-or-white content tint chosen from the surface luminance, and an _inverted_
   selection indicator. That is the same conclusion our slice 18a reached from the other
   direction ("no alpha that still reads as glass can carry a text colour step"), solved by moving
   the guarantee off the fill — which is what `ambient-contrast.test.ts` already asserts about our
   own scrim. So widening to bars does **not** mean adopting 0.40 naively; it means the scrim
   becomes load-bearing on the bars too.
3. **0.33 × sampling is the performance idea worth stealing.** They cap blur work by processing
   the effect at a third of resolution, because a large blur hides the upscale. We cannot
   downscale a `backdrop-filter`, but it is the same insight as our one-stacked-blur cap — and it
   is why "make the bars glass" is a **cost** question, which ADR-0008's method says gets measured
   before it ships.

## 7. Bars, concretely — what "glass on bars" means

The surfaces that carry it, by name, because this is the widening target: `GlassNavBar` (the
bottom navigation, with an inline mini-player dock), `FrostedTopBar` (the top app bar),
`FloatingBottomBar` + `FloatingTabBar` with a `GlassSelectionPill` (the floating pill variant),
and `TopFadeBlur` — a **gradient blur** for artwork-led top bars: full blur along the top edge,
ramping to none further down.

The fade is the transferable detail, and it is tuned rather than guessed: the ramp reaches only
**0.75** of the full blur at its outer edge (the last quarter "buys almost nothing visually and
costs the most"), a wash of **0.42** is laid _over_ the blur across 12 stops, and the run was
shortened **twice** — from 120, then from 88 — because the blur is meant to belong to the top
edge, not to eat a third of the display.

## 8. Artwork-driven theming

The mechanism behind the monochrome palette, and the part our canon has not built yet:

- **24 swatches**, sampled from a **128 px** decode of the artwork;
- the accent is chosen by **`hsl_saturation × sqrt(population)`** — deliberately rewarding a
  colour that is both vibrant _and_ actually present, so a large dull region cannot win;
- swatches below a **0.08 chroma** floor are treated as grey and rejected;
- the player tint is clamped to saturation **0.18 – 0.40** at lightness **0.88**, and a **260 ms**
  fade carries a track change rather than snapping;
- the status-bar scrim is derived from the artwork's **relative luminance** (WCAG, averaged in
  linear light), interpolating between a minimum and maximum alpha;
- a **128-entry** seed cache.

**Take, in principle.** This is the concrete version of "artwork as the only colour" — derivation
rather than decoration. It is also the change in this whole set most likely to break a contrast
ratchet, so if it is adopted it needs its own measurement, not this table.

## 9. Take / Reject

**Take.** (a) The bar-glass arrangement, with the **fade** — glass belongs to the edge the bar
occupies, not to a full-height pane. (b) **0.33 × sampling** as the permission to treat blur
resolution as a knob. (c) The artwork-derived accent as the next step for our existing
artwork-as-colour canon. (d) The retirement of a brand accent in favour of artwork colour, which
validates our own amber-vs-artwork tension rather than resolving it.

**Reject.** (a) **Everything GPL-3.0** — no code, no asset, no resource, no string (§10). (b) The
permission set and the telemetry SDK surface. (c) SF Pro. (d) The 0.40 fill adopted bare — it is
safe in BitChord because a scrim and a luminance-chosen content colour are part of the same
design, and taking the number without them would be taking the cause without the cure.

**Limit, and it governs the whole idea.** The refraction lens is not portable to CSS. Any port we
build is a blur-and-tint approximation wearing a hand-drawn rim, and it should be described that
way rather than called "liquid glass".

## 10. Licence

BitChord is **GPL-3.0**; this project is MIT. No code, asset, drawable, layout, font or string
from it may be copied, and none was. Only measured values and behavioural observations inform our
own implementation, which is written fresh against our own tokens.
