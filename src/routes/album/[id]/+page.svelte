<script lang="ts">
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { getTracksByAlbum, getAllAlbums } from '$lib/services/queries';
  import type { TrackRow, AlbumRow } from '$lib/services/types';
  import { player } from '$lib/stores/player.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import TrackRowComponent from '$lib/components/Library/TrackRow.svelte';
  import StarButton from '$lib/components/Common/StarButton.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import {
    ArrowLeft,
    Play,
    Pause,
    Shuffle,
    Music,
    CloudDownload,
    Check,
    Disc3,
  } from '@lucide/svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import { toast } from '$lib/stores/toast.svelte';
  import { downloadAlbumTracks } from '$lib/services/download';

  let albumId = $page.params.id;
  let album: AlbumRow | null = $state(null);
  let tracks: TrackRow[] = $state([]);
  let isLoading = $state(true);
  let isDownloading = $state(false);

  onMount(async () => {
    if (!albumId) return;
    try {
      const allAlbums = await getAllAlbums();
      album = allAlbums.find((a) => a.id === albumId) || null;
      tracks = await getTracksByAlbum(albumId);
    } catch (e: unknown) {
      console.error(e instanceof Error ? e.message : String(e));
    } finally {
      isLoading = false;
    }
  });

  const coverUrl = $derived.by(() => {
    const a = album;
    return a ? getCoverArtUrl(auth, a.cover_art, '600') : null;
  });

  const isAlbumPlaying = $derived(
    player.currentTrack && tracks.some((t) => t.id === player.currentTrack?.id),
  );

  function playAlbum() {
    const first = tracks[0];
    if (first) player.playTrack(first, tracks);
  }

  function togglePlay() {
    if (isAlbumPlaying && player.isPlaying) {
      player.togglePlay();
    } else {
      playAlbum();
    }
  }

  function shufflePlay() {
    const shuffled = [...tracks].sort(() => Math.random() - 0.5);
    const first = shuffled[0];
    if (first) player.playTrack(first, shuffled);
  }

  async function downloadAlbum() {
    if (!albumId || isDownloading) return;
    isDownloading = true;
    try {
      const enqueued = await downloadAlbumTracks(albumId);
      if (enqueued.length === 0) {
        toast.showToast({
          type: 'info',
          title: 'Album downloaded',
          message: 'All tracks are already downloaded',
        });
      } else {
        toast.showToast({
          type: 'success',
          title: 'Download started',
          message: `Downloading ${enqueued.length} tracks`,
        });
      }
    } catch (e) {
      toast.showToast({
        type: 'error',
        title: 'Download failed',
        message: 'Unable to start album download',
      });
      console.error('Download failed:', e);
    } finally {
      isDownloading = false;
    }
  }

  const totalDuration = $derived(tracks.reduce((acc, t) => acc + (t.duration || 0), 0));

  function formatTotalDuration(seconds: number) {
    const h = Math.floor(seconds / 3600);
    const m = Math.floor((seconds % 3600) / 60);
    if (h > 0) return `${h} hr ${m} min`;
    return `${m} min`;
  }
</script>

<div class="min-h-full">
  {#if isLoading}
    <div class="flex items-center justify-center py-32" role="status">
      <div
        class="w-8 h-8 border-2 rounded-full animate-spin"
        style="border-color: rgba(255,255,255,0.1); border-top-color: var(--accent);"
      ></div>
      <span class="sr-only">Loading album...</span>
    </div>
  {:else if album}
    <!-- Hero Section with Blurred Background -->
    <div class="relative">
      <!-- Blurred background -->
      {#if coverUrl}
        <div class="absolute inset-0 overflow-hidden" style="height: 340px;">
          <img
            src={coverUrl}
            alt=""
            class="w-full h-full object-cover scale-110 blur-[60px] opacity-30"
          />
          <div
            class="absolute inset-0"
            style="background: linear-gradient(to bottom, transparent 0%, var(--bg) 100%);"
          ></div>
        </div>
      {/if}

      <div class="relative px-8 pt-6 pb-8">
        <!-- Back button -->
        <a
          href="/"
          class="inline-flex items-center gap-1.5 text-sm font-medium mb-6 transition-colors no-underline"
          style="color: var(--text-secondary);"
        >
          <ArrowLeft size={16} />
          Back
        </a>

        <!-- Album hero layout -->
        <div class="flex flex-col md:flex-row items-start gap-8">
          <!-- Artwork -->
          <div class="w-52 h-52 md:w-56 md:h-56 shrink-0 animate-scale-in">
            <Artwork
              src={coverUrl}
              alt={album.name}
              fallbackIcon={Music}
              className="w-full h-full rounded-xl shadow-2xl"
            />
          </div>

          <!-- Info -->
          <div class="flex flex-col justify-end flex-1 min-w-0 pt-2 animate-fade-in">
            <p
              class="text-xs font-semibold uppercase tracking-widest mb-2"
              style="color: var(--text-tertiary);"
            >
              Album
            </p>
            <h1
              class="text-4xl md:text-5xl font-black tracking-tight leading-tight mb-3"
              style="color: var(--text-primary); font-family: var(--font-heading);"
            >
              {album.name}
            </h1>
            <p class="text-lg font-medium mb-1" style="color: var(--text-secondary);">
              {album.artist}
            </p>
            <p class="text-sm" style="color: var(--text-tertiary);">
              {album.year ? `${album.year} · ` : ''}{tracks.length} songs{totalDuration > 0
                ? ` · ${formatTotalDuration(totalDuration)}`
                : ''}
            </p>

            <!-- Action buttons -->
            <div class="flex items-center gap-3 mt-6">
              <button
                onclick={togglePlay}
                class="flex items-center justify-center gap-2 rounded-full px-6 py-2.5 text-sm font-semibold transition-all duration-150 hover:scale-[1.02] active:scale-[0.98]"
                style="background: var(--accent); color: white;"
                aria-label={isAlbumPlaying && player.isPlaying ? 'Pause album' : 'Play album'}
              >
                {#if isAlbumPlaying && player.isPlaying}
                  <Pause size={16} fill="currentColor" />
                {:else}
                  <Play size={16} fill="currentColor" class="ml-0.5" />
                {/if}
                Play
              </button>

              <button
                onclick={shufflePlay}
                class="flex items-center justify-center gap-2 rounded-full px-6 py-2.5 text-sm font-semibold transition-all duration-150 hover:scale-[1.02] active:scale-[0.98]"
                style="background: rgba(255,255,255,0.08); color: var(--text-primary);"
                aria-label="Shuffle play album"
              >
                <Shuffle size={16} />
                Shuffle
              </button>

              <button
                onclick={downloadAlbum}
                disabled={isDownloading}
                class="p-2.5 rounded-full transition-all disabled:opacity-50"
                style="color: var(--text-secondary);"
                aria-label="Download album"
              >
                {#if isDownloading}
                  <Check size={18} style="color: var(--success-light);" />
                {:else}
                  <CloudDownload size={18} />
                {/if}
              </button>

              <StarButton id={album.id} type="album" starred={!!album.starred} />
            </div>
          </div>
        </div>
      </div>
    </div>

    <!-- Track List -->
    <div class="px-8 pb-12">
      <div
        class="rounded-xl overflow-hidden animate-fade-in"
        style="background: var(--color-surface-2);"
      >
        <!-- Header row -->
        <div
          class="grid grid-cols-[2.5rem_1fr_3.5rem_2.5rem] gap-4 px-4 py-2.5 text-xs font-medium uppercase tracking-wider"
          style="border-bottom: 1px solid var(--border-subtle); color: var(--text-muted);"
        >
          <div class="text-center">#</div>
          <div>Title</div>
          <div class="text-right">Time</div>
          <div></div>
        </div>

        <!-- Tracks -->
        {#each tracks as track, i (track.id)}
          <TrackRowComponent {track} index={i} queue={tracks} />
        {/each}
      </div>
    </div>
  {:else}
    <div class="px-8 py-16">
      <EmptyState
        icon={Disc3}
        title="Album not found"
        description="This album may have been removed."
      />
    </div>
  {/if}
</div>
