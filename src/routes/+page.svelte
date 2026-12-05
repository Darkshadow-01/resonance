<script lang="ts">
  import { untrack } from 'svelte';
  import { auth } from '$lib/stores/auth.svelte';
  import { runSync, onSyncProgress } from '$lib/services/sync';
  import { refreshStarred } from '$lib/services/star';
  import {
    getAllAlbums,
    getAllArtists,
    getStarred,
    getDiscoverPicks,
    getAlbumListRemote,
    getRecentlyPlayed,
  } from '$lib/services/queries';
  import { reconcilePlayStats } from '$lib/services/play_stats';
  import { markFirstPaint } from '$lib/services/metrics';
  import type { AlbumRow, ArtistRow as ArtistRowData, PlayedTrackRow, TrackRow } from '$lib/services/types';
  import AlbumCard from '$lib/components/Library/AlbumCard.svelte';
  import TrackRowComponent from '$lib/components/Library/TrackRow.svelte';
  import VirtualList from '$lib/components/Library/VirtualList.svelte';
  import {
    RefreshCw,
    Heart,
    Sparkles,
    Disc3,
    Users,
    X,
    Play,
    Shuffle,
    History,
  } from '@lucide/svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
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
  import { getTopSongs, getRandomSongs, getNowPlaying } from '$lib/services/discovery';
  import type { NowPlayingEntry } from '$lib/services/discovery';
  import { toast } from '$lib/stores/toast.svelte';

  const PAGE_SIZE = 60;

  let albums: AlbumRow[] = $state([]);
  let artists: ArtistRowData[] = $state([]);
  let starredAlbums: AlbumRow[] = $state([]);
  let starredArtists: ArtistRowData[] = $state([]);
  let starredTracks: TrackRow[] = $state([]);
  let randomAlbums: AlbumRow[] = $state([]);
  let recentPlays: AlbumRow[] = $state([]);
  let frequentPlays: AlbumRow[] = $state([]);
  /** Ticket 17 — local play history (offline-capable; newest first). */
  let playHistory: PlayedTrackRow[] = $state([]);
  let isSyncing = $state(false);
  let syncProgressText = $state('');
  let syncError = $state('');

  // --- Ticket 34 — server-backed discovery surfaces ---------------------
  /** Artist top songs: only set from a real `source: 'server'` answer. */
  let topSongs: TrackRow[] = $state([]);
  let topSongsArtist = $state('');
  /** Server-wide now-playing snapshot; hidden unless the server answered. */
  let listeningNow: NowPlayingEntry[] = $state([]);
  let isShuffling = $state(false);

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

  /**
   * Tablist keyboard model (WAI-ARIA APG): the strip is a single tab stop —
   * roving `tabindex` puts 0 on the selected tab and -1 on the rest — so the
   * arrows have to do the moving. Activation follows focus (the APG's
   * automatic activation), which keeps `aria-selected`, the panel and the URL
   * in sync from one keystroke. Left/Right wrap, Home/End jump to the ends.
   */
  function tabKeydown(e: KeyboardEvent) {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight' && e.key !== 'Home' && e.key !== 'End') {
      return;
    }
    const from = e.currentTarget as HTMLButtonElement;
    const list = from.closest('[role="tablist"]');
    const tabs = list ? [...list.querySelectorAll<HTMLButtonElement>('[role="tab"]')] : [];
    const index = tabs.indexOf(from);
    if (index < 0) return;
    // The strip scrolls horizontally: without this the container would scroll
    // the selection away from the tab that just took focus.
    e.preventDefault();
    const to =
      e.key === 'Home'
        ? 0
        : e.key === 'End'
          ? tabs.length - 1
          : (index + (e.key === 'ArrowRight' ? 1 : -1) + tabs.length) % tabs.length;
    const next = tabs[to];
    if (!next) return;
    next.focus();
    const id = next.dataset.tab as typeof activeTab | undefined;
    if (id && id !== activeTab) switchTab(id);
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

      try {
        randomAlbums = await getDiscoverPicks();
      } catch {
        // Discover unavailable — hide shelf rather than mislabel non-random picks.
        randomAlbums = [];
      }
      await loadServerShelves();
      await loadPlayHistory();
      await loadDiscoveryShelves();

      if (albums.length === 0 && artists.length === 0) {
        await sync();
      }
    } catch (e: unknown) {
      console.error('Failed to load library:', sanitizeErrorMessage(e));
    }
  }

  /** Server-backed play-history shelves; non-fatal when offline. */
  async function loadServerShelves() {
    recentPlays = await getAlbumListRemote('recent', 6).catch(() => []);
    frequentPlays = await getAlbumListRemote('frequent', 6).catch(() => []);
  }

  /**
   * Ticket 34 — the two server-backed discovery shelves (top songs +
   * listening now). Both hide themselves unless the server really answered
   * (`source: 'server'`): an unsupported endpoint or a failed command leaves
   * the shelf out entirely rather than faking rows or surfacing an error on
   * Home. Top songs is seeded from the newest play, falling back to the
   * newest album's artist; with no artist there is nothing to ask for.
   */
  async function loadDiscoveryShelves() {
    topSongs = [];
    topSongsArtist = '';
    listeningNow = [];
    const artist = playHistory[0]?.artist ?? albums[0]?.artist ?? null;
    if (!artist) return;
    try {
      const top = await getTopSongs(artist, 10);
      if (top.source === 'server' && top.tracks.length > 0) {
        topSongs = top.tracks;
        topSongsArtist = artist;
      }
    } catch {
      // Hidden shelf — server offline / command failed.
    }
    try {
      const now = await getNowPlaying();
      if (now.source === 'server') listeningNow = now.entries;
    } catch {
      // Hidden shelf.
    }
  }

  /**
   * Ticket 34 — "Shuffle something": a fresh queue from `getRandomSongs`,
   * which already degrades server → local Fisher–Yates sample. The toast
   * names the provenance it actually got (`Server` vs `Local shuffle`), an
   * empty answer is a friendly no-op, and a total failure gets a sanitized
   * message — never a crash.
   */
  async function shuffleSomething() {
    if (isShuffling) return;
    isShuffling = true;
    try {
      const random = await getRandomSongs(10);
      const first = random.tracks[0];
      if (!first) {
        toast.showToast({
          type: 'info',
          title: 'Shuffle something',
          message: 'Nothing to shuffle yet \u2014 sync your library first.',
        });
        return;
      }
      player.playTrack(first, random.tracks);
      toast.showToast({
        type: 'success',
        title: 'Shuffle something',
        message:
          random.source === 'server'
            ? `Playing ${random.tracks.length} random tracks \u00b7 Server`
            : `Playing ${random.tracks.length} random tracks \u00b7 Local shuffle`,
      });
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Shuffle failed',
        message: sanitizeErrorMessage(e, 'Could not fetch random tracks'),
      });
    } finally {
      isShuffling = false;
    }
  }

  /** Now-playing entry \u2192 playable queue row (same shape as `playedToTrack`). */
  function entryToTrack(entry: NowPlayingEntry): TrackRow {
    return {
      id: entry.id,
      title: entry.title,
      album: entry.album,
      artist: entry.artist,
      track: null,
      year: null,
      genre: null,
      cover_art: entry.cover_art,
      size: null,
      duration: entry.duration,
      bit_rate: null,
      path: null,
      album_id: null,
      artist_id: null,
      starred: null,
    };
  }

  /** Play a now-playing entry with the whole snapshot as its queue. */
  function playNowPlaying(entry: NowPlayingEntry) {
    const queue = listeningNow.map(entryToTrack);
    const start = queue.find((t) => t.id === entry.id) ?? queue[0];
    if (start) void player.playTrack(start, queue);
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
          try {
            randomAlbums = await getDiscoverPicks();
          } catch {
            randomAlbums = [];
          }
          await loadServerShelves();
          await loadDiscoveryShelves();
        },
        onError: (msg) => {
          syncError = msg;
        },
      });
    } finally {
      isSyncing = false;
    }
  }

  function getGreeting() {
    const h = new Date().getHours();
    if (h < 12) return 'Good morning';
    if (h < 18) return 'Good afternoon';
    return 'Good evening';
  }

  // Doc hero eyebrow ("TUESDAY · 21:04"): the real clock above the greeting.
  function dateEyebrow() {
    const now = new Date();
    const day = now.toLocaleDateString('en-GB', { weekday: 'long' }).toUpperCase();
    const time = now.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
    return `${day} · ${time}`;
  }
</script>

{#if !auth.isInitialized}
  <div class="min-h-screen flex items-center justify-center">
    <div class="spinner w-8 h-8" aria-hidden="true"></div>
  </div>
{:else if auth.isAuthenticated}
  <CommandPalette />
  <div class="min-h-full">
    <!-- Header -->
    <!-- `top` (inline) = same env() as `#main-content`'s padding-top: a sticky
         child sticks to the scrollport edge, above the scroller's padding, so
         it would otherwise slide under the status bar on an edge-to-edge
         WebView (0px — i.e. `top-0` — everywhere else).
         `glass` (ADR-0008 addendum): the header is a sticky child of the
         scroller, so shelf rows scroll beneath it — measured pinned with a live
         backdrop, which is the property the allow-list names. The opaque
         `background` is deleted, not repainted: `.glass` owns the fill now
         (surface-1 @ 0.82 with blur; solid `--glass-bg-solid` where the engine
         has no `backdrop-filter`). -->
    <header class="glass sticky top-0 z-30" style="top: env(safe-area-inset-top, 0);">
      <div class="flex items-center justify-between px-4 sm:px-10 py-4">
        <div class="flex flex-col gap-1">
          <p class="eyebrow" style="color: var(--text-muted);">{dateEyebrow()}</p>
          <h1 class="heading heading-1 heading-serif">
            {getGreeting()}.
          </h1>
        </div>
        <div class="flex items-center gap-2">
          <!-- aria-label: below `sm` the visible text is `hidden`, leaving an
               icon-only button with no accessible name (and the `.btn-sm`
               halo gives it a full-size tap target). -->
          <button
            onclick={sync}
            disabled={isSyncing}
            class="btn btn-secondary btn-sm"
            aria-label="Sync library"
          >
            <RefreshCw size={13} class={isSyncing ? 'animate-spin' : ''} />
            <span class="hidden sm:inline"
              >{isSyncing ? syncProgressText || 'Syncing' : 'Sync'}</span
            >
          </button>
          <!-- Ticket 34 — "Shuffle something": one tap, a fresh labelled queue. -->
          <button
            type="button"
            onclick={() => void shuffleSomething()}
            disabled={isShuffling}
            class="btn btn-secondary btn-sm"
            aria-label="Shuffle something"
          >
            <Shuffle size={13} />
            <span class="hidden sm:inline">Shuffle something</span>
          </button>
        </div>
      </div>

      <!-- Tabs — `min-h-11` (real 44px) rather than a `.touch-44` halo: the
           strip is `overflow-x-auto`, which makes the block a scroll container
           on both axes, so an overlay taller than the box would be clipped and
           the target would never reach 44px. -->
      <div
        class="flex items-center gap-1 px-4 sm:px-10 pb-3 overflow-x-auto scrollbar-hide"
        role="tablist"
        aria-label="Browse library"
      >
        {#each [{ id: 'discover', label: 'Home', icon: Sparkles }, { id: 'albums', label: 'Albums', icon: Disc3 }, { id: 'artists', label: 'Artists', icon: Users }, { id: 'starred', label: 'Favorites', icon: Heart }] as tab (tab.id)}
          <button
            role="tab"
            aria-selected={activeTab === tab.id}
            aria-controls={activeTab === tab.id ? `tab-panel-${tab.id}` : undefined}
            id="tab-{tab.id}"
            data-tab={tab.id}
            tabindex={activeTab === tab.id ? 0 : -1}
            onclick={() => switchTab(tab.id as typeof activeTab)}
            onkeydown={tabKeydown}
            class="flex items-center gap-1.5 text-sm font-medium px-3 py-1.5 min-h-11 rounded-full whitespace-nowrap btn-tactile"
            style={activeTab === tab.id
              ? 'background: var(--accent-tint); color: var(--accent); border: var(--border-w) solid var(--accent-tint-border);'
              : 'color: var(--text-tertiary); border: var(--border-w) solid transparent;'}
          >
            <tab.icon size={14} />
            {tab.label}
          </button>
        {/each}
      </div>
    </header>

    <!-- Content -->
    <div class="px-4 sm:px-10 py-4 sm:py-6">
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
        <div id="tab-panel-discover" role="tabpanel" aria-labelledby="tab-discover">
          {#if albums.length === 0}
            <EmptyState
              icon={Disc3}
              title="Your library is empty"
              description="Sync once and your music is here, ready to play."
              action={{ label: 'Sync library', onclick: sync }}
            />
          {:else}
            <!-- Recently Added — local `created` order, date on cards -->
            <section class="mb-10 animate-fade-in">
              <SectionHeader
                title="Recently Added"
                count={albums.length}
                action="See All"
                onaction={() => switchTab('albums')}
              />
              <div class="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-5 gap-6">
                {#each albums.slice(0, 6) as album, i (album.id)}
                  <div class="animate-fade-in-up stagger-{i + 1}">
                    <AlbumCard {album} showDate />
                  </div>
                {/each}
              </div>
            </section>

            <!-- Recently Played — server getAlbumList2 type=recent -->
            {#if recentPlays.length > 0}
              <section class="mb-10 animate-fade-in">
                <SectionHeader title="Recently Played" count={recentPlays.length} />
                <div class="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-5 gap-6">
                  {#each recentPlays as album, i (album.id)}
                    <div class="animate-fade-in-up stagger-{Math.min(i + 1, 8)}">
                      <AlbumCard {album} />
                    </div>
                  {/each}
                </div>
              </section>
            {/if}

            <!-- Most Played — server getAlbumList2 type=frequent -->
            {#if frequentPlays.length > 0}
              <section class="mb-10 animate-fade-in">
                <SectionHeader title="Most Played" count={frequentPlays.length} />
                <div class="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-5 gap-6">
                  {#each frequentPlays as album, i (album.id)}
                    <div class="animate-fade-in-up stagger-{Math.min(i + 1, 8)}">
                      <AlbumCard {album} />
                    </div>
                  {/each}
                </div>
              </section>
            {/if}

            <!-- Top Songs — server getTopSongs, seeded from the newest play
                 (ticket 34). Hidden unless the server answered: no seeded
                 artist or an unsupported endpoint simply means no shelf. -->
            {#if topSongs.length > 0}
              <section class="mb-10 animate-fade-in" aria-label="Top songs">
                <SectionHeader title="Top Songs" count={topSongs.length} badge="server" />
                <p class="meta mb-3" style="color: var(--text-tertiary);">
                  Most played by {topSongsArtist} on your server
                </p>
                <div class="rounded-xl overflow-hidden" style="background: var(--color-surface-2);">
                  {#each topSongs as track, i (track.id)}
                    <TrackRowComponent {track} index={i} queue={topSongs} />
                  {/each}
                </div>
              </section>
            {/if}

            <!-- Listening Now — server getNowPlaying (ticket 34): pure
                 presence, so it only renders from a real server answer. -->
            {#if listeningNow.length > 0}
              <section class="mb-10 animate-fade-in" aria-label="Listening now">
                <SectionHeader title="Listening Now" count={listeningNow.length} badge="server" />
                <ul class="space-y-0.5" role="list">
                  {#each listeningNow as entry (entry.id)}
                    {@const entryCover = getCoverArtUrl(auth, entry.cover_art, '60')}
                    <li
                      class="flex items-center gap-3 p-2 rounded-lg transition-colors hover:bg-[var(--track-row-bg-hover)]"
                    >
                      <Artwork
                        src={entryCover}
                        alt=""
                        letterFallback={entry.title[0]?.toUpperCase()}
                        fadeIn={false}
                        className="w-10 h-10 rounded-lg shrink-0"
                      />
                      <div class="flex-1 min-w-0">
                        <p class="text-sm truncate" style="color: var(--text-primary);">
                          {entry.title}
                        </p>
                        <p class="text-xs truncate" style="color: var(--text-tertiary);">
                          {entry.artist || entry.album || ''}
                        </p>
                      </div>
                      {#if entry.username || entry.player_name}
                        <span class="meta shrink-0 hidden sm:block" style="color: var(--text-muted);">
                          {[entry.username, entry.player_name].filter(Boolean).join('\u00b7')}
                        </span>
                      {/if}
                      <button
                        onclick={() => playNowPlaying(entry)}
                        class="p-2 rounded-full transition-colors hover:bg-[var(--track-row-bg-hover)] touch-44"
                        style="color: var(--text-tertiary);"
                        aria-label="Play {entry.title}"
                      >
                        <Play size={14} />
                      </button>
                    </li>
                  {/each}
                </ul>
              </section>
            {/if}

            <!-- Listening History — LOCAL play counts (ticket 17). Unlike the
                 server shelves above it reads the local table, so it renders
                 offline and reflects what THIS device played. -->
            <section class="mb-10 animate-fade-in" aria-label="Listening History">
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

            <!-- Random albums from your library (not personalized) -->
            {#if randomAlbums.length > 0}
              <section class="mb-10 animate-fade-in">
                <SectionHeader title="Random From Your Library" count={randomAlbums.length} />
                <div class="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-5 gap-6">
                  {#each randomAlbums as album, i (album.id)}
                    <div class="animate-fade-in-up stagger-{Math.min(i + 1, 8)}">
                      <AlbumCard {album} />
                    </div>
                  {/each}
                </div>
              </section>
            {/if}

            <!-- Artists from your library (alphabetical/local order, not ranked) -->
            {#if artists.length > 0}
              <section class="mb-10 animate-fade-in">
                <SectionHeader
                  title="Artists"
                  count={artists.length}
                  action="See All"
                  onaction={() => switchTab('artists')}
                />
                <div class="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-5 gap-6">
                  {#each artists.slice(0, 6) as artist (artist.id)}
                    {@const coverUrl = getCoverArtUrl(auth, artist.cover_art, '300')}
                    <a
                      href="/artist/{artist.id}"
                      class="group relative block rounded-[var(--album-card-radius)] overflow-hidden transition-colors duration-base no-underline border border-[color:var(--album-card-border)] hover:border-[color:var(--album-card-border-hover)]"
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
                <div class="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-5 gap-6">
                  {#each starredAlbums.slice(0, 6) as album (album.id)}
                    <AlbumCard {album} />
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
        <div id="tab-panel-albums" role="tabpanel" aria-labelledby="tab-albums">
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
        <div id="tab-panel-artists" role="tabpanel" aria-labelledby="tab-artists">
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
        <div id="tab-panel-starred" role="tabpanel" aria-labelledby="tab-starred">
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
