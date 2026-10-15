# Reference recon: MD Vinyl — Android build (APK)

Clean-room: observations from a local, read-only inventory of the shipped APK
(v2.6.7). **No assets, drawables, layouts, strings or code may ship.** These notes
describe _patterns, numbers and structure_ in our own words. Captures stay
gitignored under `replica/screens/`; nothing is extracted into the repo.

Date: 2026-10-15 · Reconned for: the 60-day "better versions" pass (Track A).
Companion to the design-language recon in `replica/recon.md` (iOS v3.8.2 +
Play listing) — this one is the **Android binary**.

## Source

| #   | source      | location                                           | notes                                                    |
| --- | ----------- | -------------------------------------------------- | -------------------------------------------------------- |
| 1   | Shipped APK | `md.vinyl.apk.v2.6.7.apk` (user-provided, 19.4 MB) | single non-split APK; versionName 2.6.7, versionCode 189 |

Tooling used: `unzip -l` (read-only structure/listing) and the local Android SDK
`apkanalyzer` (`manifest print`). **REA is available for the deeper pass**
(dex/resources) and is the tool for it, not the one used for this inventory.

## Identity & platform

- Package `tech.miidii.mdvinyl_android`; **minSdk 26**, **targetSdk 35**,
  compileSdk 36. Two dex files (11.6 MB + 1.4 MB) — a large, R8-processed app.
- **Stack: Kotlin + Jetpack Compose + Material 3**, with Material Components XML
  also present (`abc_*`, `mtrl_*`, `m3_*`, `m3expressive_*` state lists,
  `androidx.graphics.path`, `datastore`). So: a Compose UI with classic XML
  layouts retained for widgets and legacy components.
- **Version skew vs the design recon**: Android 2.6.7 here vs iOS 3.8.2 in
  slice 11. Treat anything present in _both_ snapshots as the stable pattern.

## Permissions (this is the canonical background-audio recipe)

`INTERNET`, `ACCESS_NETWORK_STATE`, `ACCESS_WIFI_STATE`, **`WAKE_LOCK`**,
**`RECEIVE_BOOT_COMPLETED`**, **`POST_NOTIFICATIONS`**,
**`REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`**, plus
`com.google.android.gms.permission.AD_ID` (ad attribution).
Manifest `<queries>` include **`android.media.browse.MediaBrowserService`**,
MAIN/LAUNCHER, and `SEND` / `SENDTO` (share intents).

**Lesson for ADR-002 (Android playback service):** the first six permissions are
the minimum set a real background music app declares — wake lock while playing,
resume-after-boot, media notification, battery-optimisation exemption prompt, and
a media-browser query so the app is discoverable by car/assistant UIs. That is the
recipe we reimplement in our own Kotlin foreground service. The last one
(`AD_ID`) plus everything in the next section is exactly what we do **not** ship.

## What it ships that we will not (privacy / F-Droid)

Present in the APK: **AppsFlyer** (`assets/com/appsflyer/internal/…`),
**Firebase common + Crashlytics** (`res/raw/firebase_*_keep.xml`),
**RevenueCat** purchases (`purchases_defaultsRelease.kotlin_module`), and
**Google Play Billing** (`res/raw/com_android_billingclient_*`, phenotype config).
Attribution + crash telemetry + subscription paywall.

We adopt none of it. Beyond taste, this is what makes the **F-Droid** track
possible: an F-Droid build cannot carry proprietary telemetry or the Play
Billing client. Our "zero analytics" canon and the F-Droid goal are the same
constraint seen from two sides.

## Widget system (the half of the original ask that was missing)

Two **widget families**, each with a size matrix and an upsell variant:

- **`classic`**: `small`, `medium`, `medium_1_row`, `medium_compact`, `large`,
  `x_large` — each with an `_info` layout and a **`_premium_hint`** layout
  (i.e. every size has a locked-state upsell), plus `x_large_vinyl_only`.
- **`vibe`**: `small`, `medium`, `large`, `rectangle`, `rectangle_compact`.
- Provider metadata: `res/xml/ap_widget_classic_*_info.xml`,
  `res/xml/ap_widget_vibe_*.xml`.

**Theme set** (drawables): `bg_app_widget_{black, orange, pure_black, white,
classic}`, `$widget_base_circle_{black, orange, pure_black, white}`,
`ic_widget_theme_transparent`, plus an `example_appwidget_preview`.

**Pattern we take:** a widget is a **size matrix × theme set**, not one widget.
We already have a `full/simplified` vinyl preference — the Android widget should
expose **2–3 sizes** (small: art + play; medium: art + transport + title;
large: + queue) against **one amber canon** (no five-theme replication; themes are
a light/dark + accent concern in our system, not five bespoke palettes).
**Pattern we skip:** per-size premium-hint upsell layouts — we have no paywall.

## Motion vocabulary (the "physical object" feel, as numbers)

Compiled animation resources present:
`anim_vinyl_rotate`, `anim_rotate_{fast, slow}`, `anim_rotate_eccentric_{fast,
slow}`, `anim_shape_rotate_{fast, slow}` — plus 44 `res/animator` and 18
`res/interpolator` files.

**Pattern we take:** the platter has a **rotation vocabulary with speed variants**
(fast/slow) and an **eccentric** (off-centre) variant — i.e. the spinning is not a
single loop but a state machine (idle / playing-at-speed / eccentric wobble), and
the easing/duration lives in named interpolators rather than inline values.
Our vinyl mode should mirror that shape: **named motion tokens** for
spin-fast / spin-slow / wobble, gated by the existing reduced-motion rule and the
`full/simplified` preference, implemented as CSS (`animate` skill rule 5 — no
library for a rotation). Exact duration/easing values are recorded as evidence in
the design v3 pass, not copied.

## Numbers recorded for ADR-003 (design v3)

| signal                                   | value                                                     |
| ---------------------------------------- | --------------------------------------------------------- |
| Widget families                          | 2 (`classic`, `vibe`)                                     |
| Widget sizes (classic)                   | 6 + `x_large_vinyl_only` (7 layouts, each with info+hint) |
| Widget sizes (vibe)                      | 5                                                         |
| Widget themes                            | 5 (`black`, `orange`, `pure_black`, `white`, `classic`)   |
| Layout resources                         | 154                                                       |
| Drawables                                | 364 + 95 xxxhdpi + 39 xxhdpi                              |
| `res/anim` / `animator` / `interpolator` | 57 / 44 / 18                                              |
| Color resources                          | 223 (+35 `color-v31` dynamic)                             |
| minSdk / targetSdk                       | 26 / 35                                                   |

## Guardrail

Everything above is **observation for reimplementation in our own system**. The
platter art, tonearm art, widget drawables, theme palettes as files, strings, and
the Kotlin/Compose code are proprietary and must never be extracted, committed or
shipped. The deliverable of a deeper REA pass is a table of _durations, easings,
size buckets and state names_ — numbers and structure — nothing else.
