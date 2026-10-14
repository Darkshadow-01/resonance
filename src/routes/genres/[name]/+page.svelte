<script lang="ts">
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { getAlbumsByGenre } from '$lib/services/queries';
  import { runSync } from '$lib/services/sync';
  import type { AlbumRow } from '$lib/services/types';
  import AlbumCard from '$lib/components/Library/AlbumCard.svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import Skeleton from '$lib/components/Common/Skeleton.svelte';
  import Heading from '$lib/components/Common/Heading.svelte';
  import { ArrowLeft, Tag } from '@lucide/svelte';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import CommandPalette from '$lib/components/CommandPalette/CommandPalette.svelte';
  import SortControl from '$lib/components/Controls/SortControl.svelte';
  import { sortRows, albumComparator, ALBUM_SORT_OPTIONS, ALBUM_SORT_DEFAULT } from '$lib/services/sort';
  import type { SortChoice, SortDirection } from '$lib/services/sort';
  import { getSortChoice, setSortChoice } from '$lib/services/sortPrefs';

  // SvelteKit route params arrive already decoded, so this second decode is a
  // nicety — but a genre containing a literal `%` (`100%`) would throw URIError
  // and drop the whole page to the error boundary. Decode defensively.
  const genre = $derived.by(() => {
    const raw = $page.params.name ?? '';
    try {
      return decodeURIComponent(raw);
    } catch {
      return raw;
    }
  });

  /**
   * Matches the app's `PAGE_SIZE` (and the backend's `ALBUM_PAGE_DEFAULT`), so
   * a genre grid pages in the same units as the home shelf — and, because the
   * backend clamps whatever it is given, an omitted pair is never "unbounded".
   */
  const PAGE_SIZE = 60;

  let albums: AlbumRow[] = $state([]);
  let hasMore = $state(false);
  let isLoading = $state(true);
  let isLoadingMore = $state(false);
  let isSyncing = $state(false);
  /** Generation counter, so a slow page can't append itself to a newer load. */
  let albumRequest = 0;

  // --- Sort (P1-4): client-side over loaded rows, persisted per surface.
  let albumSort = $state<SortChoice>(
    getSortChoice(
      'genre-albums',
      ALBUM_SORT_DEFAULT,
      ALBUM_SORT_OPTIONS.map((o) => o.value),
    ),
  );

  function onAlbumSort(key: string, dir: SortDirection) {
    albumSort = { key, dir };
    setSortChoice('genre-albums', albumSort);
  }

  const sortedAlbums = $derived(
    sortRows(albums, albumComparator(albumSort.key, albumSort.dir)),
  );

  onMount(loadAlbums);

  async function loadAlbums() {
    const gen = ++albumRequest;
    const forGenre = genre;
    if (!forGenre) return;
    try {
      const page = await getAlbumsByGenre(forGenre, PAGE_SIZE, 0);
      if (gen !== albumRequest) return;
      albums = page.albums;
      hasMore = page.has_more;
    } catch (e: unknown) {
      console.error('Failed to load genre albums:', sanitizeErrorMessage(e));
    } finally {
      if (gen === albumRequest) isLoading = false;
    }
  }

  /** Fetch the next page and append it — the backend says whether more exist. */
  async function loadMore() {
    if (isLoadingMore || !hasMore) return;
    const gen = albumRequest;
    const forGenre = genre;
    isLoadingMore = true;
    try {
      const page = await getAlbumsByGenre(forGenre, PAGE_SIZE, albums.length);
      if (gen !== albumRequest) return;
      albums = [...albums, ...page.albums];
      hasMore = page.has_more;
    } catch (e: unknown) {
      console.error('Failed to load more genre albums:', sanitizeErrorMessage(e));
    } finally {
      isLoadingMore = false;
    }
  }

  /** Same runSync entry point the home/settings/playlists pages use. */
  async function sync() {
    if (isSyncing) return;
    isSyncing = true;
    try {
      await runSync({ onSuccess: loadAlbums });
    } finally {
      isSyncing = false;
    }
  }
</script>

<div class="px-8 py-6 max-w-5xl mx-auto">
  <a
    href="/genres"
    class="inline-flex items-center gap-1.5 text-sm mb-6 no-underline transition-colors btn-tactile touch-44"
    style="color: var(--text-tertiary);"
  >
    <ArrowLeft size={16} />
    Browse
  </a>

  <Heading level={1} class="mb-8">{genre}</Heading>

  {#if isLoading}
    <div
      class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 gap-5"
      role="status"
      aria-busy="true"
      aria-label="Loading albums"
    >
      {#each Array.from({ length: 12 }) as _, i (i)}
        <div class="flex flex-col gap-2.5">
          <Skeleton width="100%" height="auto" radius="var(--radius-lg)" class="aspect-square" />
          <Skeleton width="70%" height="0.85rem" />
          <Skeleton width="50%" height="0.7rem" />
        </div>
      {/each}
      <span class="sr-only">Loading albums...</span>
    </div>
  {:else if albums.length === 0}
    <EmptyState
      icon={Tag}
      title="No albums in this genre"
      description="Sync your library or try another genre."
      action={{ label: isSyncing ? 'Syncing…' : 'Sync library', onclick: sync }}
    />
  {:else}
    <div class="mb-4 flex flex-wrap items-center justify-end gap-3">
      <SortControl
        options={ALBUM_SORT_OPTIONS}
        value={albumSort.key}
        direction={albumSort.dir}
        label="Sort albums"
        defaultValue={ALBUM_SORT_DEFAULT.key}
        defaultDirection={ALBUM_SORT_DEFAULT.dir}
        disabled={isLoadingMore || isSyncing}
        onchange={onAlbumSort}
      />
    </div>
    <div class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 gap-5">
      {#each sortedAlbums as album (album.id)}
        <AlbumCard {album} />
      {/each}
    </div>
    {#if hasMore}
      <div class="mt-8 flex justify-center">
        <button
          onclick={loadMore}
          disabled={isLoadingMore}
          class="btn btn-secondary px-6 py-3 rounded-full text-sm font-medium btn-tactile touch-44 disabled:opacity-50"
        >
          {isLoadingMore ? 'Loading…' : 'Load more albums'}
        </button>
      </div>
    {/if}
  {/if}
</div>

<CommandPalette />
