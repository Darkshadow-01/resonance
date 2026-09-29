<script lang="ts">
  import { onMount } from 'svelte';
  import { getGenres, getYears, getAlbumsByYear } from '$lib/services/queries';
  import type { AlbumRow } from '$lib/services/types';
  import AlbumCard from '$lib/components/Library/AlbumCard.svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import Skeleton from '$lib/components/Common/Skeleton.svelte';
  import Heading from '$lib/components/Common/Heading.svelte';
  import FilterPills from '$lib/components/Common/FilterPills.svelte';
  import { Tag, Calendar } from '@lucide/svelte';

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
  let selectedYear: number | null = $state(null);
  let isLoading = $state(true);
  /** Decision 6 — pill scope row above the chip lists (both often >12 rows). */
  type Scope = 'all' | 'genres' | 'years';
  let scope: Scope = $state('all');
  /** Generation counter so a slow year-A response can't overwrite year-B. */
  let yearRequest = 0;

  const scopeOptions: Array<{ id: Scope; label: string; count?: number }> = $derived([
    { id: 'all', label: 'All', count: genres.length + years.length },
    { id: 'genres', label: 'Genres', count: genres.length },
    { id: 'years', label: 'Years', count: years.length },
  ]);

  onMount(async () => {
    try {
      [genres, years] = await Promise.all([getGenres(), getYears()]);
    } catch (e: unknown) {
      console.error(e instanceof Error ? e.message : String(e));
    } finally {
      isLoading = false;
    }
  });

  async function selectYear(year: number) {
    const gen = ++yearRequest;
    if (selectedYear === year) {
      selectedYear = null;
      yearAlbums = null;
      return;
    }
    selectedYear = year;
    // clear the previous year's grid immediately — otherwise the old albums
    // linger under the new selection until the response lands
    yearAlbums = null;
    const albums = await getAlbumsByYear(year);
    if (gen === yearRequest) yearAlbums = albums;
  }
</script>

<div class="px-8 py-6 max-w-5xl mx-auto">
  <Heading level={1} class="mb-8">Browse</Heading>

  {#if isLoading}
    <div class="flex flex-col gap-8" role="status" aria-busy="true" aria-label="Loading genres">
      <div class="flex flex-col gap-3">
        <Skeleton width="6rem" height="0.75rem" />
        <div class="flex flex-wrap gap-2">
          {#each Array.from({ length: 10 }) as _, i (i)}
            <Skeleton width="5.5rem" height="2.25rem" radius="9999px" />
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
        <div class="flex flex-wrap gap-2" role="group" aria-label="Genre chips">
          {#each genres as g (g.genre)}
            <a
              href="/genres/{encodeURIComponent(g.genre)}"
              class="px-4 py-2 rounded-full text-sm font-medium transition-all btn-tactile touch-44 no-underline hover:scale-[1.02]"
              style="background: var(--color-surface-1); color: var(--text-secondary); border: 1px solid transparent;"
            >
              {g.genre}
              <span class="meta ml-1.5" style="color: var(--text-muted);">{g.album_count}</span>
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
        <!-- Same grouping contract as FilterPills: role=group + a name, so the
             pill row is announced as one control rather than N loose toggles. -->
        <div class="flex flex-wrap gap-2" role="group" aria-label="Years">
          {#each years as y (y.year)}
            <button
              onclick={() => selectYear(y.year)}
              class="px-4 py-2 rounded-full text-sm font-medium transition-all btn-tactile touch-44 hover:scale-[1.02]"
              style={selectedYear === y.year
                ? 'background: var(--color-surface-3); color: var(--text-primary); border: 1px solid var(--border);'
                : 'background: var(--color-surface-1); color: var(--text-secondary); border: 1px solid transparent;'}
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
                class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 gap-5"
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
              <p class="text-sm" style="color: var(--text-tertiary);">
                No albums from {selectedYear}.
              </p>
            {:else}
              <div class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 gap-5">
                {#each yearAlbums as album (album.id)}
                  <AlbumCard {album} />
                {/each}
              </div>
            {/if}
          </div>
        {/if}
      </section>
    {/if}
  {/if}
</div>
