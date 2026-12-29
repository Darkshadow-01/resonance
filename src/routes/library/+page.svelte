<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import {
    Home,
    Disc3,
    Users,
    Heart,
    ListMusic,
    Compass,
    FolderOpen,
    Download,
    ListOrdered,
    Settings,
    Play,
    RefreshCw,
    ChevronRight,
  } from '@lucide/svelte';
  import { auth } from '$lib/stores/auth.svelte';
  import { player } from '$lib/stores/player.svelte';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { pinned } from '$lib/stores/pinned.svelte';
  import {
    getAllAlbums,
    getAllArtists,
    getAlbumsByArtist,
    getGenres,
    getPlaylists,
    getPlaylistTracks,
    getStarred,
    getTracksByAlbum,
  } from '$lib/services/queries';
  import { runSync } from '$lib/services/sync';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { formatBytes, formatDuration } from '$lib/utils/format';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import type { PinnedComfort, PlaylistRow, TrackRow } from '$lib/services/types';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import SectionHeader from '$lib/components/Common/SectionHeader.svelte';
  import Skeleton from '$lib/components/Common/Skeleton.svelte';
  import CommandPalette from '$lib/components/CommandPalette/CommandPalette.svelte';

  let loading = $state(true);
  let syncing = $state(false);
  let albumCount = $state(0);
  let artistCount = $state(0);
  let starredCount = $state(0);
  let genreCount = $state(0);
  let playlists = $state<PlaylistRow[]>([]);

  const totalOfflineBytes = $derived(
    downloads.downloadedTracks.reduce((sum, t) => sum + t.file_size, 0),
  );

  async function loadCounts() {
    loading = true;
    try {
      const [albumsRes, artistsRes, playlistsRes, genresRes, starredRes] = await Promise.all([
        getAllAlbums(500, 0).catch(() => []),
        getAllArtists(500, 0).catch(() => []),
        getPlaylists().catch(() => []),
        getGenres().catch(() => []),
        getStarred().catch(() => ({ albums: [], artists: [], tracks: [] })),
      ]);
      albumCount = albumsRes.length;
      artistCount = artistsRes.length;
      playlists = playlistsRes;
      genreCount = genresRes.length;
      starredCount =
        starredRes.albums.length + starredRes.artists.length + starredRes.tracks.length;
    } catch (e) {
      console.error('Failed to load library hub:', sanitizeErrorMessage(e));
    } finally {
      loading = false;
    }
  }

  async function syncNow() {
    if (syncing) return;
    syncing = true;
    try {
      await runSync({
        onSuccess: async () => {
          await loadCounts();
        },
      });
    } finally {
      syncing = false;
    }
  }

  async function quickPlayPinned(item: PinnedComfort) {
    try {
      let tracks: TrackRow[] = [];
      if (item.kind === 'album') {
        tracks = await getTracksByAlbum(item.entity_id);
      } else if (item.kind === 'playlist') {
        tracks = await getPlaylistTracks(item.entity_id);
      } else if (item.kind === 'artist') {
        const albums = await getAlbumsByArtist(item.entity_id);
        const pages = await Promise.all(albums.slice(0, 5).map((a) => getTracksByAlbum(a.id)));
        tracks = pages.flat();
      }
      if (tracks.length > 0) {
        await player.playCollection(tracks);
      }
    } catch (e) {
      console.error('Pinned quick play failed:', sanitizeErrorMessage(e));
    }
  }

  onMount(() => {
    void pinned.load();
    void downloads.init();
    void loadCounts();
  });

  const homeViews = $derived([
    {
      href: '/',
      title: 'Listen Now',
      detail: 'Discover & recent plays · Home',
      icon: Home,
    },
    {
      href: '/?tab=albums',
      title: 'Albums',
      detail: `${albumCount} ${albumCount === 1 ? 'record' : 'records'} · Home tab`,
      icon: Disc3,
    },
    {
      href: '/?tab=artists',
      title: 'Artists',
      detail: `${artistCount} ${artistCount === 1 ? 'artist' : 'artists'} · Home tab`,
      icon: Users,
    },
    {
      href: '/?tab=starred',
      title: 'Favorites',
      detail: `${starredCount} ${starredCount === 1 ? 'favorite' : 'favorites'} · Home tab`,
      icon: Heart,
    },
  ]);

  const collectionViews = $derived([
    {
      href: '/playlists',
      title: 'Playlists',
      detail: `${playlists.length} ${playlists.length === 1 ? 'playlist' : 'playlists'}`,
      icon: ListMusic,
    },
    {
      href: '/genres',
      title: 'Genres & Years',
      detail: `${genreCount} ${genreCount === 1 ? 'genre' : 'genres'}`,
      icon: Compass,
    },
    {
      href: '/folders',
      title: 'Folders',
      detail: 'Directory tree',
      icon: FolderOpen,
    },
    {
      href: '/downloads',
      title: 'Downloads',
      detail:
        downloads.downloadedTracks.length > 0
          ? `${downloads.downloadedTracks.length} offline · ${formatBytes(totalOfflineBytes)}`
          : 'No offline tracks',
      icon: Download,
    },
    {
      href: '/queue',
      title: 'Queue',
      detail:
        player.queue.length > 0
          ? `${player.queue.length} ${player.queue.length === 1 ? 'track' : 'tracks'} queued`
          : 'Queue empty',
      icon: ListOrdered,
    },
    {
      href: '/settings',
      title: 'Settings',
      detail: 'Audio quality, server & cache',
      icon: Settings,
    },
  ]);
</script>

<div class="px-4 sm:px-10 pt-6 sm:pt-8 pb-6 max-w-6xl">
  <header
    class="flex flex-wrap items-end justify-between gap-4 pb-6 mb-8 border-b border-[var(--border)]"
  >
    <div>
      <p class="eyebrow mb-1 text-[var(--text-muted)]">Collection</p>
      <h1 class="heading heading-1 heading-serif text-[var(--text-primary)]">Library</h1>
      <p class="text-sm text-[var(--text-tertiary)] mt-1.5">
        Every view in one place. Listen Now, Albums, Artists, and Favorites also open as tabs on
        Home.
      </p>
    </div>

    <div class="flex flex-wrap items-center gap-2">
      <a
        href="/"
        class="btn btn-secondary text-sm px-4 py-2 no-underline touch-44 inline-flex items-center"
      >
        Listen Now
      </a>
      <a
        href="/search"
        class="btn btn-secondary text-sm px-4 py-2 no-underline touch-44 inline-flex items-center"
      >
        Search
      </a>
      <button
        type="button"
        onclick={syncNow}
        disabled={syncing}
        class="btn btn-secondary text-sm px-4 py-2 touch-44 inline-flex items-center gap-2"
        aria-label="Sync library"
      >
        <RefreshCw size={15} class={syncing ? 'animate-spin' : ''} />
        <span>{syncing ? 'Syncing…' : 'Sync'}</span>
      </button>
    </div>
  </header>

  <section aria-label="Library destinations" class="mb-10 space-y-8">
    {#if loading && albumCount === 0}
      <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
        {#each Array.from({ length: 6 }) as _, i (i)}
          <div class="p-4 rounded-xl bg-[var(--color-surface-2)] border border-[var(--border)]">
            <Skeleton width="45%" height="1rem" />
            <Skeleton width="65%" height="0.75rem" class="mt-2" />
          </div>
        {/each}
      </div>
    {:else}
      <div>
        <SectionHeader title="Home views" count={homeViews.length} />
        <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-3">
          {#each homeViews as dest (dest.href)}
            {@const Icon = dest.icon}
            <a
              href={dest.href}
              class="group flex items-center gap-3.5 p-4 rounded-xl no-underline btn-tactile bg-[var(--color-surface-2)] border border-[var(--border)] hover:border-[var(--border-strong)] hover:bg-[var(--color-surface-3)] transition-colors"
            >
              <div
                class="w-10 h-10 rounded-lg flex items-center justify-center shrink-0 bg-[var(--accent-tint)] text-[var(--accent)]"
              >
                <Icon size={18} />
              </div>
              <div class="min-w-0 flex-1">
                <p class="text-sm font-semibold text-[var(--text-primary)] truncate">
                  {dest.title}
                </p>
                <p class="meta text-[var(--text-tertiary)] truncate mt-0.5">
                  {dest.detail}
                </p>
              </div>
              <ChevronRight
                size={16}
                class="shrink-0 text-[var(--text-muted)] group-hover:text-[var(--text-secondary)] transition-colors"
              />
            </a>
          {/each}
        </div>
      </div>

      <div>
        <SectionHeader title="Collections & tools" count={collectionViews.length} />
        <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
          {#each collectionViews as dest (dest.href)}
            {@const Icon = dest.icon}
            <a
              href={dest.href}
              class="group flex items-center gap-3.5 p-4 rounded-xl no-underline btn-tactile bg-[var(--color-surface-2)] border border-[var(--border)] hover:border-[var(--border-strong)] hover:bg-[var(--color-surface-3)] transition-colors"
            >
              <div
                class="w-10 h-10 rounded-lg flex items-center justify-center shrink-0 bg-[var(--accent-tint)] text-[var(--accent)]"
              >
                <Icon size={18} />
              </div>
              <div class="min-w-0 flex-1">
                <p class="text-sm font-semibold text-[var(--text-primary)] truncate">
                  {dest.title}
                </p>
                <p class="meta text-[var(--text-tertiary)] truncate mt-0.5">
                  {dest.detail}
                </p>
              </div>
              <ChevronRight
                size={16}
                class="shrink-0 text-[var(--text-muted)] group-hover:text-[var(--text-secondary)] transition-colors"
              />
            </a>
          {/each}
        </div>
      </div>
    {/if}
  </section>

  {#if pinned.items.length > 0}
    <section aria-label="Pinned comforts" class="mb-10">
      <SectionHeader title="Pinned" count={pinned.items.length} />
      <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
        {#each pinned.items as item (`${item.kind}:${item.entity_id}`)}
          {@const coverUrl = getCoverArtUrl(auth, item.cover_art, '100')}
          <div
            class="group flex items-center gap-3 p-3 rounded-xl bg-[var(--color-surface-2)] border border-[var(--border)] hover:border-[var(--border-strong)]"
          >
            <a
              href="/{item.kind}/{item.entity_id}"
              class="flex-1 min-w-0 flex items-center gap-3 no-underline"
            >
              <Artwork
                src={coverUrl}
                alt=""
                letterFallback={item.title[0]?.toUpperCase()}
                fadeIn={false}
                className="w-11 h-11 rounded-lg shrink-0"
              />
              <div class="min-w-0 flex-1">
                <p class="text-sm font-semibold text-[var(--text-primary)] truncate">
                  {item.title}
                </p>
                <p class="meta text-[var(--text-tertiary)] capitalize truncate">
                  {item.subtitle || item.kind}
                </p>
              </div>
            </a>
            <button
              type="button"
              onclick={() => void quickPlayPinned(item)}
              aria-label="Play {item.title}"
              class="w-9 h-9 rounded-full flex items-center justify-center shrink-0 btn-primary touch-44"
            >
              <Play size={14} fill="currentColor" />
            </button>
          </div>
        {/each}
      </div>
    </section>
  {/if}

  {#if playlists.length > 0}
    <section aria-label="Your playlists" class="mb-8">
      <SectionHeader
        title="Playlists"
        count={playlists.length}
        action="View All"
        onaction={() => void goto('/playlists')}
      />
      <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
        {#each playlists.slice(0, 6) as pl (pl.id)}
          {@const coverUrl = getCoverArtUrl(auth, pl.cover_art, '120')}
          <a
            href="/playlist/{pl.id}"
            class="flex items-center gap-3 p-3 rounded-xl no-underline btn-tactile bg-[var(--color-surface-2)] border border-[var(--border)] hover:border-[var(--border-strong)]"
          >
            <Artwork
              src={coverUrl}
              alt=""
              letterFallback={pl.name[0]?.toUpperCase()}
              fadeIn={false}
              className="w-11 h-11 rounded-lg shrink-0"
            />
            <div class="min-w-0 flex-1">
              <p class="text-sm font-semibold text-[var(--text-primary)] truncate">{pl.name}</p>
              <p class="meta text-[var(--text-tertiary)] truncate">
                {pl.song_count ?? 0}
                {(pl.song_count ?? 0) === 1 ? 'track' : 'tracks'}
                {#if pl.duration}
                  · {formatDuration(pl.duration)}
                {/if}
              </p>
            </div>
          </a>
        {/each}
      </div>
    </section>
  {/if}
</div>

<CommandPalette />
