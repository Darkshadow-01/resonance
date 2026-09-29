<script lang="ts">
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { getAlbumsByGenre } from '$lib/services/queries';
  import type { AlbumRow } from '$lib/services/types';
  import AlbumCard from '$lib/components/Library/AlbumCard.svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import Skeleton from '$lib/components/Common/Skeleton.svelte';
  import Heading from '$lib/components/Common/Heading.svelte';
  import { ArrowLeft, Tag } from '@lucide/svelte';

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
  let albums: AlbumRow[] = $state([]);
  let isLoading = $state(true);

  onMount(async () => {
    if (!genre) return;
    try {
      albums = await getAlbumsByGenre(genre);
    } catch (e: unknown) {
      console.error(e instanceof Error ? e.message : String(e));
    } finally {
      isLoading = false;
    }
  });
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
    />
  {:else}
    <div class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 gap-5">
      {#each albums as album (album.id)}
        <AlbumCard {album} />
      {/each}
    </div>
  {/if}
</div>
