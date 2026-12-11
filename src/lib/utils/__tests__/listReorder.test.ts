import { describe, it, expect } from 'vitest';
import {
  ascendingIndices,
  clampSelection,
  clearSelection,
  computeDropPosition,
  computeDropTargetIndex,
  computeMoveSteps,
  createSelectionState,
  descendingIndices,
  moveIndicesToSlot,
  remapSelectionAfterMove,
  reorderArray,
  selectAll,
  toggleSelection,
} from '../listReorder';

describe('computeDropPosition & computeDropTargetIndex', () => {
  it('resolves before vs after from pointer midpoint when rect has height', () => {
    const rect = { top: 100, height: 40 };
    expect(computeDropPosition(0, 2, 110, rect)).toBe('before');
    expect(computeDropPosition(0, 2, 125, rect)).toBe('after');
  });

  it('falls back to direction-aware drop position when layout rect is absent (jsdom)', () => {
    expect(computeDropPosition(0, 2, 0, null)).toBe('after');
    expect(computeDropPosition(2, 0, 0, null)).toBe('before');
    expect(computeDropPosition(1, 2, 0, { top: 0, height: 0 })).toBe('after');
  });

  it('computes shifted target indices cleanly for forward and backward drops', () => {
    // [0, 1, 2, 3]: drag 0 after 2 -> insertAt 3 -> shifted toIndex 2
    expect(computeDropTargetIndex(4, 0, 2, 'after')).toBe(2);
    // drag 0 before 2 -> insertAt 2 -> shifted toIndex 1
    expect(computeDropTargetIndex(4, 0, 2, 'before')).toBe(1);
    // drag 3 before 1 -> insertAt 1 -> toIndex 1
    expect(computeDropTargetIndex(4, 3, 1, 'before')).toBe(1);
    // drag 3 after 1 -> insertAt 2 -> toIndex 2
    expect(computeDropTargetIndex(4, 3, 1, 'after')).toBe(2);
  });

  it('returns null for no-op drops and invalid inputs', () => {
    expect(computeDropTargetIndex(4, 1, 1, 'before')).toBeNull();
    expect(computeDropTargetIndex(4, 1, 1, 'after')).toBeNull();
    expect(computeDropTargetIndex(4, 1, 0, 'after')).toBeNull();
    expect(computeDropTargetIndex(4, 1, 2, 'before')).toBeNull();
    expect(computeDropTargetIndex(1, 0, 0, 'before')).toBeNull();
    expect(computeDropTargetIndex(4, -1, 2, 'before')).toBeNull();
    expect(computeDropTargetIndex(4, 0, 9, 'before')).toBeNull();
  });

  it('reorderArray returns a new reordered copy without mutating the source', () => {
    const source = ['a', 'b', 'c', 'd'];
    expect(reorderArray(source, 0, 2)).toEqual(['b', 'c', 'a', 'd']);
    expect(reorderArray(source, 3, 1)).toEqual(['a', 'd', 'b', 'c']);
    expect(reorderArray(source, 1, 1)).toEqual(['a', 'b', 'c', 'd']);
    expect(source).toEqual(['a', 'b', 'c', 'd']);
  });
});

describe('multi-select batch selection state machine', () => {
  it('toggles individual items and updates anchor', () => {
    let state = createSelectionState();
    state = toggleSelection(state, 1, 5);
    expect(ascendingIndices(state.selected)).toEqual([1]);
    expect(state.anchor).toBe(1);

    state = toggleSelection(state, 3, 5);
    expect(ascendingIndices(state.selected)).toEqual([1, 3]);
    expect(state.anchor).toBe(3);

    state = toggleSelection(state, 1, 5);
    expect(ascendingIndices(state.selected)).toEqual([3]);
    expect(state.anchor).toBe(1);
  });

  it('supports Shift+Click range selection forward and backward while preserving anchor', () => {
    let state = createSelectionState();
    state = toggleSelection(state, 3, 6);
    // Shift-click backward to index 1 selects 1..3, anchor remains 3
    state = toggleSelection(state, 1, 6, { shiftKey: true });
    expect(ascendingIndices(state.selected)).toEqual([1, 2, 3]);
    expect(state.anchor).toBe(3);

    // Shift-click forward to index 5 extends with 3..5
    state = toggleSelection(state, 5, 6, { shiftKey: true });
    expect(ascendingIndices(state.selected)).toEqual([1, 2, 3, 4, 5]);
  });

  it('supports selectAll, clearSelection, clampSelection, and descendingIndices', () => {
    const all = selectAll(4);
    expect(ascendingIndices(all.selected)).toEqual([0, 1, 2, 3]);
    expect(descendingIndices(all.selected)).toEqual([3, 2, 1, 0]);

    const clamped = clampSelection(all, 2);
    expect(ascendingIndices(clamped.selected)).toEqual([0, 1]);

    const cleared = clearSelection();
    expect(cleared.selected.size).toBe(0);
    expect(cleared.anchor).toBeNull();
  });

  it('remaps selected indices accurately when a row moves', () => {
    let state = createSelectionState();
    state = toggleSelection(state, 0, 5);
    state = toggleSelection(state, 2, 5);

    // Move index 0 -> 3: selected 0 moves to 3, selected 2 shifts down to 1
    const movedDown = remapSelectionAfterMove(state, 0, 3, 5);
    expect(ascendingIndices(movedDown.selected)).toEqual([1, 3]);

    // Move index 3 -> 1: selected 3 moves to 1, selected 1 shifts up to 2
    const movedUp = remapSelectionAfterMove(movedDown, 3, 1, 5);
    expect(ascendingIndices(movedUp.selected)).toEqual([1, 2]);
  });
});

describe('multi-item block moves & move steps', () => {
  it('moves non-contiguous selected items as an order-preserving block', () => {
    const items = ['a', 'b', 'c', 'd', 'e'];
    const result = moveIndicesToSlot(items, new Set([0, 3]), 5);
    expect(result.moved).toBe(true);
    expect(result.items).toEqual(['b', 'c', 'e', 'a', 'd']);
    expect(ascendingIndices(result.nextSelected)).toEqual([3, 4]);
  });

  it('detects no-op block moves accurately (even with duplicate values)', () => {
    const items = ['x', 'x', 'y'];
    const result = moveIndicesToSlot(items, new Set([0, 1]), 2);
    expect(result.moved).toBe(false);
    expect(result.items).toEqual(['x', 'x', 'y']);
  });

  it('produces minimal single-step moves matching moveIndicesToSlot', () => {
    const items = ['t0', 't1', 't2', 't3', 't4'];
    const selected = new Set([2, 4]);
    const steps = computeMoveSteps(items.length, selected, 1);

    const simulated = [...items];
    for (const step of steps) {
      const [item] = simulated.splice(step.from, 1);
      simulated.splice(step.to, 0, item!);
    }

    expect(simulated).toEqual(moveIndicesToSlot(items, selected, 1).items);
    expect(simulated).toEqual(['t0', 't2', 't4', 't1', 't3']);
  });
});
