# ADR-0007: Design canon v3 — absorb the new references, keep the audits

## Status

Accepted (2026-10-15) — direction chosen by the project owner during Track A planning.

**Amended 2026-10-15 by [ADR-0008](0008-bounded-glassmorphism.md): the glassmorphism ban in
this ADR is lifted for a bounded set of overlay surfaces, with a measured envelope.
Everything else here stands — and this ADR's contrast and paint-cost concerns are precisely
why ADR-0008 was calibrated by probe instead of by taste.**

**Executed 2026-10-15 (slice 18g): the reference-doc rewrite this ADR's decision item 6 called
for is done** — `docs/design-references/` is re-anchored to the app-reference set (NaviBeat /
AmpSonic / MD Vinyl / Apple Music Web) as its canon, with the 2026-09 web-gallery evidence kept
as the archived measured record behind `decisions.md` rows 1–15. The context below is left as it
was written, when the ten-site base still was the canon.

## Context

- `DESIGN.md` is at v2: a warm charcoal surface ladder 0–4, a single amber accent, no
  pure black, **no glassmorphism**, audited AA contrast (with the Surface-3 residual
  documented and accepted), and it is **enforced** — `design-enforcement.test.ts` ratchets
  raw-millisecond usage and inline styles, and coverage floors guard the rest.
- `docs/design-references/` holds a 10-site evidence base (`sites.md`, `design-brief.md`,
  `decisions.md`, `extracted/*`), and `replica/recon.md` holds the slice-11 design-language
  recon (MD Vinyl iOS + Apple Music Web) that slices 12–13 executed against.
- The new references add three specifications the canon does not yet carry:
  - **An accent-colour system.** NaviBeat ships six presets plus a full picker and a hex
    field, amber as the default, with the foreground flipping black/white automatically
    and the gradient following the choice.
  - **A widget spec.** The MD Vinyl Android APK ships a size matrix (11 layouts) across
    five themes, each size with an upsell variant.
  - **A motion vocabulary.** The same APK names its platter motion
    (`anim_vinyl_rotate`, `anim_rotate_{fast,slow}`, `anim_rotate_eccentric_*`) — i.e.
    spinning is a state machine with speed variants, not one loop — with 44 animators and
    18 interpolators carrying the curves.
- The project owner chose "rewrite refs, DESIGN v3": rewrite the reference set and version
  the canon, **without discarding the measured contrast work**.

Options considered:

1. **Overwrite everything and drop the audits** — rejected: throws away verified AA work
   and the tests that keep it true.
2. **Add new docs, leave the old canon untouched** — rejected: leaves two competing
   sources of truth.
3. **Rewrite the reference and recon docs to the new source set; version `DESIGN.md` to
   v3, absorbing the new specifications while keeping the audited rules and their
   enforcement.**

## Decision

Adopt option 3.

**Keep, unchanged and still enforced:** amber as the single accent; the warm charcoal
surface ladder 0–4; no pure black, no cold slate, **no glassmorphism** (NaviBeat's frosted
glass is explicitly not adopted; **amended by ADR-0008** — the ban is lifted for a bounded
set of overlay surfaces, on a measured envelope, and only there); the AA contrast rules
including the documented Surface-3 residual; the `design-enforcement` ratchets; the 14px
body floor; one accent per screen.

**Add in v3:**

1. **Accent system.** Amber stays the default; a small preset set plus a custom picker.
   The foreground drawn on the accent flips black/white automatically and is
   **contrast-checked, not eyeballed**; the ratchet gains a token assertion. The picker
   must clamp to AA or state its own warning — an accessible accent is a requirement, not
   a nicety.
2. **Vinyl motion tokens.** Named tokens — `spin-fast`, `spin-slow`, `wobble` — with values
   recorded from the reference as numbers in evidence (never copied code or art). Gated by
   the existing reduced-motion rule and the `full/simplified` preference, implemented in
   CSS only (`animate` skill rule 5: no motion library for a rotation).
3. **Configurable surfaces.** Home row pin/hide and a configurable player-button set, with
   **opinionated defaults that ship** (the AmpSonic pattern). Configuration must not become
   a settings wall; changing the defaults is opt-in.
4. **Widget spec.** The Android widget is 2–3 sizes × light/dark drawn from the `DESIGN.md`
   token set — **not** bespoke per-widget palettes.
5. **Honesty in the UI copy.** An audio-format badge that shows _what is actually playing_
   (including when the server transcoded), and a "state the limit" rule for platform
   caveats (casting and equivalent transports). The copy lives in a spec section, not
   inline in components.
6. **Reference docs rewritten.** `sites.md`, `design-brief.md`, `decisions.md` and
   `extracted/*` are rewritten to the NaviBeat / AmpSonic / MD Vinyl set; `replica/recon.md`
   is extended by the three Track A recon docs.

**Reject:** MD Vinyl's five bespoke widget palettes (multiplies the contrast-audit surface
for no gain over light/dark plus accent); NaviBeat's frosted glass; per-size paywall or
upsell layouts; skeuomorphic 3D (stays `skip` in `replica/features.csv`).

## Consequences

- `DESIGN.md` goes to v3 with a dated changelog block; `design-enforcement.test.ts` is
  extended (accent tokens, motion token names, no raw ms outside `animation*`/`@keyframes`);
  the contrast ratchet is re-run for every palette the accent picker can produce.
- The reference rewrite is a docs-only slice. Actual UI changes land in Track B as their
  own slices, each with a probe and a test — not as one large restyle.
- **Risk** — an accent picker can produce unreadable combinations. Mitigated by generating
  and contrast-checking the foreground and ratcheting the token set.
- `replica/features.csv` motion rows move from `should` to specified-in-v3; the
  paywall/monetisation and skeuomorphism rows stay `skip`.
