# 42 — Now Playing: the record, volume, playback state

Type: task
Status: resolved
Priority: P1
Owner: engineering-frontend-developer
Blocked by: -

## Resolution (2026-10-14, verified against code)

All four items landed in the working tree and were committed in `4cbee55`:

1. Volume on the destination: `FullPlayer.svelte:608` renders
   `VolumeControl idPrefix="full"`; disabled path renders
   `full-volume-unavailable-note` (`FullPlayer.test.ts:642-653`).
2. Crossfade/preload readout: `FullPlayer.svelte:611-629` — mono meta row
   states configured crossfade, preload state, and a blocked crossfade
   (`FullPlayer.test.ts:655-707`).
3. Vinyl default ON: `prefs.ts:123` `DEFAULT_VINYL_MODE = 'full'`; Full /
   Simplified / Off all persisted (`FullPlayer.test.ts:478-570`).
4. Grooves: `app.css:299` `repeating-radial-gradient` on `.vinyl-disc`;
   reduced-motion static rule `app.css:343`.

## Problem

`/now-playing` is the emotional center of the product (brief §7) but is incomplete against it:

1. `FullPlayer.svelte` has **no volume control** — the mini `NowPlaying.svelte` does
   (`:280-310`), the destination route does not.
2. **Crossfade / preload state is never surfaced**, though `player.svelte.ts` implements the
   ramp and `_crossfadeBlocked`.
3. Vinyl mode **defaults OFF** (`prefs.ts:97-100` → `=== 'true'`), so the default destination
   is a plain art card. Brief §7 asks for a setting to *disable or simplify* — implying it is
   the default experience.
4. The disc has **no grooves** (`FullPlayer.svelte:394-397`: disc + label + hole only), so it
   reads as a progress ring, not a record.

## Files to change

`src/lib/components/Player/FullPlayer.svelte`, `src/lib/services/prefs.ts`,
`src/app.css` (vinyl styles), `src/lib/components/Player/__tests__/FullPlayer.test.ts`,
`src/routes/settings/__tests__/page.test.ts`

## Implementation approach (per design contract §11)

- Disc gains concentric groove rings via `repeating-radial-gradient` at ≤6% contrast; label
  keeps ambient/`--accent`; spindle hole stays. Rotation only while `isPlaying && !reducedMotion`.
- Vinyl mode default becomes ON; Settings → Playback offers **Full / Simplified / Off**.
  "Simplified" = sleeve only, no disc, no rotation (the low-motion, low-decoration option).
- Volume slider added to the destination, reusing the mini-player's semantics: `aria-label`,
  `disabled` + `aria-describedby` note when `player.supportsVolume` is false (native audio).
- A playback-state readout row exposes crossfade/preload status in mono meta type, and a
  blocked-crossfade condition is stated, not silent.
- No `filter`, no animated `box-shadow`, no blur. Reduced motion keeps the composition.

## Acceptance criteria

- Volume present, keyboard-operable, honest when unsupported.
- Disc rotates only while playing; static under reduced motion.
- Vinyl default ON; Full/Simplified/Off all selectable and persisted.
- Crossfade/preload state visible.
- Zero new transition durations or easings outside the contract scale.

## Tests required

Component: rotation class while playing / not when paused; reduced-motion static; default
vinyl on; three-way setting persists; volume slider present, `aria-label` correct, disabled
path renders the note; crossfade readout renders.
