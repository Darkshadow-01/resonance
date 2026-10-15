# ADR-0008: Bounded glassmorphism — overlays only, measured

## Status

Accepted (2026-10-15) — direction chosen by the project owner; the shipping envelope
calibrated by the slice-18a probe (`tests/e2e/glass-probe.spec.ts`).

Amends [ADR-0007](0007-design-canon-v3.md) (the glassmorphism ban), openly and in place.

## Context

- ADR-0007 kept "no glassmorphism" and explicitly rejected NaviBeat's frosted glass. The
  reason recorded for it in `docs/design-references/decisions.md` was **reference-driven**:
  none of the ten sampled sites used `backdrop-filter` in its shell. The last
  `backdrop-blur-sm` usages were removed in Phase 3c and the now-dead `--glass-*` tokens
  were deleted.
- **The reference set changed, so that reason no longer holds.** MD Vinyl ships glass as a
  first-class material — on Android through `dev.chrisbanes.haze` (`HazeSourceNode` /
  `GraphicsLayer`, `BlurEffect(renderEffect = …)`, plus **pre-rendered blur assets** for
  API < 31), and on iOS as a translucent pill with `backdrop-blur` measured at **20–40px**.
  Apple's own web recipe is `backdrop-filter: saturate(180%) blur(20px)` with an
  ~0.8-alpha tint (`rgba(255,255,255,.8)` light, `rgba(22,22,23,.8)` dark).
- Re-examining a rejection is not the same as reversing it. The concerns ADR-0007 actually
  named — **contrast over unknown backdrops** and **paint cost** — are still live. Slice 18a
  was therefore run _before_ any token was written, to settle both with numbers.
- Measured (tokens read from the live document; worst case = text over pure-**white**
  artwork, then pure-**black** artwork — the two extremes, so no artwork can fail if both
  pass):
  - `--color-surface-1` beats `surface-2` at **every** alpha: in a dark theme with light
    text the darker fill wins against both extremes, so the chrome fill steps **down** the
    ladder rather than up.
  - `--text-primary` clears AA (4.5:1) from alpha **0.65**; at 0.82 its worst case is
    **9.05:1**.
  - `--text-secondary` reaches 4.5:1 only at alpha **0.90 + scrim 0.18** (ceiling 4.63) —
    i.e. only when the surface is effectively opaque. At 0.82 it is **3.53:1**.
  - Chromium resolves `blur(20px) saturate(1.8)` and does **not** recognise
    `-webkit-backdrop-filter`.
  - Paint cost over a scrolling 200-row list, identical content, glass bar vs solid bar:
    **+46 % p50 at 20px, +58 % at 30px, +85 % at 40px**.
- Two things CSS cannot reproduce, stated rather than faked:
  - **Vibrancy.** Apple's material lifts _secondary_ text toward the foreground; there is
    no CSS equivalent. That is exactly why the measured secondary ceiling is so low, and it
    is the honest shape of the fidelity gap.
  - **Desktop show-through.** The Tauri window is opaque, so glass blurs in-app content
    only — never the desktop behind it.

The owner's directive is explicit: match MD Vinyl and Apple Music as closely as possible,
default **on**, on **both** Android and desktop.

Options considered:

1. **Keep the ban.** Rejected: its recorded reason is false against the current references,
   and the treatment has been asked for on both platforms.
2. **Adopt glass as a general surface treatment** (cards, rows, page backgrounds).
   Rejected: the probe prices a blurred overlay at roughly **+46–85 %** frame time, and a
   content plane full of such layers would spend that everywhere for a look that mostly
   hides the content it sits on.
3. **Bounded glass** — a closed allow-list of overlay surfaces, a measured envelope, a
   solid fallback and a user opt-out.

## Decision

Adopt option 3.

**Glass is an overlay material, not a surface colour.** It may appear only on: the
now-playing bar; the ambient art backdrop behind it and the full-screen player; the queue
sheet; dialogs and their scrims; and toasts. It must **never** appear on the content plane —
cards, list rows, or any list or page background. This is the canon's existing "transient
surfaces come forward" idea, with translucency as the mechanism instead of a surface step.

**The envelope is measured, not chosen by eye:**

- fill `--color-surface-1` (not `surface-2` — the probe shows darker wins);
- fill alpha **0.82** (primary worst case 9.05:1; within a step of Apple's 0.8);
- blur **20px** (the cheapest radius measured; 30px and 40px cost 58 % and 85 %);
- `saturate(180%)`;
- both `backdrop-filter` and `-webkit-backdrop-filter` are declared, and whichever the
  engine understands applies.

**Hierarchy on glass comes from size and weight, not colour.** Because no alpha that still
reads as glass can carry a text _colour step_ over arbitrary artwork (the measured
secondary ceiling above), a glass surface carries `--text-primary` only. Secondary or muted
text that must sit on glass is promoted, or moves onto a solid sub-surface inside the
glass. This cost is accepted knowingly; it is as close as CSS gets to vibrancy.

**Always degradable, never load-bearing.**

- **Solid fallback** — under `@supports not (backdrop-filter: blur(1px))` the same surface
  renders as opaque `--color-surface-1`. Nothing depends on the blur rendering.
- **Opt-out** — a "Reduce transparency" setting (default off, so glass is **on** by
  default) and `prefers-reduced-transparency: reduced` both force the solid path.
- **Cost guard** — the ambient backdrop is static, not animated, and at most one blurred
  layer may stack over another in a region.

**Naming.** The resurrected `--glass-*` token names are reused deliberately, so code
archaeology shows the Phase-3c deletion was **superseded, not accidental**.

**Reject:** blur on the content plane; pre-rendered blur bitmaps (MD Vinyl renders them for
API < 31, but our WebView gives real runtime blur at Android API 26+ — an advantage to be
verified rather than discarded); bespoke per-surface blur values (one envelope, until a
probe justifies more); glass as the background of any scrollable list.

## Consequences

- ADR-0007's ban is **amended here, in the open** — not edited quietly out of that record.
  Its contrast and paint-cost concerns remain in force, and 18a exists because of them.
- `DESIGN.md` v3 gains a glass tier section; `docs/design-references/decisions.md` and
  `design-brief.md` are corrected where they assert that no sampled site uses blur.
- `design-enforcement.test.ts` gains a ratchet: `backdrop-filter` may appear **only** in
  `src/app.css`, never in a component; the shipped alphas are asserted against the composite
  contrast maths (`src/lib/utils/contrast.ts`) over **both** worst-case backdrops.
- Until slices 18c/18d land, nothing in `src/` uses blur; the probe stays green and the
  ratchet is trivially satisfied.
- **Risk — desktop paint cost is unmeasured.** The probe runs in Chromium (Blink), a fair
  proxy for the Android WebView but not for WebKitGTK. Support is expected (this box runs
  WebKitGTK 2.54.1, past the release where WebKit shipped unprefixed `backdrop-filter`) and
  the fallback covers its absence; the _cost_ is left explicitly unverified rather than
  assumed, and is owed as a real-app check before release.
- **Risk — mobile GPU variance.** A full-width blur over a scrolling list is the expensive
  case, and the probe quantifies it only on desktop-class headless compositing. On-device
  numbers are owed alongside the Android evidence row.
