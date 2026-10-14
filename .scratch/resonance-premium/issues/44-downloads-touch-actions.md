# 44 — Touch-visible row actions on Downloads

Type: task
Status: open
Priority: P1
Owner: engineering-frontend-developer
Blocked by: -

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
