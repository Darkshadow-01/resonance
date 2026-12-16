# 44 — Touch-visible row actions on Downloads

Type: task
Status: resolved
Priority: P1
Owner: engineering-frontend-developer
Blocked by: -

## Resolution (2026-10-14, verified against code)

Landed in the working tree; committed in `4cbee55`:

- Both buttons carry `focus-within:opacity-100 [@media(hover:none)]:opacity-100`
  (`downloads/+page.svelte:205,213`) — the exact AlbumCard guard.
- Accessible names include the title: `Play {row.title}`,
  `Delete download of {row.title}`.
- Tests present: `downloads/__tests__/page.test.ts:189-214` asserts the guard
  classes by source match and both accessible names.

## Problem

`src/routes/downloads/+page.svelte` (2 sites) uses `opacity-0 group-hover:opacity-100
focus-visible:opacity-100` on the **Play** and **Delete** buttons with no `hover:none` guard
and no overflow-menu fallback.

Every other file with the pattern already handles touch: `AlbumCard.svelte` and
`QueuePanel.svelte` append `[@media(hover:none)]:opacity-100 focus-within:opacity-100`;
`TrackRow.svelte` hides `.row-actions` on coarse pointers and shows an overflow toggle instead.
Downloads is the lone holdout — the buttons are invisible on touch, which is exactly the
brief's "hover-only controls fail on touch" finding.

## Files to change

`src/routes/downloads/+page.svelte`, `src/routes/downloads/__tests__/page.test.ts`

## Implementation approach

Match `AlbumCard`: add `focus-within:opacity-100` and `[@media(hover:none)]:opacity-100` to
both buttons so they are visible wherever they are tappable. Buttons keep their existing
`aria-label`s ("Play track", "Delete download") — which should become specific
(`Play {title}`, `Delete {title}`) because two identically-named controls in one list are
indistinguishable to a screen-reader user.

## Acceptance criteria

- Both actions visible on coarse pointers.
- `focus-within` reveals them for keyboard users without hover.
- Each button's accessible name includes the track title.

## Tests required

Vitest source assertions mirroring `QueuePanel.test.ts:275-279` for the guard classes; assert
the accessible name contains the title.
