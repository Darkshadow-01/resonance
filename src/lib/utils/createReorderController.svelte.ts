/**
 * One stateful reorder controller for the queue and playlist surfaces.
 *
 * The controller owns selection, drag/drop state, announcements and the
 * in-flight guard. Each list supplies only its write strategy via `apply`:
 * the queue writes N sequential moves, the playlist writes one atomic reorder.
 *
 * Read state through `reorder.*` in markup. Destructuring the returned object
 * snapshots plain values and breaks rune reactivity.
 */
import {
  clearBatchSelection,
  computeBlockMoveOrder,
  computeDropTargetIndex,
  createBatchSelection,
  formatBatchAnnouncementLabel,
  formatBlockMoveAnnouncement,
  formatRemovalAnnouncement,
  formatReorderAnnouncement,
  normalizeIndices,
  reconcileBatchAfterRemoval,
  reconcileBatchAfterSingleMove,
  reorderList,
  selectAllBatch,
  selectBatchWithEvent,
  type BatchSelectionState,
  type BlockMoveDirection,
  type DropPlacement,
} from './listReorderBatch';
import { SvelteSet } from 'svelte/reactivity';

export interface ReorderHost<T> {
  items: () => readonly T[];
  /**
   * The write strategy. Resolves true when the order was committed.
   * `single` is set for a one-item move so the queue can issue the exact
   * `from`/`to` it issued before (the planner may pick the mirrored pair).
   */
  apply: (order: readonly number[], single?: { from: number; to: number }) => Promise<boolean>;
  /** Playlist: owner/smart guard. Defaults to always enabled. */
  enabled?: () => boolean;
  /** Page-local removal in flight. Defaults to never busy. */
  busy?: () => boolean;
}

export interface ReorderController {
  readonly selection: BatchSelectionState;
  readonly selectedSet: Set<number>;
  readonly selectedCount: number;
  readonly allSelected: boolean;
  readonly canMoveUp: boolean;
  readonly canMoveDown: boolean;
  readonly draggedIndex: number | null;
  readonly draggedIndices: number[];
  readonly dropTarget: { index: number; placement: DropPlacement } | null;
  readonly announcement: string;
  readonly isApplying: boolean;
  toggle(index: number, shiftKey: boolean): void;
  toggleAll(): void;
  clearSelection(): void;
  clearDragState(): void;
  moveSingle(from: number, to: number): Promise<void>;
  moveBlock(
    direction: BlockMoveDirection,
    destinationLabel?: string,
    explicitIndices?: readonly number[],
  ): Promise<void>;
  startDrag(event: DragEvent, index: number): void;
  dragOver(event: DragEvent, index: number): void;
  dragLeave(event: DragEvent, index: number): void;
  drop(event: DragEvent, targetIndex: number): Promise<void>;
  dndRow(node: HTMLElement, index: number): { update(index: number): void; destroy(): void };
  sync(): void;
  handleKeydown(event: KeyboardEvent): void;
  reconcileRemoval(removed: readonly number[], length?: number): void;
  announceRemoval(removedCount: number, length?: number): void;
}

export function createReorderController<T extends { id: string; title?: string | null }>(
  host: ReorderHost<T>,
): ReorderController {
  let selection = $state<BatchSelectionState>(createBatchSelection());
  let draggedIndex = $state<number | null>(null);
  let draggedIndices = $state<number[]>([]);
  let dropTarget = $state<{ index: number; placement: DropPlacement } | null>(null);
  let announcement = $state('');
  let isApplying = $state(false);

  const selectedSet = $derived(new SvelteSet(selection.selected));
  const selectedCount = $derived(selection.selected.length);
  const allSelected = $derived(
    host.items().length > 0 && selection.selected.length === host.items().length,
  );
  const canMoveUp = $derived.by(() => {
    if (!isEnabled() || selectedCount === 0 || host.items().length <= 1) return false;
    return computeBlockMoveOrder(host.items().length, selection.selected, 'up').moved;
  });
  const canMoveDown = $derived.by(() => {
    if (!isEnabled() || selectedCount === 0 || host.items().length <= 1) return false;
    return computeBlockMoveOrder(host.items().length, selection.selected, 'down').moved;
  });

  function isEnabled(): boolean {
    return host.enabled?.() ?? true;
  }

  function isBlocked(): boolean {
    return isApplying || (host.busy?.() ?? false) || !isEnabled();
  }

  function clearDragState(): void {
    draggedIndex = null;
    draggedIndices = [];
    dropTarget = null;
  }

  function toggle(index: number, shiftKey: boolean): void {
    if (!isEnabled()) return;
    selection = selectBatchWithEvent(selection, index, host.items().length, shiftKey);
  }

  function toggleAll(): void {
    if (!isEnabled()) return;
    selection = allSelected ? clearBatchSelection() : selectAllBatch(host.items().length);
  }

  function clearSelection(): void {
    selection = clearBatchSelection();
  }

  /** Re-clamp selection after the list changes outside the controller. */
  function sync(): void {
    const len = host.items().length;
    if (!isEnabled() || len === 0) {
      if (selection.selected.length > 0 || selection.anchor !== null) {
        selection = clearBatchSelection();
      }
      draggedIndex = null;
      draggedIndices = [];
      dropTarget = null;
      return;
    }
    const normalized = normalizeIndices(selection.selected, len);
    const nextAnchor =
      selection.anchor !== null && selection.anchor >= 0 && selection.anchor < len
        ? selection.anchor
        : null;
    if (
      normalized.length !== selection.selected.length ||
      normalized.some((v, idx) => v !== selection.selected[idx]) ||
      nextAnchor !== selection.anchor
    ) {
      selection = { selected: normalized, anchor: nextAnchor };
    }
  }

  function handleKeydown(event: KeyboardEvent): void {
    if (event.key !== 'Escape') return;
    if (draggedIndex !== null) {
      clearDragState();
    } else if (selection.selected.length > 0) {
      selection = clearBatchSelection();
    }
  }

  async function runApply(
    order: readonly number[],
    single?: { from: number; to: number },
  ): Promise<boolean> {
    isApplying = true;
    try {
      return await host.apply(order, single);
    } catch {
      return false;
    } finally {
      isApplying = false;
    }
  }

  async function moveSingle(from: number, to: number): Promise<void> {
    if (isBlocked()) return;
    const len = host.items().length;
    if (from === to || from < 0 || from >= len || to < 0 || to >= len) return;
    const title = host.items()[from]?.title ?? 'Track';
    const order = reorderList(
      Array.from({ length: len }, (_, i) => i),
      from,
      to,
    );
    if (!(await runApply(order, { from, to }))) return;
    selection = reconcileBatchAfterSingleMove(selection, from, to, len);
    announcement = formatReorderAnnouncement(title, from, to, len);
  }

  async function moveBlock(
    direction: BlockMoveDirection,
    destinationLabel?: string,
    explicitIndices?: readonly number[],
  ): Promise<void> {
    if (isBlocked()) return;
    const len = host.items().length;
    const movingIndices = explicitIndices ?? selection.selected;
    const { order, newSelected, moved } = computeBlockMoveOrder(len, movingIndices, direction);
    if (!moved) return;
    if (!(await runApply(order))) return;
    selection = { selected: newSelected, anchor: newSelected[0] ?? null };
    announcement = formatBlockMoveAnnouncement(
      movingIndices.length,
      destinationLabel ?? formatBatchAnnouncementLabel(direction),
    );
  }

  function resolvePlacement(
    event: DragEvent,
    targetIndex: number,
    fromIndex: number,
  ): DropPlacement {
    const el = event.currentTarget as HTMLElement | null;
    if (el) {
      const rect = el.getBoundingClientRect();
      if (rect.height > 0) {
        return event.clientY >= rect.top + rect.height / 2 ? 'after' : 'before';
      }
    }
    return targetIndex > fromIndex ? 'after' : 'before';
  }

  function startDrag(event: DragEvent, index: number): void {
    if (host.items().length <= 1 || isBlocked()) return;
    draggedIndex = index;
    draggedIndices =
      selectedSet.has(index) && selection.selected.length > 1 ? [...selection.selected] : [index];
    if (event.dataTransfer) {
      event.dataTransfer.effectAllowed = 'move';
      event.dataTransfer.setData('text/plain', String(index));
    }
  }

  function dragOver(event: DragEvent, index: number): void {
    if (!isEnabled() || draggedIndex === null) return;
    event.preventDefault();
    if (event.dataTransfer) {
      event.dataTransfer.dropEffect = 'move';
    }
    const placement = resolvePlacement(event, index, draggedIndex);
    if (!dropTarget || dropTarget.index !== index || dropTarget.placement !== placement) {
      dropTarget = { index, placement };
    }
  }

  function dragLeave(event: DragEvent, index: number): void {
    if (dropTarget?.index !== index) return;
    const next = event.relatedTarget as Node | null;
    if (next && (event.currentTarget as HTMLElement | null)?.contains(next)) return;
    dropTarget = null;
  }

  async function drop(event: DragEvent, targetIndex: number): Promise<void> {
    event.preventDefault();
    if (!isEnabled()) {
      clearDragState();
      return;
    }
    const fallbackRaw = event.dataTransfer?.getData('text/plain');
    const parsed =
      fallbackRaw !== undefined && fallbackRaw !== '' ? Number.parseInt(fallbackRaw, 10) : NaN;
    const fromIndex = draggedIndex ?? (Number.isInteger(parsed) ? parsed : null);
    if (fromIndex === null) {
      clearDragState();
      return;
    }

    const placement =
      dropTarget?.index === targetIndex
        ? dropTarget.placement
        : resolvePlacement(event, targetIndex, fromIndex);
    const activeBlock = [...draggedIndices];
    clearDragState();

    if (activeBlock.length > 1) {
      await moveBlock({ targetIndex, placement }, `${placement} position ${targetIndex + 1}`);
      return;
    }

    const toIndex = computeDropTargetIndex(host.items().length, fromIndex, targetIndex, placement);
    if (toIndex !== null) {
      await moveSingle(fromIndex, toIndex);
    }
  }

  function dndRow(
    node: HTMLElement,
    index: number,
  ): { update(index: number): void; destroy(): void } {
    let currentIndex = index;
    const onDragStart = (e: DragEvent) => startDrag(e, currentIndex);
    const onDragOver = (e: DragEvent) => dragOver(e, currentIndex);
    const onDragLeave = (e: DragEvent) => dragLeave(e, currentIndex);
    const onDrop = (e: DragEvent) => void drop(e, currentIndex);
    const onDragEnd = () => clearDragState();
    node.addEventListener('dragstart', onDragStart);
    node.addEventListener('dragover', onDragOver);
    node.addEventListener('dragleave', onDragLeave);
    node.addEventListener('drop', onDrop);
    node.addEventListener('dragend', onDragEnd);
    return {
      update(nextIndex: number) {
        currentIndex = nextIndex;
      },
      destroy() {
        node.removeEventListener('dragstart', onDragStart);
        node.removeEventListener('dragover', onDragOver);
        node.removeEventListener('dragleave', onDragLeave);
        node.removeEventListener('drop', onDrop);
        node.removeEventListener('dragend', onDragEnd);
      },
    };
  }

  function reconcileRemoval(removed: readonly number[], length?: number): void {
    selection = reconcileBatchAfterRemoval(selection, removed, length ?? host.items().length);
    if (dropTarget !== null) dropTarget = null;
  }

  function announceRemoval(removedCount: number, length?: number): void {
    announcement = formatRemovalAnnouncement(
      removedCount,
      Math.max(0, length ?? host.items().length),
    );
  }

  return {
    get selection() {
      return selection;
    },
    get selectedSet() {
      return selectedSet;
    },
    get selectedCount() {
      return selectedCount;
    },
    get allSelected() {
      return allSelected;
    },
    get canMoveUp() {
      return canMoveUp;
    },
    get canMoveDown() {
      return canMoveDown;
    },
    get draggedIndex() {
      return draggedIndex;
    },
    get draggedIndices() {
      return draggedIndices;
    },
    get dropTarget() {
      return dropTarget;
    },
    get announcement() {
      return announcement;
    },
    get isApplying() {
      return isApplying;
    },
    toggle,
    toggleAll,
    clearSelection,
    clearDragState,
    moveSingle,
    moveBlock,
    startDrag,
    dragOver,
    dragLeave,
    drop,
    dndRow,
    sync,
    handleKeydown,
    reconcileRemoval,
    announceRemoval,
  };
}
