<script lang="ts">
  import { player } from '$lib/stores/player.svelte';
  import { getCoverArtUrl, handleImageError } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatDuration } from '$lib/utils/format';
  import StarButton from '$lib/components/Common/StarButton.svelte';
  import QueuePanel from './QueuePanel.svelte';
  import {
    Play,
    Pause,
    SkipBack,
    SkipForward,
    ChevronDown,
    Repeat,
    Repeat1,
    Shuffle,
    Music,
    ListMusic,
  } from '@lucide/svelte';

  let { onClose }: { onClose: () => void } = $props();
  let showQueue = $state(false);

  const coverUrl = $derived(
    player.currentTrack ? getCoverArtUrl(auth, player.currentTrack.cover_art, '500') : null,
  );

  const progressPercent = $derived.by(() => {
    if (!player.duration) return 0;
    return (player.currentTime / player.duration) * 100;
  });
</script>

<div class="fixed inset-0 z-50 flex flex-col" style="background: var(--bg);">
  <!-- Background blur -->
  {#if coverUrl}
    <div class="absolute inset-0 overflow-hidden pointer-events-none">
      <img
        src={coverUrl}
        alt=""
        class="w-full h-full object-cover scale-110 blur-[80px] opacity-20"
      />
    </div>
  {/if}

  <!-- Header -->
  <div class="relative flex items-center justify-between px-6 py-4">
    <button
      onclick={onClose}
      class="transition-colors"
      style="color: var(--text-secondary);"
      aria-label="Close player"
    >
      <ChevronDown size={24} />
    </button>
    <p
      class="text-xs font-semibold uppercase tracking-wider"
      style="color: var(--text-secondary); font-family: var(--font-heading);"
    >
      Now Playing
    </p>
    <button
      onclick={() => (showQueue = !showQueue)}
      class="transition-colors"
      style="color: var(--text-secondary);"
      aria-label="Toggle queue"
    >
      <ListMusic size={20} />
    </button>
  </div>

  <!-- Main content -->
  <div class="relative flex-1 flex flex-col items-center justify-center px-6 min-h-0">
    {#if player.currentTrack}
      {#if showQueue}
        <QueuePanel />
      {:else}
        <!-- Album Art -->
        <div
          class="w-72 h-72 md:w-80 md:h-80 rounded-xl overflow-hidden shadow-2xl mb-10 shrink-0"
          style="background: var(--bg-elevated);"
        >
          {#if coverUrl}
            <img
              src={coverUrl}
              alt={player.currentTrack.title}
              class="w-full h-full object-cover"
              onerror={handleImageError}
            />
          {:else}
            <div class="w-full h-full flex items-center justify-center">
              <Music size={64} style="color: var(--text-muted);" />
            </div>
          {/if}
        </div>

        <!-- Track Info -->
        <div class="w-full max-w-md text-center mb-6">
          <h2
            class="text-2xl font-bold tracking-tight truncate"
            style="color: var(--text-primary); font-family: var(--font-heading);"
          >
            {player.currentTrack.title}
          </h2>
          <p class="mt-1 truncate" style="color: var(--text-secondary);">
            {player.currentTrack.artist}
          </p>
        </div>

        <!-- Seek Bar -->
        <div class="w-full max-w-md mb-8">
          <!-- svelte-ignore a11y_no_static_element_interactions a11y_click_events_have_key_events -->
          <div
            class="relative h-1 rounded-full cursor-pointer group"
            style="background: var(--range-track);"
            onclick={(e) => {
              const rect = e.currentTarget.getBoundingClientRect();
              const pct = (e.clientX - rect.left) / rect.width;
              player.seek(pct * player.duration);
            }}
          >
            <div
              class="absolute left-0 top-0 h-full rounded-full transition-all"
              style="background: var(--color-white); width: {progressPercent}%;"
            ></div>
            <div
              class="absolute top-1/2 -translate-y-1/2 w-3 h-3 rounded-full opacity-0 group-hover:opacity-100 transition-opacity"
              style="background: var(--color-white); left: calc({progressPercent}% - 6px);"
            ></div>
          </div>
          <div class="flex justify-between mt-2">
            <span class="text-xs tabular-nums" style="color: var(--text-muted);">
              {formatDuration(player.currentTime)}
            </span>
            <span class="text-xs tabular-nums" style="color: var(--text-muted);">
              -{formatDuration(player.duration - player.currentTime)}
            </span>
          </div>
        </div>

        <!-- Controls -->
        <div class="flex items-center gap-8">
          <button
            onclick={() => player.toggleShuffle()}
            class="transition-colors"
            style="color: {player.shuffle ? 'var(--text-primary)' : 'var(--text-secondary)'};"
            aria-label="Shuffle"
          >
            <Shuffle size={20} />
          </button>
          <button
            onclick={() => player.playPrevious()}
            class="transition-colors"
            style="color: var(--text-secondary);"
            aria-label="Previous"
          >
            <SkipBack size={24} fill="currentColor" />
          </button>
          <button
            onclick={() => player.togglePlay()}
            class="w-16 h-16 rounded-full flex items-center justify-center hover:scale-105 transition-transform shadow-lg"
            style="background: var(--color-white); color: var(--color-zinc-950);"
            aria-label={player.isPlaying ? 'Pause' : 'Play'}
          >
            {#if player.isPlaying}
              <Pause size={28} fill="currentColor" />
            {:else}
              <Play size={28} fill="currentColor" class="ml-1" />
            {/if}
          </button>
          <button
            onclick={() => player.playNext()}
            class="transition-colors"
            style="color: var(--text-secondary);"
            aria-label="Next"
          >
            <SkipForward size={24} fill="currentColor" />
          </button>
          <button
            onclick={() => player.toggleRepeat()}
            class="transition-colors"
            style="color: {player.repeat !== 'off' ? 'var(--text-primary)' : 'var(--text-secondary)'};"
            aria-label="Repeat"
          >
            {#if player.repeat === 'one'}
              <Repeat1 size={20} />
            {:else}
              <Repeat size={20} />
            {/if}
          </button>
        </div>

        <!-- Star + Extra actions -->
        <div class="flex items-center gap-6 mt-8">
          <StarButton
            id={player.currentTrack.id}
            type="track"
            starred={!!player.currentTrack.starred}
          />
        </div>
      {/if}
    {:else}
      <div class="flex flex-col items-center" style="color: var(--text-muted);">
        <Music size={48} class="mb-4" />
        <p>No track playing</p>
      </div>
    {/if}
  </div>
</div>
