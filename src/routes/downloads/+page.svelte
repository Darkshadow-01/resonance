<script lang="ts">
  import { onMount } from 'svelte';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { player } from '$lib/stores/player.svelte';
  import { CloudDownload, Trash2, Play } from '@lucide/svelte';

  onMount(() => {
    downloads.init();
    return () => downloads.destroy();
  });

  function formatBytes(bytes: number): string {
    if (bytes === 0) return '0 B';
    const k = 1024;
    const sizes = ['B', 'KB', 'MB', 'GB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return parseFloat((bytes / Math.pow(k, i)).toFixed(1)) + ' ' + sizes[i];
  }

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
      <h1 class="text-2xl font-bold tracking-tight">Downloads</h1>
      <p class="text-sm text-zinc-500 mt-1">Offline music library</p>
    </div>
    {#if downloads.storageUsage && downloads.storageUsage.track_count > 0}
      <div class="flex items-center gap-4 text-sm text-zinc-400">
        <span class="tabular-nums">{downloads.storageUsage.track_count} tracks</span>
        <span class="text-zinc-600">·</span>
        <span class="tabular-nums">{formatBytes(downloads.storageUsage.cache_size_bytes)}</span>
      </div>
    {/if}
  </header>

  <!-- Active Downloads -->
  {#if downloads.activeDownloads.length > 0}
    <section class="mb-10">
      <h2 class="text-xs font-semibold text-zinc-400 uppercase tracking-wider mb-3">Active</h2>
      <div class="space-y-2">
        {#each downloads.activeDownloads as download (download.trackId)}
          <div class="bg-zinc-900/80 border border-zinc-800/60 rounded-xl p-4 backdrop-blur-sm">
            <div class="flex items-center justify-between mb-3">
              <span class="text-sm text-white font-medium">{download.trackId}</span>
              <span class="text-xs text-zinc-500 tabular-nums">
                {formatBytes(download.bytesDownloaded)} / {formatBytes(download.totalBytes)}
              </span>
            </div>
            <div class="w-full bg-zinc-800 rounded-full h-1.5 overflow-hidden">
              <div
                class="bg-gradient-to-r from-blue-500 to-blue-400 h-1.5 rounded-full transition-all duration-300 ease-out"
                style="width: {download.totalBytes > 0
                  ? (download.bytesDownloaded / download.totalBytes) * 100
                  : 0}%"
              ></div>
            </div>
          </div>
        {/each}
      </div>
    </section>
  {/if}

  <!-- Downloaded Tracks -->
  <section>
    <h2 class="text-xs font-semibold text-zinc-400 uppercase tracking-wider mb-3">Downloaded</h2>
    {#if downloads.downloadedTracks.length === 0}
      <div class="flex flex-col items-center justify-center py-20 text-center">
        <div
          class="w-16 h-16 rounded-2xl bg-zinc-800/50 border border-zinc-700/50 flex items-center justify-center mb-5"
        >
          <CloudDownload size={28} class="text-zinc-600" />
        </div>
        <p class="text-zinc-400 font-medium mb-1">No downloads yet</p>
        <p class="text-sm text-zinc-600 max-w-[240px]">
          Download albums or playlists to listen offline
        </p>
      </div>
    {:else}
      <div class="flex flex-col gap-0.5">
        {#each downloads.downloadedTracks as track (track.track_id)}
          <div
            class="group grid grid-cols-[1fr_auto_auto] gap-4 px-4 py-3 rounded-xl hover:bg-zinc-800/40 transition-colors items-center"
          >
            <div class="min-w-0">
              <p class="text-sm text-white truncate font-medium">{track.title}</p>
              <p class="text-xs text-zinc-500 truncate">{track.artist} · {track.album}</p>
            </div>
            <button
              onclick={() => playTrack(track.track_id)}
              class="p-1.5 text-zinc-400 hover:text-white transition-colors opacity-0 group-hover:opacity-100 rounded-lg hover:bg-zinc-700/50"
              aria-label="Play track"
            >
              <Play size={16} />
            </button>
            <button
              onclick={() => downloads.deleteDownload(track.track_id)}
              class="p-1.5 text-zinc-400 hover:text-red-400 transition-colors opacity-0 group-hover:opacity-100 rounded-lg hover:bg-zinc-700/50"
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
