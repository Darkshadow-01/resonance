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
    CornerDownRight,
    Trash2,
  } from '@lucide/svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import {
    createSelectionState,
    selectAll,
    clearSelection,
    clampSelection,
    toggleSelection,
    ascendingIndices,
    descendingIndices,
    computeDropPosition,
    computeDropTargetIndex,
    computeMoveSteps,
    moveIndicesToSlot,
    remapSelectionAfterMove,
    type DropPosition,
    type SelectionState,
  } from '$lib/utils/listReorder';

  let selection: SelectionState = $state(createSelectionState());
  let draggingIndex: number | null = $state(null);
  let dropTarget: { index: number; position: DropPosition } | null = $state(null);
  let isBusy = $state(false);
  let liveAnnouncement = $state('');

  $effect(() => {
    const len = player.queue.length;
    const clamped = clampSelection(selection, len);
    if (
      clamped.selected.size !== selection.selected.size ||
      clamped.anchor !== selection.anchor
    ) {
      selection = clamped;
    }
  });

  function announce(message: string) {
    liveAnnouncement = message;
  }

  function handleSelectToggle(index: number, shiftKey: boolean) {
    selection = toggleSelection(selection, index, player.queue.length, { shiftKey });
  }

  function toggleSelectAll() {
    if (selection.selected.size === player.queue.length && player.queue.length > 0) {
      selection = clearSelection();
      announce('Cleared queue selection');
    } else {
      selection = selectAll(player.queue.length);
      announce(`Selected all ${player.queue.length} tracks in queue`);
    }
  }

  function handleClearSelection() {
    selection = clearSelection();
    announce('Cleared queue selection');
  }

  function handleDragStart(index: number, e: DragEvent) {
    draggingIndex = index;
    if (e.dataTransfer) {
      e.dataTransfer.effectAllowed = 'move';
      e.dataTransfer.setData('text/plain', String(index));
    }
  }

  function handleDragOver(index: number, e: DragEvent) {
    e.preventDefault();
    const fromIdx = draggingIndex;
    if (fromIdx === null) return;
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const position = computeDropPosition(fromIdx, index, e.clientY, rect);
    dropTarget = { index, position };
    if (e.dataTransfer) {
      e.dataTransfer.dropEffect = 'move';
    }
  }

  function handleDragLeave(index: number, e: DragEvent) {
    const related = e.relatedTarget;
    if (related instanceof Node && (e.currentTarget as HTMLElement).contains(related)) return;
    if (dropTarget?.index === index) {
      dropTarget = null;
    }
  }

  function handleDragEnd() {
    draggingIndex = null;
    dropTarget = null;
  }

  async function handleDrop(index: number, e: DragEvent) {
    e.preventDefault();
    const raw = e.dataTransfer?.getData('text/plain') ?? '';
    const parsed = raw !== '' ? Number(raw) : NaN;
    const fromIdx = draggingIndex ?? (Number.isInteger(parsed) ? parsed : null);
    draggingIndex = null;
    dropTarget = null;

    const total = player.queue.length;
    if (fromIdx === null || fromIdx < 0 || fromIdx >= total || isBusy) return;

    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const position = computeDropPosition(fromIdx, index, e.clientY, rect);

    isBusy = true;
    try {
      if (selection.selected.size > 1 && selection.selected.has(fromIdx)) {
        const insertSlot = position === 'before' ? index : index + 1;
        const steps = computeMoveSteps(total, selection.selected, insertSlot);
        if (steps.length === 0) return;
        const { nextSelected } = moveIndicesToSlot(
          Array.from({ length: total }, (_, idx) => idx),
          selection.selected,
          insertSlot,
        );
        const count = selection.selected.size;
        for (const step of steps) {
          await player.moveTrack(step.from, step.to);
        }
        const firstAnchor = ascendingIndices(nextSelected)[0] ?? null;
        selection = { selected: nextSelected, anchor: firstAnchor };
        announce(`Moved ${count} selected tracks`);
      } else {
        const toIdx = computeDropTargetIndex(total, fromIdx, index, position);
        if (toIdx === null) return;
        const title = player.queue[fromIdx]?.title ?? 'Track';
        await player.moveTrack(fromIdx, toIdx);
        selection = remapSelectionAfterMove(selection, fromIdx, toIdx, total);
        announce(`Moved ${title} to position ${toIdx + 1} of ${total}`);
      }
    } finally {
      isBusy = false;
    }
  }

  async function moveSingle(fromIndex: number, toIndex: number, title: string) {
    if (isBusy) return;
    const total = player.queue.length;
    if (toIndex < 0 || toIndex >= total || fromIndex === toIndex) return;
    isBusy = true;
    try {
      await player.moveTrack(fromIndex, toIndex);
      selection = remapSelectionAfterMove(selection, fromIndex, toIndex, total);
      announce(`Moved ${title} to position ${toIndex + 1} of ${total}`);
    } finally {
      isBusy = false;
    }
  }

  async function removeSingle(index: number, title: string) {
    if (isBusy) return;
    isBusy = true;
    try {
      await player.removeFromQueue(index);
      const nextSelected = new Set<number>();
      for (const idx of selection.selected) {
        if (idx < index) nextSelected.add(idx);
        else if (idx > index) nextSelected.add(idx - 1);
      }
      const nextAnchor =
        selection.anchor === null || selection.anchor === index
          ? null
          : selection.anchor > index
            ? selection.anchor - 1
            : selection.anchor;
      selection = { selected: nextSelected, anchor: nextAnchor };
      announce(`Removed ${title} from queue`);
    } finally {
      isBusy = false;
    }
  }

  async function batchPlayNext() {
    if (isBusy || selection.selected.size === 0) return;
    const total = player.queue.length;
    const currentIdx = player.currentTrack
      ? player.queue.findIndex((t) => t.id === player.currentTrack?.id)
      : -1;
    const insertSlot = currentIdx >= 0 ? currentIdx + 1 : 0;
    const steps = computeMoveSteps(total, selection.selected, insertSlot);
    const count = selection.selected.size;
    if (steps.length === 0) {
      selection = clearSelection();
      announce(`${count} ${count === 1 ? 'track is' : 'tracks are'} already next in queue`);
      return;
    }

    isBusy = true;
    try {
      for (const step of steps) {
        await player.moveTrack(step.from, step.to);
      }
      selection = clearSelection();
      announce(`Moved ${count} ${count === 1 ? 'track' : 'tracks'} to play next`);
    } finally {
      isBusy = false;
    }
  }

  async function batchRemove() {
    if (isBusy || selection.selected.size === 0) return;
    const indices = descendingIndices(selection.selected);
    const count = indices.length;
    isBusy = true;
    try {
      if (typeof player.removeQueueIndices === 'function') {
        await player.removeQueueIndices(indices);
      } else {
        for (const idx of indices) {
          await player.removeFromQueue(idx);
        }
      }
      selection = clearSelection();
      announce(`Removed ${count} ${count === 1 ? 'track' : 'tracks'} from queue`);
    } finally {
      isBusy = false;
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
  <div class="sr-only" role="status" aria-live="polite" aria-atomic="true">
    {liveAnnouncement}
  </div>

  {#if selection.selected.size > 0}
    <div
      role="region"
      aria-label="Queue selection actions"
      class="mb-2 flex flex-wrap items-center justify-between gap-2 rounded-lg px-3 py-2 text-xs shrink-0 bg-[var(--color-surface-2)] border border-[var(--accent-tint-border)]"
    >
      <span class="font-medium text-[var(--text-primary)]">
        {selection.selected.size} selected
      </span>
      <div class="flex flex-wrap items-center gap-1.5">
        <button
          type="button"
          onclick={toggleSelectAll}
          class="btn btn-secondary btn-sm"
          disabled={isBusy}
        >
          {selection.selected.size === player.queue.length ? 'Deselect all' : 'Select all'}
        </button>
        <button
          type="button"
          onclick={() => void batchPlayNext()}
          class="btn btn-secondary btn-sm inline-flex items-center gap-1"
          disabled={isBusy}
          aria-label="Play selected next"
        >
          <CornerDownRight size={13} />
          Play next
        </button>
        <button
          type="button"
          onclick={() => void batchRemove()}
          class="btn btn-danger btn-sm inline-flex items-center gap-1"
          disabled={isBusy}
          aria-label="Remove selected from queue"
        >
          <Trash2 size={13} />
          Remove
        </button>
        <button
          type="button"
          onclick={handleClearSelection}
          class="btn btn-ghost btn-sm"
          disabled={isBusy}
          aria-label="Clear selection"
        >
          Clear
        </button>
      </div>
    </div>
  {/if}

  <div class="flex-1 overflow-y-auto space-y-0.5 min-h-0" role="list" aria-label="Queue">
    {#each player.queue as track, i (track.id + '-' + i)}
      {@const isCurrent = player.currentTrack?.id === track.id}
      {@const isSelected = selection.selected.has(i)}
      {@const isDragging = draggingIndex === i}
      {@const isDropBefore = dropTarget?.index === i && dropTarget.position === 'before'}
      {@const isDropAfter = dropTarget?.index === i && dropTarget.position === 'after'}
      {@const trackCover = getCoverArtUrl(auth, track.cover_art, '60')}
      <div
        class="flex items-center gap-2 p-2 rounded-lg transition-colors group hover:bg-[var(--track-row-bg-hover)] {isSelected
          ? 'bg-[var(--accent-tint)]'
          : isCurrent
            ? 'bg-[var(--track-row-bg-active)]'
            : 'bg-transparent'} {isDropBefore
          ? 'border-t-2 border-t-[var(--accent)]'
          : ''} {isDropAfter ? 'border-b-2 border-b-[var(--accent)]' : ''} {isDragging
          ? 'opacity-60'
          : ''}"
        role="listitem"
        draggable={!isBusy}
        ondragstart={(e) => handleDragStart(i, e)}
        ondragover={(e) => handleDragOver(i, e)}
        ondragleave={(e) => handleDragLeave(i, e)}
        ondrop={(e) => void handleDrop(i, e)}
        ondragend={handleDragEnd}
        aria-current={isCurrent ? 'true' : undefined}
      >
        <input
          type="checkbox"
          checked={isSelected}
          onclick={(e) => handleSelectToggle(i, e.shiftKey)}
          aria-label="Select {track.title}"
          class="h-4 w-4 shrink-0 rounded cursor-pointer accent-[var(--accent)]"
        />

        <span
          class="hidden sm:inline-flex items-center justify-center cursor-grab shrink-0 opacity-40 group-hover:opacity-80 text-[var(--text-tertiary)]"
          aria-hidden="true"
        >
          <GripVertical size={14} />
        </span>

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
              void moveSingle(i, i - 1, track.title);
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
              void moveSingle(i, i + 1, track.title);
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
          onclick={() => void removeSingle(i, track.title)}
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
