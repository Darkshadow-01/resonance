<script lang="ts">
  /**
   * The queue's rows and its empty state — the presentation the `/queue` page
   * and the in-player sheet share.
   *
   * The launch review's item 8 found the queue to be one visual object doing
   * two jobs: the page and the sheet were the same component nested in
   * different chrome. The data presentation (this file) is shared; the chrome
   * around it — the sheet's "Up Next" heading vs the page's title bar — is not.
   */
  import { player } from '$lib/stores/player.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatDuration } from '$lib/utils/format';
  import {
    X,
    Music,
    ChevronUp,
    ChevronDown,
    GripVertical,
    Check,
    ArrowUpToLine,
    ArrowDownToLine,
    Trash2,
  } from '@lucide/svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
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
    planSingleMovesForOrder,
    reconcileBatchAfterRemoval,
    reconcileBatchAfterSingleMove,
    selectAllBatch,
    selectBatchWithEvent,
    type BatchSelectionState,
    type BlockMoveDirection,
    type DropPlacement,
  } from '$lib/utils/listReorderBatch';

  let selection = $state<BatchSelectionState>(createBatchSelection());
  let draggedIndex = $state<number | null>(null);
  let draggedIndices = $state<number[]>([]);
  let dropTarget = $state<{ index: number; placement: DropPlacement } | null>(null);
  let announcement = $state('');
  let isApplyingBatch = $state(false);
  let listEl: HTMLDivElement | undefined = $state(undefined);

  const selectedSet = $derived(new Set(selection.selected));
  const selectedCount = $derived(selection.selected.length);
  const allSelected = $derived(
    player.queue.length > 0 && selection.selected.length === player.queue.length,
  );
  const canMoveSelectedUp = $derived.by(() => {
    if (selectedCount === 0 || player.queue.length <= 1) return false;
    return computeBlockMoveOrder(player.queue.length, selection.selected, 'up').moved;
  });
  const canMoveSelectedDown = $derived.by(() => {
    if (selectedCount === 0 || player.queue.length <= 1) return false;
    return computeBlockMoveOrder(player.queue.length, selection.selected, 'down').moved;
  });

  // Clamp selection if the queue shrinks or clears externally.
  $effect(() => {
    const len = player.queue.length;
    if (len === 0) {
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
  });

  $effect(() => {
    const el = listEl;
    if (!el) return;
    const onKeydown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      if (draggedIndex !== null) {
        clearDragState();
      } else if (selectedCount > 0) {
        selection = clearBatchSelection();
      }
    };
    el.addEventListener('keydown', onKeydown);
    return () => el.removeEventListener('keydown', onKeydown);
  });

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

  function clearDragState() {
    draggedIndex = null;
    draggedIndices = [];
    dropTarget = null;
  }

  function handleSelectRow(index: number, shiftKey: boolean) {
    selection = selectBatchWithEvent(selection, index, player.queue.length, shiftKey);
  }

  async function moveSingleTrack(fromIndex: number, toIndex: number) {
    const len = player.queue.length;
    if (
      fromIndex === toIndex ||
      fromIndex < 0 ||
      fromIndex >= len ||
      toIndex < 0 ||
      toIndex >= len
    ) {
      return;
    }
    const title = player.queue[fromIndex]?.title ?? 'Track';
    selection = reconcileBatchAfterSingleMove(selection, fromIndex, toIndex, len);
    announcement = formatReorderAnnouncement(title, fromIndex, toIndex, len);
    await player.moveTrack(fromIndex, toIndex);
  }

  async function removeSingleTrack(index: number) {
    const len = player.queue.length;
    if (index < 0 || index >= len) return;
    selection = reconcileBatchAfterRemoval(selection, [index], Math.max(0, len - 1));
    announcement = formatRemovalAnnouncement(1, Math.max(0, len - 1));
    await player.removeFromQueue(index);
  }

  async function applyBlockMove(direction: BlockMoveDirection, destinationLabel?: string) {
    if (isApplyingBatch) return;
    const len = player.queue.length;
    const movingIndices =
      draggedIndices.length > 1 && typeof direction === 'object'
        ? draggedIndices
        : selection.selected;
    const { order, newSelected, moved } = computeBlockMoveOrder(len, movingIndices, direction);
    if (!moved) return;

    const moves = planSingleMovesForOrder(len, order);
    if (moves.length === 0) return;

    isApplyingBatch = true;
    try {
      for (const step of moves) {
        await player.moveTrack(step.from, step.to);
      }
      selection = {
        selected: newSelected,
        anchor: newSelected[0] ?? null,
      };
      announcement = formatBlockMoveAnnouncement(
        movingIndices.length,
        destinationLabel ?? formatBatchAnnouncementLabel(direction),
      );
    } finally {
      isApplyingBatch = false;
    }
  }

  async function removeSelectedTracks() {
    if (isApplyingBatch || selection.selected.length === 0) return;
    const len = player.queue.length;
    const descending = [...selection.selected].sort((a, b) => b - a);
    isApplyingBatch = true;
    try {
      for (const idx of descending) {
        await player.removeFromQueue(idx);
      }
      selection = clearBatchSelection();
      announcement = formatRemovalAnnouncement(
        descending.length,
        Math.max(0, len - descending.length),
      );
    } finally {
      isApplyingBatch = false;
    }
  }

  function handleDragStart(event: DragEvent, index: number) {
    if (player.queue.length <= 1 || isApplyingBatch) return;
    draggedIndex = index;
    draggedIndices =
      selectedSet.has(index) && selection.selected.length > 1 ? [...selection.selected] : [index];
    if (event.dataTransfer) {
      event.dataTransfer.effectAllowed = 'move';
      event.dataTransfer.setData('text/plain', String(index));
    }
  }

  function handleDragOver(event: DragEvent, index: number) {
    if (draggedIndex === null) return;
    event.preventDefault();
    if (event.dataTransfer) {
      event.dataTransfer.dropEffect = 'move';
    }
    const placement = resolvePlacement(event, index, draggedIndex);
    if (!dropTarget || dropTarget.index !== index || dropTarget.placement !== placement) {
      dropTarget = { index, placement };
    }
  }

  function handleDragLeave(event: DragEvent, index: number) {
    if (dropTarget?.index !== index) return;
    const next = event.relatedTarget as Node | null;
    if (next && (event.currentTarget as HTMLElement | null)?.contains(next)) return;
    dropTarget = null;
  }

  async function handleDrop(event: DragEvent, targetIndex: number) {
    event.preventDefault();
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
      await applyBlockMove({ targetIndex, placement }, `${placement} position ${targetIndex + 1}`);
      return;
    }

    const toIndex = computeDropTargetIndex(player.queue.length, fromIndex, targetIndex, placement);
    if (toIndex !== null) {
      await moveSingleTrack(fromIndex, toIndex);
    }
  }
</script>

{#if player.queue.length === 0}
  <!-- A hand-rolled version of this lived here: an icon, a muted `<p>`, and no
       `role="status"`, so the one moment a screen-reader user most needs to be
       told what happened went unannounced. It is now the same component the
       routes use, which announces, and offers the remedy rather than only the
       diagnosis. -->
  <div class="flex-1 flex items-center justify-center min-h-0 w-full">
    <EmptyState
      size="section"
      icon={Music}
      title="Queue is empty"
      description="Tracks you play from your library land here."
      action={{ label: 'Browse your library', href: '/' }}
    />
  </div>
{:else}
  <div
    role="status"
    aria-live="polite"
    aria-atomic="true"
    data-testid="queue-reorder-status"
    class="sr-only"
  >
    {announcement}
  </div>

  {#if selectedCount > 0}
    <div
      role="region"
      aria-label="Queue selection actions"
      class="mb-2 p-2.5 rounded-lg border flex flex-wrap items-center justify-between gap-2 bg-[var(--color-surface-2)] border-[var(--border)]"
    >
      <div class="flex items-center gap-3">
        <span
          data-testid="queue-selection-count"
          class="text-xs font-medium text-[var(--text-primary)]"
        >
          {selectedCount} selected
        </span>
        <button
          type="button"
          data-testid="queue-select-all"
          onclick={() =>
            (selection = allSelected ? clearBatchSelection() : selectAllBatch(player.queue.length))}
          class="text-xs font-medium text-[var(--accent-light)] hover:underline touch-44"
        >
          {allSelected ? 'Deselect all' : 'Select all'}
        </button>
      </div>

      <div class="flex flex-wrap items-center gap-1.5">
        <button
          type="button"
          disabled={!canMoveSelectedUp || isApplyingBatch}
          onclick={() => void applyBlockMove('up', 'up')}
          class="btn btn-secondary btn-sm text-xs disabled:opacity-40"
          aria-label="Move selected tracks up"
        >
          <ChevronUp size={14} />
          <span>Up</span>
        </button>
        <button
          type="button"
          disabled={!canMoveSelectedDown || isApplyingBatch}
          onclick={() => void applyBlockMove('down', 'down')}
          class="btn btn-secondary btn-sm text-xs disabled:opacity-40"
          aria-label="Move selected tracks down"
        >
          <ChevronDown size={14} />
          <span>Down</span>
        </button>
        <button
          type="button"
          disabled={!canMoveSelectedUp || isApplyingBatch}
          onclick={() => void applyBlockMove('top', 'to top of queue')}
          class="btn btn-secondary btn-sm text-xs disabled:opacity-40"
          aria-label="Move selected tracks to top"
        >
          <ArrowUpToLine size={14} />
          <span>Top</span>
        </button>
        <button
          type="button"
          disabled={!canMoveSelectedDown || isApplyingBatch}
          onclick={() => void applyBlockMove('bottom', 'to bottom of queue')}
          class="btn btn-secondary btn-sm text-xs disabled:opacity-40"
          aria-label="Move selected tracks to bottom"
        >
          <ArrowDownToLine size={14} />
          <span>Bottom</span>
        </button>
        <button
          type="button"
          disabled={isApplyingBatch}
          onclick={() => void removeSelectedTracks()}
          class="btn btn-danger btn-sm text-xs disabled:opacity-40"
          aria-label="Remove selected tracks from queue"
        >
          <Trash2 size={14} />
          <span>Remove</span>
        </button>
        <button
          type="button"
          onclick={() => (selection = clearBatchSelection())}
          class="btn btn-ghost btn-sm text-xs"
          aria-label="Clear selection"
        >
          Clear
        </button>
      </div>
    </div>
  {/if}

  <div
    bind:this={listEl}
    class="flex-1 overflow-y-auto space-y-0.5 min-h-0"
    role="list"
    aria-label="Queue"
  >
    {#each player.queue as track, i (track.id + '-' + i)}
      {@const isCurrent = player.currentTrack?.id === track.id}
      {@const trackCover = getCoverArtUrl(auth, track.cover_art, '60')}
      {@const isSelected = selectedSet.has(i)}
      {@const isDragged = draggedIndices.includes(i)}
      {@const isDropBefore = dropTarget?.index === i && dropTarget.placement === 'before'}
      {@const isDropAfter = dropTarget?.index === i && dropTarget.placement === 'after'}
      <div
        data-testid="queue-row"
        data-track-id={track.id}
        draggable={player.queue.length > 1}
        ondragstart={(e) => handleDragStart(e, i)}
        ondragover={(e) => handleDragOver(e, i)}
        ondragleave={(e) => handleDragLeave(e, i)}
        ondrop={(e) => void handleDrop(e, i)}
        ondragend={clearDragState}
        class="flex items-center gap-2.5 p-2 rounded-lg transition-colors group hover:bg-[var(--track-row-bg-hover)] {isDragged
          ? 'opacity-50'
          : ''} {isDropBefore ? 'border-t-2 border-[var(--accent)]' : ''} {isDropAfter
          ? 'border-b-2 border-[var(--accent)]'
          : ''} {isSelected ? 'bg-[var(--accent-tint-quiet)]' : ''}"
        role="listitem"
        aria-current={isCurrent ? 'true' : undefined}
        style={isCurrent && !isSelected
          ? 'background: var(--track-row-bg-active);'
          : !isSelected
            ? 'background: transparent;'
            : undefined}
      >
        <span
          class="hidden sm:inline-flex items-center justify-center text-[var(--text-muted)] cursor-grab active:cursor-grabbing shrink-0 opacity-0 group-hover:opacity-100 focus-within:opacity-100 transition-opacity"
          aria-hidden="true"
        >
          <GripVertical size={14} />
        </span>

        <button
          type="button"
          role="checkbox"
          aria-checked={isSelected}
          aria-label="Select {track.title}"
          onclick={(e) => handleSelectRow(i, e.shiftKey)}
          class="w-5 h-5 rounded border flex items-center justify-center shrink-0 transition-colors {isSelected
            ? 'bg-[var(--accent)] border-[var(--accent)] text-[var(--button-primary-text)]'
            : 'border-[var(--border-strong)] bg-transparent text-transparent hover:border-[var(--text-secondary)]'}"
        >
          <Check size={12} />
        </button>

        <div class="w-6 text-center shrink-0">
          {#if isCurrent && player.isPlaying}
            <div class="flex items-center justify-center gap-0.5" aria-hidden="true">
              <div
                class="w-0.5 h-3 rounded-full animate-pulse"
                style="background: var(--accent);"
              ></div>
              <div
                class="w-0.5 h-4 rounded-full animate-pulse"
                style="background: var(--accent); animation-delay: 0.15s;"
              ></div>
              <div
                class="w-0.5 h-2 rounded-full animate-pulse"
                style="background: var(--accent); animation-delay: 0.3s;"
              ></div>
            </div>
          {:else}
            <span class="meta" style="color: var(--text-secondary);">{i + 1}</span>
          {/if}
        </div>

        <Artwork
          src={trackCover}
          alt={track.title}
          fallbackIcon={Music}
          fadeIn={false}
          className="w-9 h-9 rounded-lg shrink-0"
        />

        <button
          onclick={() => player.playQueuedTrack(track, player.queue)}
          class="flex-1 min-w-0 text-left touch-44"
          title="{track.title}{track.artist ? ` — ${track.artist}` : ''}"
        >
          <p
            class="text-sm truncate"
            title={track.title}
            style={isCurrent
              ? 'color: var(--accent-light); font-weight: 500;'
              : 'color: var(--text-primary);'}
          >
            {track.title}
          </p>
          <p
            class="text-xs truncate"
            title={track.artist || undefined}
            style="color: var(--text-tertiary);"
          >
            {track.artist || ''}
          </p>
        </button>

        <span class="meta shrink-0" style="color: var(--text-secondary);">
          {formatDuration(track.duration)}
        </span>

        <!-- Ticket 19 — playback gave up on this track: the skip is shown,
             never silent. Optional chain: player-store test doubles don't
             model the field. -->
        {#if player.skippedTrackIds?.includes(track.id)}
          <span
            class="meta shrink-0 px-1.5 py-0.5 rounded"
            style="background: var(--color-surface-2); color: var(--text-tertiary);"
          >
            Skipped
          </span>
        {/if}

        <!-- Reorder controls.
             Names carry the track title: "Move up" alone is meaningless when
             a screen reader is reading a list of ten identically-labelled
             pairs. aria-disabled (not `disabled`) keeps the first/last
             control in the tab order so focus is never dropped mid-list —
             the handler guards the no-op instead. -->
        <div
          class="flex flex-col opacity-0 group-hover:opacity-100 focus-within:opacity-100 [@media(hover:none)]:opacity-100 transition-opacity shrink-0"
        >
          <button
            onclick={() => {
              if (i === 0) return;
              void moveSingleTrack(i, i - 1);
            }}
            aria-disabled={i === 0 ? 'true' : undefined}
            class="p-0.5 aria-disabled:opacity-30 aria-disabled:cursor-not-allowed"
            style="color: var(--text-tertiary);"
            aria-label="Move {track.title} up"
          >
            <ChevronUp size={12} />
          </button>
          <button
            onclick={() => {
              if (i === player.queue.length - 1) return;
              void moveSingleTrack(i, i + 1);
            }}
            aria-disabled={i === player.queue.length - 1 ? 'true' : undefined}
            class="p-0.5 aria-disabled:opacity-30 aria-disabled:cursor-not-allowed"
            style="color: var(--text-tertiary);"
            aria-label="Move {track.title} down"
          >
            <ChevronDown size={12} />
          </button>
        </div>

        <button
          onclick={() => void removeSingleTrack(i)}
          class="opacity-0 group-hover:opacity-100 focus-visible:opacity-100 [@media(hover:none)]:opacity-100 transition-opacity shrink-0"
          style="color: var(--text-tertiary);"
          aria-label="Remove {track.title} from queue"
        >
          <X size={14} />
        </button>
      </div>
      {#if isCurrent && i < player.queue.length - 1}
        <div
          class="px-2 pt-3 pb-1 flex items-center gap-2 text-2xs uppercase tracking-wider text-[var(--text-muted)]"
        >
          <span>Up Next</span>
          <span class="flex-1 h-px bg-[var(--border-subtle)]" aria-hidden="true"></span>
        </div>
      {/if}
    {/each}
  </div>
{/if}
