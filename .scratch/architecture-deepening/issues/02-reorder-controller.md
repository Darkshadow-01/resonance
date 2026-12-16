# 02 — One reorder controller, two adapters

Status: done
Type: task
Blocked by: none

## Goal

One stateful reorder controller owns selection, drag indices, drop target, announcement and the
in-flight guard. Each list supplies only an `apply(order)` adapter. The arithmetic stays in
`listReorderBatch.ts`.

Behaviour is preserved per surface: the queue still applies N sequential `moveTrack` calls; the
playlist still applies one atomic `reorderPlaylist`.

## Current state (verified)

- Pure engine: `src/lib/utils/listReorderBatch.ts:1–437` — `computeDropTargetIndex` (35),
  `computeBlockMoveOrder` (81), `moveSelectionBlock` (162), `planSingleMovesForOrder` (192),
  selection helpers (228–407). Tested in `src/lib/utils/__tests__/listReorderBatch.test.ts`.
- Copy A: `src/lib/components/Player/QueueList.svelte:111–260` — `resolvePlacement` (111),
  `clearDragState` (126), `applyBlockMove` (161), `removeSelectedTracks` (192),
  `handleDragStart` (211), `handleDrop` (241). Apply is sequential `player.moveTrack`
  (176–178).
- Copy B: `src/routes/playlist/[id]/+page.svelte:145–499` — same machine (`resolvePlacement`
  151, `applyBlockMove` 319, `removeSelectedTracks` 363, `handleDragStart` 416, `handleDrop`
  446, `dndRow` 483). Apply is one atomic `reorderPlaylist` (336–339).
- The copies already diverge: a queue batch can fail halfway; a playlist reorder cannot.

## Design

New `src/lib/utils/createReorderController.svelte.ts`:

```ts
export interface ReorderHost<T extends { id: string }> {
  items: () => readonly T[];
  /** The write strategy. Queue: N moveTrack calls. Playlist: one reorderPlaylist. */
  apply: (order: number[]) => Promise<void>;
  /** Optional: surfaces differ on removal too; default is descending removes. */
  remove?: (indices: number[]) => Promise<void>;
  announce: (message: string) => void;
}

export function createReorderController<T extends { id: string }>(
  host: ReorderHost<T>,
): {
  selection: SelectionState;
  draggedIndices: number[];
  dropTarget: DropTarget | null;
  isApplying: boolean;
  startDrag(index: number, event: DragEvent): void;
  resolvePlacement(event: DragEvent): DropTarget | null;
  clearDragState(): void;
  drop(event: DragEvent): Promise<void>;
  moveBlock(direction: BlockMoveDirection, label?: string): Promise<void>;
  removeSelected(): Promise<void>;
};
```

- The controller calls the existing pure helpers; it adds no arithmetic.
- Queue adapter: `planSingleMovesForOrder(len, order)` then `await player.moveTrack(from, to)`
  for each step — byte-for-byte today's loop, including stopping on the first rejection.
- Playlist adapter: `next = order.map(i => tracks[i])`, then one
  `reorderPlaylist(playlistId, next.map(t => t.id))`.
- A11y strings (`formatBlockMoveAnnouncement`, `formatRemovalAnnouncement`) move with the
  controller; the `aria-live` region stays in each page and receives `announce(message)`.
- `isApplying` is the controller's; pages must not keep a duplicate.

## Tests

- New unit tests for the controller with two fake hosts: assert the queue host receives one
  `apply` per block move (and that a rejected move stops the loop), and the playlist host
  receives one `apply` with the final order.
- Keep `listReorderBatch.test.ts` unchanged.
- Existing page tests (`QueueList.test.ts`, `playlist/[id]/__tests__/page.test.ts`) must pass
  with only adapter wiring changes.
- `tests/e2e/reorder-batch.spec.ts` must pass unchanged: this is the behaviour-preservation
  evidence.

## Out of scope

- Changing the apply strategy on either surface.
- Rewriting the pure helpers.
- Moving markup out of the pages.

## Definition of done

- Both pages contain one adapter each and no duplicated drag/selection state.
- No change to the number or meaning of e2e reorder assertions.
- `npm run test` and the reorder e2e spec pass.

## Risks

- `.svelte.ts` runes must be created in component initialisation; do not export a module-level
  singleton.
- Drag handlers are bound in markup. Keep the existing handler names on the controller so the
  markup diff stays small.

## Implementation amendments (found during implementation)

- No `remove` / `removeSelected` on the controller. Removal stays per surface: the queue's
  removals cannot be undone once one fails, while the playlist reconciles the partial set and
  adjusts `song_count`. The controller exposes `reconcileRemoval` / `announceRemoval` so each
  page keeps ownership of its own failure path.
- `apply` resolves a boolean instead of `void`, and a thrown rejection takes the same branch as
  `false`: selection and announcement stay untouched. Both are unit-tested.
- The controller owns `announcement`; the `aria-live` region stays in each page.
- The two reactive effects are registered in the pages and delegate to `sync()` /
  `handleKeydown()`, so nothing is duplicated and the factory stays testable outside an effect
  root.
- Announcement timing is unified to after the write. The queue used to announce before its
  `moveTrack` await; the only observable difference is a rejected queue move, which the planner's
  bounds guarantee does not reach. `tests/e2e/reorder-batch.spec.ts` passes with zero edits.
- `apply` takes an optional `single` move so the queue forwards the exact `from`/`to` arguments it
  used before. The planner may express the same permutation with the mirrored pair.
- Removal helpers accept an explicit post-removal length, preserving the old pre-await
  announcement arithmetic on surfaces whose list mock does not shrink.

## Tests

- New `createReorderController.test.ts`: 12 cases (single-step plans both directions, block
  sequence order, stop-on-first-rejection, thrown vs false parity, one atomic playlist
  permutation, selection/range/select-all/sync clamp, Escape ordering, enabled/busy guards, three
  `reconcileRemoval` cases).
- `QueueList.test.ts` stays at 8 cases; assertions unchanged, only a flush helper waits for the
  after-apply announcement.
- Playlist page reorder cases unchanged; its drag helper gained the same flush, no assertion
  edits.
- `tests/e2e/reorder-batch.spec.ts` passes unchanged (2 tests).

### Follow-up: removal-length parameters

Production call sites pass the optional removal length explicitly (queue `removeSingleTrack` /
`removeSelectedTracks`, playlist `removeAt` / `removeSelectedTracks`), so they are not test-only in
the literal sense. The override is redundant against a real list that shrinks; it exists only
because the `QueueList` test mock does not mutate its queue array. **Cleanup candidate:** drop the
optional `length` parameters and the four explicit arguments once that mock removes from its own
array, letting `host.items().length` drive reconciliation and the announcement.
