# extracted — MD Vinyl, the stage (iOS + Android)

## 1. Identity

A proprietary iOS/Android music player (by Miidii Tech; iOS v3.8.2, Android v2.6.7 at time of
inspection) whose whole identity is **playback as a physical object**: album art rendered as a
spinning vinyl platter on a themed desk, with a tonearm that drops on play. It is the set's
**now-playing reference** — the largest single visual distance between Resonance and the feel the
brief asks for.

The Android binary is checked separately in `mdvinyl-android.md` (widgets, permissions, motion
resource inventory, and what we refuse to ship).

## 2. Coverage

Observed: the App Store listing and its screenshots, the Google Play listing, and a public
interaction inventory (60fps.design's MD Vinyl page — previews only; the full shots are gated).
No logged-in capture of the live player, so interaction detail comes from the public inventory.

## 3. Palette

- **Main themes: dark and cream**, plus broader themed stages on Android — near-black, cream, and
  saturated colour backgrounds. _(Approximate, from listing screenshots.)_
- The platter is album art in a circle with a **centre label**; the stage colour is a theme
  choice, not a per-album colour extraction.
- Nothing is copied. Resonance keeps one canvas (`DESIGN.md` §2) and expresses the stage with the
  **ambient wash + scrim** treatment shipped in slice 18e.

## 4. Typography

Not extractable at usable fidelity from listing screenshots. Resonance's type system stands
(`DESIGN.md` §3); the transferable observation is that the stage gives the **track title** the
visual weight and reduces everything else to a small readout.

## 5. Shape

- **Widget radius ~20–24px** (Android; approximate from screenshots — see `mdvinyl-android.md` for
  the counted facts).
- Platter = circle; the label is a concentric disc; the tonearm is a rounded arm with a pivot.
- The stage is a **desk surface**, so the object casts depth against it rather than sitting in a
  flat card. This is what a "now playing card" cannot do.

## 6. Layout

- The now-playing surface is a **single vertical stage**: stage surface → platter + tonearm →
  title/meta readout → transport row styled like hardware (knobs / a transport bar).
- Themes change the **stage**, not the layout — a light/cream stage and a near-black stage share
  one geometry.

## 7. Components observed

- **Platter** (art as vinyl: circle + centre label; spin state tied to playback).
- **Tonearm with needle-drop** on play — the motion identity.
- **Three-dimensional album picker** — a perspective carousel for choosing an album.
- **Now Spinning card / round vinyl widget / extra-large art widget** on the home screen — the
  same object pushed out to the OS (`mdvinyl-android.md` has the size matrix).
- **Themed stage selector**, presented as app appearance options.

## 8. Motion

The reference's motion vocabulary as observed publicly (60fps.design inventory): needle-drop on
play, continuous slow platter rotation while playing, a 3D album picker, perspective list
transitions, a widget carousel. Android's compiled resources back this up with **named** animators
(`anim_vinyl_rotate`, `anim_rotate_{fast,slow}`, `anim_rotate_eccentric_{fast,slow}`,
`anim_shape_rotate_{fast,slow}`) and dedicated interpolators — i.e. **rotation is a state machine
with speed variants and an off-centre ("eccentric") variant, and easing lives in named resources,
not inline values.**

**Take (shape, not values):** our vinyl mode should expose **named motion tokens** —
`spin-fast`, `spin-slow`, `wobble` — gated by the existing reduced-motion rule and the
`full`/`simplified` preference, implemented in CSS (a rotation needs no motion library). The
durations are **ours**, chosen to match the shape and validated on device; the reference's exact
values are recorded as evidence and deliberately not copied. → `DESIGN.md` §9 (motion
vocabulary).

## 9. Accessibility signals

The listing claims a dark interface, not relying on colour alone, and sufficient contrast. Two
things follow for us, and both cut against a literal copy of the reference:

1. **A themed cream/saturated stage is a contrast surface.** Every stage colour must be
   contrast-checked against the text on it, which is why Resonance's stage keeps the shipped scrim
   contract (solid `--bg` plateau to 50% of the viewport) instead of an arbitrary theme colour
   behind text.
2. **Rotation must stop for `prefers-reduced-motion`** and under the `simplified`/`off` vinyl
   preference. Our existing rule already does this; the new tokens inherit it.

## 10. Borrow for Resonance

**Take:**

- **The stage treatment** — a surface with depth behind the artwork, rather than artwork in a card.
  Shipped as the ambient wash + scrims (slice 18e), with the contrast problem solved by the scrim
  rather than by the fill.
- **One physical metaphor, and restraint everywhere else.** One object moves (the platter); the
  chrome does not. Any second animation must justify itself against that rule.
- **Motion as named state tokens** (`spin-fast`/`spin-slow`/`wobble`), with easing in named
  resources rather than inline values, reduced-motion gated. → `DESIGN.md` §9.
- **The themed stage as a preference**, not a fixed look — in our system that is the existing
  vinyl mode (`full`/`simplified`/`off`) plus the reduced-transparency opt-out, not five bespoke
  palettes.

**Skip / reject:** the **five bespoke widget palettes** (they multiply the contrast-audit surface
for no gain over light/dark plus accent); the **paywall/subscription/ads UX** and per-size premium
upsell layouts; **true 3D/skeuomorphic rebuilds** of the picker and any WebGL stage (we grow the
metaphor through surface and motion, not a renderer). The attributed SDKs in the Android build are
listed and rejected in `mdvinyl-android.md`.

## 11. Evidence pointers

`replica/recon.md` (sources: 60fps.design/apps/md-vinyl · App Store id1606306441 v3.8.2 · Google
Play listing · Apple Music Web). Motion resource names and counts: `replica/mdvinyl-android.md`.
Captures stay gitignored in `replica/screens/`.
