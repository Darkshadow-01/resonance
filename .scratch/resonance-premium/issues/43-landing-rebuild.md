# 43 — Landing page rebuild (brief §6)

Type: task
Status: resolved
Priority: P1
Owner: engineering-frontend-developer, product-manager, visual-storyteller
Blocked by: -

## Resolution (2026-10-14, verified against code + browser)

Rebuilt `src/lib/views/Landing.svelte` to the §12 narrative:
Hero → Listening ritual → Promises → Surfaces → Trust & privacy →
Connection flow → Closing CTA.

1. Motif: the waveform is gone; the hero now shows the crate + record
   (sleeve, peeking disc with grooves, mono catalog strip, amber
   now-playing state) — the same object as §11, static.
2. Track numbers: hero rows carry `01/02/03` in data; the current row
   shows the now-playing indicator (was a hardcoded "3" twice).
3. Eyebrow: "For the music you already own" — no protocol term in the
   first viewport (guarded by test).
4. Claim drift fixed: "Originals by default … cap the bitrate and only
   that changes" (both the feature row and the how-section chip).
5. New sections: listening ritual (three beats with live fragments),
   product surfaces (six shipped surfaces), trust & privacy (keychain,
   HTTPS, no telemetry, opt-in scrobbling; protocol names moved here
   and explained).
6. Inline-style count for the file went DOWN (42 → 41) — the T27
   ratchet in `design-enforcement.test.ts` enforced this.

Tests: `src/routes/__tests__/landing.test.ts` (10 tests: section order,
one h1 + no level skips, no protocol term in hero, honest claims, real
track numbers, no waveform, static record, CTA links, decorative
fragment hidden, protocol explained only in trust) and
`public-screens.spec.ts` "landing renders every narrative section"
at 390 and 1280. Visual QA via browser at 390/1280.

## Problem

`src/lib/views/Landing.svelte` is a competent but generic product page and misses §6:

1. **No memorable Resonance motif.** The hero visual is a decorative waveform
   (`:18-23,144-157`) — a chart with no data behind it (§5 banned).
2. **Hero bug:** non-current rows hardcode track number `3` (`:177`) — two rows show "3",
   the current row shows nothing.
3. **Protocol jargon above the fold:** eyebrow reads "Local-first Subsonic client" (`:104`).
4. **Missing sections:** listening ritual, product surfaces, trust & privacy.
5. **Claim drift:** "Original files, not transcodes" (`:33`) contradicts the shipped
   `maxBitRate` transcoding preference (`prefs.ts:107`).
6. **No live product fragment** that demonstrates what is distinctive about Resonance.

## Files to change

`src/lib/views/Landing.svelte`, `src/routes/__tests__/` (landing tests), `src/app.css` if a
motif class is needed.

## Implementation approach (design contract §12)

Reorder to: **Hero → Listening ritual → Promises → Surfaces → Trust & privacy → Connection →
Closing CTA.**

- **Hero motif = the crate + the record.** Replace the waveform with a composed live fragment
  that uses *real* components: an album sleeve with the disc peeking out, a mono catalog strip,
  and one amber "now playing" state. This is the same object as §11, seen dry — the promise the
  player later pays off.
- Eyebrow becomes plain language; protocol names move to the trust section where they are
  explained, not asserted.
- **Listening ritual:** three-beat visual of browse → sleeve → needle/play. Motion only where
  it explains (respects reduced motion).
- **Product surfaces:** Browse, Search, Now Playing, Queue, Downloads, Lyrics — shipped items
  only, no "planned" features dressed as shipped.
- **Trust & privacy:** human copy on credentials, HTTPS, no telemetry, opt-in scrobbling.
  No raw MD5/protocol jargon.
- **Claim fix:** transcode wording must match `maxBitRate` behavior.
- Responsive: 390 / 768 / 1024 / wide. No horizontal scroll.

## Acceptance criteria

- Six §6 sections present in order.
- Zero hardcoded track numbers; hero data reads correctly.
- No protocol term in the first viewport.
- No claim contradicted by shipped behavior.
- Keyboard + SR navigable; reduced-motion compliant; fast first paint.
- Screenshots at 390, 768, 1024, wide.

## Tests required

Vitest: section presence, claim copy, no `Subsonic` above the fold, no decorative-only markup
errors. Playwright: landing renders each section at 390 and 1280; CTA still reaches `/login`.
