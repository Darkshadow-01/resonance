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

<div class="fixed inset-0 z-50 bg-zinc-950 flex flex-col">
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
      class="text-zinc-400 hover:text-white transition-colors"
      aria-label="Close player"
    >
      <ChevronDown size={24} />
    </button>
    <p class="text-xs font-semibold text-zinc-400 uppercase tracking-wider">Now Playing</p>
    <button
      onclick={() => (showQueue = !showQueue)}
      class="text-zinc-400 hover:text-white transition-colors"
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
          class="w-72 h-72 md:w-80 md:h-80 rounded-xl overflow-hidden bg-zinc-800 shadow-2xl mb-10 shrink-0"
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
              <Music size={64} class="text-zinc-600" />
            </div>
          {/if}
        </div>

        <!-- Track Info -->
        <div class="w-full max-w-md text-center mb-6">
          <h2 class="text-2xl font-bold tracking-tight text-white truncate">
            {player.currentTrack.title}
          </h2>
          <p class="text-zinc-400 mt-1 truncate">{player.currentTrack.artist}</p>
        </div>

        <!-- Seek Bar -->
        <div class="w-full max-w-md mb-8">
          <!-- svelte-ignore a11y_no_static_element_interactions a11y_click_events_have_key_events -->
          <div
            class="relative h-1 bg-zinc-700 rounded-full cursor-pointer group"
            onclick={(e) => {
              const rect = e.currentTarget.getBoundingClientRect();
              const pct = (e.clientX - rect.left) / rect.width;
              player.seek(pct * player.duration);
            }}
          >
            <div
              class="absolute left-0 top-0 h-full bg-white rounded-full transition-all"
              style="width: {progressPercent}%"
            ></div>
            <div
              class="absolute top-1/2 -translate-y-1/2 w-3 h-3 bg-white rounded-full opacity-0 group-hover:opacity-100 transition-opacity"
              style="left: calc({progressPercent}% - 6px)"
            ></div>
          </div>
          <div class="flex justify-between mt-2">
            <span class="text-xs text-zinc-500 tabular-nums"
              >{formatDuration(player.currentTime)}</span
            >
            <span class="text-xs text-zinc-500 tabular-nums"
              >-{formatDuration(player.duration - player.currentTime)}</span
            >
          </div>
        </div>

        <!-- Controls -->
        <div class="flex items-center gap-8">
          <button
            onclick={() => player.toggleShuffle()}
            class="transition-colors {player.shuffle
              ? 'text-white'
              : 'text-zinc-400 hover:text-white'}"
            aria-label="Shuffle"
          >
            <Shuffle size={20} />
          </button>
          <button
            onclick={() => player.playPrevious()}
            class="text-zinc-300 hover:text-white transition-colors"
            aria-label="Previous"
          >
            <SkipBack size={24} fill="currentColor" />
          </button>
          <button
            onclick={() => player.togglePlay()}
            class="w-16 h-16 rounded-full bg-white text-zinc-950 flex items-center justify-center hover:scale-105 transition-transform shadow-lg"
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
            class="text-zinc-300 hover:text-white transition-colors"
            aria-label="Next"
          >
            <SkipForward size={24} fill="currentColor" />
          </button>
          <button
            onclick={() => player.toggleRepeat()}
            class="transition-colors {player.repeat !== 'off'
              ? 'text-white'
              : 'text-zinc-400 hover:text-white'}"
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
      <div class="text-zinc-500 flex flex-col items-center">
        <Music size={48} class="mb-4" />
        <p>No track playing</p>
      </div>
    {/if}
  </div>
</div>
