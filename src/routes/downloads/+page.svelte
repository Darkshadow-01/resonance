<script lang="ts">
  import { onMount } from 'svelte';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { player } from '$lib/stores/player.svelte';
  import { formatBytes } from '$lib/utils/format';
  import { CloudDownload, Trash2, Play } from '@lucide/svelte';

  onMount(() => {
    downloads.init();
    return () => downloads.destroy();
  });

  async function playTrack(trackId: string) {
    const track = downloads.downloadedTracks.find((t) => t.track_id === trackId);
    if (track) {
      await player.playLocalFile(track.file_path, track.title, track.artist);
    }
  }
</script>

<div class="p-6 max-w-5xl mx-auto">
  <header class="flex items-center justify-between mb-8">
    <div>
      <h1 class="text-2xl font-bold tracking-tight" style="color: var(--text-primary);">
        Downloads
      </h1>
      <p class="text-sm mt-1" style="color: var(--text-tertiary);">Offline music library</p>
    </div>
    {#if downloads.storageUsage && downloads.storageUsage.track_count > 0}
      <div class="flex items-center gap-4 text-sm" style="color: var(--text-secondary);">
        <span class="tabular-nums">{downloads.storageUsage.track_count} tracks</span>
        <span style="color: var(--text-muted);">·</span>
        <span class="tabular-nums">{formatBytes(downloads.storageUsage.cache_size_bytes)}</span>
      </div>
    {/if}
  </header>

  <!-- Active Downloads -->
  {#if downloads.activeDownloads.length > 0}
    <section class="mb-10">
      <h2
        class="text-xs font-semibold uppercase tracking-wider mb-3"
        style="color: var(--text-secondary);"
      >
        Active
      </h2>
      <div class="space-y-2">
        {#each downloads.activeDownloads as download (download.trackId)}
          <div
            class="rounded-xl p-4 backdrop-blur-sm"
            style="background: var(--bg-surface); border: 1px solid var(--border);"
          >
            <div class="flex items-center justify-between mb-3">
              <span class="text-sm font-medium" style="color: var(--text-primary);">
                {download.trackId}
              </span>
              <span class="text-xs tabular-nums" style="color: var(--text-tertiary);">
                {formatBytes(download.bytesDownloaded)} / {formatBytes(download.totalBytes)}
              </span>
            </div>
            <div
              class="w-full rounded-full h-1.5 overflow-hidden"
              style="background: var(--bg-elevated);"
            >
              <div
                class="h-1.5 rounded-full transition-all duration-300 ease-out"
                style="background: linear-gradient(to right, var(--accent), var(--accent-light)); width: {download.totalBytes >
                0
                  ? (download.bytesDownloaded / download.totalBytes) * 100
                  : 0}%;"
              ></div>
            </div>
          </div>
        {/each}
      </div>
    </section>
  {/if}

  <!-- Downloaded Tracks -->
  <section>
    <h2
      class="text-xs font-semibold uppercase tracking-wider mb-3"
      style="color: var(--text-secondary);"
    >
      Downloaded
    </h2>
    {#if downloads.downloadedTracks.length === 0}
      <div class="flex flex-col items-center justify-center py-20 text-center">
        <div
          class="w-16 h-16 rounded-2xl flex items-center justify-center mb-5"
          style="background: var(--bg-elevated); border: 1px solid var(--border-strong);"
        >
          <CloudDownload size={28} style="color: var(--text-muted);" />
        </div>
        <p class="font-medium mb-1" style="color: var(--text-secondary);">No downloads yet</p>
        <p class="text-sm max-w-[240px]" style="color: var(--text-muted);">
          Download albums or playlists to listen offline
        </p>
      </div>
    {:else}
      <div class="flex flex-col gap-0.5">
        {#each downloads.downloadedTracks as track (track.track_id)}
          <div
            class="group grid grid-cols-[1fr_auto_auto] gap-4 px-4 py-3 rounded-xl transition-colors items-center"
            role="listitem"
            style="background: transparent;"
            onmouseenter={(e) => (e.currentTarget.style.background = 'var(--track-row-bg-hover)')}
            onmouseleave={(e) => (e.currentTarget.style.background = 'transparent')}
          >
            <div class="min-w-0">
              <p class="text-sm truncate font-medium" style="color: var(--text-primary);">
                {track.title}
              </p>
              <p class="text-xs truncate" style="color: var(--text-tertiary);">
                {track.artist} · {track.album}
              </p>
            </div>
            <button
              onclick={() => playTrack(track.track_id)}
              class="p-1.5 transition-colors opacity-0 group-hover:opacity-100 rounded-lg"
              style="color: var(--text-secondary);"
              aria-label="Play track"
            >
              <Play size={16} />
            </button>
            <button
              onclick={() => downloads.deleteDownload(track.track_id)}
              class="p-1.5 transition-colors opacity-0 group-hover:opacity-100 rounded-lg"
              style="color: var(--text-secondary);"
              aria-label="Delete download"
            >
              <Trash2 size={16} />
            </button>
          </div>
        {/each}
      </div>
    {/if}
  </section>
</div>
