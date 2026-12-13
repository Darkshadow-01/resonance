// @vitest-environment jsdom
import { describe, it, expect, vi } from 'vitest';
import { createReorderController, type ReorderHost } from '../createReorderController.svelte';
import { computeBlockMoveOrder, planSingleMovesForOrder, reorderList } from '../listReorderBatch';

interface Item {
  id: string;
  title: string;
}

function makeItems(n: number): Item[] {
  return Array.from({ length: n }, (_, i) => ({ id: `t${i}`, title: `Track ${i}` }));
}

function dragEvent(type: string): DragEvent {
  return new Event(type, { bubbles: true, cancelable: true }) as unknown as DragEvent;
}

interface HostLog {
  orders: number[][];
  singles: Array<{ from: number; to: number } | undefined>;
  moves: Array<{ from: number; to: number }>;
}

function makeHost(
  items: Item[],
  options: {
    enabled?: () => boolean;
    busy?: () => boolean;
    rejectAt?: number;
    returnFalse?: boolean;
  } = {},
): { host: ReorderHost<Item>; log: HostLog } {
  const log: HostLog = { orders: [], singles: [], moves: [] };
  let step = 0;
  const host: ReorderHost<Item> = {
    items: () => items,
    enabled: options.enabled,
    busy: options.busy,
    apply: vi.fn(async (order, single) => {
      log.orders.push([...order]);
      log.singles.push(single);
      const steps = single ? [single] : planSingleMovesForOrder(items.length, order);
      for (const move of steps) {
        if (options.rejectAt === step) throw new Error('server rejected');
        log.moves.push(move);
        step += 1;
      }
      return !options.returnFalse;
    }),
  };
  return { host, log };
}

describe('createReorderController', () => {
  describe('single moves', () => {
    it('issues exactly one step in both directions and forwards the requested move', async () => {
      const items = makeItems(4);
      const down = makeHost(items);
      const reorderDown = createReorderController(down.host);

      await reorderDown.moveSingle(0, 2);

      expect(down.log.orders).toEqual([reorderList([0, 1, 2, 3], 0, 2)]);
      expect(down.log.singles).toEqual([{ from: 0, to: 2 }]);
      expect(planSingleMovesForOrder(items.length, down.log.orders[0]!)).toHaveLength(1);
      expect(down.log.moves).toEqual([{ from: 0, to: 2 }]);
      expect(reorderDown.announcement).toBe('Moved Track 0 from position 1 to 3 of 4.');

      const up = makeHost(items);
      const reorderUp = createReorderController(up.host);

      await reorderUp.moveSingle(3, 1);

      expect(up.log.singles).toEqual([{ from: 3, to: 1 }]);
      expect(planSingleMovesForOrder(items.length, up.log.orders[0]!)).toHaveLength(1);
      expect(up.log.moves).toEqual([{ from: 3, to: 1 }]);
    });

    it('does not write on a no-op or out-of-bounds move', async () => {
      const items = makeItems(3);
      const { host, log } = makeHost(items);
      const reorder = createReorderController(host);

      await reorder.moveSingle(1, 1);
      await reorder.moveSingle(-1, 0);
      await reorder.moveSingle(0, 3);

      expect(log.orders).toEqual([]);
      expect(reorder.announcement).toBe('');
    });
  });

  describe('block moves and failure handling', () => {
    it('applies the planner sequence in order and stops on the first rejection', async () => {
      const items = makeItems(4);
      const { host, log } = makeHost(items, { rejectAt: 1 });
      const reorder = createReorderController(host);
      reorder.toggle(0, false);
      reorder.toggle(1, false);

      await reorder.moveBlock('bottom');

      const expected = planSingleMovesForOrder(
        items.length,
        computeBlockMoveOrder(4, [0, 1], 'bottom').order,
      );
      expect(expected.length).toBeGreaterThan(1);
      expect(log.moves).toEqual(expected.slice(0, 1));
      expect(reorder.selection.selected).toEqual([0, 1]);
      expect(reorder.announcement).toBe('');
      expect(reorder.isApplying).toBe(false);
    });

    it('treats a thrown rejection and a false return as the same failure branch', async () => {
      const items = makeItems(4);

      const thrown = makeHost(items, { rejectAt: 0 });
      const reorderThrown = createReorderController(thrown.host);
      reorderThrown.toggle(2, false);
      await reorderThrown.moveBlock('up');
      expect(reorderThrown.selection.selected).toEqual([2]);
      expect(reorderThrown.announcement).toBe('');
      expect(reorderThrown.isApplying).toBe(false);

      const refused = makeHost(items, { returnFalse: true });
      const reorderRefused = createReorderController(refused.host);
      reorderRefused.toggle(2, false);
      await reorderRefused.moveBlock('up');
      expect(reorderRefused.selection.selected).toEqual([2]);
      expect(reorderRefused.announcement).toBe('');
      expect(reorderRefused.isApplying).toBe(false);
    });

    it('sends one atomic permutation for a single move and for a block move', async () => {
      const items = makeItems(4);
      const single = makeHost(items);
      const reorderSingle = createReorderController(single.host);

      await reorderSingle.moveSingle(2, 0);

      expect(single.log.orders).toHaveLength(1);
      expect(single.log.orders[0]).toEqual(reorderList([0, 1, 2, 3], 2, 0));

      const block = makeHost(items);
      const reorderBlock = createReorderController(block.host);
      reorderBlock.toggle(0, false);
      reorderBlock.toggle(1, false);

      await reorderBlock.moveBlock('bottom');

      expect(block.log.orders).toHaveLength(1);
      expect(block.log.orders[0]).toEqual(computeBlockMoveOrder(4, [0, 1], 'bottom').order);
    });
  });

  describe('selection and guards', () => {
    it('toggles, range-selects, selects all, and clamps after external shrinkage', () => {
      const items = makeItems(5);
      const { host } = makeHost(items);
      const reorder = createReorderController(host);

      reorder.toggle(1, false);
      expect(reorder.selection.selected).toEqual([1]);

      reorder.toggle(4, true);
      expect(reorder.selection.selected).toEqual([1, 2, 3, 4]);

      reorder.toggleAll();
      expect(reorder.allSelected).toBe(true);

      reorder.toggleAll();
      expect(reorder.selection.selected).toEqual([]);

      reorder.toggleAll();
      items.length = 3;
      reorder.sync();
      expect(reorder.selection.selected).toEqual([0, 1, 2]);
    });

    it('Escape clears the drag first, then the selection', () => {
      const items = makeItems(3);
      const { host } = makeHost(items);
      const reorder = createReorderController(host);
      reorder.toggle(0, false);

      reorder.startDrag(dragEvent('dragstart'), 0);
      expect(reorder.draggedIndex).toBe(0);

      reorder.handleKeydown(new KeyboardEvent('keydown', { key: 'Escape' }));
      expect(reorder.draggedIndex).toBeNull();
      expect(reorder.selection.selected).toEqual([0]);

      reorder.handleKeydown(new KeyboardEvent('keydown', { key: 'Escape' }));
      expect(reorder.selection.selected).toEqual([]);
    });

    it('blocks selection and writes while disabled', async () => {
      const items = makeItems(3);
      const { host, log } = makeHost(items, { enabled: () => false });
      const reorder = createReorderController(host);

      reorder.toggle(0, false);
      reorder.toggleAll();
      expect(reorder.selection.selected).toEqual([]);

      await reorder.moveSingle(0, 1);
      await reorder.moveBlock('up');

      expect(log.orders).toEqual([]);
      expect(reorder.isApplying).toBe(false);
    });

    it('blocks writes while the page reports itself busy', async () => {
      const items = makeItems(3);
      const { host, log } = makeHost(items, { busy: () => true });
      const reorder = createReorderController(host);

      reorder.toggle(0, false);
      expect(reorder.selection.selected).toEqual([0]);

      await reorder.moveSingle(0, 1);
      await reorder.moveBlock('up');

      expect(log.orders).toEqual([]);
      expect(reorder.isApplying).toBe(false);
    });
  });

  describe('reconcileRemoval', () => {
    it('remaps selections when a removed index falls inside a selected range', () => {
      const items = makeItems(5);
      const { host } = makeHost(items);
      const reorder = createReorderController(host);
      reorder.toggle(1, false);
      reorder.toggle(2, false);
      reorder.toggle(3, false);

      items.splice(2, 1);
      reorder.reconcileRemoval([2], 4);

      expect(reorder.selection.selected).toEqual([1, 2]);
    });

    it('shifts later selections down when earlier selected rows are removed', () => {
      const items = makeItems(4);
      const { host } = makeHost(items);
      const reorder = createReorderController(host);
      reorder.toggle(0, false);
      reorder.toggle(1, false);
      reorder.toggle(2, false);

      items.splice(0, 2);
      reorder.reconcileRemoval([0, 1], 2);

      expect(reorder.selection.selected).toEqual([0]);
    });

    it('clears an active drop target', () => {
      const items = makeItems(4);
      const { host } = makeHost(items);
      const reorder = createReorderController(host);
      reorder.startDrag(dragEvent('dragstart'), 0);
      reorder.dragOver(dragEvent('dragover'), 2);
      expect(reorder.dropTarget).not.toBeNull();

      items.splice(3, 1);
      reorder.reconcileRemoval([3], 3);

      expect(reorder.dropTarget).toBeNull();
    });
  });
});
