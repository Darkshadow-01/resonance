<script lang="ts">
  /**
   * The queue's controls (remaining runtime + save as playlist + clear upcoming +
   * clear + count), shared by the `/queue` page header and the sheet header.
   */
  import { player } from '$lib/stores/player.svelte';
  import { formatDuration } from '$lib/utils/format';
  import { getPlaylists } from '$lib/services/queries';
  import { createPlaylist, addTrackToPlaylist } from '$lib/services/playlists';
  import { toast } from '$lib/stores/toast.svelte';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import { ListPlus, ListX, Trash2, Check, X } from '@lucide/svelte';

  let showSaveForm = $state(false);
  let playlistName = $state('');
  let isSavingPlaylist = $state(false);

  const upcomingCount = $derived.by(() => {
    if (!player.currentTrack || player.queue.length === 0) return 0;
    const idx =
      player.currentIndex ?? player.queue.findIndex((t) => t.id === player.currentTrack?.id);
    if (idx < 0) return 0;
    return Math.max(0, player.queue.length - 1 - idx);
  });

  const remainingSeconds = $derived.by(() => {
    if (typeof player.upcomingDurationSeconds === 'number') {
      return player.upcomingDurationSeconds;
    }
    return player.queue.reduce((sum, t) => sum + Math.max(0, t.duration || 0), 0);
  });

  async function saveQueueAsPlaylist(e: SubmitEvent) {
    e.preventDefault();
    const trimmed = playlistName.trim();
    if (!trimmed || isSavingPlaylist || player.queue.length === 0) return;
    isSavingPlaylist = true;
    try {
      const created = await createPlaylist(trimmed);
      if (!created) {
        toast.showToast({
          type: 'info',
          title: 'Queued for sync',
          message: 'Playlist creation queued while offline.',
        });
        showSaveForm = false;
        playlistName = '';
        return;
      }
      const all = await getPlaylists();
      const target = [...all].reverse().find((p) => p.name === trimmed && !p.smart);
      if (target) {
        for (const t of player.queue) {
          await addTrackToPlaylist(target.id, t.id);
        }
      }
      toast.showToast({
        type: 'success',
        title: 'Playlist created',
        message: `${trimmed} (${player.queue.length} tracks)`,
      });
      showSaveForm = false;
      playlistName = '';
    } catch (err) {
      toast.showToast({
        type: 'error',
        title: 'Save failed',
        message: sanitizeErrorMessage(err, 'Could not save queue as playlist'),
      });
    } finally {
      isSavingPlaylist = false;
    }
  }
</script>

<div class="flex flex-wrap items-center justify-end gap-2">
  {#if player.queue.length > 0}
    {#if showSaveForm}
      <form onsubmit={saveQueueAsPlaylist} class="flex items-center gap-1.5">
        <input
          type="text"
          bind:value={playlistName}
          placeholder="Playlist name…"
          aria-label="New playlist name"
          class="w-36 rounded-lg px-2.5 py-1.5 text-xs bg-[var(--color-surface-3)] text-[var(--text-primary)] border border-[var(--border)]"
        />
        <button
          type="submit"
          disabled={!playlistName.trim() || isSavingPlaylist}
          class="p-2 rounded-lg text-[var(--accent)] disabled:opacity-40"
          aria-label="Confirm save playlist"
        >
          <Check size={14} />
        </button>
        <button
          type="button"
          onclick={() => {
            showSaveForm = false;
            playlistName = '';
          }}
          class="p-2 rounded-lg text-[var(--text-tertiary)]"
          aria-label="Cancel save playlist"
        >
          <X size={14} />
        </button>
      </form>
    {:else}
      <button
        type="button"
        onclick={() => (showSaveForm = true)}
        class="text-sm transition-colors min-h-11 min-w-11 inline-flex items-center justify-center rounded-lg hover:bg-[var(--track-row-bg-hover)]"
        style="color: var(--text-tertiary);"
        aria-label="Save queue as playlist"
        title="Save queue as playlist"
      >
        <ListPlus size={14} />
      </button>
    {/if}

    {#if upcomingCount > 0 && typeof player.clearUpcoming === 'function'}
      <button
        type="button"
        onclick={() => player.clearUpcoming?.()}
        class="text-sm transition-colors min-h-11 min-w-11 inline-flex items-center justify-center rounded-lg hover:bg-[var(--track-row-bg-hover)]"
        style="color: var(--text-tertiary);"
        aria-label="Clear upcoming tracks"
        title="Clear upcoming tracks"
      >
        <ListX size={14} />
      </button>
    {/if}

    <!-- Real 44px box rather than a touch halo: in the sheet this is the first
         row of a scroll container, so a halo would be clipped at the top and
         the effective target would never reach 44px. -->
    <button
      onclick={() => player.clearQueue()}
      class="text-sm transition-colors min-h-11 min-w-11 inline-flex items-center justify-center rounded-lg hover:bg-[var(--track-row-bg-hover)]"
      style="color: var(--text-tertiary);"
      aria-label="Clear queue"
    >
      <Trash2 size={14} />
    </button>
  {/if}
  {#if typeof player.toggleAutoplay === 'function'}
    <button
      type="button"
      onclick={() => player.toggleAutoplay?.()}
      aria-pressed={player.autoplayEnabled ?? true}
      class="text-xs font-medium px-2.5 rounded-lg min-h-11 inline-flex items-center transition-colors border {player.autoplayEnabled
        ? 'bg-[var(--accent-tint)] text-[var(--accent)] border-[var(--accent-tint-border)]'
        : 'bg-transparent text-[var(--text-tertiary)] border-[var(--border)]'}"
      title="Queue similar tracks automatically when queue ends"
    >
      Autoplay
    </button>
  {/if}
  <span class="text-sm tabular-nums" style="color: var(--text-tertiary);">
    {player.queue.length} tracks
  </span>
  {#if remainingSeconds > 0}
    <span class="text-sm tabular-nums" style="color: var(--text-muted);">
      · {formatDuration(remainingSeconds)} left
    </span>
  {/if}
</div>
