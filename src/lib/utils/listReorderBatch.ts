/**
 * Pure drag-and-drop reorder math and multi-select batch state machine
 * shared by QueueList and playlist detail routes.
 */

export type DropPlacement = 'before' | 'after';

export type BlockMoveDirection =
  'up' | 'down' | 'top' | 'bottom' | { targetIndex: number; placement: DropPlacement };

export interface BatchSelectionState {
  /** Sorted, unique 0-based indices currently selected. */
  selected: number[];
  /** Anchor index for Shift+click range selection, or null when unset. */
  anchor: number | null;
}

/** Normalize valid unique sorted indices within [0, length). */
export function normalizeIndices(indices: readonly number[], length: number): number[] {
  if (length <= 0) return [];
  const unique = new Set<number>();
  for (const idx of indices) {
    if (Number.isInteger(idx) && idx >= 0 && idx < length) {
      unique.add(idx);
    }
  }
  return Array.from(unique).sort((a, b) => a - b);
}

/**
 * Compute the post-removal destination index for moving a single item from
 * `fromIndex` to `placement` ('before' | 'after') relative to `targetIndex`.
 * Returns `null` if bounds are invalid or the move is a no-op.
 */
export function computeDropTargetIndex(
  length: number,
  fromIndex: number,
  targetIndex: number,
  placement: DropPlacement,
): number | null {
  if (
    length <= 1 ||
    !Number.isInteger(fromIndex) ||
    !Number.isInteger(targetIndex) ||
    fromIndex < 0 ||
    fromIndex >= length ||
    targetIndex < 0 ||
    targetIndex >= length
  ) {
    return null;
  }

  const rawInsert = placement === 'before' ? targetIndex : targetIndex + 1;
  const adjusted = fromIndex < rawInsert ? rawInsert - 1 : rawInsert;
  const clamped = Math.max(0, Math.min(length - 1, adjusted));
  return clamped === fromIndex ? null : clamped;
}

/** Immutably move one item from `fromIndex` to `toIndex`. */
export function reorderList<T>(items: readonly T[], fromIndex: number, toIndex: number): T[] {
  if (
    fromIndex < 0 ||
    fromIndex >= items.length ||
    toIndex < 0 ||
    toIndex >= items.length ||
    fromIndex === toIndex
  ) {
    return [...items];
  }
  const next = [...items];
  const [item] = next.splice(fromIndex, 1);
  if (item === undefined) return [...items];
  next.splice(toIndex, 0, item);
  return next;
}

/**
 * Compute the new index permutation (`order[newPos] = oldIndex`) for moving
 * `selectedIndices` by `direction`.
 */
export function computeBlockMoveOrder(
  length: number,
  selectedIndices: readonly number[],
  direction: BlockMoveDirection,
): { order: number[]; newSelected: number[]; moved: boolean } {
  const identity = Array.from({ length }, (_, i) => i);
  const selected = normalizeIndices(selectedIndices, length);
  if (length <= 1 || selected.length === 0) {
    return { order: identity, newSelected: selected, moved: false };
  }

  const selectedSet = new Set(selected);
  let order: number[];

  if (direction === 'up') {
    order = [...identity];
    const nextSelected = new Set(selected);
    for (let i = 1; i < length; i++) {
      if (nextSelected.has(i) && !nextSelected.has(i - 1)) {
        const tmp = order[i - 1]!;
        order[i - 1] = order[i]!;
        order[i] = tmp;
        nextSelected.delete(i);
        nextSelected.add(i - 1);
      }
    }
    const newSelected = Array.from(nextSelected).sort((a, b) => a - b);
    const moved = order.some((oldIdx, idx) => oldIdx !== idx);
    return { order, newSelected, moved };
  }

  if (direction === 'down') {
    order = [...identity];
    const nextSelected = new Set(selected);
    for (let i = length - 2; i >= 0; i--) {
      if (nextSelected.has(i) && !nextSelected.has(i + 1)) {
        const tmp = order[i + 1]!;
        order[i + 1] = order[i]!;
        order[i] = tmp;
        nextSelected.delete(i);
        nextSelected.add(i + 1);
      }
    }
    const newSelected = Array.from(nextSelected).sort((a, b) => a - b);
    const moved = order.some((oldIdx, idx) => oldIdx !== idx);
    return { order, newSelected, moved };
  }

  const remaining = identity.filter((i) => !selectedSet.has(i));
  let insertInRemaining: number;

  if (direction === 'top') {
    insertInRemaining = 0;
  } else if (direction === 'bottom') {
    insertInRemaining = remaining.length;
  } else {
    const { targetIndex, placement } = direction;
    if (!Number.isInteger(targetIndex) || targetIndex < 0 || targetIndex >= length) {
      return { order: identity, newSelected: selected, moved: false };
    }
    const rawInsert = placement === 'before' ? targetIndex : targetIndex + 1;
    let selectedBeforeRaw = 0;
    for (const s of selected) {
      if (s < rawInsert) selectedBeforeRaw += 1;
    }
    insertInRemaining = Math.max(0, Math.min(remaining.length, rawInsert - selectedBeforeRaw));
  }

  order = [
    ...remaining.slice(0, insertInRemaining),
    ...selected,
    ...remaining.slice(insertInRemaining),
  ];
  const moved = order.some((oldIdx, idx) => oldIdx !== idx);
  const newSelected = moved
    ? Array.from({ length: selected.length }, (_, k) => insertInRemaining + k)
    : selected;
  return { order, newSelected, moved };
}

/** Immutably move selected items within `items` according to `direction`. */
export function moveSelectionBlock<T>(
  items: readonly T[],
  selectedIndices: readonly number[],
  direction: BlockMoveDirection,
): { items: T[]; selected: number[]; moved: boolean } {
  const { order, newSelected, moved } = computeBlockMoveOrder(
    items.length,
    selectedIndices,
    direction,
  );
  if (!moved) {
    return {
      items: [...items],
      selected: newSelected,
      moved: false,
    };
  }
  return {
    items: order.map((oldIdx) => items[oldIdx]!),
    selected: newSelected,
    moved: true,
  };
}

/**
 * Compute a compact sequence of single-item `{ from, to }` moves that transforms
 * `[0..length-1]` into `targetOrder` (`targetOrder[pos] = oldIndex`).
 * Picks the shorter of forward-pass and backward-pass plans so single forward
 * moves (`0 -> 2`) execute in 1 call instead of `n - 1` calls.
 */
export function planSingleMovesForOrder(
  length: number,
  targetOrder: readonly number[],
): Array<{ from: number; to: number }> {
  if (length <= 1 || targetOrder.length !== length) return [];
  const isIdentity = targetOrder.every((v, i) => v === i);
  if (isIdentity) return [];

  const forwardMoves: Array<{ from: number; to: number }> = [];
  const forwardState = Array.from({ length }, (_, i) => i);
  for (let pos = 0; pos < length; pos++) {
    const wanted = targetOrder[pos]!;
    const cur = forwardState.indexOf(wanted);
    if (cur !== -1 && cur !== pos) {
      forwardMoves.push({ from: cur, to: pos });
      const [item] = forwardState.splice(cur, 1);
      forwardState.splice(pos, 0, item!);
    }
  }

  const backwardMoves: Array<{ from: number; to: number }> = [];
  const backwardState = Array.from({ length }, (_, i) => i);
  for (let pos = length - 1; pos >= 0; pos--) {
    const wanted = targetOrder[pos]!;
    const cur = backwardState.indexOf(wanted);
    if (cur !== -1 && cur !== pos) {
      backwardMoves.push({ from: cur, to: pos });
      const [item] = backwardState.splice(cur, 1);
      backwardState.splice(pos, 0, item!);
    }
  }

  return backwardMoves.length < forwardMoves.length ? backwardMoves : forwardMoves;
}

/** Initial empty batch selection state. */
export function createBatchSelection(): BatchSelectionState {
  return { selected: [], anchor: null };
}

/** Toggle selection for a single row index and update anchor. */
export function toggleBatchItem(
  state: BatchSelectionState,
  index: number,
  length: number,
): BatchSelectionState {
  if (!Number.isInteger(index) || index < 0 || index >= length) {
    return {
      selected: normalizeIndices(state.selected, length),
      anchor: state.anchor !== null && state.anchor < length ? state.anchor : null,
    };
  }

  const current = new Set(normalizeIndices(state.selected, length));
  if (current.has(index)) {
    current.delete(index);
    const nextSelected = Array.from(current).sort((a, b) => a - b);
    const nextAnchor =
      state.anchor === index ? (nextSelected[nextSelected.length - 1] ?? null) : state.anchor;
    return { selected: nextSelected, anchor: nextAnchor };
  }

  current.add(index);
  return {
    selected: Array.from(current).sort((a, b) => a - b),
    anchor: index,
  };
}

/** Select an inclusive contiguous range between `state.anchor` (or `index`) and `index`. */
export function selectBatchRange(
  state: BatchSelectionState,
  index: number,
  length: number,
  additive = false,
): BatchSelectionState {
  if (length <= 0 || !Number.isInteger(index) || index < 0 || index >= length) {
    return {
      selected: normalizeIndices(state.selected, length),
      anchor: state.anchor !== null && state.anchor < length ? state.anchor : null,
    };
  }

  const validAnchor =
    state.anchor !== null &&
    Number.isInteger(state.anchor) &&
    state.anchor >= 0 &&
    state.anchor < length
      ? state.anchor
      : index;
  const start = Math.min(validAnchor, index);
  const end = Math.max(validAnchor, index);
  const next = additive ? new Set(normalizeIndices(state.selected, length)) : new Set<number>();
  for (let i = start; i <= end; i++) {
    next.add(i);
  }
  return {
    selected: Array.from(next).sort((a, b) => a - b),
    anchor: validAnchor,
  };
}

/** Dispatch row checkbox/selection click with optional Shift range modifier. */
export function selectBatchWithEvent(
  state: BatchSelectionState,
  index: number,
  length: number,
  shiftKey: boolean,
): BatchSelectionState {
  if (shiftKey && state.anchor !== null) {
    return selectBatchRange(state, index, length, false);
  }
  return toggleBatchItem(state, index, length);
}

/** Select every row in a list of `length` items. */
export function selectAllBatch(length: number): BatchSelectionState {
  if (length <= 0) return createBatchSelection();
  return {
    selected: Array.from({ length }, (_, i) => i),
    anchor: 0,
  };
}

/** Clear all selected rows and anchor. */
export function clearBatchSelection(): BatchSelectionState {
  return createBatchSelection();
}

/**
 * Reconcile selection indices after removing one or more `removedIndices` from
 * a list whose post-removal length is `newLength`.
 */
export function reconcileBatchAfterRemoval(
  state: BatchSelectionState,
  removedIndices: readonly number[],
  newLength: number,
): BatchSelectionState {
  if (newLength <= 0) return createBatchSelection();
  const removed = new Set(removedIndices.filter((i) => Number.isInteger(i) && i >= 0));
  if (removed.size === 0) {
    return {
      selected: normalizeIndices(state.selected, newLength),
      anchor: state.anchor !== null && state.anchor < newLength ? state.anchor : null,
    };
  }

  const sortedRemoved = Array.from(removed).sort((a, b) => a - b);
  const shiftIndex = (oldIdx: number): number | null => {
    if (removed.has(oldIdx)) return null;
    let delta = 0;
    for (const r of sortedRemoved) {
      if (r < oldIdx) delta += 1;
      else break;
    }
    const next = oldIdx - delta;
    return next >= 0 && next < newLength ? next : null;
  };

  const nextSelected: number[] = [];
  for (const idx of state.selected) {
    const mapped = shiftIndex(idx);
    if (mapped !== null) nextSelected.push(mapped);
  }
  const deduped = Array.from(new Set(nextSelected)).sort((a, b) => a - b);
  const nextAnchor = state.anchor !== null ? shiftIndex(state.anchor) : null;
  return {
    selected: deduped,
    anchor: nextAnchor ?? deduped[0] ?? null,
  };
}

/** Reconcile selection state after a single-item move (`fromIndex` -> `toIndex`). */
export function reconcileBatchAfterSingleMove(
  state: BatchSelectionState,
  fromIndex: number,
  toIndex: number,
  length: number,
): BatchSelectionState {
  if (
    length <= 1 ||
    fromIndex < 0 ||
    fromIndex >= length ||
    toIndex < 0 ||
    toIndex >= length ||
    fromIndex === toIndex
  ) {
    return {
      selected: normalizeIndices(state.selected, length),
      anchor: state.anchor !== null && state.anchor < length ? state.anchor : null,
    };
  }

  const order = reorderList(
    Array.from({ length }, (_, i) => i),
    fromIndex,
    toIndex,
  );
  const mapIndex = (oldIdx: number): number | null => {
    const found = order.indexOf(oldIdx);
    return found >= 0 ? found : null;
  };

  const nextSelected = normalizeIndices(
    state.selected.map(mapIndex).filter((v): v is number => v !== null),
    length,
  );
  const nextAnchor = state.anchor !== null ? mapIndex(state.anchor) : null;
  return {
    selected: nextSelected,
    anchor: nextAnchor,
  };
}

/** Accessible live-region message for a single-track reorder action. */
export function formatReorderAnnouncement(
  title: string,
  fromIndex: number,
  toIndex: number,
  total: number,
): string {
  const safeTitle = title.trim() || 'Track';
  return `Moved ${safeTitle} from position ${fromIndex + 1} to ${toIndex + 1} of ${total}.`;
}

/** Accessible live-region message for a batch reorder action. */
export function formatBlockMoveAnnouncement(count: number, destinationLabel: string): string {
  const unit = count === 1 ? 'track' : 'tracks';
  return `Moved ${count} ${unit} ${destinationLabel}.`;
}

/** Human-readable destination label for a BlockMoveDirection. */
export function formatBatchAnnouncementLabel(direction: BlockMoveDirection): string {
  if (direction === 'up') return 'up';
  if (direction === 'down') return 'down';
  if (direction === 'top') return 'to top';
  if (direction === 'bottom') return 'to bottom';
  return `${direction.placement} position ${direction.targetIndex + 1}`;
}

/** Accessible live-region message for removing one or more tracks. */
export function formatRemovalAnnouncement(removedCount: number, remainingCount: number): string {
  const unit = removedCount === 1 ? 'track' : 'tracks';
  const remUnit = remainingCount === 1 ? 'track' : 'tracks';
  return `Removed ${removedCount} ${unit}. ${remainingCount} ${remUnit} remaining.`;
}
