<script lang="ts">
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { getArtist, getAlbumsByArtist, getArtistInfo, getTracksByAlbum } from '$lib/services/queries';
  import { getTopSongs } from '$lib/services/discovery';
  import type { ArtistRow, AlbumRow, TrackRow } from '$lib/services/types';
  import type { ArtistInfo as ArtistInfoData } from '$lib/services/queries';
  import { getCoverArtUrl, getRemoteImageUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { player } from '$lib/stores/player.svelte';
  import { toast } from '$lib/stores/toast.svelte';
  import AlbumCard from '$lib/components/Library/AlbumCard.svelte';
  import TrackRowComponent from '$lib/components/Library/TrackRow.svelte';
  import VirtualList from '$lib/components/Library/VirtualList.svelte';
  import StarButton from '$lib/components/Common/StarButton.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import Skeleton from '$lib/components/Common/Skeleton.svelte';
  import SectionHeader from '$lib/components/Common/SectionHeader.svelte';
  import { Users, Play, Pin, PinOff } from '@lucide/svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import MobileGlassTopBar from '$lib/components/Common/MobileGlassTopBar.svelte';
  import { pinned } from '$lib/stores/pinned.svelte';
  import { Disc3, ChevronRight } from '@lucide/svelte';
  import { handleBackClick } from '$lib/utils/navigation';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import CommandPalette from '$lib/components/CommandPalette/CommandPalette.svelte';
  import SortControl from '$lib/components/Controls/SortControl.svelte';
  import {
    ALBUM_SORT_OPTIONS,
    ARTIST_ALBUMS_SORT_DEFAULT,
  } from '$lib/services/sort';
  import type { SortChoice, SortDirection } from '$lib/services/sort';
  import { getSortChoice, setSortChoice } from '$lib/services/sortPrefs';

  let artistId = $page.params.id;
  let artist: ArtistRow | null = $state(null);
  let albums: AlbumRow[] = $state([]);
  let topSongs: TrackRow[] = $state([]);
  let info: ArtistInfoData | null = $state(null);
  let isLoading = $state(true);

  // --- Sort (ticket 31): SQL-backed via get_albums_by_artist sort args,
  // persisted per surface. Default = the server's own order (year DESC).
  let albumSort = $state<SortChoice>(
    getSortChoice(
      'artist-albums',
      ARTIST_ALBUMS_SORT_DEFAULT,
      ALBUM_SORT_OPTIONS.map((o) => o.value),
    ),
  );

  function onAlbumSort(key: string, dir: SortDirection) {
    albumSort = { key, dir };
    setSortChoice('artist-albums', albumSort);
    void loadAlbums();
  }

  async function loadAlbums() {
    if (!artistId) return;
    try {
      albums = await getAlbumsByArtist(artistId, albumSort);
    } catch (e: unknown) {
      console.error('Failed to load artist albums:', sanitizeErrorMessage(e));
    }
  }

  let isQueueing = $state(false);

  // Doc hero Play button: queue the artist's albums in order using the
  // existing per-album track query — no new backend surface.
  async function playArtist() {
    if (isQueueing || albums.length === 0) return;
    isQueueing = true;
    try {
      const pages = await Promise.all(albums.map((a) => getTracksByAlbum(a.id)));
      const queue = pages.flat();
      const first = queue[0];
      if (first) {
        await player.playTrack(first, queue);
      } else {
        toast.showToast({ type: 'info', title: 'Nothing to play', message: 'This artist has no tracks yet.' });
      }
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Playback failed',
        message: sanitizeErrorMessage(e, 'Could not start playback'),
      });
    } finally {
      isQueueing = false;
    }
  }

  onMount(async () => {
    if (!artistId) return;
    try {
      artist = await getArtist(artistId);
      await loadAlbums();
    } catch (e: unknown) {
      console.error('Failed to load artist:', sanitizeErrorMessage(e));
    } finally {
      isLoading = false;
    }
    // Non-fatal enrichment: bio/image and top songs when server supports them.
    if (artistId) {
      try {
        info = await getArtistInfo(artistId);
      } catch {
        info = null;
      }
      if (artist?.name) {
        try {
          const top = await getTopSongs(artist.name, 6);
          if (top.source === 'server' && top.tracks.length > 0) {
            topSongs = top.tracks;
          }
        } catch {
          topSongs = [];
        }
      }
    }
  });

  /**
   * `info.image_url` comes from the remote server (`get_artist_info`) and is
   * rendered straight into `<img src>` — allowlist schemes at the sink so a
   * hostile/on-path server can't hand us `javascript:`/`data:`/`file:`.
   * `http(s):` then goes through our credential-free `cover://…/remote` proxy
   * (the Tauri CSP only allows `cover:` for remote images, and Rust re-checks
   * it for SSRF); `cover:` is already ours and `leading /` is same-origin, so
   * those two render directly. Anything else → default artwork.
   */
  const safeRemoteImage = (u: string | null | undefined): string | null => {
    const v = u?.trim();
    if (!v) return null;
    if (/^https?:/i.test(v)) return getRemoteImageUrl(v);
    return /^(cover:|\/)/i.test(v) ? v : null;
  };

  const coverUrl = $derived.by(() => {
    const remote = safeRemoteImage(info?.image_url);
    if (remote) return remote;
    const a = artist;
    return a ? getCoverArtUrl(auth, a.cover_art, '600') : null;
  });

  /** Back returns to the view the user came from (search, library, …) when the
      history stack has an entry to return to; otherwise the anchor's stable
      `/` href takes over. */
  function goBack(event: MouseEvent) {
    handleBackClick(event, window.history);
  }
</script>

<div class="min-h-full">
  {#if isLoading}
    <div class="px-8 pt-6 pb-8" role="status" aria-busy="true" aria-label="Loading artist">
      <Skeleton width="4rem" height="1rem" class="mb-6" />
      <div class="flex flex-col md:flex-row items-center md:items-end gap-8">
        <Skeleton width="13rem" height="13rem" radius="9999px" />
        <div class="flex flex-col gap-3 items-center md:items-start flex-1">
          <Skeleton width="5rem" height="0.7rem" />
          <Skeleton width="14rem" height="2.5rem" />
          <Skeleton width="6rem" height="0.85rem" />
        </div>
      </div>
      <div class="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-5 gap-6 mt-10">
        {#each Array.from({ length: 6 }) as _, i (i)}
          <div class="flex flex-col gap-2.5">
            <Skeleton width="100%" height="auto" radius="var(--radius-lg)" class="aspect-square" />
            <Skeleton width="70%" height="0.85rem" />
            <Skeleton width="50%" height="0.7rem" />
          </div>
        {/each}
      </div>
      <span class="sr-only">Loading artist...</span>
    </div>
  {:else if artist}
    <!-- Hero Section with Blurred Background -->
    <div class="relative">
      <!-- Blurred background -->
      {#if coverUrl}
        <div
          class="absolute inset-x-0 top-0 overflow-hidden h-96 md:h-[var(--hero-h)]"
        >
          <img
            src={coverUrl}
            alt=""
            class="w-full h-full object-cover scale-110 blur-[60px] opacity-40 md:opacity-30"
          />
          <div
            class="absolute inset-0"
            style="background: linear-gradient(to bottom, transparent 0%, var(--bg) 100%);"
          ></div>
        </div>
      {/if}

      <MobileGlassTopBar backHref="/" backLabel="Back" onBack={goBack}>
        {#snippet actions()}
          {#if artist}
            <StarButton id={artist.id} type="artist" starred={!!artist.starred} />
            <button
              type="button"
              onclick={() => {
                if (!artist) return;
                void pinned.toggle({
                  kind: 'artist',
                  entityId: artist.id,
                  title: artist.name,
                  subtitle: artist.album_count
                    ? `${artist.album_count} ${artist.album_count === 1 ? 'album' : 'albums'}`
                    : 'Artist',
                  coverArt: artist.cover_art,
                });
              }}
              disabled={pinned.isSaving}
              class="w-9 h-9 rounded-full flex items-center justify-center disabled:opacity-50 touch-44"
              style="color: {pinned.isPinned('artist', artist.id)
                ? 'var(--accent)'
                : 'var(--text-primary)'};"
              aria-label={pinned.isPinned('artist', artist.id)
                ? `Unpin ${artist.name}`
                : `Pin ${artist.name} to comforts`}
              aria-pressed={pinned.isPinned('artist', artist.id)}
            >
              {#if pinned.isPinned('artist', artist.id)}
                <PinOff size={18} />
              {:else}
                <Pin size={18} />
              {/if}
            </button>
          {/if}
        {/snippet}
      </MobileGlassTopBar>

      <!-- min-h keeps the content at least --hero-h tall on desktop, so the absolute
           backdrop never overshoots into the section below when the hero copy is short. -->
      <div class="relative px-4 md:px-8 pt-3 md:pt-2 pb-8 min-h-[20rem] md:min-h-[var(--hero-h)]">
        <!-- Artist hero -->
        <div class="flex flex-col md:flex-row items-center md:items-end gap-5 md:gap-8">
          <!-- Avatar -->
          <div class="w-40 h-40 md:w-52 md:h-52 shrink-0 animate-scale-in">
            <Artwork
              src={coverUrl}
              alt={artist.name}
              letterFallback={artist.name[0]?.toUpperCase()}
              fadeIn={false}
              className="w-full h-full rounded-full shadow-2xl"
            />
          </div>

          <!-- Info -->
          <div class="flex flex-col justify-end text-center md:text-left pb-2 animate-fade-in">
            <p class="eyebrow mb-2 md:mb-3">Artist</p>
            <div class="flex items-center gap-3 justify-center md:justify-start">
              <h1 class="heading heading-1 heading-serif">{artist.name}</h1>
            </div>
            {#if artist.album_count}
              <p class="meta mt-2 md:mt-3" style="color: var(--text-secondary);">
                {artist.album_count}
                {artist.album_count === 1 ? 'album' : 'albums'}
              </p>
            {/if}
            {#if info?.bio}
              <p class="mt-3 max-w-md text-sm leading-relaxed" style="color: var(--text-secondary);">
                {info.bio}
              </p>
            {/if}
            {#if albums.length > 0}
              <div class="mt-5 flex justify-center md:justify-start">
                <button
                  onclick={playArtist}
                  disabled={isQueueing}
                  class="btn btn-primary rounded-full px-7 py-2.5 md:btn-sm md:px-3.5 md:py-1.5"
                >
                  <Play size={16} fill="currentColor" />
                  {isQueueing ? 'Queueing…' : 'Play'}
                </button>
              </div>
            {/if}
          </div>
        </div>

        <!-- Mobile Latest Release featured card -->
        {#if albums.length > 0}
          {@const latest = albums[0]!}
          {@const latestCover = getCoverArtUrl(auth, latest.cover_art, '300')}
          <a
            href="/album/{latest.id}"
            class="md:hidden mt-6 flex items-center gap-3.5 p-3 rounded-2xl border border-[var(--border)] bg-[var(--color-surface-2)]/85 shadow-lg no-underline btn-tactile"
          >
            <Artwork
              src={latestCover}
              alt={latest.name}
              fallbackIcon={Disc3}
              className="w-16 h-16 rounded-xl shrink-0 shadow-md"
            />
            <div class="min-w-0 flex-1">
              <p class="eyebrow mb-1 text-[var(--accent)]">
                {latest.year ? `Latest Release · ${latest.year}` : 'Latest Release'}
              </p>
              <p class="text-sm font-semibold truncate text-[var(--text-primary)]">{latest.name}</p>
              {#if latest.song_count}
                <p class="text-xs text-[var(--text-tertiary)] mt-0.5">
                  {latest.song_count} {latest.song_count === 1 ? 'song' : 'songs'}
                </p>
              {/if}
            </div>
            <ChevronRight size={18} class="shrink-0 text-[var(--text-tertiary)]" aria-hidden="true" />
          </a>
        {/if}
      </div>
    </div>

    <!-- Top Songs + Albums Grid -->
    <div class="px-4 md:px-8 pb-12">
      {#if topSongs.length > 0}
        <section class="mb-10" aria-label="Top songs">
          <SectionHeader title="Top Songs" count={topSongs.length} />
          <div
            class="rounded-2xl overflow-hidden border border-[var(--border-subtle)] divide-y divide-[var(--border-subtle)]"
            style="background: var(--color-surface-2);"
          >
            {#each topSongs as song, i (song.id)}
              <TrackRowComponent track={song} index={i} queue={topSongs} showYear />
            {/each}
          </div>
        </section>
      {/if}
      <SectionHeader title="Albums" count={albums.length} />
      {#if albums.length === 0}
        <EmptyState
          icon={Disc3}
          title="No albums found"
          description="This artist doesn't have any albums in your library."
        />
      {:else}
        <div class="mb-4 flex flex-wrap items-center justify-end gap-3">
          <SortControl
            options={ALBUM_SORT_OPTIONS}
            value={albumSort.key}
            direction={albumSort.dir}
            label="Sort albums"
            defaultValue={ARTIST_ALBUMS_SORT_DEFAULT.key}
            defaultDirection={ARTIST_ALBUMS_SORT_DEFAULT.dir}
            disabled={isLoading}
            onchange={onAlbumSort}
          />
        </div>
        {#snippet artistAlbumCard(album: AlbumRow, i: number)}
          <div class="animate-fade-in-up" style="animation-delay: {Math.min(i * 30, 300)}ms;">
            <AlbumCard {album} />
          </div>
        {/snippet}
        <VirtualList
          items={albums}
          ariaLabel="Albums"
          gridClass="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-5 gap-6"
          columns={6}
          itemHeight={260}
          gap={20}
          row={artistAlbumCard}
        />
      {/if}
    </div>
  {:else}
    <div class="px-8 py-16">
      <EmptyState
        icon={Users}
        title="Artist not found"
        description="This artist may have been removed."
        action={{ label: 'Browse library', href: '/?tab=artists' }}
      />
    </div>
  {/if}
</div>

<CommandPalette />
