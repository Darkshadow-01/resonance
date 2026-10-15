# extracted — MD Vinyl, Android APK (the counted reference)

## 1. Identity

The **Android build of MD Vinyl**, inspected as a shipped artifact rather than as screenshots. It
is in the set for two reasons no other reference can serve: it is the **only reference we could
count rather than guess** (resource inventories, size matrices, SDK levels, the exact permission
set a real background music app declares), and it is the **negative reference** — the shipped
inventory of everything we refuse to include, which is the same constraint as the F-Droid goal
seen from the other side.

## 2. Coverage

Read-only inventory of the user-provided APK: **`md.vinyl.apk.v2.6.7.apk`, 19.4 MB**, package
`tech.miidii.mdvinyl_android`, versionName 2.6.7 / versionCode 189, versionCode-backed single
non-split APK. Tools: `unzip -l` (structure/listing) and the local Android SDK `apkanalyzer`
(`manifest print`). **Nothing was extracted into the repo.** A deeper REA pass (dex/resources) is
available and is the right tool for reading durations and easings; it has not been run, and this
file does not pretend to have one.

## 3. Palette

Not read from the APK's palette files (that would mean extracting them). The observable fact is
the **theme set** at the drawable level: `bg_app_widget_{black, orange, pure_black, white,
classic}` and matching `$widget_base_circle_*` — i.e. the widget ships **five colourways**.

**Reject.** Five bespoke palettes multiply the contrast-audit surface for no gain over
light/dark plus accent, and they are exactly the kind of hard-coded colour set this repo's
orphan-token and contrast ratchets exist to prevent. Our widget draws from the `DESIGN.md` token
set instead.

## 4. Typography

Not applicable — Android widget and Compose typography, platform-driven. No claim recorded.

## 5. Shape

Structural facts (counted, not estimated):

| Signal                                   | Value                                                     |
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

Two structural lessons:

1. **A widget is a size matrix, not a widget.** Two families × (6+1) and 5 sizes, each layout
   paired with an `_info` variant and a **`_premium_hint`** variant (every size has a locked-state
   upsell).
2. **Geometry lives in resources** (154 layouts, 364 drawables) rather than being derived from
   tokens — which is why the theme set multiplies: each colourway needs its own drawables. Our
   widget should derive geometry and colour from tokens so a size is a layout decision, not a
   resource fork.

## 6. Layout

Widget size buckets as above. The `classic` family is the art-and-transport widget; `vibe` is the
larger composition. `x_large_vinyl_only` is a stage widget with no chrome — the "object on the
home screen" idea taken to its conclusion.

**Take 2–3 sizes** (small: art + play; medium: art + transport + title; large: + queue) against
**one amber canon**, drawn from tokens. **Skip** the per-size premium-hint upsell layouts — there
is no paywall in this app.

## 7. Components observed

- **Widget providers** (two families, size matrix above, `res/xml/ap_widget_*_info.xml` metadata).
- **The canonical background-audio permission recipe** — `INTERNET`, `ACCESS_NETWORK_STATE`,
  `ACCESS_WIFI_STATE`, **`WAKE_LOCK`**, **`RECEIVE_BOOT_COMPLETED`**, **`POST_NOTIFICATIONS`**,
  **`REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`**, plus manifest `<queries>` for
  `android.media.browse.MediaBrowserService`, MAIN/LAUNCHER and SEND/SENDTO. The first six are the
  minimum set a real background music app declares: wake lock while playing, resume after boot, a
  media notification, the battery-optimisation exemption prompt, and a media-browser query so the
  app is discoverable by car/assistant UIs. **We reimplement exactly that set** in our own Kotlin
  foreground service (ADR-0006).
- **Stack**: Kotlin + Jetpack Compose + Material 3, with Material Components XML still present
  (`abc_*`, `mtrl_*`, `m3_*`, `m3expressive_*` state lists) for widgets and legacy components. Two
  dex files (11.6 MB + 1.4 MB) — a large, R8-processed app.

## 8. Motion

Compiled animation resources present (counted): `anim_vinyl_rotate`,
`anim_rotate_{fast,slow}`, `anim_rotate_eccentric_{fast,slow}`, `anim_shape_rotate_{fast,slow}`,
with **44 animators and 18 interpolators** in total.

**The pattern, and the whole reason this file exists:** the platter's rotation is a **state
machine with speed variants** (`fast`/`slow`) and an **eccentric** (off-centre) variant, and
easing/duration live in **named** interpolators rather than inline values. Our vinyl mode mirrors
the _shape_: named tokens `spin-fast`, `spin-slow`, `wobble`, gated by the reduced-motion rule and
the `full`/`simplified` preference, implemented as CSS. **The values are not read out and not
copied** — reading them is the REA pass this file explicitly has not run.

## 9. Accessibility signals

The manifest's `targetSdk 35` and `minSdk 26` are the useful signal: they bound what an Android
music client can assume in 2026 (no pre-Oreo devices, so notification channels, foreground-service
types and battery-optimisation exemption flows are all available). Our own Android target is
recorded in ADR-0006; nothing here sets our a11y bar.

## 10. Borrow for Resonance

**Take:** the size-matrix shape for the Android widget (2–3 sizes, from tokens, one accent);
the canonical permission/queries recipe for the background playback service; the motion
vocabulary _shape_ (named tokens, speed variants, eccentric variant); and the discipline of
reading a shipped artifact for **counts and structure** instead of estimating.

**Reject explicitly (all present in the APK):** **AppsFlyer**
(`assets/com/appsflyer/internal/…`), **Firebase common + Crashlytics** (`res/raw/firebase_*_keep.xml`),
**RevenueCat** (`purchases_defaultsRelease.kotlin_module`), **Google Play Billing**
(`res/raw/com_android_billingclient_*`, phenotype config), and `com.google.android.gms.permission.AD_ID`
in the manifest. Attribution + crash telemetry + subscription paywall. Beyond taste, this is what
makes the F-Droid track possible: an F-Droid build cannot carry proprietary telemetry or Play
Billing, so "zero analytics" and F-Droid are the same constraint.

## 11. Evidence pointers

`replica/mdvinyl-android.md` — the full inventory, the guardrail (no asset, drawable, layout,
string or code may ever be extracted), and the tool list (`unzip -l`, `apkanalyzer manifest
print`). REA is the tool for the deeper pass on durations/easings; that pass produces numbers and
structure only.
