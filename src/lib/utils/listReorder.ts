export type DropPosition = 'before' | 'after';

export interface SelectionState {
  readonly selected: ReadonlySet<number>;
  readonly anchor: number | null;
}

export function createSelectionState(): SelectionState {
  return { selected: new Set(), anchor: null };
}

export function selectAll(length: number): SelectionState {
  if (length <= 0) return createSelectionState();
  const next = new Set<number>();
  for (let i = 0; i < length; i++) next.add(i);
  return { selected: next, anchor: 0 };
}

export function clearSelection(): SelectionState {
  return createSelectionState();
}

export function clampSelection(state: SelectionState, length: number): SelectionState {
  if (length <= 0) return createSelectionState();
  const next = new Set<number>();
  for (const idx of state.selected) {
    if (idx >= 0 && idx < length) next.add(idx);
  }
  const anchor =
    state.anchor !== null && state.anchor >= 0 && state.anchor < length ? state.anchor : null;
  return { selected: next, anchor };
}

export function toggleSelection(
  state: SelectionState,
  index: number,
  length: number,
  options?: { shiftKey?: boolean },
): SelectionState {
  if (index < 0 || index >= length) return clampSelection(state, length);

  if (options?.shiftKey && state.anchor !== null && state.anchor >= 0 && state.anchor < length) {
    const start = Math.min(state.anchor, index);
    const end = Math.max(state.anchor, index);
    const next = new Set(state.selected);
    for (let i = start; i <= end; i++) {
      next.add(i);
    }
    return { selected: next, anchor: state.anchor };
  }

  const next = new Set(state.selected);
  if (next.has(index)) {
    next.delete(index);
  } else {
    next.add(index);
  }
  return { selected: next, anchor: index };
}

export function ascendingIndices(selected: ReadonlySet<number>): number[] {
  return [...selected].filter((i) => Number.isInteger(i) && i >= 0).sort((a, b) => a - b);
}

export function descendingIndices(selected: ReadonlySet<number>): number[] {
  return [...selected].filter((i) => Number.isInteger(i) && i >= 0).sort((a, b) => b - a);
}

/**
 * Resolve whether a pointer drop lands before or after `overIndex`.
 * When layout geometry is unavailable (e.g. jsdom synthetic drops with `clientY === 0`
 * or `height === 0`), dragging downward defaults to `'after'` and dragging upward
 * defaults to `'before'` so dropping row A onto row C places A at C's slot.
 */
export function computeDropPosition(
  fromIndex: number,
  overIndex: number,
  pointerY?: number,
  rect?: { top: number; height: number } | null,
): DropPosition {
  if (
    rect &&
    rect.height > 0 &&
    typeof pointerY === 'number' &&
    Number.isFinite(pointerY) &&
    pointerY > 0
  ) {
    return pointerY < rect.top + rect.height / 2 ? 'before' : 'after';
  }
  return fromIndex < overIndex ? 'after' : 'before';
}

/**
 * Compute the post-removal destination index for moving a single row from
 * `fromIndex` to `position` relative to `overIndex`. Returns `null` for no-ops
 * or out-of-range inputs.
 */
export function computeDropTargetIndex(
  length: number,
  fromIndex: number,
  overIndex: number,
  position: DropPosition,
): number | null {
  if (length <= 1) return null;
  if (fromIndex < 0 || fromIndex >= length) return null;
  if (overIndex < 0 || overIndex >= length) return null;

  const insertAt = position === 'before' ? overIndex : overIndex + 1;
  const toIndex = fromIndex < insertAt ? insertAt - 1 : insertAt;
  const clamped = Math.max(0, Math.min(length - 1, toIndex));
  return clamped === fromIndex ? null : clamped;
}

export function reorderArray<T>(items: readonly T[], fromIndex: number, toIndex: number): T[] {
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
  const [moved] = next.splice(fromIndex, 1);
  if (moved === undefined) return [...items];
  next.splice(toIndex, 0, moved);
  return next;
}

/**
 * Move all selected indices as a contiguous block (preserving their relative order)
 * to `insertBeforeIndex` (in original pre-move index coordinates, `0..items.length`).
 */
export function moveIndicesToSlot<T>(
  items: readonly T[],
  selected: ReadonlySet<number>,
  insertBeforeIndex: number,
): { items: T[]; nextSelected: Set<number>; moved: boolean } {
  const valid = ascendingIndices(selected).filter((i) => i < items.length);
  if (valid.length === 0) {
    return { items: [...items], nextSelected: new Set(), moved: false };
  }

  const clampedSlot = Math.max(0, Math.min(items.length, insertBeforeIndex));
  const selectedSet = new Set(valid);
  const moving: T[] = [];
  const remaining: T[] = [];
  let targetRemainingIdx = 0;

  for (let i = 0; i < items.length; i++) {
    const item = items[i]!;
    if (selectedSet.has(i)) {
      moving.push(item);
    } else {
      if (i < clampedSlot) targetRemainingIdx += 1;
      remaining.push(item);
    }
  }

  const nextItems = [
    ...remaining.slice(0, targetRemainingIdx),
    ...moving,
    ...remaining.slice(targetRemainingIdx),
  ];

  // Track original-index permutation rather than item reference equality so
  // duplicate track references still detect exact position changes.
  const origOrder = items.map((_, i) => i);
  const movedOrder = [
    ...origOrder.filter((i) => !selectedSet.has(i)).slice(0, targetRemainingIdx),
    ...valid,
    ...origOrder.filter((i) => !selectedSet.has(i)).slice(targetRemainingIdx),
  ];
  const moved = movedOrder.some((origIdx, pos) => origIdx !== pos);

  const nextSelected = new Set<number>();
  for (let offset = 0; offset < moving.length; offset++) {
    nextSelected.add(targetRemainingIdx + offset);
  }

  return { items: nextItems, nextSelected, moved };
}

/**
 * Translate a multi-item block move into sequential `(from, to)` single-item moves
 * compatible with `QueueClient.move(from, to)`.
 */
export function computeMoveSteps(
  length: number,
  selected: ReadonlySet<number>,
  insertBeforeIndex: number,
): Array<{ from: number; to: number }> {
  if (length <= 1) return [];
  const sim = Array.from({ length }, (_, i) => i);
  const { items: desired, moved } = moveIndicesToSlot(sim, selected, insertBeforeIndex);
  if (!moved) return [];

  const steps: Array<{ from: number; to: number }> = [];
  for (let targetIdx = 0; targetIdx < desired.length; targetIdx++) {
    const want = desired[targetIdx]!;
    const curIdx = sim.indexOf(want);
    if (curIdx !== targetIdx && curIdx >= 0) {
      steps.push({ from: curIdx, to: targetIdx });
      const [item] = sim.splice(curIdx, 1);
      sim.splice(targetIdx, 0, item!);
    }
  }
  return steps;
}

export function remapSelectionAfterMove(
  state: SelectionState,
  fromIndex: number,
  toIndex: number,
  length: number,
): SelectionState {
  if (
    fromIndex < 0 ||
    fromIndex >= length ||
    toIndex < 0 ||
    toIndex >= length ||
    fromIndex === toIndex
  ) {
    return clampSelection(state, length);
  }

  const mapIndex = (idx: number): number | null => {
    if (idx < 0 || idx >= length) return null;
    if (idx === fromIndex) return toIndex;
    if (fromIndex < toIndex && idx > fromIndex && idx <= toIndex) return idx - 1;
    if (fromIndex > toIndex && idx >= toIndex && idx < fromIndex) return idx + 1;
    return idx;
  };

  const next = new Set<number>();
  for (const idx of state.selected) {
    const mapped = mapIndex(idx);
    if (mapped !== null) next.add(mapped);
  }
  const anchor = state.anchor !== null ? mapIndex(state.anchor) : null;
  return { selected: next, anchor };
}
