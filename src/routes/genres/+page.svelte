<script lang="ts">
  import { onMount } from 'svelte';
  import { getGenres, getYears, getAlbumsByYear } from '$lib/services/queries';
  import { runSync } from '$lib/services/sync';
  import type { AlbumRow } from '$lib/services/types';
  import AlbumCard from '$lib/components/Library/AlbumCard.svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import Skeleton from '$lib/components/Common/Skeleton.svelte';
  import Heading from '$lib/components/Common/Heading.svelte';
  import FilterPills from '$lib/components/Common/FilterPills.svelte';
  import { Tag, Calendar, FolderTree, Disc3 } from '@lucide/svelte';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import { pickBrowseTileTheme } from '$lib/utils/mobile_liquid_glass';
  import CommandPalette from '$lib/components/CommandPalette/CommandPalette.svelte';
  import SortControl from '$lib/components/Controls/SortControl.svelte';
  import {
    sortRows,
    genreChipComparator,
    yearChipComparator,
    albumComparator,
    GENRE_CHIP_SORT_OPTIONS,
    GENRE_CHIP_SORT_DEFAULT,
    YEAR_CHIP_SORT_OPTIONS,
    YEAR_CHIP_SORT_DEFAULT,
    ALBUM_SORT_OPTIONS,
    ALBUM_SORT_DEFAULT,
  } from '$lib/services/sort';
  import type { SortChoice, SortDirection } from '$lib/services/sort';
  import { getSortChoice, setSortChoice } from '$lib/services/sortPrefs';

  interface GenreCount {
    genre: string;
    album_count: number;
  }
  interface YearCount {
    year: number;
    album_count: number;
  }

  let genres: GenreCount[] = $state([]);
  let years: YearCount[] = $state([]);
  let yearAlbums: AlbumRow[] | null = $state(null);
  let yearHasMore = $state(false);
  let isLoadingMoreYear = $state(false);
  let selectedYear: number | null = $state(null);
  let isLoading = $state(true);
  let isSyncing = $state(false);
  /** Decision 6 — pill scope row above the chip lists (both often >12 rows). */
  type Scope = 'all' | 'genres' | 'years';
  let scope: Scope = $state('all');
  /** Generation counter so a slow year-A response can't overwrite year-B. */
  let yearRequest = 0;

  /**
   * Matches the app's `PAGE_SIZE` and the backend's `ALBUM_PAGE_DEFAULT`, so
   * year results page in the same units as every other album grid — and an
   * omitted pair on the backend side can never mean "unbounded".
   */
  const PAGE_SIZE = 60;

  // --- Sort (P1-4): client-side over loaded rows, persisted per section.
  let genreSort = $state<SortChoice>(
    getSortChoice(
      'browse-genres',
      GENRE_CHIP_SORT_DEFAULT,
      GENRE_CHIP_SORT_OPTIONS.map((o) => o.value),
    ),
  );
  let yearSort = $state<SortChoice>(
    getSortChoice(
      'browse-years',
      YEAR_CHIP_SORT_DEFAULT,
      YEAR_CHIP_SORT_OPTIONS.map((o) => o.value),
    ),
  );
  let yearAlbumSort = $state<SortChoice>(
    getSortChoice(
      'browse-year-albums',
      ALBUM_SORT_DEFAULT,
      ALBUM_SORT_OPTIONS.map((o) => o.value),
    ),
  );

  function onGenreSort(key: string, dir: SortDirection) {
    genreSort = { key, dir };
    setSortChoice('browse-genres', genreSort);
  }
  function onYearSort(key: string, dir: SortDirection) {
    yearSort = { key, dir };
    setSortChoice('browse-years', yearSort);
  }
  function onYearAlbumSort(key: string, dir: SortDirection) {
    yearAlbumSort = { key, dir };
    setSortChoice('browse-year-albums', yearAlbumSort);
  }

  const sortedGenres = $derived(
    sortRows(genres, genreChipComparator(genreSort.key, genreSort.dir)),
  );
  const sortedYears = $derived(sortRows(years, yearChipComparator(yearSort.key, yearSort.dir)));
  const sortedYearAlbums = $derived(
    sortRows(yearAlbums ?? [], albumComparator(yearAlbumSort.key, yearAlbumSort.dir)),
  );

  const scopeOptions: Array<{ id: Scope; label: string; count?: number }> = $derived([
    { id: 'all', label: 'All', count: genres.length + years.length },
    { id: 'genres', label: 'Genres', count: genres.length },
    { id: 'years', label: 'Years', count: years.length },
  ]);

  onMount(loadGenres);

  async function loadGenres() {
    try {
      [genres, years] = await Promise.all([getGenres(), getYears()]);
    } catch (e: unknown) {
      console.error('Failed to load genres:', sanitizeErrorMessage(e));
    } finally {
      isLoading = false;
    }
  }

  /** Same runSync entry point the home/settings/playlists pages use. */
  async function sync() {
    if (isSyncing) return;
    isSyncing = true;
    try {
      await runSync({ onSuccess: loadGenres });
    } finally {
      isSyncing = false;
    }
  }

  async function selectYear(year: number) {
    const gen = ++yearRequest;
    if (selectedYear === year) {
      selectedYear = null;
      yearAlbums = null;
      yearHasMore = false;
      return;
    }
    selectedYear = year;
    // clear the previous year's grid immediately — otherwise the old albums
    // linger under the new selection until the response lands
    yearAlbums = null;
    yearHasMore = false;
    const page = await getAlbumsByYear(year, PAGE_SIZE, 0);
    if (gen === yearRequest) {
      yearAlbums = page.albums;
      yearHasMore = page.has_more;
    }
  }

  /** Next page of the selected year; appends, guarded by the year generation. */
  async function loadMoreYearAlbums() {
    if (isLoadingMoreYear || selectedYear === null || !yearHasMore) return;
    const gen = yearRequest;
    const year = selectedYear;
    isLoadingMoreYear = true;
    try {
      const page = await getAlbumsByYear(year, PAGE_SIZE, yearAlbums?.length ?? 0);
      if (gen !== yearRequest) return;
      yearAlbums = [...(yearAlbums ?? []), ...page.albums];
      yearHasMore = page.has_more;
    } catch (e: unknown) {
      console.error('Failed to load more year albums:', sanitizeErrorMessage(e));
    } finally {
      isLoadingMoreYear = false;
    }
  }
</script>

<div class="px-4 sm:px-8 py-6 max-w-5xl mx-auto">
  <div class="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 mb-8">
    <Heading level={1}>Browse</Heading>
    <!-- The mobile route to folder browsing: the dock is capped at six
         destinations (BottomNav), so this is where a phone user reaches it. -->
    <a
      href="/folders"
      class="inline-flex items-center gap-1.5 text-sm no-underline transition-colors btn-tactile touch-44"
      style="color: var(--text-tertiary);"
    >
      <FolderTree size={15} />
      Browse by folder
    </a>
  </div>

  {#if isLoading}
    <div class="flex flex-col gap-8" role="status" aria-busy="true" aria-label="Loading genres">
      <div class="flex flex-col gap-3">
        <Skeleton width="6rem" height="0.75rem" />
        <div class="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-4 gap-3 sm:gap-4">
          {#each Array.from({ length: 8 }) as _, i (i)}
            <Skeleton width="100%" height="5.75rem" radius="var(--radius-2xl)" />
          {/each}
        </div>
      </div>
      <div class="flex flex-col gap-3">
        <Skeleton width="5rem" height="0.75rem" />
        <div class="flex flex-wrap gap-2">
          {#each Array.from({ length: 8 }) as _, i (i)}
            <Skeleton width="4.5rem" height="2.25rem" radius="9999px" />
          {/each}
        </div>
      </div>
      <span class="sr-only">Loading genres...</span>
    </div>
  {:else if genres.length === 0 && years.length === 0}
    <EmptyState
      icon={Tag}
      title="No genres yet"
      description="Sync your library to browse by genre and year."
      action={{ label: isSyncing ? 'Syncing…' : 'Sync library', onclick: sync }}
    />
  {:else}
    {#if genres.length > 0 && years.length > 0}
      <FilterPills
        label="Browse scope"
        class="mb-6"
        value={scope}
        onchange={(id) => (scope = id)}
        options={scopeOptions}
      />
    {/if}

    {#if genres.length > 0 && scope !== 'years'}
      <section class="mb-10">
        <h2 class="flex items-center gap-2 eyebrow mb-4">
          <Tag size={14} />
          Genres
        </h2>
        <div class="mb-4 flex flex-wrap items-center justify-end gap-3">
          <SortControl
            options={GENRE_CHIP_SORT_OPTIONS}
            value={genreSort.key}
            direction={genreSort.dir}
            label="Sort genres"
            defaultValue={GENRE_CHIP_SORT_DEFAULT.key}
            defaultDirection={GENRE_CHIP_SORT_DEFAULT.dir}
            disabled={isLoading}
            onchange={onGenreSort}
          />
        </div>
        <div
          class="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-4 gap-3 sm:gap-4"
          role="group"
          aria-label="Genre categories"
        >
          {#each sortedGenres as g, idx (g.genre)}
            {@const tile = pickBrowseTileTheme(g.genre, idx)}
            <a
              href="/genres/{encodeURIComponent(g.genre)}"
              class="{tile.className} group relative aspect-[16/10] rounded-2xl p-3.5 sm:p-4 flex flex-col justify-between overflow-hidden no-underline shadow-md btn-tactile hover:brightness-110"
            >
              <div
                class="absolute -right-3 -top-3 opacity-20 text-[var(--color-white)] transition-transform duration-base group-hover:scale-110 pointer-events-none"
                aria-hidden="true"
              >
                <Disc3 size={68} strokeWidth={1.4} />
              </div>
              <span
                class="meta self-start px-2 py-0.5 rounded-full text-[var(--color-white)]/90"
                style="background: rgba(0, 0, 0, 0.28);"
              >
                {g.album_count}
              </span>
              <span
                class="relative z-10 text-sm sm:text-base font-bold leading-tight text-[var(--color-white)] line-clamp-2"
              >
                {g.genre}
              </span>
            </a>
          {/each}
        </div>
      </section>
    {/if}

    {#if years.length > 0 && scope !== 'genres'}
      <section class="mb-10">
        <h2 class="flex items-center gap-2 eyebrow mb-4">
          <Calendar size={14} />
          Years
        </h2>
        <div class="mb-4 flex flex-wrap items-center justify-end gap-3">
          <SortControl
            options={YEAR_CHIP_SORT_OPTIONS}
            value={yearSort.key}
            direction={yearSort.dir}
            label="Sort years"
            defaultValue={YEAR_CHIP_SORT_DEFAULT.key}
            defaultDirection={YEAR_CHIP_SORT_DEFAULT.dir}
            disabled={isLoading}
            onchange={onYearSort}
          />
        </div>
        <!-- Same grouping contract as FilterPills: role=group + a name, so the
             pill row is announced as one control rather than N loose toggles. -->
        <div class="flex flex-wrap gap-2" role="group" aria-label="Years">
          {#each sortedYears as y (y.year)}
            <button
              onclick={() => selectYear(y.year)}
              class="px-4 py-2 rounded-full text-sm font-medium btn-tactile touch-44 hover:scale-[1.02]"
              style={selectedYear === y.year
                ? 'background: var(--color-surface-3); color: var(--text-primary); border: var(--border-w) solid var(--border);'
                : 'background: var(--color-surface-1); color: var(--text-secondary); border: var(--border-w) solid transparent;'}
              aria-pressed={selectedYear === y.year}
            >
              {y.year}
              <span class="meta ml-1.5" style="color: var(--text-muted);">{y.album_count}</span>
            </button>
          {/each}
        </div>

        {#if selectedYear !== null}
          <div class="mt-6 animate-fade-in">
            {#if yearAlbums === null}
              <div
                class="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-5 gap-6"
                role="status"
                aria-busy="true"
                aria-label="Loading albums"
              >
                {#each Array.from({ length: 6 }) as _, i (i)}
                  <div class="flex flex-col gap-2.5">
                    <Skeleton
                      width="100%"
                      height="auto"
                      radius="var(--radius-lg)"
                      class="aspect-square"
                    />
                    <Skeleton width="70%" height="0.85rem" />
                    <Skeleton width="50%" height="0.7rem" />
                  </div>
                {/each}
                <span class="sr-only">Loading albums...</span>
              </div>
            {:else if yearAlbums.length === 0}
              <EmptyState
                size="section"
                icon={Calendar}
                title={`No albums from ${selectedYear}.`}
                description="Try another year."
              />
            {:else}
              <div class="mb-4 flex flex-wrap items-center justify-end gap-3">
                <SortControl
                  options={ALBUM_SORT_OPTIONS}
                  value={yearAlbumSort.key}
                  direction={yearAlbumSort.dir}
                  label="Sort albums"
                  defaultValue={ALBUM_SORT_DEFAULT.key}
                  defaultDirection={ALBUM_SORT_DEFAULT.dir}
                  disabled={isLoadingMoreYear}
                  onchange={onYearAlbumSort}
                />
              </div>
              <div class="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-5 gap-6">
                {#each sortedYearAlbums as album (album.id)}
                  <AlbumCard {album} />
                {/each}
              </div>
              {#if yearHasMore}
                <div class="mt-6 flex justify-center">
                  <button
                    onclick={loadMoreYearAlbums}
                    disabled={isLoadingMoreYear}
                    class="btn btn-secondary px-6 py-3 rounded-full text-sm font-medium btn-tactile touch-44 disabled:opacity-50"
                  >
                    {isLoadingMoreYear ? 'Loading…' : 'Load more albums'}
                  </button>
                </div>
              {/if}
            {/if}
          </div>
        {/if}
      </section>
    {/if}
  {/if}
</div>

<CommandPalette />
