<script lang="ts">
  import { searchLibrary } from '$lib/services/queries';
  import {
    getRecentSearches,
    addRecentSearch,
    clearRecentSearches,
    removeRecentSearch,
  } from '$lib/services/recent-searches';
  import type { SearchResults } from '$lib/services/types';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import TrackRowComponent from '$lib/components/Library/TrackRow.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import SectionHeader from '$lib/components/Common/SectionHeader.svelte';
  import FilterPills from '$lib/components/Common/FilterPills.svelte';
  import { Search, Music, SearchX, History, X } from '@lucide/svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';

  let query = $state('');
  let results: SearchResults = $state({ artists: [], albums: [], tracks: [] });
  let isSearching = $state(false);
  let errorMessage = $state('');
  let recents = $state<string[]>([]);
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;
  // Generation counter: only the latest search may write results (race guard).
  let searchGen = 0;
  // Bumped by Retry to re-run the effect without changing query text.
  let retryTick = $state(0);

  $effect(() => {
    // Refresh recents whenever query clears (effect re-runs on query change)
    if (!query.trim()) {
      recents = getRecentSearches();
    }
  });

  $effect(() => {
    const q = query;
    // Depend on retryTick so Retry re-triggers a failed search.
    void retryTick;
    const gen = ++searchGen;
    if (debounceTimer) clearTimeout(debounceTimer);

    if (!q.trim()) {
      results = { artists: [], albums: [], tracks: [] };
      errorMessage = '';
      return;
    }

    debounceTimer = setTimeout(async () => {
      isSearching = true;
      errorMessage = '';
      try {
        const next = await searchLibrary(q);
        if (gen !== searchGen) return; // stale response — newer search owns results
        results = next;
        if (next.artists.length > 0 || next.albums.length > 0 || next.tracks.length > 0) {
          recents = addRecentSearch(q);
        }
      } catch (e: unknown) {
        if (gen !== searchGen) return;
        const msg = e instanceof Error ? e.message : String(e);
        console.error('Search failed:', msg);
        errorMessage = 'Search failed. Please try again.';
      } finally {
        if (gen === searchGen) isSearching = false;
      }
    }, 150);

    return () => {
      if (debounceTimer) clearTimeout(debounceTimer);
    };
  });

  const hasResults = $derived(
    results.artists.length > 0 || results.albums.length > 0 || results.tracks.length > 0,
  );

  // Result-scope filter — decision 6: pill row with counts above any list,
  // shown only once there is something to filter.
  // The options array is annotated so `id` stays a literal union — without it
  // the array widens to `string` and FilterPills' generic T infers `string`.
  type Filter = 'all' | 'artists' | 'albums' | 'tracks';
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

  const visibleArtists = $derived(filter === 'all' || filter === 'artists' ? results.artists : []);
  const visibleAlbums = $derived(filter === 'all' || filter === 'albums' ? results.albums : []);
  const visibleTracks = $derived(filter === 'all' || filter === 'tracks' ? results.tracks : []);
  const nothingVisible = $derived(
    visibleArtists.length === 0 && visibleAlbums.length === 0 && visibleTracks.length === 0,
  );
</script>

<div class="px-8 py-6 max-w-4xl mx-auto">
  <h1 class="heading heading-1 heading-serif mb-6">Search</h1>

  <div class="relative mb-8 max-w-lg">
    <Search
      size={16}
      class="absolute left-4 top-1/2 -translate-y-1/2"
      style="color: var(--text-muted);"
    />
    <input
      type="search"
      bind:value={query}
      placeholder="Artists, albums, tracks..."
      class="w-full rounded-full pl-11 pr-4 py-3 text-sm transition-all"
      style="background: var(--color-surface-2); border: 1px solid var(--border); color: var(--input-text);"
      aria-label="Search library"
    />
    {#if isSearching}
      <div
        class="absolute right-4 top-1/2 -translate-y-1/2 w-4 h-4 border-2 rounded-full animate-spin"
        style="border-color: rgba(255,255,255,0.1); border-top-color: var(--accent);"
      ></div>
    {/if}
  </div>

  {#if !query.trim()}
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
                class="px-4 py-2 pr-9 rounded-full text-sm font-medium transition-all btn-tactile touch-44 hover:scale-[1.02]"
                style="background: var(--color-surface-2); color: var(--text-primary); border: 1px solid var(--border);"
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
  {:else if errorMessage && !isSearching}
    <div
      class="p-4 rounded-xl text-sm flex items-center justify-between my-6"
      style="background: var(--error-muted); border: 1px solid rgba(239, 68, 68, 0.25); color: var(--error-light);"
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
  {:else if !hasResults && !isSearching}
    <div role="status" class="mb-4">
      <EmptyState
        icon={SearchX}
        title="No results for &ldquo;{query}&rdquo;"
        description="Try checking spelling or syncing your library."
      />
    </div>
  {:else}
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

    <!-- Pill filter row (decision 6) — active pill is a surface step + hairline,
         counts are mono; amber stays reserved for the single primary action -->
    {#if hasResults}
      <FilterPills
        options={filterOptions}
        value={filter}
        onchange={(id) => (filter = id)}
        label="Filter results"
        class="mb-6"
      />
    {/if}
    <!-- Artists -->
    {#if visibleArtists.length > 0}
      <section class="mb-8">
        <SectionHeader title="Artists" count={visibleArtists.length} />
        <div class="flex flex-col gap-0.5">
          {#each visibleArtists as artist (artist.id)}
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
          {/each}
        </div>
      </section>
    {/if}

    <!-- Albums -->
    {#if visibleAlbums.length > 0}
      <section class="mb-8">
        <SectionHeader title="Albums" count={visibleAlbums.length} />
        <div class="flex flex-col gap-0.5">
          {#each visibleAlbums as album (album.id)}
            {@const albumCover = getCoverArtUrl(auth, album.cover_art, '100')}
            <a
              href="/album/{album.id}"
              class="flex items-center gap-3 px-3 py-2.5 rounded-xl transition-colors no-underline hover:bg-white/[0.04]"
              style="color: var(--text-primary); background: transparent;"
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
          {/each}
        </div>
      </section>
    {/if}

    <!-- Tracks -->
    {#if visibleTracks.length > 0}
      <section>
        <SectionHeader title="Tracks" count={visibleTracks.length} />
        <div class="flex flex-col gap-0.5">
          {#each visibleTracks as track (track.id)}
            <TrackRowComponent {track} queue={visibleTracks} />
          {/each}
        </div>
      </section>
    {/if}

    <!-- Filtered to a type with no matches in this result set -->
    {#if hasResults && nothingVisible}
      <div class="pt-2">
        <EmptyState
          icon={SearchX}
          title="No {filter} in these results"
          description="Try the All filter to see every match."
        />
      </div>
    {/if}
  {/if}
</div>
