import { describe, it, expect } from 'vitest';
import {
  clearBatchSelection,
  computeBlockMoveOrder,
  computeDropTargetIndex,
  createBatchSelection,
  formatBatchAnnouncementLabel,
  formatBlockMoveAnnouncement,
  formatRemovalAnnouncement,
  formatReorderAnnouncement,
  moveSelectionBlock,
  normalizeIndices,
  planSingleMovesForOrder,
  reconcileBatchAfterRemoval,
  reconcileBatchAfterSingleMove,
  reorderList,
  selectAllBatch,
  selectBatchRange,
  selectBatchWithEvent,
  toggleBatchItem,
} from '../listReorderBatch';

describe('listReorderBatch — DnD reorder math', () => {
  it('normalizes indices by filtering invalid/duplicate entries and sorting', () => {
    expect(normalizeIndices([3, -1, 1, 1, 9, 0, 2.5], 5)).toEqual([0, 1, 3]);
    expect(normalizeIndices([0, 1], 0)).toEqual([]);
  });

  it('computes forward and backward drop target indices for before/after placements', () => {
    // List of 4: [0, 1, 2, 3]
    // Drag 0 before 2 => rawInsert=2 => adjusted=1
    expect(computeDropTargetIndex(4, 0, 2, 'before')).toBe(1);
    // Drag 0 after 2 => rawInsert=3 => adjusted=2
    expect(computeDropTargetIndex(4, 0, 2, 'after')).toBe(2);
    // Drag 3 before 1 => rawInsert=1 => adjusted=1
    expect(computeDropTargetIndex(4, 3, 1, 'before')).toBe(1);
    // Drag 3 after 1 => rawInsert=2 => adjusted=2
    expect(computeDropTargetIndex(4, 3, 1, 'after')).toBe(2);

    // Adjacent no-ops return null
    expect(computeDropTargetIndex(4, 1, 1, 'before')).toBeNull();
    expect(computeDropTargetIndex(4, 1, 1, 'after')).toBeNull();
    expect(computeDropTargetIndex(4, 1, 2, 'before')).toBeNull();
    expect(computeDropTargetIndex(4, 1, 0, 'after')).toBeNull();

    // Invalid bounds or single-item lists return null
    expect(computeDropTargetIndex(1, 0, 0, 'before')).toBeNull();
    expect(computeDropTargetIndex(4, -1, 2, 'before')).toBeNull();
    expect(computeDropTargetIndex(4, 0, 4, 'after')).toBeNull();
  });

  it('reorders arrays immutably', () => {
    const items = ['a', 'b', 'c', 'd'];
    expect(reorderList(items, 0, 2)).toEqual(['b', 'c', 'a', 'd']);
    expect(reorderList(items, 3, 1)).toEqual(['a', 'd', 'b', 'c']);
    expect(reorderList(items, 1, 1)).toEqual(items);
    expect(reorderList(items, -1, 2)).toEqual(items);
    expect(items).toEqual(['a', 'b', 'c', 'd']);
  });
});

describe('listReorderBatch — block moves and move planning', () => {
  it('moves contiguous and non-contiguous selections up and down while respecting boundaries', () => {
    const items = ['A', 'B', 'C', 'D', 'E'];

    // Non-contiguous [1, 3] moved up => [0, 2]
    const up = moveSelectionBlock(items, [1, 3], 'up');
    expect(up).toEqual({
      items: ['B', 'A', 'D', 'C', 'E'],
      selected: [0, 2],
      moved: true,
    });

    // At top [0, 1] moving up => no-op
    expect(moveSelectionBlock(items, [0, 1], 'up')).toEqual({
      items,
      selected: [0, 1],
      moved: false,
    });

    // Mixed [0, 2] moving up => 0 stays pinned, 2 moves to 1
    expect(moveSelectionBlock(items, [0, 2], 'up')).toEqual({
      items: ['A', 'C', 'B', 'D', 'E'],
      selected: [0, 1],
      moved: true,
    });

    // [1, 3] moving down => [2, 4]
    expect(moveSelectionBlock(items, [1, 3], 'down')).toEqual({
      items: ['A', 'C', 'B', 'E', 'D'],
      selected: [2, 4],
      moved: true,
    });

    // [3, 4] moving down => no-op
    expect(moveSelectionBlock(items, [3, 4], 'down')).toEqual({
      items,
      selected: [3, 4],
      moved: false,
    });
  });

  it('moves non-contiguous selections to top, bottom, or a specific drop placement', () => {
    const items = ['A', 'B', 'C', 'D', 'E'];

    expect(moveSelectionBlock(items, [1, 4], 'top')).toEqual({
      items: ['B', 'E', 'A', 'C', 'D'],
      selected: [0, 1],
      moved: true,
    });

    expect(moveSelectionBlock(items, [0, 2], 'bottom')).toEqual({
      items: ['B', 'D', 'E', 'A', 'C'],
      selected: [3, 4],
      moved: true,
    });

    // Drag [0, 2] after index 3 ('D') => ['B', 'D', 'A', 'C', 'E']
    expect(moveSelectionBlock(items, [0, 2], { targetIndex: 3, placement: 'after' })).toEqual({
      items: ['B', 'D', 'A', 'C', 'E'],
      selected: [2, 3],
      moved: true,
    });

    // Out-of-bounds target index is ignored cleanly
    expect(computeBlockMoveOrder(5, [1, 2], { targetIndex: 9, placement: 'before' }).moved).toBe(
      false,
    );
  });

  it('plans minimal single-item moves that transform [0..n-1] into targetOrder', () => {
    const applyPlan = <T>(list: T[], moves: Array<{ from: number; to: number }>): T[] => {
      const copy = [...list];
      for (const m of moves) {
        const [item] = copy.splice(m.from, 1);
        copy.splice(m.to, 0, item!);
      }
      return copy;
    };

    // Single forward move (0 -> 3) should take exactly 1 move
    const forwardOrder = [1, 2, 3, 0, 4];
    const forwardPlan = planSingleMovesForOrder(5, forwardOrder);
    expect(forwardPlan).toHaveLength(1);
    expect(applyPlan([0, 1, 2, 3, 4], forwardPlan)).toEqual(forwardOrder);

    // Block move [0, 2] to bottom => [1, 3, 4, 0, 2]
    const { order } = computeBlockMoveOrder(5, [0, 2], 'bottom');
    const blockPlan = planSingleMovesForOrder(5, order);
    expect(applyPlan([0, 1, 2, 3, 4], blockPlan)).toEqual(order);
    expect(planSingleMovesForOrder(5, [0, 1, 2, 3, 4])).toEqual([]);
  });
});

describe('listReorderBatch — batch selection state machine', () => {
  it('toggles single items and updates anchor predictably', () => {
    let state = createBatchSelection();
    state = toggleBatchItem(state, 2, 5);
    expect(state).toEqual({ selected: [2], anchor: 2 });

    state = toggleBatchItem(state, 4, 5);
    expect(state).toEqual({ selected: [2, 4], anchor: 4 });

    // Deselecting non-anchor keeps anchor; deselecting anchor falls back to last remaining
    state = toggleBatchItem(state, 2, 5);
    expect(state).toEqual({ selected: [4], anchor: 4 });
    state = toggleBatchItem(state, 4, 5);
    expect(state).toEqual({ selected: [], anchor: null });
  });

  it('supports Shift+click range selection and fallback when anchor is null', () => {
    let state = createBatchSelection();
    // First click with shiftKey and null anchor toggles normally and sets anchor
    state = selectBatchWithEvent(state, 1, 6, true);
    expect(state).toEqual({ selected: [1], anchor: 1 });

    // Shift+click forward
    state = selectBatchWithEvent(state, 4, 6, true);
    expect(state).toEqual({ selected: [1, 2, 3, 4], anchor: 1 });

    // Shift+click backward around same anchor
    state = selectBatchWithEvent(state, 0, 6, true);
    expect(state).toEqual({ selected: [0, 1], anchor: 1 });

    // Additive range preserves prior selection
    const additive = selectBatchRange({ selected: [5], anchor: 2 }, 3, 6, true);
    expect(additive).toEqual({ selected: [2, 3, 5], anchor: 2 });

    expect(selectAllBatch(3)).toEqual({ selected: [0, 1, 2], anchor: 0 });
    expect(clearBatchSelection()).toEqual({ selected: [], anchor: null });
  });

  it('reconciles selection after single moves and multi-row removals', () => {
    // Move index 1 -> 3 in 5-item list; selected [1, 4] becomes [3, 4]
    expect(reconcileBatchAfterSingleMove({ selected: [1, 4], anchor: 1 }, 1, 3, 5)).toEqual({
      selected: [3, 4],
      anchor: 3,
    });

    // Removing [0, 2] from 5-item list shifts [1, 4] -> [0, 2]
    expect(reconcileBatchAfterRemoval({ selected: [0, 1, 4], anchor: 0 }, [0, 2], 3)).toEqual({
      selected: [0, 2],
      anchor: 0,
    });
    expect(reconcileBatchAfterRemoval({ selected: [0], anchor: 0 }, [0], 0)).toEqual({
      selected: [],
      anchor: null,
    });
  });

  it('formats accessible reorder and removal announcements', () => {
    expect(formatReorderAnnouncement('Night Train', 0, 2, 5)).toBe(
      'Moved Night Train from position 1 to 3 of 5.',
    );
    expect(formatBlockMoveAnnouncement(2, 'up')).toBe('Moved 2 tracks up.');
    expect(formatBatchAnnouncementLabel('top')).toBe('to top');
    expect(formatBatchAnnouncementLabel({ targetIndex: 2, placement: 'before' })).toBe(
      'before position 3',
    );
    expect(formatRemovalAnnouncement(2, 1)).toBe('Removed 2 tracks. 1 track remaining.');
  });
});
