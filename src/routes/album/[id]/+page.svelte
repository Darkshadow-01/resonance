<script lang="ts">
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { getTracksByAlbum, getAlbumById, getAlbumFallback } from '$lib/services/queries';
  import type { TrackRow, AlbumRow } from '$lib/services/types';
  import { player } from '$lib/stores/player.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import TrackRowComponent from '$lib/components/Library/TrackRow.svelte';
  import VirtualList from '$lib/components/Library/VirtualList.svelte';
  import StarButton from '$lib/components/Common/StarButton.svelte';
  import RatingStars from '$lib/components/Common/RatingStars.svelte';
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
  import { downloads } from '$lib/stores/downloads.svelte';
  import { shuffle } from '$lib/utils/shuffle';
  import CommandPalette from '$lib/components/CommandPalette/CommandPalette.svelte';
  import { handleBackClick } from '$lib/utils/navigation';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import { playMoreLikeThis } from '$lib/services/more_like_this';
  import { Sparkles } from '@lucide/svelte';

  let albumId = $page.params.id;
  let album: AlbumRow | null = $state(null);
  let tracks: TrackRow[] = $state([]);
  let isLoading = $state(true);
  let isDownloading = $state(false);

  onMount(async () => {
    if (!albumId) return;
    try {
      album = await getAlbumById(albumId);
      tracks = await getTracksByAlbum(albumId);
      // Album not in local DB (e.g. search result before sync) → server getAlbum fallback.
      if (!album || tracks.length === 0) {
        try {
          const fallback = await getAlbumFallback(albumId);
          album = album ?? fallback.album;
          if (tracks.length === 0) tracks = fallback.tracks;
        } catch {
          // offline / unsupported — keep local-only view
        }
      }
    } catch (e: unknown) {
      console.error('Failed to load album:', sanitizeErrorMessage(e));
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

  /**
   * Ticket 34 — album-level "More like this". Similar-tracks commands are
   * track-scoped in Subsonic, so the album seeds from its first track; the
   * shared helper handles the server/unsupported/empty/error branches.
   */
  function moreLikeThis() {
    const seed = tracks[0];
    if (seed) void playMoreLikeThis(seed.id);
  }

  function shufflePlay() {
    // Fisher–Yates (shared helper) — `sort(() => Math.random() - 0.5)` is
    // biased and `shuffle` leaves `tracks` untouched for the unshuffled list.
    const shuffled = shuffle(tracks);
    const first = shuffled[0];
    if (first) player.playTrack(first, shuffled);
  }

  async function downloadAlbum() {
    if (!albumId || isDownloading) return;
    isDownloading = true;
    try {
      const enqueued = await downloads.downloadAlbum(
        albumId,
        { title: album?.name ?? 'Album', artist: album?.artist, coverArt: album?.cover_art },
        tracks,
      );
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
      console.error('Download failed:', sanitizeErrorMessage(e));
    } finally {
      isDownloading = false;
    }
  }

  const totalDuration = $derived(tracks.reduce((acc, t) => acc + (t.duration || 0), 0));

  /** Back returns to the view the user came from (search, library, …) when the
      history stack has an entry to return to; otherwise the anchor's stable
      `/` href takes over. */
  function goBack(event: MouseEvent) {
    handleBackClick(event, window.history);
  }

  function formatTotalDuration(seconds: number) {
    const h = Math.floor(seconds / 3600);
    const m = Math.floor((seconds % 3600) / 60);
    if (h > 0) return `${h} hr ${m} min`;
    return `${m} min`;
  }

  // Key-value rail entries — mono labels, tabular values (decision 9).
  const metaEntries = $derived.by(() => {
    const entries: { label: string; value: string }[] = [];
    if (album?.year) entries.push({ label: 'Released', value: String(album.year) });
    if (album?.genre) entries.push({ label: 'Genre', value: album.genre });
    entries.push({ label: 'Tracks', value: String(album?.song_count ?? tracks.length) });
    if (totalDuration > 0) {
      entries.push({ label: 'Runtime', value: formatTotalDuration(totalDuration) });
    }
    return entries;
  });
</script>

<div class="min-h-full">
  {#if isLoading}
    <div class="flex items-center justify-center py-32" role="status">
      <div class="spinner w-8 h-8"></div>
      <span class="sr-only">Loading album...</span>
    </div>
  {:else if album}
    <!-- Hero Section with Blurred Background -->
    <div class="relative">
      <!-- Blurred background -->
      {#if coverUrl}
        <div class="absolute inset-0 overflow-hidden" style="height: var(--hero-h);">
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
        <!-- Back button — href is the stable fallback; the click prefers real
             history so the previous context (search / library) survives. -->
        <a
          href="/"
          onclick={goBack}
          class="inline-flex items-center gap-1.5 text-sm font-medium mb-6 transition-colors no-underline touch-44"
          style="color: var(--text-secondary);"
        >
          <ArrowLeft size={16} />
          Back
        </a>

        <!-- Two-pane layout (decision 14): sticky key-value rail on the left,
             artefact + tracks on the right — recent.design's `aside 220px`
             meta rail (100/100 sampled pages) and threeui's sticky rail (100/100). -->
        <div class="grid gap-6 md:grid-cols-[13.5rem_1fr] md:gap-8">
          <aside
            class="order-2 self-start md:order-none md:col-start-1 md:row-span-2 md:row-start-1 md:sticky md:top-4"
          >
            <dl class="flex flex-row flex-wrap gap-x-8 gap-y-4 md:flex-col md:gap-0">
              {#each metaEntries as entry (entry.label)}
                <div
                  class="md:flex md:items-baseline md:justify-between md:gap-3 md:border-b md:py-2.5"
                  style="border-color: var(--border-subtle);"
                >
                  <dt class="eyebrow">{entry.label}</dt>
                  <dd class="meta m-0" style="color: var(--text-primary);">{entry.value}</dd>
                </div>
              {/each}
            </dl>
          </aside>

          <div class="order-1 min-w-0 md:order-none md:col-start-2 md:row-start-1">
            <div class="flex flex-col sm:flex-row items-start gap-6 md:gap-8">
              <!-- Artwork — hero radius 16px -->
              <div class="w-44 h-44 sm:w-56 sm:h-56 shrink-0 animate-scale-in">
                <Artwork
                  src={coverUrl}
                  alt={album.name}
                  fallbackIcon={Music}
                  className="w-full h-full rounded-[var(--artwork-radius-hero)] shadow-2xl"
                />
              </div>

              <!-- Info -->
              <div class="min-w-0 flex-1 animate-fade-in">
                <p class="eyebrow mb-3">Album</p>
                <h1 class="heading heading-1 heading-serif mb-2 break-words">{album.name}</h1>
                <p class="text-base font-medium" style="color: var(--text-secondary);">
                  {album.artist}
                </p>

                <!-- Action buttons — exactly one amber action (decision 7).
                     gap-4 (was gap-3): StarButton's 44px halo reaches 13px
                     past its 18px box and the download button's reaches 3px,
                     so 12px of gap would have let them collide.
                     flex-wrap: the five-star strip (5×44px, ticket 35) joins
                     the row and would otherwise push it off a narrow hero. -->
                <div class="flex flex-wrap items-center gap-4 mt-6">
                  <button
                    onclick={togglePlay}
                    class="flex items-center justify-center gap-2 rounded-full px-6 py-2.5 text-sm font-semibold hover:scale-[1.02] active:scale-[0.98] btn btn-primary touch-44"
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
                    class="btn btn-secondary flex items-center justify-center gap-2 rounded-full px-6 py-2.5 text-sm font-semibold hover:scale-[1.02] active:scale-[0.98] touch-44"
                    aria-label="Shuffle play album"
                  >
                    <Shuffle size={16} />
                    Shuffle
                  </button>

                  <button
                    onclick={moreLikeThis}
                    disabled={tracks.length === 0}
                    class="btn btn-secondary flex items-center justify-center gap-2 rounded-full px-6 py-2.5 text-sm font-semibold hover:scale-[1.02] active:scale-[0.98] disabled:opacity-50 touch-44"
                    aria-label="More like this: play tracks similar to this album"
                  >
                    <Sparkles size={16} />
                    More like this
                  </button>

                  <button
                    onclick={downloadAlbum}
                    disabled={isDownloading}
                    class="p-2.5 rounded-full disabled:opacity-50 touch-44"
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

                  <!-- Ticket 35 — album rating. Renders nothing when the
                       server has reported it cannot store ratings. -->
                  <RatingStars
                    id={album.id}
                    type="album"
                    rating={album.rating}
                    label={album.name}
                  />
                </div>
              </div>
            </div>
          </div>

          <!-- Track List -->
          <div class="order-3 min-w-0 md:order-none md:col-start-2 md:row-start-2">
            <div
              class="rounded-[var(--radius-xl)] overflow-hidden animate-fade-in"
              style="background: var(--color-surface-2);"
            >
              <!-- Header row — columns mirror TrackRow's grid exactly -->
              <div
                class="track-row-grid px-4 py-2.5"
                style="border-bottom: var(--border-w) solid var(--border-subtle);"
              >
                <div class="eyebrow text-center">#</div>
                <div class="eyebrow">Title</div>
                <!-- `track-row-time` (app.css): below 768px the Duration
                     column drops from the rows, so the label and the spacer
                     drop with it — otherwise the spacer re-flows into an
                     empty second grid row and the header mis-aligns with the
                     3-column mobile template the rows now use. -->
                <div class="eyebrow text-right track-row-time">Time</div>
                <div class="track-row-time"></div>
              </div>

              <!-- Tracks -->
              {#snippet albumTrackRow(track: TrackRow, i: number)}
                <TrackRowComponent {track} index={i} queue={tracks} />
              {/snippet}
              <VirtualList items={tracks} ariaLabel="Tracks" gap={0} row={albumTrackRow} />
            </div>
          </div>
        </div>
      </div>
    </div>
  {:else}
    <div class="px-8 py-16">
      <EmptyState
        icon={Disc3}
        title="Album not found"
        description="This album may have been removed."
        action={{ label: 'Browse library', href: '/?tab=albums' }}
      />
    </div>
  {/if}
</div>

<CommandPalette />
