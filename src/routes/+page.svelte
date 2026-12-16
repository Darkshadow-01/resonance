<script lang="ts">
  import { untrack } from 'svelte';
  import { auth } from '$lib/stores/auth.svelte';
  import { runSync, onSyncProgress } from '$lib/services/sync';
  import { refreshStarred } from '$lib/services/star';
  import {
    getAllAlbums,
    getAllArtists,
    getStarred,
    getRecentlyPlayed,
  } from '$lib/services/queries';
  import { reconcilePlayStats } from '$lib/services/play_stats';
  import { markFirstPaint } from '$lib/services/metrics';
  import type { AlbumRow, ArtistRow as ArtistRowData, PlayedTrackRow, TrackRow } from '$lib/services/types';
  import AlbumCard from '$lib/components/Library/AlbumCard.svelte';
  import TrackRowComponent from '$lib/components/Library/TrackRow.svelte';
  import VirtualList from '$lib/components/Library/VirtualList.svelte';
  import { Heart, Disc3, Users, X, Play, History, RefreshCw, Settings } from '@lucide/svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import ContinueListeningCard from '$lib/components/Home/ContinueListeningCard.svelte';
  import LocalDiscovery from '$lib/components/Home/LocalDiscovery.svelte';
  import Landing from '$lib/views/Landing.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import Skeleton from '$lib/components/Common/Skeleton.svelte';
  import SectionHeader from '$lib/components/Common/SectionHeader.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { page } from '$app/stores';
  import { goto } from '$app/navigation';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import { player } from '$lib/stores/player.svelte';
  import { formatPlayedWhen } from '$lib/utils/format';
  import CommandPalette from '$lib/components/CommandPalette/CommandPalette.svelte';
  import SortControl from '$lib/components/Controls/SortControl.svelte';
  import FilterControl from '$lib/components/Controls/FilterControl.svelte';
  import {
    ALBUM_SORT_OPTIONS,
    ALBUM_SORT_DEFAULT,
    ARTIST_SORT_OPTIONS,
    ARTIST_SORT_DEFAULT,
    STARRED_ALBUM_SORT_OPTIONS,
    STARRED_ALBUM_SORT_DEFAULT,
    STARRED_ARTIST_SORT_OPTIONS,
    STARRED_ARTIST_SORT_DEFAULT,
    TRACK_SORT_OPTIONS,
    TRACK_SORT_DEFAULT,
  } from '$lib/services/sort';
  import type { SortChoice, SortDirection } from '$lib/services/sort';
  import {
    getSortChoice,
    setSortChoice,
    getFilterValue,
    setFilterValue,
  } from '$lib/services/sortPrefs';
  import { getOrientationSeen, markOrientationSeen } from '$lib/services/prefs';

  const PAGE_SIZE = 60;

  let albums: AlbumRow[] = $state([]);
  let artists: ArtistRowData[] = $state([]);
  let starredAlbums: AlbumRow[] = $state([]);
  let starredArtists: ArtistRowData[] = $state([]);
  let starredTracks: TrackRow[] = $state([]);
  /** Ticket 17 — local play history (offline-capable; newest first). */
  let playHistory: PlayedTrackRow[] = $state([]);
  let isSyncing = $state(false);
  let syncProgressText = $state('');
  let syncError = $state('');

  /**
   * Ticket 05 — display boundary for the sync-failure banner (same policy as
   * `SyncProgressBar.svelte`): redact (idempotent — `sync.ts` redacts at
   * set-time), then drop anything that still reads backend-shaped (Rust enum
   * paths, URLs, JSON, `server_msg`). What survives is informative fixed
   * copy; otherwise the banner says only what the user can act on.
   */
  function safeErrorDetail(raw: string): string | null {
    const safe = sanitizeErrorMessage(raw);
    return /\bAppError\b|\w+::|:\/\/|\bserver_msg\b|^\s*[{["]/.test(safe) ? null : safe;
  }

  const syncErrorDetail = $derived.by(() => (syncError ? safeErrorDetail(syncError) : null));
  let activeTab: 'discover' | 'albums' | 'artists' | 'starred' = $state('discover');

  // --- Post-connect orientation (ticket 33) -----------------------------
  // One card, one time per install: the moment it is shown we write the flag,
  // so any later visit (reload, tab hop, re-auth) stays quiet. Dismissing
  // only hides it for this session — it never re-arms. Waiting for a library
  // with content in it keeps "Your library is ready." honest.
  let orientationSeen = $state(false);
  let showOrientation = $state(false);

  $effect(() => {
    if (orientationSeen || !auth.isAuthenticated || activeTab !== 'discover' || albums.length === 0)
      return;
    orientationSeen = true;
    if (getOrientationSeen()) return;
    markOrientationSeen();
    showOrientation = true;
  });

  function dismissOrientation() {
    showOrientation = false;
  }
  let albumsOffset = $state(0);
  let albumsLoading = $state(false);
  let albumsExhausted = $state(false);
  let albumsSentinel: HTMLElement | undefined = $state();

  // Artists tab — same bounded-pagination shape as the albums tab above.
  let artistsOffset = $state(0);
  let artistsLoading = $state(false);
  let artistsExhausted = $state(false);
  let artistsError = $state('');
  let artistsInitialLoading = $state(false);
  let artistsSentinel: HTMLElement | undefined = $state();

  // --- Sort/filter (ticket 31) --------------------------------------------
  // SQL-backed: each surface persists its own choice (validated against the
  // option keys so a stale pref falls back to the server order) and forwards
  // it into the list query; a change re-fetches from offset 0 with the new
  // ORDER BY instead of re-sorting loaded rows. The genre filter stays a
  // client-side narrowing of what has been loaded.
  let albumSort = $state<SortChoice>(
    getSortChoice(
      'home-albums',
      ALBUM_SORT_DEFAULT,
      ALBUM_SORT_OPTIONS.map((o) => o.value),
    ),
  );
  let artistSort = $state<SortChoice>(
    getSortChoice(
      'home-artists',
      ARTIST_SORT_DEFAULT,
      ARTIST_SORT_OPTIONS.map((o) => o.value),
    ),
  );
  let starredAlbumSort = $state<SortChoice>(
    getSortChoice(
      'home-starred-albums',
      STARRED_ALBUM_SORT_DEFAULT,
      STARRED_ALBUM_SORT_OPTIONS.map((o) => o.value),
    ),
  );
  let starredArtistSort = $state<SortChoice>(
    getSortChoice(
      'home-starred-artists',
      STARRED_ARTIST_SORT_DEFAULT,
      STARRED_ARTIST_SORT_OPTIONS.map((o) => o.value),
    ),
  );
  let starredTrackSort = $state<SortChoice>(
    getSortChoice(
      'home-starred-tracks',
      TRACK_SORT_DEFAULT,
      TRACK_SORT_OPTIONS.map((o) => o.value),
    ),
  );
  let albumGenreFilter = $state(getFilterValue('home-albums'));

  function onAlbumSort(key: string, dir: SortDirection) {
    albumSort = { key, dir };
    setSortChoice('home-albums', albumSort);
    void loadFirstAlbumsPage();
  }
  function onArtistSort(key: string, dir: SortDirection) {
    artistSort = { key, dir };
    setSortChoice('home-artists', artistSort);
    resetArtists();
    void loadFirstArtistsPage();
  }
  function onStarredAlbumSort(key: string, dir: SortDirection) {
    starredAlbumSort = { key, dir };
    setSortChoice('home-starred-albums', starredAlbumSort);
    void loadStarred();
  }
  function onStarredArtistSort(key: string, dir: SortDirection) {
    starredArtistSort = { key, dir };
    setSortChoice('home-starred-artists', starredArtistSort);
    void loadStarred();
  }
  function onStarredTrackSort(key: string, dir: SortDirection) {
    starredTrackSort = { key, dir };
    setSortChoice('home-starred-tracks', starredTrackSort);
    void loadStarred();
  }
  function onAlbumGenreFilter(value: string) {
    albumGenreFilter = value;
    setFilterValue('home-albums', value);
  }

  /** Genre vocabulary for the albums filter — derived from loaded rows. */
  const albumGenres = $derived(
    [...new Set(albums.map((a) => a.genre).filter((g): g is string => !!g))].sort((a, b) =>
      a.localeCompare(b),
    ),
  );
  /** Keeps an active-but-now-unlisted filter selectable (stale after sync). */
  const genreFilterOptions = $derived.by(() => {
    const opts = albumGenres.map((g) => ({ value: g, label: g }));
    if (albumGenreFilter && !albumGenres.includes(albumGenreFilter)) {
      opts.push({ value: albumGenreFilter, label: albumGenreFilter });
    }
    return opts;
  });

  // Server ORDER BY owns the row order; the filter only narrows what loaded.
  const visibleAlbums = $derived(
    albumGenreFilter ? albums.filter((a) => a.genre === albumGenreFilter) : albums,
  );

  const VALID_TABS = ['discover', 'albums', 'artists', 'starred'] as const;

  // A row belongs to the server that produced it (ADR-0003 server_id scoping):
  // this identity keys the artists reset when the active server changes.
  const serverKey = $derived(`${auth.serverUrl ?? ''}|${auth.username ?? ''}`);
  // Non-reactive: which server populated the current `artists` rows.
  let artistsLoadedFor = '';

  // Sync tab state with URL ?tab= param
  $effect(() => {
    const tabParam = $page.url.searchParams.get('tab');
    if (tabParam && (VALID_TABS as readonly string[]).includes(tabParam)) {
      activeTab = tabParam as typeof activeTab;
    } else {
      activeTab = 'discover';
    }
  });

  function switchTab(tab: typeof activeTab) {
    const url = tab === 'discover' ? '/' : `/?tab=${tab}`;
    goto(url, { replaceState: true, noScroll: true });
  }

  $effect(() => {
    let unlisten: (() => void) | undefined;
    if (auth.isAuthenticated) {
      loadLibrary();
      // Structured sync-progress payload; the human-readable label rides in
      // `message` (counts live in completed/total for the progress bar).
      onSyncProgress((progress) => {
        // Backend label — may carry a raw diagnostic from the sync engine, so
        // it goes through the redaction choke point before it is rendered.
        syncProgressText = progress.message ? sanitizeErrorMessage(progress.message) : '';
      }).then((u) => (unlisten = u));
    }
    return () => {
      if (unlisten) unlisten();
    };
  });

  async function loadLibrary() {
    try {
      await loadFirstAlbumsPage();
      // Skipped when the server-key effect already claimed this server, so a
      // fresh login never issues two first-page requests.
      if (artistsLoadedFor !== serverKey) await loadFirstArtistsPage();
      await loadStarred();
      await loadPlayHistory();

      if (albums.length === 0 && artists.length === 0) {
        await sync();
      }
    } catch (e: unknown) {
      console.error('Failed to load library:', sanitizeErrorMessage(e));
    }
  }

  /**
   * Ticket 17 — local play history (SQLite): loads offline, and only ever
   * replaces rows on success so a transient failure keeps what was shown.
   */
  async function loadPlayHistory() {
    try {
      playHistory = await getRecentlyPlayed(12);
    } catch {
      // Local query failed (no active server yet, DB busy) — keep current rows.
    }
  }

  /** Ticket 17 — history row → playable TrackRow (unknown album fields stay null). */
  function playedToTrack(row: PlayedTrackRow): TrackRow {
    return {
      id: row.id,
      title: row.title,
      album: row.album,
      artist: row.artist,
      track: null,
      year: null,
      genre: null,
      cover_art: row.cover_art,
      size: null,
      duration: row.duration,
      bit_rate: null,
      path: null,
      album_id: null,
      artist_id: null,
      starred: null,
    };
  }

  /** Play a history row with the rest of the history as its queue. */
  function playHistoryRow(row: PlayedTrackRow) {
    const queue = playHistory.map(playedToTrack);
    const start = queue.find((t) => t.id === row.id) ?? queue[0];
    if (start) void player.playTrack(start, queue);
  }

  /**
   * Ticket 17 — app-resume hook: refresh the local history shelf (cheap
   * SQLite read) and reconcile play stats with the server, throttled so a
   * window shuffle can't turn focus into a request loop.
   */
  $effect(() => {
    if (!auth.isAuthenticated) return;
    let lastReconcileAt = 0;
    const onVisibilityChange = () => {
      if (document.visibilityState !== 'visible') return;
      const now = Date.now();
      if (now - lastReconcileAt < 60_000) return;
      lastReconcileAt = now;
      void loadPlayHistory();
      void reconcilePlayStats();
    };
    document.addEventListener('visibilitychange', onVisibilityChange);
    return () => document.removeEventListener('visibilitychange', onVisibilityChange);
  });

  /**
   * First albums page with the current sort (ticket 31). The sort read is
   * untracked: `loadLibrary` runs inside an effect, and a tracked read would
   * re-run the whole library load on every sort change — the sort handler
   * calls this explicitly instead.
   */
  async function loadFirstAlbumsPage(): Promise<void> {
    const sort = untrack(() => albumSort);
    albums = await getAllAlbums(PAGE_SIZE, 0, sort);
    albumsOffset = albums.length;
    albumsExhausted = albums.length < PAGE_SIZE;
    // Ticket 40 — library first paint: the first albums page resolved, i.e. the
    // last frame before the rows render. First call wins inside `metrics`.
    markFirstPaint();
  }

  async function loadMoreAlbums() {
    if (albumsLoading || albumsExhausted) return;
    albumsLoading = true;
    try {
      const next = await getAllAlbums(PAGE_SIZE, albumsOffset, untrack(() => albumSort));
      if (next.length === 0) {
        albumsExhausted = true;
      } else {
        const seen = new Set(albums.map((a) => a.id));
        const fresh = next.filter((a) => !seen.has(a.id));
        albums = [...albums, ...fresh];
        albumsOffset += next.length;
        if (next.length < PAGE_SIZE) albumsExhausted = true;
      }
    } catch (e: unknown) {
      console.error('Failed to load more albums:', sanitizeErrorMessage(e));
    } finally {
      albumsLoading = false;
    }
  }

  // Infinite scroll: load next album page when sentinel enters viewport
  $effect(() => {
    const el = albumsSentinel;
    if (!el || activeTab !== 'albums') return;
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) loadMoreAlbums();
      },
      { rootMargin: '400px' },
    );
    io.observe(el);
    return () => io.disconnect();
  });

  /** First artists page — also the retry path for a failed (re)load. */
  async function loadFirstArtistsPage() {
    const requestedFor = serverKey;
    // Claim synchronously, before the first await: the server-switch effect
    // and loadLibrary both consult this to avoid issuing the same request.
    artistsLoadedFor = requestedFor;
    artistsInitialLoading = true;
    try {
      const first = await getAllArtists(PAGE_SIZE, 0, untrack(() => artistSort));
      // Active server changed while this page was in flight — its rows are
      // another server's, and the switch effect owns the reload.
      if (requestedFor !== serverKey) return;
      artists = first;
      artistsOffset = first.length;
      artistsExhausted = first.length < PAGE_SIZE;
      artistsError = '';
    } catch (e: unknown) {
      if (requestedFor !== serverKey) return;
      artists = [];
      artistsOffset = 0;
      artistsExhausted = false;
      artistsError = 'Artists could not be loaded.';
      console.error('Failed to load artists:', sanitizeErrorMessage(e));
    } finally {
      if (requestedFor === serverKey) artistsInitialLoading = false;
    }
  }

  /** Drop every row and pagination marker for the current artists list. */
  function resetArtists() {
    artists = [];
    artistsOffset = 0;
    artistsExhausted = false;
    artistsError = '';
    artistsLoading = false;
  }

  async function loadMoreArtists() {
    if (artistsLoading || artistsExhausted) return;
    artistsLoading = true;
    artistsError = '';
    try {
      const next = await getAllArtists(PAGE_SIZE, artistsOffset, untrack(() => artistSort));
      if (next.length === 0) {
        artistsExhausted = true;
      } else {
        // Server-side data can shift between pages — never render a row twice.
        const seen = new Set(artists.map((a) => a.id));
        const fresh = next.filter((a) => !seen.has(a.id));
        artists = [...artists, ...fresh];
        artistsOffset += next.length;
        if (next.length < PAGE_SIZE) artistsExhausted = true;
      }
    } catch (e: unknown) {
      artistsError = 'Could not load more artists.';
      console.error('Failed to load more artists:', sanitizeErrorMessage(e));
    } finally {
      artistsLoading = false;
    }
  }

  // Infinite scroll for artists: same sentinel pattern as the albums tab.
  $effect(() => {
    const el = artistsSentinel;
    if (!el || activeTab !== 'artists') return;
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) loadMoreArtists();
      },
      { rootMargin: '400px' },
    );
    io.observe(el);
    return () => io.disconnect();
  });

  // Server switch (ADR-0003): rows are server_id-scoped in the backend, so the
  // previous server's artists must never stay on screen. Reset + reload here;
  // `artistsLoadedFor` keeps this effect and loadLibrary from both fetching
  // the same first page for one server.
  $effect(() => {
    const key = serverKey;
    if (!auth.isAuthenticated) {
      artistsLoadedFor = '';
      return;
    }
    if (key === artistsLoadedFor) return;
    resetArtists();
    void loadFirstArtistsPage();
  });

  async function loadStarred() {
    // Untracked for the same reason as loadFirstAlbumsPage: called from
    // loadLibrary's effect, so a tracked read would loop the whole load.
    const sorts = untrack(() => ({
      artists: starredArtistSort,
      albums: starredAlbumSort,
      tracks: starredTrackSort,
    }));
    try {
      // Light server reconcile (getStarred2) so external star changes show without full sync.
      // Non-fatal: backend keeps local stars if server unreachable.
      await refreshStarred();
      const starred = await getStarred(sorts);
      starredAlbums = starred.albums;
      starredArtists = starred.artists;
      starredTracks = starred.tracks;
    } catch (e: unknown) {
      console.error('Failed to load starred:', sanitizeErrorMessage(e));
      // Fall back to local-only starred state
      try {
        const starred = await getStarred(sorts);
        starredAlbums = starred.albums;
        starredArtists = starred.artists;
        starredTracks = starred.tracks;
      } catch {
        // leave previous state
      }
    }
  }

  async function sync() {
    isSyncing = true;
    syncError = '';
    try {
      await runSync({
        onSuccess: async () => {
          await loadFirstAlbumsPage();
          await loadFirstArtistsPage();
          await loadStarred();
          await loadPlayHistory();
        },
        onError: (msg) => {
          syncError = msg;
        },
      });
    } finally {
      isSyncing = false;
    }
  }
</script>

{#if !auth.isInitialized}
  <div class="min-h-screen flex items-center justify-center">
    <div class="spinner w-8 h-8" aria-hidden="true"></div>
  </div>
{:else if auth.isAuthenticated}
  <CommandPalette />
  <div class="min-h-full">
    <!-- Content -->
    <div class="px-4 sm:px-10 pt-6 sm:pt-8 pb-2">
      <header class="mb-7">
        <div class="flex flex-wrap items-center justify-between gap-3 mb-4">
          <div class="min-w-0">
            <h1 class="heading heading-1 heading-serif text-[var(--text-primary)]">
              {activeTab === 'albums'
                ? 'Albums'
                : activeTab === 'artists'
                  ? 'Artists'
                  : activeTab === 'starred'
                    ? 'Favorites'
                    : 'Listen Now'}
            </h1>
          </div>
          <div class="flex items-center gap-2 shrink-0">
            <a
              href="/library"
              class="hidden md:inline-flex btn btn-secondary px-3 py-1.5 text-xs no-underline touch-44 items-center"
              title="All collections: Playlists, Browse, Folders, Downloads, Queue"
            >
              Library
            </a>
            <button
              type="button"
              onclick={sync}
              disabled={isSyncing}
              aria-label="Sync library"
              class="btn btn-secondary px-3 py-1.5 text-xs touch-44 inline-flex items-center gap-1.5 rounded-full"
            >
              <RefreshCw size={14} class={isSyncing ? 'animate-spin' : ''} />
              <span class="hidden sm:inline">{isSyncing ? 'Syncing…' : 'Sync'}</span>
            </button>
            <a
              href="/settings"
              aria-label="Settings"
              class="md:hidden w-11 h-11 min-w-11 min-h-11 rounded-full bg-[var(--color-surface-2)] border border-[var(--border)] flex items-center justify-center text-[var(--text-primary)] no-underline btn-tactile"
            >
              <Settings size={17} aria-hidden="true" />
            </a>
          </div>
        </div>

        <div class="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)]">
          <div
            class="flex items-center gap-1 overflow-x-auto"
            role="tablist"
            aria-label="Home sections"
          >
            <button
              id="tab-discover"
              type="button"
              role="tab"
              aria-selected={activeTab === 'discover'}
              onclick={() => switchTab('discover')}
              class="px-3.5 py-2.5 text-sm font-medium border-b-2 transition-colors whitespace-nowrap touch-44 {activeTab ===
              'discover'
                ? 'border-[var(--accent)] text-[var(--text-primary)]'
                : 'border-transparent text-[var(--text-tertiary)] hover:text-[var(--text-primary)]'}"
            >
              Discover
            </button>
            <button
              id="tab-albums"
              type="button"
              role="tab"
              aria-selected={activeTab === 'albums'}
              onclick={() => switchTab('albums')}
              class="px-3.5 py-2.5 text-sm font-medium border-b-2 transition-colors whitespace-nowrap touch-44 {activeTab ===
              'albums'
                ? 'border-[var(--accent)] text-[var(--text-primary)]'
                : 'border-transparent text-[var(--text-tertiary)] hover:text-[var(--text-primary)]'}"
            >
              Albums
            </button>
            <button
              id="tab-artists"
              type="button"
              role="tab"
              aria-selected={activeTab === 'artists'}
              onclick={() => switchTab('artists')}
              class="px-3.5 py-2.5 text-sm font-medium border-b-2 transition-colors whitespace-nowrap touch-44 {activeTab ===
              'artists'
                ? 'border-[var(--accent)] text-[var(--text-primary)]'
                : 'border-transparent text-[var(--text-tertiary)] hover:text-[var(--text-primary)]'}"
            >
              Artists
            </button>
            <button
              id="tab-starred"
              type="button"
              role="tab"
              aria-selected={activeTab === 'starred'}
              onclick={() => switchTab('starred')}
              class="px-3.5 py-2.5 text-sm font-medium border-b-2 transition-colors whitespace-nowrap touch-44 {activeTab ===
              'starred'
                ? 'border-[var(--accent)] text-[var(--text-primary)]'
                : 'border-transparent text-[var(--text-tertiary)] hover:text-[var(--text-primary)]'}"
            >
              Favorites
            </button>
          </div>

          <nav
            aria-label="Library collections"
            class="hidden md:flex items-center gap-3 overflow-x-auto pb-1 text-xs"
          >
            <a
              href="/playlists"
              class="no-underline whitespace-nowrap text-[var(--text-tertiary)] hover:text-[var(--text-primary)] transition-colors"
            >
              Playlists
            </a>
            <a
              href="/genres"
              class="no-underline whitespace-nowrap text-[var(--text-tertiary)] hover:text-[var(--text-primary)] transition-colors"
            >
              Browse
            </a>
            <a
              href="/folders"
              class="no-underline whitespace-nowrap text-[var(--text-tertiary)] hover:text-[var(--text-primary)] transition-colors"
            >
              Folders
            </a>
            <a
              href="/downloads"
              class="no-underline whitespace-nowrap text-[var(--text-tertiary)] hover:text-[var(--text-primary)] transition-colors"
            >
              Downloads
            </a>
          </nav>
        </div>
      </header>

      {#if syncError}
        <div
          class="p-3 rounded-xl text-sm mb-6"
          style="background: var(--error-muted); border: var(--border-w) solid rgba(239, 68, 68, 0.2); color: var(--error-light);"
          role="alert"
        >
          {syncErrorDetail ?? 'Unable to update the library. Try again.'}
        </div>
      {/if}

      <!-- Once-only orientation (ticket 33): shown on the first arrival at a
           library that has content, then never again (the flag is written at
           show time, not on dismiss). -->
      {#if showOrientation && activeTab === 'discover'}
        <aside
          class="mb-6 p-5 relative motion-safe:animate-fade-in-up"
          style="background: var(--color-surface-2); border: var(--border-w) solid var(--border);"
          aria-label="Getting started"
        >
          <button
            type="button"
            onclick={dismissOrientation}
            aria-label="Dismiss getting started"
            class="absolute right-2 top-2 w-9 h-9 flex items-center justify-center rounded-full transition-colors duration-fast hover:text-white"
            style="color: var(--text-tertiary);"
          >
            <X size={16} />
          </button>
          <h2 class="heading heading-3 heading-serif mb-1.5" style="color: var(--text-primary);">
            Your library is ready.
          </h2>
          <p class="text-sm mb-3" style="color: var(--text-tertiary);">Three good first moves:</p>
          <ul class="flex flex-wrap gap-2">
            <li>
              <a
                href="/search"
                class="btn btn-secondary px-4 py-2 rounded-full text-sm font-medium hover:scale-[1.02] active:scale-[0.98] touch-44 no-underline"
                >Try search.</a
              >
            </li>
            <li>
              <a
                href="/?tab=albums"
                class="btn btn-secondary px-4 py-2 rounded-full text-sm font-medium hover:scale-[1.02] active:scale-[0.98] touch-44 no-underline"
                >Start an album.</a
              >
            </li>
            <li>
              <a
                href="/settings"
                class="btn btn-secondary px-4 py-2 rounded-full text-sm font-medium hover:scale-[1.02] active:scale-[0.98] touch-44 no-underline"
                >Enable offline downloads.</a
              >
            </li>
          </ul>
        </aside>
      {/if}

      {#if isSyncing && albums.length === 0}
        <div role="status" aria-busy="true" aria-label="Syncing library">
          <p class="text-sm mb-6" style="color: var(--text-tertiary);">
            {syncProgressText || 'Syncing your library...'}
          </p>
          <div class="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-5 gap-6">
            {#each Array.from({ length: 6 }) as _, i (i)}
              <div class="flex flex-col gap-2.5">
                <Skeleton
                  width="100%"
                  height="auto"
                  radius="var(--album-card-radius)"
                  class="aspect-square"
                />
                <Skeleton width="70%" height="0.85rem" />
                <Skeleton width="50%" height="0.7rem" />
              </div>
            {/each}
          </div>
          <span class="sr-only">{syncProgressText || 'Syncing your library...'}</span>
        </div>
      {:else if activeTab === 'discover'}
        <div id="tab-panel-discover">
          {#if albums.length === 0}
            <EmptyState
              icon={Disc3}
              title="Your library is empty"
              description="Sync once and your music is here, ready to play."
              action={{ label: 'Sync library', onclick: sync }}
            />
          {:else}
            <ContinueListeningCard {playHistory} />

            <LocalDiscovery {albums} {starredTracks} {playHistory} />

            <!-- Recently Added — local `created` order, date on cards -->
            <section class="mb-10 animate-fade-in">
              <SectionHeader
                title="Recently Added"
                count={albums.length}
                action="See All"
                onaction={() => switchTab('albums')}
              />
              <div
                class="flex overflow-x-auto snap-x snap-mandatory gap-4 scrollbar-hide -mx-4 px-4 pb-2 md:mx-0 md:px-0 md:pb-0 md:grid md:grid-cols-3 desktop:grid-cols-5 md:gap-6 md:overflow-visible"
              >
                {#each albums.slice(0, 6) as album, i (album.id)}
                  <div class="w-40 shrink-0 snap-start md:w-auto animate-fade-in-up stagger-{i + 1}">
                    <AlbumCard {album} showDate />
                  </div>
                {/each}
              </div>
            </section>

            <!-- Listening History — LOCAL play counts (ticket 17). -->
            <section class="animate-fade-in" aria-label="Listening History">
              <SectionHeader title="Listening History" count={playHistory.length} />
              {#if playHistory.length === 0}
                <!-- Was a one-off dashed box: a third visual dialect for the
                     same idea, and silent to assistive tech like the others.
                     The section density of the shared component keeps it a
                     quiet note — the same note every other section makes. -->
                <EmptyState
                  size="section"
                  icon={History}
                  title="Nothing played yet"
                  description="Plays show up here as you listen."
                />
              {:else}
                <ul class="space-y-0.5" role="list">
                  {#each playHistory as row (row.id)}
                    {@const coverUrl = getCoverArtUrl(auth, row.cover_art, '60')}
                    <li
                      class="flex items-center gap-3 p-2 rounded-lg transition-colors hover:bg-[var(--track-row-bg-hover)]"
                    >
                      <Artwork
                        src={coverUrl}
                        alt=""
                        letterFallback={row.title[0]?.toUpperCase()}
                        fadeIn={false}
                        className="w-10 h-10 rounded-lg shrink-0"
                      />
                      <div class="flex-1 min-w-0">
                        <p class="text-sm truncate" style="color: var(--text-primary);">
                          {row.title}
                        </p>
                        <p class="text-xs truncate" style="color: var(--text-tertiary);">
                          {row.artist || row.album || ''}
                        </p>
                      </div>
                      <span class="meta shrink-0 hidden sm:block" style="color: var(--text-muted);">
                        {formatPlayedWhen(row.last_played_at)}
                      </span>
                      <span class="meta shrink-0" style="color: var(--text-muted);">
                        {row.play_count > 1 ? `${row.play_count} plays` : '1 play'}
                      </span>
                      <button
                        onclick={() => playHistoryRow(row)}
                        class="p-2 rounded-full transition-colors hover:bg-[var(--track-row-bg-hover)] touch-44"
                        style="color: var(--text-tertiary);"
                        aria-label="Play {row.title}"
                      >
                        <Play size={14} />
                      </button>
                    </li>
                  {/each}
                </ul>
              {/if}
            </section>

            <!-- Artists from your library (alphabetical/local order, not ranked) -->
            {#if artists.length > 0}
              <section class="mb-10 animate-fade-in">
                <SectionHeader
                  title="Artists"
                  count={artists.length}
                  action="See All"
                  onaction={() => switchTab('artists')}
                />
                <div
                  class="flex overflow-x-auto snap-x snap-mandatory gap-4 scrollbar-hide -mx-4 px-4 pb-2 md:mx-0 md:px-0 md:pb-0 md:grid md:grid-cols-3 desktop:grid-cols-5 md:gap-6 md:overflow-visible"
                >
                  {#each artists.slice(0, 6) as artist (artist.id)}
                    {@const coverUrl = getCoverArtUrl(auth, artist.cover_art, '300')}
                    <a
                      href="/artist/{artist.id}"
                      class="w-36 shrink-0 snap-start md:w-auto group relative block rounded-[var(--album-card-radius)] overflow-hidden transition-colors duration-base no-underline border border-[color:var(--album-card-border)] hover:border-[color:var(--album-card-border-hover)]"
                      style="background: var(--color-surface-2);"
                    >
                      <div class="aspect-square relative overflow-hidden">
                        <Artwork
                          src={coverUrl}
                          alt={artist.name}
                          letterFallback={artist.name[0]?.toUpperCase()}
                          fadeIn={false}
                          className="w-full h-full transition-transform duration-slow group-hover:scale-[1.04]"
                        />
                      </div>
                      <div class="p-3">
                        <p
                          class="text-sm font-semibold truncate"
                          style="color: var(--text-primary);"
                        >
                          {artist.name}
                        </p>
                        {#if artist.album_count}
                          <p class="meta mt-0.5" style="color: var(--text-tertiary);">
                            {artist.album_count}
                            {artist.album_count === 1 ? 'album' : 'albums'}
                          </p>
                        {/if}
                      </div>
                    </a>
                  {/each}
                </div>
              </section>
            {/if}

            <!-- Favorite albums shelf -->
            {#if starredAlbums.length > 0}
              <section class="mb-10 animate-fade-in">
                <SectionHeader
                  title="Favorites"
                  count={starredAlbums.length}
                  action="See All"
                  onaction={() => switchTab('starred')}
                />
                <div
                  class="flex overflow-x-auto snap-x snap-mandatory gap-4 scrollbar-hide -mx-4 px-4 pb-2 md:mx-0 md:px-0 md:pb-0 md:grid md:grid-cols-3 desktop:grid-cols-5 md:gap-6 md:overflow-visible"
                >
                  {#each starredAlbums.slice(0, 6) as album (album.id)}
                    <div class="w-40 shrink-0 snap-start md:w-auto">
                      <AlbumCard {album} />
                    </div>
                  {/each}
                </div>
              </section>
            {/if}

            <!-- Favorite tracks list -->
            {#if starredTracks.length > 0}
              <section class="mb-10 animate-fade-in">
                <SectionHeader
                  title="Favorite Songs"
                  count={starredTracks.length}
                  action="See All"
                  onaction={() => switchTab('starred')}
                />
                <div class="rounded-xl overflow-hidden" style="background: var(--color-surface-2);">
                  {#each starredTracks.slice(0, 5) as track, i (track.id)}
                    <TrackRowComponent {track} index={i} queue={starredTracks} />
                  {/each}
                </div>
              </section>
            {/if}
          {/if}
        </div>
      {:else if activeTab === 'albums'}
        <div id="tab-panel-albums">
          {#if albums.length === 0}
            <EmptyState
              icon={Disc3}
              title="No albums found"
              description="Sync once and your albums land here."
              action={{ label: 'Sync library', onclick: sync }}
            />
          {:else}
            <div class="mb-4 flex flex-wrap items-center justify-end gap-3">
              <FilterControl
                options={genreFilterOptions}
                value={albumGenreFilter}
                label="Genre"
                onchange={onAlbumGenreFilter}
              />
              <SortControl
                options={ALBUM_SORT_OPTIONS}
                value={albumSort.key}
                direction={albumSort.dir}
                label="Sort albums"
                defaultValue={ALBUM_SORT_DEFAULT.key}
                defaultDirection={ALBUM_SORT_DEFAULT.dir}
                disabled={isSyncing}
                onchange={onAlbumSort}
              />
            </div>
            {#if visibleAlbums.length === 0}
              <EmptyState
                icon={Disc3}
                title="No albums match this filter"
                description="No loaded albums have the genre “{albumGenreFilter}”."
                action={{ label: 'Clear filter', onclick: () => onAlbumGenreFilter('') }}
              />
            {:else}
              {#snippet albumsTabCard(album: AlbumRow, i: number)}
                <div class="animate-fade-in-up" style="animation-delay: {Math.min(i * 20, 300)}ms;">
                  <AlbumCard {album} />
                </div>
              {/snippet}
              <VirtualList
                items={visibleAlbums}
                ariaLabel="Albums"
                gridClass="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-5 gap-6"
                columns={6}
                itemHeight={260}
                gap={20}
                row={albumsTabCard}
              />
              {#if !albumsExhausted}
                <div
                  bind:this={albumsSentinel}
                  class="h-px w-full"
                  role="presentation"
                  aria-hidden="true"
                ></div>
                {#if albumsLoading}
                  <div class="flex justify-center py-6" role="status" aria-live="polite">
                    <div class="spinner w-6 h-6"></div>
                    <span class="sr-only">Loading more albums…</span>
                  </div>
                {/if}
              {/if}
            {/if}
          {/if}
        </div>
      {:else if activeTab === 'artists'}
        <div id="tab-panel-artists">
          {#if artists.length === 0}
            {#if artistsInitialLoading}
              <div role="status" aria-busy="true" aria-label="Loading artists">
                <div class="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-5 gap-6">
                  {#each Array.from({ length: 6 }) as _, i (i)}
                    <div class="flex flex-col gap-2.5">
                      <Skeleton
                        width="100%"
                        height="auto"
                        radius="var(--album-card-radius)"
                        class="aspect-square"
                      />
                      <Skeleton width="70%" height="0.85rem" />
                      <Skeleton width="50%" height="0.7rem" />
                    </div>
                  {/each}
                </div>
                <span class="sr-only">Loading artists...</span>
              </div>
            {:else if artistsError}
              <EmptyState
                icon={Users}
                title="Artists could not be loaded"
                description={artistsError}
                action={{ label: 'Retry', onclick: loadFirstArtistsPage }}
              />
            {:else}
              <EmptyState
                icon={Users}
                title="No artists found"
                description="Sync once and your artists land here."
                action={{ label: 'Sync library', onclick: sync }}
              />
            {/if}
          {:else}
            <div class="mb-4 flex flex-wrap items-center justify-end gap-3">
              <SortControl
                options={ARTIST_SORT_OPTIONS}
                value={artistSort.key}
                direction={artistSort.dir}
                label="Sort artists"
                defaultValue={ARTIST_SORT_DEFAULT.key}
                defaultDirection={ARTIST_SORT_DEFAULT.dir}
                disabled={artistsInitialLoading}
                onchange={onArtistSort}
              />
            </div>
            {#snippet artistsTabCard(artist: ArtistRowData)}
              {@const coverUrl = getCoverArtUrl(auth, artist.cover_art, '300')}
              <a
                href="/artist/{artist.id}"
                class="group relative block rounded-[var(--album-card-radius)] overflow-hidden transition-colors duration-base no-underline border border-[color:var(--album-card-border)] hover:border-[color:var(--album-card-border-hover)]"
                style="background: var(--color-surface-2);"
              >
                <div class="aspect-square relative">
                  <Artwork
                    src={coverUrl}
                    alt={artist.name}
                    letterFallback={artist.name[0]?.toUpperCase()}
                    fadeIn={false}
                    className="w-full h-full"
                  />
                </div>
                <div class="p-3">
                  <p class="text-sm font-semibold truncate" style="color: var(--text-primary);">
                    {artist.name}
                  </p>
                  {#if artist.album_count}
                    <p class="meta mt-0.5" style="color: var(--text-tertiary);">
                      {artist.album_count}
                      {artist.album_count === 1 ? 'album' : 'albums'}
                    </p>
                  {/if}
                </div>
              </a>
            {/snippet}
            <!-- overscan 8: grid windows step in whole lines (5 cards each), so a
                 fully-loaded page still fits the window before layout measurement. -->
            <VirtualList
              items={artists}
              ariaLabel="Artists"
              gridClass="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-5 gap-6"
              columns={5}
              itemHeight={260}
              gap={20}
              overscan={8}
              row={artistsTabCard}
            />
            {#if artistsError}
              <div
                class="mt-6 flex items-center justify-between gap-4 p-3 rounded-xl text-sm"
                style="background: var(--error-muted); border: var(--border-w) solid rgba(239, 68, 68, 0.2); color: var(--error-light);"
                role="alert"
              >
                <span>{artistsError}</span>
                <button
                  type="button"
                  onclick={loadMoreArtists}
                  class="text-sm font-semibold underline hover:opacity-80 transition-opacity cursor-pointer touch-44"
                >
                  Retry
                </button>
              </div>
            {/if}
            {#if !artistsExhausted}
              <div
                bind:this={artistsSentinel}
                class="h-px w-full"
                role="presentation"
                aria-hidden="true"
              ></div>
              {#if artistsLoading}
                <div class="flex justify-center py-6" role="status" aria-live="polite">
                  <div class="spinner w-6 h-6"></div>
                  <span class="sr-only">Loading more artists…</span>
                </div>
              {/if}
            {/if}
          {/if}
        </div>
      {:else if activeTab === 'starred'}
        <div id="tab-panel-starred">
          {#if starredAlbums.length === 0 && starredArtists.length === 0 && starredTracks.length === 0}
            <EmptyState
              icon={Heart}
              title="No favorites yet"
              description="Tap the heart on any album, artist, or track to add it to Favorites."
              action={{ label: 'Browse library', href: '/?tab=albums' }}
            />
          {:else}
            {#if starredAlbums.length > 0}
              <section class="mb-10">
                <SectionHeader title="Favorite Albums" count={starredAlbums.length} />
                <div class="mb-4 flex flex-wrap items-center justify-end gap-3">
                  <SortControl
                    options={STARRED_ALBUM_SORT_OPTIONS}
                    value={starredAlbumSort.key}
                    direction={starredAlbumSort.dir}
                    label="Sort favorite albums"
                    defaultValue={STARRED_ALBUM_SORT_DEFAULT.key}
                    defaultDirection={STARRED_ALBUM_SORT_DEFAULT.dir}
                    onchange={onStarredAlbumSort}
                  />
                </div>
                {#snippet starredAlbumCard(album: AlbumRow)}
                  <AlbumCard {album} />
                {/snippet}
                <VirtualList
                  items={starredAlbums}
                  ariaLabel="Favorite albums"
                  gridClass="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-5 gap-6"
                  columns={6}
                  itemHeight={260}
                  gap={20}
                  row={starredAlbumCard}
                />
              </section>
            {/if}

            {#if starredArtists.length > 0}
              <section class="mb-10">
                <SectionHeader title="Favorite Artists" count={starredArtists.length} />
                <div class="mb-4 flex flex-wrap items-center justify-end gap-3">
                  <SortControl
                    options={STARRED_ARTIST_SORT_OPTIONS}
                    value={starredArtistSort.key}
                    direction={starredArtistSort.dir}
                    label="Sort favorite artists"
                    defaultValue={STARRED_ARTIST_SORT_DEFAULT.key}
                    defaultDirection={STARRED_ARTIST_SORT_DEFAULT.dir}
                    onchange={onStarredArtistSort}
                  />
                </div>
                {#snippet starredArtistCard(artist: ArtistRowData)}
                  {@const coverUrl = getCoverArtUrl(auth, artist.cover_art, '300')}
                  <a
                    href="/artist/{artist.id}"
                    class="group relative block rounded-[var(--album-card-radius)] overflow-hidden transition-colors duration-base no-underline border border-[color:var(--album-card-border)] hover:border-[color:var(--album-card-border-hover)]"
                    style="background: var(--color-surface-2);"
                  >
                    <div class="aspect-square relative">
                      <Artwork
                        src={coverUrl}
                        alt={artist.name}
                        letterFallback={artist.name[0]?.toUpperCase()}
                        fadeIn={false}
                        className="w-full h-full"
                      />
                    </div>
                    <div class="p-3">
                      <p
                        class="text-sm font-semibold truncate"
                        style="color: var(--text-primary);"
                      >
                        {artist.name}
                      </p>
                    </div>
                  </a>
                {/snippet}
                <VirtualList
                  items={starredArtists}
                  ariaLabel="Favorite artists"
                  gridClass="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-5 gap-6"
                  columns={5}
                  itemHeight={260}
                  gap={20}
                  row={starredArtistCard}
                />
              </section>
            {/if}

            {#if starredTracks.length > 0}
              <section class="mb-10">
                <SectionHeader title="Favorite Tracks" count={starredTracks.length} />
                <div class="mb-4 flex flex-wrap items-center justify-end gap-3">
                  <SortControl
                    options={TRACK_SORT_OPTIONS}
                    value={starredTrackSort.key}
                    direction={starredTrackSort.dir}
                    label="Sort favorite tracks"
                    defaultValue={TRACK_SORT_DEFAULT.key}
                    defaultDirection={TRACK_SORT_DEFAULT.dir}
                    onchange={onStarredTrackSort}
                  />
                </div>
                {#snippet starredTrackRow(track: TrackRow, i: number)}
                  <TrackRowComponent {track} index={i} queue={starredTracks} />
                {/snippet}
                <div class="rounded-xl overflow-hidden" style="background: var(--color-surface-2);">
                  <VirtualList
                    items={starredTracks}
                    ariaLabel="Favorite tracks"
                    gap={0}
                    row={starredTrackRow}
                  />
                </div>
              </section>
            {/if}
          {/if}
        </div>
      {/if}
    </div>
  </div>
{:else}
  <!-- Signed out: marketing landing lives at `/`, auth lives at `/login`. -->
  <Landing />
{/if}
