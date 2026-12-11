<script lang="ts">
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { getPlaylists, getPlaylistTracks } from '$lib/services/queries';
  import { registerPlaylistSnapshot } from '$lib/services/offline-outbox';
  import {
    renamePlaylist,
    deletePlaylist,
    removeTrackFromPlaylist,
    reorderPlaylist,
  } from '$lib/services/playlists';
  import type { PlaylistRow, TrackRow } from '$lib/services/types';
  import { formatDuration } from '$lib/utils/format';
  import { player } from '$lib/stores/player.svelte';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { toast } from '$lib/stores/toast.svelte';
  import { auth } from '$lib/stores/auth.svelte';
  import TrackRowComponent from '$lib/components/Library/TrackRow.svelte';
  import CollectionTransport from '$lib/components/Library/CollectionTransport.svelte';
  import VirtualList from '$lib/components/Library/VirtualList.svelte';
  import {
    ArrowLeft,
    ArrowUpToLine,
    ArrowDownToLine,
    ListMusic,
    CloudDownload,
    Check,
    GripVertical,
    Pencil,
    Trash2,
    X,
    ChevronUp,
    ChevronDown,
    Pin,
    PinOff,
  } from '@lucide/svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import SmartBadge from '$lib/components/Common/SmartBadge.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import { shuffle } from '$lib/utils/shuffle';
  import { pinned } from '$lib/stores/pinned.svelte';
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
    selectAllBatch,
    selectBatchWithEvent,
    type BatchSelectionState,
    type BlockMoveDirection,
    type DropPlacement,
  } from '$lib/utils/listReorderBatch';

  let playlistId = $page.params.id;
  let playlist: PlaylistRow | null = $state(null);
  let tracks: TrackRow[] = $state([]);
  let isLoading = $state(true);
  let isDownloading = $state(false);
  let isRenaming = $state(false);
  let renameValue = $state('');
  let showDelete = $state(false);
  let isReordering = $state(false);
  let isBatchBusy = $state(false);

  let selection = $state<BatchSelectionState>(createBatchSelection());
  let draggedIndex = $state<number | null>(null);
  let draggedIndices = $state<number[]>([]);
  let dropTarget = $state<{ index: number; placement: DropPlacement } | null>(null);
  let announcement = $state('');
  let listContainerEl: HTMLDivElement | undefined = $state(undefined);

  /** Owner-only mutations; unknown owner (None) treated as editable until server rejects. */
  const canEdit = $derived.by(() => {
    if (!playlist) return false;
    // Ticket 36: a smart playlist is derived by the server. The backend does
    // not guard these writes and the server dead-letters them, so the whole
    // edit surface (rename / delete / remove / reorder) is absent rather than
    // present-and-failing. Play and queue are untouched.
    if (playlist.smart) return false;
    if (!playlist.owner || !auth.username) return true;
    return playlist.owner === auth.username;
  });

  const selectedSet = $derived(new Set(selection.selected));
  const selectedCount = $derived(selection.selected.length);
  const allSelected = $derived(tracks.length > 0 && selection.selected.length === tracks.length);
  const canMoveSelectedUp = $derived.by(() => {
    if (!canEdit || selectedCount === 0 || tracks.length <= 1) return false;
    return computeBlockMoveOrder(tracks.length, selection.selected, 'up').moved;
  });
  const canMoveSelectedDown = $derived.by(() => {
    if (!canEdit || selectedCount === 0 || tracks.length <= 1) return false;
    return computeBlockMoveOrder(tracks.length, selection.selected, 'down').moved;
  });

  $effect(() => {
    const len = tracks.length;
    if (!canEdit || len === 0) {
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
    const el = listContainerEl;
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

  function clearDragState() {
    draggedIndex = null;
    draggedIndices = [];
    dropTarget = null;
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

  function handleSelectRow(index: number, shiftKey: boolean) {
    if (!canEdit) return;
    selection = selectBatchWithEvent(selection, index, tracks.length, shiftKey);
  }

  /** Start the playlist from the top, in order. */
  function playPlaylist() {
    const first = tracks[0];
    if (first) player.playTrack(first, tracks);
  }

  /** Start the playlist on a shuffled copy (Fisher–Yates helper); `tracks` itself
      — and therefore the visible order — is left untouched. */
  function shufflePlay() {
    const shuffled = shuffle(tracks);
    const first = shuffled[0];
    if (first) player.playTrack(first, shuffled);
  }

  async function reload() {
    if (!playlistId) return;
    try {
      const allPlaylists = await getPlaylists();
      playlist = allPlaylists.find((p) => p.id === playlistId) || null;
      tracks = await getPlaylistTracks(playlistId);
      selection = clearBatchSelection();
      clearDragState();
      registerPlaylistSnapshot(
        playlistId,
        tracks.map((t) => t.id),
      );
    } catch (e: unknown) {
      console.error('Failed to load playlist:', sanitizeErrorMessage(e));
    } finally {
      isLoading = false;
    }
  }

  onMount(reload);

  async function downloadPlaylist() {
    if (!tracks.length || isDownloading) return;
    isDownloading = true;
    try {
      for (const track of tracks) {
        await downloads.downloadTrack(track.id, {
          title: track.title ?? undefined,
          artist: track.artist ?? undefined,
          coverArt: track.cover_art,
        });
      }
    } catch (e) {
      console.error('Download failed:', sanitizeErrorMessage(e));
    } finally {
      isDownloading = false;
    }
  }

  async function submitRename() {
    if (!playlistId || !renameValue.trim() || !playlist || !canEdit) return;
    try {
      const applied = await renamePlaylist(playlistId, renameValue.trim());
      playlist = { ...playlist, name: renameValue.trim() };
      isRenaming = false;
      if (applied) {
        toast.showToast({ type: 'success', title: 'Playlist renamed', message: '' });
      }
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Rename failed',
        message: sanitizeErrorMessage(e, 'Could not rename playlist'),
      });
    }
  }

  async function confirmDelete() {
    if (!playlistId || !canEdit) return;
    try {
      const applied = await deletePlaylist(playlistId);
      if (applied) {
        toast.showToast({ type: 'success', title: 'Playlist deleted', message: '' });
      }
      // Queued delete: leave anyway — the queue removes it on reconnect.
      await goto('/playlists');
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Delete failed',
        message: sanitizeErrorMessage(e, 'Could not delete playlist'),
      });
      showDelete = false;
    }
  }

  async function removeAt(index: number) {
    if (!playlistId || !canEdit || isBatchBusy) return;
    const prevLength = tracks.length;
    try {
      const applied = await removeTrackFromPlaylist(playlistId, index);
      const nextTracks = tracks.filter((_, i) => i !== index);
      tracks = nextTracks;
      selection = reconcileBatchAfterRemoval(selection, [index], nextTracks.length);
      announcement = formatRemovalAnnouncement(1, nextTracks.length);
      if (playlist) {
        playlist = {
          ...playlist,
          song_count: Math.max(0, (playlist.song_count ?? prevLength) - 1),
        };
      }
      if (applied) {
        toast.showToast({ type: 'success', title: 'Removed from playlist', message: '' });
      }
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Remove failed',
        message: sanitizeErrorMessage(e, 'Could not remove track'),
      });
    }
  }

  async function moveTrack(from: number, to: number) {
    if (!playlistId || !canEdit || isReordering || isBatchBusy) return;
    const total = tracks.length;
    if (to < 0 || to >= total || from === to) return;
    const next = [...tracks];
    const [item] = next.splice(from, 1);
    if (!item) return;
    next.splice(to, 0, item);
    isReordering = true;
    try {
      const applied = await reorderPlaylist(
        playlistId,
        next.map((t) => t.id),
      );
      tracks = next;
      selection = reconcileBatchAfterSingleMove(selection, from, to, total);
      announcement = formatReorderAnnouncement(item.title, from, to, total);
      if (applied) {
        toast.showToast({ type: 'success', title: 'Playlist reordered', message: '' });
      }
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Reorder failed',
        message: sanitizeErrorMessage(e, 'Could not reorder playlist'),
      });
    } finally {
      isReordering = false;
    }
  }

  async function applyBlockMove(
    direction: BlockMoveDirection,
    destinationLabel?: string,
    explicitIndices?: readonly number[],
  ) {
    if (!playlistId || !canEdit || isReordering || isBatchBusy) return;
    const movingIndices = explicitIndices ?? selection.selected;
    const { order, newSelected, moved } = computeBlockMoveOrder(
      tracks.length,
      movingIndices,
      direction,
    );
    if (!moved) return;

    const next = order.map((oldIdx) => tracks[oldIdx]!);
    isReordering = true;
    try {
      const applied = await reorderPlaylist(
        playlistId,
        next.map((t) => t.id),
      );
      tracks = next;
      selection = {
        selected: newSelected,
        anchor: newSelected[0] ?? null,
      };
      announcement = formatBlockMoveAnnouncement(
        movingIndices.length,
        destinationLabel ?? formatBatchAnnouncementLabel(direction),
      );
      if (applied) {
        toast.showToast({ type: 'success', title: 'Playlist reordered', message: '' });
      }
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Reorder failed',
        message: sanitizeErrorMessage(e, 'Could not reorder playlist'),
      });
    } finally {
      isReordering = false;
    }
  }

  async function removeSelectedTracks() {
    if (!playlistId || !canEdit || isBatchBusy || isReordering || selection.selected.length === 0) {
      return;
    }
    const descending = [...selection.selected].sort((a, b) => b - a);
    const removedSet = new Set(descending);
    const prevLength = tracks.length;
    isBatchBusy = true;
    let removedCount = 0;
    try {
      for (const idx of descending) {
        await removeTrackFromPlaylist(playlistId, idx);
        removedCount += 1;
      }
      const nextTracks = tracks.filter((_, i) => !removedSet.has(i));
      tracks = nextTracks;
      selection = clearBatchSelection();
      announcement = formatRemovalAnnouncement(removedCount, nextTracks.length);
      if (playlist) {
        playlist = {
          ...playlist,
          song_count: Math.max(0, (playlist.song_count ?? prevLength) - removedCount),
        };
      }
      toast.showToast({
        type: 'success',
        title: `Removed ${removedCount} ${removedCount === 1 ? 'track' : 'tracks'}`,
        message: '',
      });
    } catch (e: unknown) {
      if (removedCount > 0) {
        const actuallyRemoved = descending.slice(0, removedCount);
        const partialSet = new Set(actuallyRemoved);
        const nextTracks = tracks.filter((_, i) => !partialSet.has(i));
        tracks = nextTracks;
        selection = reconcileBatchAfterRemoval(selection, actuallyRemoved, nextTracks.length);
        if (playlist) {
          playlist = {
            ...playlist,
            song_count: Math.max(0, (playlist.song_count ?? prevLength) - removedCount),
          };
        }
      }
      toast.showToast({
        type: 'error',
        title: 'Remove failed',
        message: sanitizeErrorMessage(e, 'Could not remove selected tracks'),
      });
    } finally {
      isBatchBusy = false;
    }
  }

  function handleDragStart(event: DragEvent, index: number) {
    if (!canEdit || tracks.length <= 1 || isReordering || isBatchBusy) return;
    draggedIndex = index;
    draggedIndices =
      selectedSet.has(index) && selection.selected.length > 1 ? [...selection.selected] : [index];
    if (event.dataTransfer) {
      event.dataTransfer.effectAllowed = 'move';
      event.dataTransfer.setData('text/plain', String(index));
    }
  }

  function handleDragOver(event: DragEvent, index: number) {
    if (!canEdit || draggedIndex === null) return;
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
    if (!canEdit) {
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
      await applyBlockMove(
        { targetIndex, placement },
        `${placement} position ${targetIndex + 1}`,
        activeBlock,
      );
      return;
    }

    const toIndex = computeDropTargetIndex(tracks.length, fromIndex, targetIndex, placement);
    if (toIndex !== null) {
      await moveTrack(fromIndex, toIndex);
    }
  }

  function dndRow(node: HTMLElement, index: number) {
    let currentIndex = index;
    const onDragStart = (e: DragEvent) => handleDragStart(e, currentIndex);
    const onDragOver = (e: DragEvent) => handleDragOver(e, currentIndex);
    const onDragLeave = (e: DragEvent) => handleDragLeave(e, currentIndex);
    const onDrop = (e: DragEvent) => void handleDrop(e, currentIndex);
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
</script>

{#snippet playlistRow(track: TrackRow, i: number)}
  <!-- Below `md` the side cluster is hidden and the row's own ⋯ overflow
       menu owns Move up / Move down / Remove (the P0-7 fix, second pass):
       a 120px side cluster at 390px squeezed the title column to ~34px of
       text — three truncated characters next to empty space. Folded into
       the menu, the row takes the full content width and titles render in
       full (app.css documents the column math). The `close` callback runs
       before the action so the menu dismisses on the async paths too. -->
  {#snippet rowMenu(close: () => void)}
    <button
      type="button"
      role="menuitem"
      class="track-row-menu-item"
      disabled={i === 0 || isReordering}
      onclick={() => {
        close();
        void moveTrack(i, i - 1);
      }}
    >
      Move up
    </button>
    <button
      type="button"
      role="menuitem"
      class="track-row-menu-item"
      disabled={i === tracks.length - 1 || isReordering}
      onclick={() => {
        close();
        void moveTrack(i, i + 1);
      }}
    >
      Move down
    </button>
    <button
      type="button"
      role="menuitem"
      class="track-row-menu-item"
      onclick={() => {
        close();
        void removeAt(i);
      }}
    >
      Remove from playlist
    </button>
  {/snippet}
  {@const isSelected = canEdit && selectedSet.has(i)}
  {@const isDragged = canEdit && draggedIndices.includes(i)}
  {@const isDropBefore = canEdit && dropTarget?.index === i && dropTarget.placement === 'before'}
  {@const isDropAfter = canEdit && dropTarget?.index === i && dropTarget.placement === 'after'}
  <div
    use:dndRow={i}
    data-testid="playlist-row"
    data-track-id={track.id}
    draggable={canEdit && tracks.length > 1 && !isReordering && !isBatchBusy}
    class="group flex items-stretch gap-2 rounded-lg transition-colors {isDragged
      ? 'opacity-50'
      : ''} {isDropBefore ? 'border-t-2 border-[var(--accent)]' : ''} {isDropAfter
      ? 'border-b-2 border-[var(--accent)]'
      : ''} {isSelected ? 'bg-[var(--accent-tint-quiet)]' : ''}"
  >
    {#if canEdit}
      <div class="flex items-center gap-1.5 pl-1 shrink-0 self-center">
        <span
          class="hidden sm:inline-flex items-center justify-center text-[var(--text-muted)] cursor-grab active:cursor-grabbing opacity-0 group-hover:opacity-100 focus-within:opacity-100 transition-opacity"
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
      </div>
    {/if}
    <!-- Grid/column behavior is app.css's mobile row grid note; the side
         cluster hides below md and the row menu above owns reorder there. -->
    <div class="flex-1 min-w-0">
      <TrackRowComponent
        {track}
        index={i}
        queue={tracks}
        menuActions={canEdit ? rowMenu : undefined}
      />
    </div>
    {#if canEdit}
      <!-- Own cluster with gap-3: each 32px button carries a 44px touch
           halo reaching 6px past its box, so two halos need 12px between
           boxes to meet at equality instead of stealing taps (DESIGN.md §5
           "sum the reaches"). The row↔cluster gap stays gap-2 (8px ≥ 1+6):
           the star's halo reaches ~1px past the row's padding edge.
           Hidden below md (768px — the shared mobile-row breakpoint): the
           row menu above owns reorder/remove at phone widths. -->
      <div class="hidden md:flex items-center gap-3 self-center shrink-0">
        <button
          onclick={() => moveTrack(i, i - 1)}
          disabled={i === 0 || isReordering || isBatchBusy}
          class="p-2 rounded-lg transition-colors hover:bg-white/10 shrink-0 disabled:opacity-30 touch-44"
          style="color: var(--text-tertiary);"
          aria-label="Move {track.title} up"
        >
          <ChevronUp size={16} />
        </button>
        <button
          onclick={() => moveTrack(i, i + 1)}
          disabled={i === tracks.length - 1 || isReordering || isBatchBusy}
          class="p-2 rounded-lg transition-colors hover:bg-white/10 shrink-0 disabled:opacity-30 touch-44"
          style="color: var(--text-tertiary);"
          aria-label="Move {track.title} down"
        >
          <ChevronDown size={16} />
        </button>
        <button
          onclick={() => removeAt(i)}
          disabled={isReordering || isBatchBusy}
          class="p-2 rounded-lg transition-colors hover:bg-white/10 shrink-0 disabled:opacity-30 touch-44"
          style="color: var(--text-tertiary);"
          aria-label="Remove {track.title} from playlist"
        >
          <X size={16} />
        </button>
      </div>
    {/if}
  </div>
{/snippet}

<div class="p-4 md:p-6 max-w-5xl mx-auto">
  <header class="flex items-center gap-4 mb-6">
    <a
      href="/playlists"
      class="transition-colors touch-44"
      style="color: var(--text-secondary);"
      aria-label="Go back to playlists"
    >
      <ArrowLeft size={20} />
    </a>
  </header>

  {#if isLoading}
    <div class="flex justify-center py-24">
      <div class="spinner w-8 h-8" aria-hidden="true"></div>
    </div>
  {:else if playlist}
    <!-- Stack below 640px (390px targets): the 160px artwork + gap + heading
         row overflowed narrow viewports; artwork shrinks to 128px on mobile. -->
    <div class="flex flex-col sm:flex-row sm:items-center gap-4 sm:gap-6 mb-8">
      <Artwork
        fallbackIcon={ListMusic}
        fadeIn={false}
        className="w-32 h-32 sm:w-40 sm:h-40 rounded-[var(--artwork-radius-hero)] shrink-0 shadow-2xl"
      />
      <div class="min-w-0">
        <p class="eyebrow mb-2 flex items-center gap-2" style="color: var(--text-secondary);">
          Playlist
          {#if playlist.smart}
            <SmartBadge />
          {/if}
        </p>
        <!-- Single title for the page (mirrors album/artist: hero is the h1) —
             the header back-bar used to repeat the same name at h1 AND h2,
             with the h2 (36px, synthetic bold) outranking it.
             It stays mounted while the rename form is open (sr-only rather
             than removed): dropping it left the page with no h1 at all, which
             is the heading outline a screen reader navigates by. -->
        <h1 class="heading heading-1 heading-serif mb-2 break-words{isRenaming ? ' sr-only' : ''}">
          {playlist.name}
        </h1>
        {#if isRenaming}
          <form
            class="flex flex-wrap gap-2 mb-2"
            onsubmit={(e) => {
              e.preventDefault();
              void submitRename();
            }}
          >
            <input
              type="text"
              bind:value={renameValue}
              class="min-w-0 flex-1 rounded-lg px-3 py-3 text-sm"
              style="background: var(--color-surface-2); border: var(--border-w) solid var(--border); color: var(--input-text);"
              aria-label="Playlist name"
            />
            <button type="submit" class="btn btn-primary btn-sm" disabled={!renameValue.trim()}>
              Save
            </button>
            <button
              type="button"
              class="btn btn-secondary btn-sm"
              onclick={() => (isRenaming = false)}
            >
              Cancel
            </button>
          </form>
        {/if}
        <p class="text-sm" style="color: var(--text-tertiary);">
          {playlist.song_count || tracks.length} tracks{playlist.duration
            ? ` · ${formatDuration(playlist.duration, 'long')}`
            : ''}
        </p>
        {#if playlist.comment}
          <p class="text-sm mt-1" style="color: var(--text-secondary);">{playlist.comment}</p>
        {/if}
        <div class="mt-6 flex flex-wrap items-center gap-4">
          <CollectionTransport
            playLabel="Play playlist"
            shuffleLabel="Shuffle play playlist"
            onPlay={playPlaylist}
            onShuffle={shufflePlay}
          />
          <button
            onclick={downloadPlaylist}
            disabled={isDownloading}
            class="btn btn-secondary rounded-full p-3 transition-colors flex items-center justify-center disabled:opacity-50 touch-44"
            aria-label="Download playlist"
          >
            {#if isDownloading}
              <Check size={18} style="color: var(--success-light);" />
            {:else}
              <CloudDownload size={18} />
            {/if}
          </button>
          <button
            type="button"
            onclick={() => {
              if (!playlist) return;
              void pinned.toggle({
                kind: 'playlist',
                entityId: playlist.id,
                title: playlist.name,
                subtitle: 'Playlist',
                coverArt: playlist.cover_art,
              });
            }}
            disabled={pinned.isSaving}
            class="btn btn-secondary rounded-full p-3 transition-colors flex items-center justify-center disabled:opacity-50 touch-44"
            style="color: {pinned.isPinned('playlist', playlist.id)
              ? 'var(--accent)'
              : 'var(--text-secondary)'};"
            aria-label={pinned.isPinned('playlist', playlist.id)
              ? `Unpin ${playlist.name}`
              : `Pin ${playlist.name} to comforts`}
            aria-pressed={pinned.isPinned('playlist', playlist.id)}
          >
            {#if pinned.isPinned('playlist', playlist.id)}
              <PinOff size={18} />
            {:else}
              <Pin size={18} />
            {/if}
          </button>
          {#if canEdit}
            <button
              onclick={() => {
                renameValue = playlist?.name ?? '';
                isRenaming = true;
              }}
              class="rounded-full p-3 transition-colors shadow-lg flex items-center justify-center touch-44"
              style="background: var(--bg-elevated); color: var(--text-secondary);"
              aria-label="Rename playlist"
            >
              <Pencil size={18} />
            </button>
            <button
              onclick={() => (showDelete = true)}
              class="rounded-full p-3 transition-colors shadow-lg flex items-center justify-center touch-44"
              style="background: var(--bg-elevated); color: var(--error-light);"
              aria-label="Delete playlist"
            >
              <Trash2 size={18} />
            </button>
          {/if}
        </div>
        {#if showDelete}
          <div
            class="mt-4 p-4 rounded-xl text-sm"
            style="background: var(--error-muted); border: var(--border-w) solid rgba(239, 68, 68, 0.25);"
            role="alertdialog"
            aria-label="Confirm delete playlist"
          >
            <p class="mb-3" style="color: var(--error-light);">
              Delete “{playlist.name}”? This removes it from the server.
            </p>
            <div class="flex gap-2">
              <button class="btn btn-secondary btn-sm" onclick={() => (showDelete = false)}>
                Cancel
              </button>
              <button class="btn btn-danger btn-sm" onclick={confirmDelete}> Delete </button>
            </div>
          </div>
        {/if}
      </div>
    </div>

    {#if tracks.length > 0}
      <div
        role="status"
        aria-live="polite"
        aria-atomic="true"
        data-testid="playlist-reorder-status"
        class="sr-only"
      >
        {announcement}
      </div>

      {#if canEdit && selectedCount > 0}
        <div
          role="region"
          aria-label="Playlist selection actions"
          class="mb-3 p-2.5 rounded-lg border flex flex-wrap items-center justify-between gap-2 bg-[var(--color-surface-2)] border-[var(--border)]"
        >
          <div class="flex items-center gap-3">
            <span
              data-testid="playlist-selection-count"
              class="text-xs font-medium text-[var(--text-primary)]"
            >
              {selectedCount} selected
            </span>
            <button
              type="button"
              data-testid="playlist-select-all"
              onclick={() =>
                (selection = allSelected ? clearBatchSelection() : selectAllBatch(tracks.length))}
              class="text-xs font-medium text-[var(--accent-light)] hover:underline touch-44"
            >
              {allSelected ? 'Deselect all' : 'Select all'}
            </button>
          </div>

          <div class="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              disabled={!canMoveSelectedUp || isReordering || isBatchBusy}
              onclick={() => void applyBlockMove('up', 'up')}
              class="btn btn-secondary btn-sm text-xs disabled:opacity-40"
              aria-label="Move selected tracks up"
            >
              <ChevronUp size={14} />
              <span>Up</span>
            </button>
            <button
              type="button"
              disabled={!canMoveSelectedDown || isReordering || isBatchBusy}
              onclick={() => void applyBlockMove('down', 'down')}
              class="btn btn-secondary btn-sm text-xs disabled:opacity-40"
              aria-label="Move selected tracks down"
            >
              <ChevronDown size={14} />
              <span>Down</span>
            </button>
            <button
              type="button"
              disabled={!canMoveSelectedUp || isReordering || isBatchBusy}
              onclick={() => void applyBlockMove('top', 'to top of playlist')}
              class="btn btn-secondary btn-sm text-xs disabled:opacity-40"
              aria-label="Move selected tracks to top"
            >
              <ArrowUpToLine size={14} />
              <span>Top</span>
            </button>
            <button
              type="button"
              disabled={!canMoveSelectedDown || isReordering || isBatchBusy}
              onclick={() => void applyBlockMove('bottom', 'to bottom of playlist')}
              class="btn btn-secondary btn-sm text-xs disabled:opacity-40"
              aria-label="Move selected tracks to bottom"
            >
              <ArrowDownToLine size={14} />
              <span>Bottom</span>
            </button>
            <button
              type="button"
              disabled={isReordering || isBatchBusy}
              onclick={() => void removeSelectedTracks()}
              class="btn btn-danger btn-sm text-xs disabled:opacity-40"
              aria-label="Remove selected tracks from playlist"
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

      <div bind:this={listContainerEl}>
        <VirtualList items={tracks} ariaLabel="Playlist tracks" row={playlistRow} />
      </div>
    {:else}
      <EmptyState
        icon={ListMusic}
        title="This playlist is empty"
        description="Search for tracks and add them to this playlist."
        action={{ label: 'Search for tracks', href: '/search' }}
      />
    {/if}
  {:else}
    <EmptyState
      icon={ListMusic}
      title="Playlist not found"
      description="This playlist may have been removed."
      action={{ label: 'Back to playlists', href: '/playlists' }}
    />
  {/if}
</div>
