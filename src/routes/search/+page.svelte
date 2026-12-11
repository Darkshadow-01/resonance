<script lang="ts">
  import { searchLibrary, searchLocal } from '$lib/services/queries';
  import * as queries from '$lib/services/queries';
  import {
    getRecentSearches,
    addRecentSearch,
    clearRecentSearches,
    removeRecentSearch,
  } from '$lib/services/recent-searches';
  import type { GenreCount } from '$lib/services/queries';
  import type { SearchResults, ArtistRow, AlbumRow, TrackRow } from '$lib/services/types';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { player } from '$lib/stores/player.svelte';
  import { downloads } from '$lib/stores/downloads.svelte';
  import TrackRowComponent from '$lib/components/Library/TrackRow.svelte';
  import VirtualList from '$lib/components/Library/VirtualList.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import SectionHeader from '$lib/components/Common/SectionHeader.svelte';
  import FilterPills from '$lib/components/Common/FilterPills.svelte';
  import { Search, Music, SearchX, History, X, Play, CloudCheck, Disc } from '@lucide/svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import CommandPalette from '$lib/components/CommandPalette/CommandPalette.svelte';
  import { paletteShortcutLabel } from '$lib/components/CommandPalette/platform';
  import { commandPalette } from '$lib/stores/commandPalette.svelte';
  import { onMount } from 'svelte';
  import { parseTrackAudioFormat } from '$lib/services/audioQuality';

  let query = $state('');
  let results: SearchResults = $state({ artists: [], albums: [], tracks: [] });
  let isSearching = $state(false);
  let errorMessage = $state('');
  let searchSource: 'local' | 'server' | null = $state(null);
  let remoteFailed = $state(false);
  let recents = $state<string[]>([]);
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;
  // Generation counter: only the latest search may write results (race guard).
  let searchGen = 0;
  // Bumped by Retry to re-run the effect without changing query text.
  let retryTick = $state(0);
  // Section currently paging (per-section "Load more"), null when idle.
  let loadingSection: Section | null = $state(null);
  let allGenres = $state<GenreCount[]>([]);
  let libraryDecades = $state<number[]>([]);
  let libraryAlbums = $state<AlbumRow[]>([]);
  let libraryArtists = $state<ArtistRow[]>([]);
  let downloadedOnly = $state(false);
  let losslessOnly = $state(false);
  let selectedGenre = $state('');
  let selectedDecade = $state('');
  let playingAlbumId = $state<string | null>(null);

  let searchField: HTMLInputElement | undefined = $state();

  const anyFacetActive = $derived(
    Boolean(selectedGenre || selectedDecade || losslessOnly || downloadedOnly),
  );

  function clearAllFacets(): void {
    selectedGenre = '';
    selectedDecade = '';
    losslessOnly = false;
    downloadedOnly = false;
  }

  function optionalQueryFn<T extends (...args: never[]) => unknown>(name: string): T | undefined {
    try {
      const candidate = (queries as Record<string, unknown>)[name];
      return typeof candidate === 'function' ? (candidate as T) : undefined;
    } catch {
      return undefined;
    }
  }

  onMount(async () => {
    if (typeof window !== 'undefined') {
      const sp = new URLSearchParams(window.location.search);
      const qParam = sp.get('q');
      const genreParam = sp.get('genre');
      const decadeParam = sp.get('decade');
      if (qParam) query = qParam;
      if (genreParam) selectedGenre = genreParam;
      if (decadeParam && /^\d{4}$/.test(decadeParam)) selectedDecade = decadeParam;
      if (sp.get('lossless') === '1') losslessOnly = true;
      if (sp.get('downloaded') === '1') downloadedOnly = true;
    }
    try {
      const getGenresFn = optionalQueryFn<typeof queries.getGenres>('getGenres');
      const getDecadesFn = optionalQueryFn<typeof queries.getLibraryDecades>('getLibraryDecades');
      const getAlbumsFn = optionalQueryFn<typeof queries.getAllAlbums>('getAllAlbums');
      const getArtistsFn = optionalQueryFn<typeof queries.getAllArtists>('getAllArtists');
      const [g, decs, albs, arts] = await Promise.all([
        getGenresFn?.().catch(() => []) ?? Promise.resolve([]),
        getDecadesFn?.().catch(() => []) ?? Promise.resolve([]),
        getAlbumsFn?.(200, 0).catch(() => []) ?? Promise.resolve([]),
        getArtistsFn?.(200, 0).catch(() => []) ?? Promise.resolve([]),
      ]);
      if (Array.isArray(g)) allGenres = g;
      if (Array.isArray(decs)) libraryDecades = decs;
      if (Array.isArray(albs)) libraryAlbums = albs;
      if (Array.isArray(arts)) libraryArtists = arts;
    } catch {
      // Optional local catalog helpers
    }
  });

  async function playSearchAlbum(album: AlbumRow) {
    if (playingAlbumId === album.id) return;
    playingAlbumId = album.id;
    try {
      const getTracksFn = optionalQueryFn<typeof queries.getTracksByAlbum>('getTracksByAlbum');
      const tracks = await getTracksFn?.(album.id);
      const first = tracks?.[0];
      if (first && tracks) {
        await player.playTrack(first, tracks);
      }
    } catch {
      // Ignore transient play failure
    } finally {
      playingAlbumId = null;
    }
  }

  function clearQuery(): void {
    query = '';
    searchField?.focus();
  }

  $effect(() => {
    const field = searchField;
    if (!field) return;
    const timer = setTimeout(() => {
      if (document.activeElement === document.body) field.focus();
    }, 0);
    return () => clearTimeout(timer);
  });

  const SEARCH_PAGE_SIZE = 30;

  $effect(() => {
    if (!query.trim()) {
      recents = getRecentSearches();
    }
  });

  $effect(() => {
    const q = query;
    const genre = selectedGenre;
    const decade = selectedDecade;
    const lossless = losslessOnly;
    const downloaded = downloadedOnly;
    const facetsActive = Boolean(genre || decade || lossless || downloaded);
    void retryTick;
    const gen = ++searchGen;
    if (debounceTimer) clearTimeout(debounceTimer);

    if (!q.trim() && !facetsActive) {
      results = { artists: [], albums: [], tracks: [] };
      errorMessage = '';
      searchSource = null;
      remoteFailed = false;
      isSearching = false;
      return;
    }

    const delay = q.trim() ? 150 : 0;
    debounceTimer = setTimeout(async () => {
      isSearching = true;
      errorMessage = '';
      try {
        const browseFn = optionalQueryFn<typeof queries.browseLibraryFacets>('browseLibraryFacets');
        if (facetsActive && browseFn) {
          const next = await browseFn({
            query: q.trim() || null,
            section: 'all',
            genre: genre || null,
            decade: decade ? Number(decade) : null,
            losslessOnly: lossless,
            downloadedOnly: downloaded,
            limit: SEARCH_PAGE_SIZE,
            offset: 0,
          });
          if (gen !== searchGen) return;
          results = next;
          searchSource = 'local';
          remoteFailed = false;
          if (
            q.trim() &&
            (next.artists.length > 0 || next.albums.length > 0 || next.tracks.length > 0)
          ) {
            recents = addRecentSearch(q);
          }
        } else if (q.trim()) {
          const next = await searchLibrary(q);
          if (gen !== searchGen) return;
          results = next.results;
          searchSource = next.source;
          remoteFailed = next.remoteFailed;
          if (
            next.results.artists.length > 0 ||
            next.results.albums.length > 0 ||
            next.results.tracks.length > 0
          ) {
            recents = addRecentSearch(q);
          }
        }
      } catch (e: unknown) {
        if (gen !== searchGen) return;
        console.error('Search failed:', sanitizeErrorMessage(e));
        errorMessage = 'Search failed. Please try again.';
      } finally {
        if (gen === searchGen) isSearching = false;
      }
    }, delay);

    return () => {
      if (debounceTimer) clearTimeout(debounceTimer);
    };
  });

  const hasResults = $derived(
    results.artists.length > 0 || results.albums.length > 0 || results.tracks.length > 0,
  );

  function appendSection(
    current: SearchResults,
    section: Section,
    page: SearchResults,
  ): SearchResults {
    const more = page.has_more ?? { artists: false, albums: false, tracks: false };
    const currentMore = current.has_more ?? { artists: false, albums: false, tracks: false };
    return {
      artists: section === 'artists' ? [...current.artists, ...page.artists] : current.artists,
      albums: section === 'albums' ? [...current.albums, ...page.albums] : current.albums,
      tracks: section === 'tracks' ? [...current.tracks, ...page.tracks] : current.tracks,
      has_more: {
        artists: section === 'artists' ? more.artists : currentMore.artists,
        albums: section === 'albums' ? more.albums : currentMore.albums,
        tracks: section === 'tracks' ? more.tracks : currentMore.tracks,
      },
    };
  }

  async function loadMore(section: Section) {
    if (loadingSection || isSearching) return;
    const gen = searchGen;
    const q = query;
    loadingSection = section;
    try {
      const browseFn = optionalQueryFn<typeof queries.browseLibraryFacets>('browseLibraryFacets');
      const page =
        anyFacetActive && browseFn
          ? await browseFn({
              query: q.trim() || null,
              section,
              genre: selectedGenre || null,
              decade: selectedDecade ? Number(selectedDecade) : null,
              losslessOnly,
              downloadedOnly,
              limit: SEARCH_PAGE_SIZE,
              offset: results[section].length,
            })
          : await searchLocal(q, {
              section,
              limit: SEARCH_PAGE_SIZE,
              offset: results[section].length,
            });
      if (gen !== searchGen) return;
      results = appendSection(results, section, page);
    } catch (e: unknown) {
      if (gen !== searchGen) return;
      console.error('Failed to load more results:', sanitizeErrorMessage(e));
    } finally {
      loadingSection = null;
    }
  }

  type Filter = 'all' | 'artists' | 'albums' | 'tracks';
  type Section = Exclude<Filter, 'all'>;
  let filter = $state<Filter>('all');

  const filterOptions: Array<{ id: Filter; label: string; count?: number }> = $derived([
    {
      id: 'all',
      label: 'All',
      count: results.artists.length + results.albums.length + results.tracks.length,
    },
    { id: 'artists', label: 'Artists', count: results.artists.length },
    { id: 'albums', label: 'Albums', count: results.albums.length },
    { id: 'tracks', label: 'Tracks', count: results.tracks.length },
  ]);

  const downloadedIds = $derived(
    new Set((downloads.downloadedTracks ?? []).map((t) => t.track_id)),
  );
  const downloadedAlbumNames = $derived(
    new Set((downloads.downloadedTracks ?? []).map((t) => t.album).filter(Boolean)),
  );
  const downloadedArtistNames = $derived(
    new Set((downloads.downloadedTracks ?? []).map((t) => t.artist).filter(Boolean)),
  );

  const availableDecades = $derived.by(() => {
    const years: number[] = [];
    const addDecade = (y: number) => {
      if (!years.includes(y)) years.push(y);
    };
    for (const d of libraryDecades) addDecade(d);
    for (const a of libraryAlbums) {
      if (a.year && a.year >= 1900) addDecade(Math.floor(a.year / 10) * 10);
    }
    for (const a of results.albums) {
      if (a.year && a.year >= 1900) addDecade(Math.floor(a.year / 10) * 10);
    }
    for (const t of results.tracks) {
      if (t.year && t.year >= 1900) addDecade(Math.floor(t.year / 10) * 10);
    }
    return years.sort((a, b) => b - a);
  });

  const resultGenres = $derived.by(() => {
    const list: string[] = [];
    for (const g of allGenres) if (g.genre && !list.includes(g.genre)) list.push(g.genre);
    for (const a of libraryAlbums) if (a.genre && !list.includes(a.genre)) list.push(a.genre);
    for (const a of results.albums) if (a.genre && !list.includes(a.genre)) list.push(a.genre);
    for (const t of results.tracks) if (t.genre && !list.includes(t.genre)) list.push(t.genre);
    return list.sort((a, b) => a.localeCompare(b));
  });

  function matchesDecade(year: number | null | undefined, decadeStr: string): boolean {
    if (!decadeStr) return true;
    if (!year) return false;
    const dec = Number(decadeStr);
    return Math.floor(year / 10) * 10 === dec;
  }

  function editDistance(a: string, b: string): number {
    if (a === b) return 0;
    const m = a.length;
    const n = b.length;
    if (m === 0) return n;
    if (n === 0) return m;
    const dp: number[] = Array.from({ length: n + 1 }, (_, j) => j);
    for (let i = 1; i <= m; i++) {
      let prev = dp[0]!;
      dp[0] = i;
      for (let j = 1; j <= n; j++) {
        const temp = dp[j]!;
        dp[j] = a[i - 1] === b[j - 1] ? prev : 1 + Math.min(prev, dp[j]!, dp[j - 1]!);
        prev = temp;
      }
    }
    return dp[n]!;
  }

  function fuzzyScore(text: string, q: string): number {
    const t = text.toLowerCase();
    const target = q.toLowerCase();
    if (!t || !target) return 0;
    if (t.includes(target)) return 1;
    const words = t.split(/\s+/);
    let best = Infinity;
    for (const w of [t, ...words]) {
      if (Math.abs(w.length - target.length) > 3) continue;
      best = Math.min(best, editDistance(w, target));
    }
    const maxDist = target.length >= 6 ? 2 : 1;
    return best <= maxDist ? 1 - best / (target.length + 1) : 0;
  }

  const fuzzySuggestions = $derived.by(() => {
    const q = query.trim();
    if (q.length < 3 || hasResults || isSearching || anyFacetActive) {
      return { artists: [] as ArtistRow[], albums: [] as AlbumRow[] };
    }
    const artists = libraryArtists
      .map((ar) => ({ ar, score: fuzzyScore(ar.name, q) }))
      .filter((x) => x.score > 0)
      .sort((a, b) => b.score - a.score)
      .slice(0, 4)
      .map((x) => x.ar);
    const albums = libraryAlbums
      .map((al) => ({
        al,
        score: Math.max(fuzzyScore(al.name, q), fuzzyScore(al.artist, q)),
      }))
      .filter((x) => x.score > 0)
      .sort((a, b) => b.score - a.score)
      .slice(0, 6)
      .map((x) => x.al);
    return { artists, albums };
  });

  const matchingGenres = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q || downloadedOnly || anyFacetActive) return [];
    return allGenres.filter((g) => g.genre.toLowerCase().includes(q)).slice(0, 8);
  });

  const hasBackendFacets = $derived(
    Boolean(optionalQueryFn<typeof queries.browseLibraryFacets>('browseLibraryFacets')),
  );

  // When searchSource === 'server' (or mocked tests without backend facet query), keep client scoping safe;
  // when browseLibraryFacets handles SQL facets, rows already satisfy all facets (including inherited album genre/year).
  const scopedTracks = $derived.by(() =>
    results.tracks.filter((t) => {
      if (downloadedOnly && !hasBackendFacets && !downloadedIds.has(t.id)) {
        return false;
      }
      if (losslessOnly && !parseTrackAudioFormat(t).isLossless) return false;
      if (!hasBackendFacets) {
        if (selectedGenre && (t.genre ?? '').toLowerCase() !== selectedGenre.toLowerCase())
          return false;
        if (!matchesDecade(t.year, selectedDecade)) return false;
      }
      return true;
    }),
  );
  const scopedAlbums = $derived.by(() =>
    hasBackendFacets && anyFacetActive
      ? results.albums
      : results.albums.filter((a) => {
          if (downloadedOnly && !downloadedAlbumNames.has(a.name)) return false;
          if (selectedGenre && (a.genre ?? '').toLowerCase() !== selectedGenre.toLowerCase())
            return false;
          if (!matchesDecade(a.year, selectedDecade)) return false;
          return true;
        }),
  );
  const scopedArtists = $derived.by(() =>
    hasBackendFacets && anyFacetActive
      ? results.artists
      : downloadedOnly
        ? results.artists.filter((ar) => downloadedArtistNames.has(ar.name))
        : results.artists,
  );
  const visibleArtists = $derived(filter === 'all' || filter === 'artists' ? scopedArtists : []);
  const visibleAlbums = $derived(filter === 'all' || filter === 'albums' ? scopedAlbums : []);
  const visibleTracks = $derived(filter === 'all' || filter === 'tracks' ? scopedTracks : []);
  const visibleGenres = $derived(filter === 'all' ? matchingGenres : []);
  const nothingVisible = $derived(
    visibleArtists.length === 0 &&
      visibleAlbums.length === 0 &&
      visibleTracks.length === 0 &&
      visibleGenres.length === 0,
  );
</script>

<div class="px-8 py-6 max-w-4xl mx-auto">
  <CommandPalette />
  <!-- Doc search header: mono eyebrow over the serif heading -->
  <p class="eyebrow mb-2" style="color: var(--text-muted);">Search</p>
  <h1 class="heading heading-1 heading-serif mb-6">What are you in the mood for?</h1>

  <div class="relative mb-4 max-w-lg">
    <Search
      size={16}
      class="absolute left-4 top-1/2 -translate-y-1/2"
      style="color: var(--text-muted);"
    />
    <input
      type="search"
      bind:this={searchField}
      bind:value={query}
      placeholder="Artists, albums, tracks..."
      class="w-full rounded-full pl-11 pr-20 py-3 text-sm transition-colors"
      style="background: var(--color-surface-2); border: var(--border-w) solid var(--border); color: var(--input-text);"
      aria-label="Search library"
    />
    {#if query}
      <button type="button" class="search-clear" aria-label="Clear query" onclick={clearQuery}>
        <X size={16} aria-hidden="true" />
      </button>
    {:else}
      <button
        type="button"
        class="search-kbd meta focus-halo"
        aria-label="Open command palette, {paletteShortcutLabel()}"
        title="Open command palette ({paletteShortcutLabel()})"
        onclick={() => commandPalette.open()}
      >
        {paletteShortcutLabel()}
      </button>
    {/if}
    {#if isSearching}
      <div
        class="spinner absolute right-[4.25rem] top-1/2 -translate-y-1/2 w-4 h-4"
        aria-hidden="true"
      ></div>
    {/if}
  </div>

  <!-- Library-wide facet controls: always visible and queryable even with an empty search box -->
  <div class="flex flex-wrap items-center gap-2 mb-8" aria-label="Library filters">
    <select
      bind:value={selectedGenre}
      aria-label="Filter by genre"
      class="rounded-full px-3 py-1.5 text-xs bg-[var(--color-surface-2)] text-[var(--text-secondary)] border border-[var(--border)]"
    >
      <option value="">All genres</option>
      {#each resultGenres as g (g)}
        <option value={g}>{g}</option>
      {/each}
    </select>
    <select
      bind:value={selectedDecade}
      aria-label="Filter by decade"
      class="rounded-full px-3 py-1.5 text-xs bg-[var(--color-surface-2)] text-[var(--text-secondary)] border border-[var(--border)]"
    >
      <option value="">All years</option>
      {#each availableDecades as dec (dec)}
        <option value={String(dec)}>{dec}s</option>
      {/each}
    </select>
    <button
      type="button"
      onclick={() => (losslessOnly = !losslessOnly)}
      aria-pressed={losslessOnly}
      class="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full text-xs font-medium border transition-colors duration-fast cursor-pointer {losslessOnly
        ? 'bg-[var(--accent-tint)] text-[var(--accent)] border-[var(--accent-tint-border)]'
        : 'bg-[var(--color-surface-2)] text-[var(--text-secondary)] border-[var(--border)]'}"
    >
      Lossless
    </button>
    <button
      type="button"
      onclick={() => (downloadedOnly = !downloadedOnly)}
      aria-pressed={downloadedOnly}
      class="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full text-xs font-medium border transition-colors duration-fast cursor-pointer {downloadedOnly
        ? 'bg-[var(--accent-tint)] text-[var(--accent)] border-[var(--accent-tint-border)]'
        : 'bg-[var(--color-surface-2)] text-[var(--text-secondary)] border-[var(--border)]'}"
    >
      <CloudCheck size={14} aria-hidden="true" />
      Downloaded only
    </button>
    {#if anyFacetActive}
      <button
        type="button"
        onclick={clearAllFacets}
        class="text-xs font-medium px-2.5 py-1.5 text-[var(--text-tertiary)] hover:text-[var(--accent)] transition-colors cursor-pointer"
      >
        Clear filters
      </button>
    {/if}
  </div>

  {#if !query.trim() && !anyFacetActive}
    {#if recents.length > 0}
      <section class="mb-8" aria-label="Recent searches">
        <div class="flex items-center justify-between mb-3">
          <div class="flex items-baseline gap-2.5 min-w-0">
            <h2 class="heading heading-3 heading-serif flex items-center gap-2">
              <History size={14} aria-hidden="true" />
              Recent searches
            </h2>
            <span class="meta" style="color: var(--text-tertiary);" aria-hidden="true">
              {recents.length}
            </span>
          </div>
          <button
            onclick={() => {
              clearRecentSearches();
              recents = [];
            }}
            class="text-sm font-medium transition-colors touch-44 text-[var(--text-secondary)] hover:text-[var(--accent)] focus-visible:text-[var(--accent)]"
          >
            Clear
          </button>
        </div>
        <div class="flex flex-wrap gap-2">
          {#each recents as term (term)}
            <div class="relative">
              <button
                onclick={() => (query = term)}
                class="btn btn-secondary px-4 py-2 pr-9 rounded-full text-sm font-medium btn-tactile touch-44 hover:scale-[1.02]"
              >
                {term}
              </button>
              <button
                onclick={() => {
                  recents = removeRecentSearch(term);
                }}
                class="absolute right-1.5 top-1/2 -translate-y-1/2 p-1 rounded-full transition-colors touch-44 hover:bg-white/10"
                aria-label={`Remove ${term} from recent searches`}
              >
                <X size={12} style="color: var(--text-tertiary);" />
              </button>
            </div>
          {/each}
        </div>
      </section>
    {/if}
    <EmptyState
      icon={Search}
      title="Search your library"
      description="Find artists, albums, and tracks — results appear instantly."
    />
    <!-- Doc empty state: the library's genre index is one link away -->
    <p class="text-center mt-2 text-sm" style="color: var(--text-tertiary);">
      <a
        href="/genres"
        class="underline underline-offset-4 hover:text-[var(--accent)] transition-colors"
      >
        Browse all genres
      </a>
    </p>
  {:else if errorMessage && !isSearching}
    <div
      class="p-4 rounded-xl text-sm flex items-center justify-between my-6"
      style="background: var(--error-muted); border: var(--border-w) solid rgba(239, 68, 68, 0.25); color: var(--error-light);"
      role="alert"
    >
      <span>{errorMessage}</span>
      <button
        onclick={() => {
          errorMessage = '';
          retryTick += 1;
        }}
        class="text-sm font-semibold underline hover:opacity-80 transition-opacity cursor-pointer touch-44"
      >
        Retry
      </button>
    </div>
  {:else if !hasResults && matchingGenres.length === 0 && !isSearching}
    <div role="status" class="mb-4">
      {#if remoteFailed}
        <div
          class="p-3 rounded-xl text-sm mb-4"
          style="background: var(--error-muted); border: var(--border-w) solid rgba(239, 68, 68, 0.2); color: var(--error-light);"
        >
          Server unreachable — showing local results only.
        </div>
      {/if}
      {#if fuzzySuggestions.artists.length > 0 || fuzzySuggestions.albums.length > 0}
        <section class="mb-6" aria-label="Close matches">
          <p class="eyebrow mb-3 text-[var(--text-muted)]">
            No exact matches — closest in your library
          </p>
          <div class="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
            {#each fuzzySuggestions.artists as artist (artist.id)}
              <a
                href="/artist/{artist.id}"
                class="flex items-center gap-3 p-3 rounded-xl bg-[var(--color-surface-2)] border border-[var(--border)] no-underline text-[var(--text-primary)] hover:border-[var(--border-strong)]"
              >
                <Artwork
                  letterFallback={artist.name[0]?.toUpperCase()}
                  fadeIn={false}
                  className="w-9 h-9 rounded-full shrink-0"
                />
                <div class="min-w-0">
                  <p class="text-sm font-medium truncate">{artist.name}</p>
                  <p class="meta text-[var(--text-tertiary)]">Artist</p>
                </div>
              </a>
            {/each}
            {#each fuzzySuggestions.albums as album (album.id)}
              <a
                href="/album/{album.id}"
                class="flex items-center gap-3 p-3 rounded-xl bg-[var(--color-surface-2)] border border-[var(--border)] no-underline text-[var(--text-primary)] hover:border-[var(--border-strong)]"
              >
                <Artwork
                  src={getCoverArtUrl(auth, album.cover_art, '100')}
                  alt={album.name}
                  fallbackIcon={Music}
                  fadeIn={false}
                  className="w-9 h-9 rounded-lg shrink-0"
                />
                <div class="min-w-0">
                  <p class="text-sm font-medium truncate">{album.name}</p>
                  <p class="meta truncate text-[var(--text-tertiary)]">{album.artist}</p>
                </div>
              </a>
            {/each}
          </div>
        </section>
      {:else if anyFacetActive}
        <EmptyState
          icon={SearchX}
          title={query.trim()
            ? `No results for "${query}" with these filters`
            : 'No matches for these filters'}
          description="Adjust or clear your active library filters to see more results."
          action={{ label: 'Clear filters', onclick: clearAllFacets }}
          secondaryAction={query.trim()
            ? { label: 'Clear search', onclick: () => (query = '') }
            : undefined}
        />
      {:else}
        <EmptyState
          icon={SearchX}
          title="No results for &ldquo;{query}&rdquo;"
          description="Try checking spelling or syncing your library."
          action={{ label: 'Clear search', onclick: () => (query = '') }}
          secondaryAction={{ label: 'Browse library', href: '/?tab=albums' }}
        />
      {/if}
    </div>
  {:else}
    {#if remoteFailed}
      <div
        class="p-3 rounded-xl text-sm mb-4"
        role="status"
        style="background: var(--error-muted); border: var(--border-w) solid rgba(239, 68, 68, 0.2); color: var(--error-light);"
      >
        Server unreachable — showing local results only.
      </div>
    {/if}
    <div role="status" aria-live="polite" class="sr-only">
      {#if results.artists.length > 0 || results.albums.length > 0 || results.tracks.length > 0}
        Found {results.artists.length}
        {results.artists.length === 1 ? 'artist' : 'artists'},
        {results.albums.length}
        {results.albums.length === 1 ? 'album' : 'albums'},
        {results.tracks.length}
        {results.tracks.length === 1 ? 'track' : 'tracks'}.
      {/if}
    </div>
    {#if searchSource && (hasResults || remoteFailed)}
      <p class="meta mb-4" style="color: var(--text-tertiary);">
        {#if searchSource === 'server'}
          From server
        {:else}
          From local library
        {/if}
      </p>
    {/if}

    {#if hasResults}
      <div class="flex flex-wrap items-center justify-between gap-3 mb-6">
        <FilterPills
          options={filterOptions}
          value={filter}
          onchange={(id) => (filter = id)}
          label="Filter results"
        />
      </div>
    {/if}

    {#if visibleGenres.length > 0}
      <section class="mb-8" aria-label="Matching genres">
        <SectionHeader title="Genres" count={visibleGenres.length} />
        <div class="flex flex-wrap gap-2">
          {#each visibleGenres as g (g.genre)}
            <a
              href="/genres/{encodeURIComponent(g.genre)}"
              class="inline-flex items-center gap-2 px-3.5 py-2 rounded-full text-xs font-medium no-underline transition-colors bg-[var(--color-surface-2)] border border-[var(--border)] text-[var(--text-primary)] hover:border-[var(--border-strong)]"
            >
              <Disc size={13} class="text-[var(--accent)]" aria-hidden="true" />
              <span>{g.genre}</span>
              <span class="meta text-[var(--text-muted)] tabular-nums">{g.album_count}</span>
            </a>
          {/each}
        </div>
      </section>
    {/if}

    <!-- Artists -->
    {#if visibleArtists.length > 0}
      <section class="mb-8">
        <SectionHeader title="Artists" count={visibleArtists.length} />
        {#snippet searchArtistRow(artist: ArtistRow)}
          <a
            href="/artist/{artist.id}"
            class="flex items-center gap-3 px-3 py-2.5 rounded-xl transition-colors no-underline hover:bg-white/[0.04]"
            style="color: var(--text-primary);"
          >
            <Artwork
              letterFallback={artist.name[0]?.toUpperCase()}
              fadeIn={false}
              className="w-10 h-10 rounded-full shrink-0"
            />
            <div class="min-w-0">
              <p class="text-sm font-medium truncate" style="color: var(--text-primary);">
                {artist.name}
              </p>
              {#if artist.album_count}
                <p class="meta" style="color: var(--text-tertiary);">
                  {artist.album_count} albums
                </p>
              {/if}
            </div>
          </a>
        {/snippet}
        <VirtualList items={visibleArtists} ariaLabel="Artists" row={searchArtistRow} />
        {#if results.has_more?.artists}
          <div class="mt-3 flex justify-center">
            <button
              type="button"
              onclick={() => loadMore('artists')}
              disabled={loadingSection !== null}
              class="btn btn-secondary px-6 py-3 rounded-full text-sm font-medium btn-tactile touch-44 disabled:opacity-50"
            >
              {loadingSection === 'artists' ? 'Loading…' : 'Load more artists'}
            </button>
          </div>
        {/if}
      </section>
    {/if}

    <!-- Albums -->
    {#if visibleAlbums.length > 0}
      <section class="mb-8">
        <SectionHeader title="Albums" count={visibleAlbums.length} />
        {#snippet searchAlbumRow(album: AlbumRow)}
          {@const albumCover = getCoverArtUrl(auth, album.cover_art, '100')}
          <div
            class="flex items-center gap-2 px-2 py-1 rounded-xl transition-colors group hover:bg-white/[0.04]"
          >
            <a
              href="/album/{album.id}"
              class="bg-transparent text-[var(--text-primary)] flex-1 min-w-0 flex items-center gap-3 px-1 py-1.5 rounded-lg no-underline"
            >
              <Artwork
                src={albumCover}
                alt={album.name}
                fallbackIcon={Music}
                fadeIn={false}
                className="w-10 h-10 rounded-lg shrink-0"
              />
              <div class="min-w-0">
                <p class="text-sm font-medium truncate" style="color: var(--text-primary);">
                  {album.name}
                </p>
                <p class="meta truncate" style="color: var(--text-tertiary);">
                  {album.artist}{album.year ? ` · ${album.year}` : ''}
                </p>
              </div>
            </a>
            <button
              type="button"
              onclick={() => void playSearchAlbum(album)}
              disabled={playingAlbumId === album.id}
              aria-label="Play {album.name}"
              title="Play {album.name}"
              class="p-2 rounded-full opacity-0 group-hover:opacity-100 focus-visible:opacity-100 [@media(hover:none)]:opacity-100 transition-opacity shrink-0 text-[var(--text-secondary)] hover:text-[var(--accent)] touch-44"
            >
              <Play size={15} fill="currentColor" />
            </button>
          </div>
        {/snippet}
        <VirtualList items={visibleAlbums} ariaLabel="Albums" row={searchAlbumRow} />
        {#if results.has_more?.albums}
          <div class="mt-3 flex justify-center">
            <button
              type="button"
              onclick={() => loadMore('albums')}
              disabled={loadingSection !== null}
              class="btn btn-secondary px-6 py-3 rounded-full text-sm font-medium btn-tactile touch-44 disabled:opacity-50"
            >
              {loadingSection === 'albums' ? 'Loading…' : 'Load more albums'}
            </button>
          </div>
        {/if}
      </section>
    {/if}

    <!-- Tracks -->
    {#if visibleTracks.length > 0}
      <section>
        <SectionHeader title="Tracks" count={visibleTracks.length} />
        {#snippet searchTrackRow(track: TrackRow)}
          <TrackRowComponent {track} queue={visibleTracks} showYear />
        {/snippet}
        <VirtualList items={visibleTracks} ariaLabel="Tracks" row={searchTrackRow} />
        {#if results.has_more?.tracks}
          <div class="mt-3 flex justify-center">
            <button
              type="button"
              onclick={() => loadMore('tracks')}
              disabled={loadingSection !== null}
              class="btn btn-secondary px-6 py-3 rounded-full text-sm font-medium btn-tactile touch-44 disabled:opacity-50"
            >
              {loadingSection === 'tracks' ? 'Loading…' : 'Load more tracks'}
            </button>
          </div>
        {/if}
      </section>
    {/if}

    {#if hasResults && nothingVisible}
      <div class="pt-2">
        <EmptyState
          icon={SearchX}
          title="No {filter} in these results"
          description="Try the All filter to see every match."
          action={{ label: 'Show all results', onclick: () => (filter = 'all') }}
        />
      </div>
    {/if}
  {/if}
</div>

<style>
  .search-kbd {
    position: absolute;
    top: 1px;
    bottom: 1px;
    right: 0.25rem;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 3.5rem;
    padding: 0 0.5rem;
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    background: var(--color-surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-full);
    cursor: pointer;
    transition:
      color var(--transition-fast),
      border-color var(--transition-fast);
  }

  .search-kbd:hover {
    color: var(--text-primary);
    border-color: var(--border-strong);
  }

  .search-clear {
    position: absolute;
    top: 1px;
    bottom: 1px;
    right: 0.25rem;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 2.75rem;
    border-radius: var(--radius-full);
    color: var(--text-tertiary);
    transition: color var(--transition-fast);
  }

  .search-clear:hover {
    color: var(--text-primary);
  }
</style>
