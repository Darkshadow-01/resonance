<script lang="ts">
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { getArtist, getAlbumsByArtist } from '$lib/services/queries';
  import type { ArtistRow, AlbumRow } from '$lib/services/types';
  import { getCoverArtUrl, handleImageError } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import AlbumCard from '$lib/components/Library/AlbumCard.svelte';
  import StarButton from '$lib/components/Common/StarButton.svelte';
  import { ArrowLeft } from '@lucide/svelte';

  let artistId = $page.params.id;
  let artist: ArtistRow | null = $state(null);
  let albums: AlbumRow[] = $state([]);
  let isLoading = $state(true);

  onMount(async () => {
    if (!artistId) return;
    try {
      artist = await getArtist(artistId);
      albums = await getAlbumsByArtist(artistId);
    } catch (e: unknown) {
      console.error(e instanceof Error ? e.message : String(e));
    } finally {
      isLoading = false;
    }
  });

  const coverUrl = $derived.by(() => {
    const a = artist;
    return a ? getCoverArtUrl(auth, a.cover_art, '500') : null;
  });
</script>

<div class="p-6 max-w-5xl mx-auto">
  <header class="flex items-center gap-4 mb-6">
    <a href="/" class="transition-colors" style="color: var(--text-secondary);">
      <ArrowLeft size={20} />
    </a>
    <h1 class="text-lg font-bold tracking-tight truncate" style="color: var(--text-primary);">
      {artist ? artist.name : 'Loading...'}
    </h1>
  </header>

  {#if isLoading}
    <div class="flex justify-center py-24">
      <div
        class="w-8 h-8 border-2 rounded-full animate-spin"
        style="border-color: rgba(255,255,255,0.3); border-top-color: var(--color-white);"
      ></div>
    </div>
  {:else if artist}
    <div class="flex flex-col md:flex-row items-center md:items-end gap-6 mb-12">
      <div
        class="w-48 h-48 rounded-full overflow-hidden shrink-0 shadow-xl flex items-center justify-center"
        style="background: var(--bg-elevated); border: 4px solid var(--bg);"
      >
        {#if coverUrl}
          <img
            src={coverUrl}
            alt={artist.name}
            class="w-full h-full object-cover"
            onerror={handleImageError}
          />
        {:else}
          <span class="text-4xl font-bold" style="color: var(--text-tertiary);">
            {artist.name[0]?.toUpperCase()}
          </span>
        {/if}
      </div>
      <div class="text-center md:text-left">
        <p
          class="text-xs font-semibold uppercase tracking-wider mb-2"
          style="color: var(--text-secondary);"
        >
          Artist
        </p>
        <div class="flex items-center gap-3">
          <h2
            class="text-5xl font-bold tracking-tight mb-2"
            style="color: var(--text-primary); font-family: var(--font-heading);"
          >
            {artist.name}
          </h2>
          <StarButton id={artist.id} type="artist" starred={!!artist.starred} />
        </div>
        {#if artist.album_count}
          <p style="color: var(--text-secondary);">{artist.album_count} Albums</p>
        {/if}
      </div>
    </div>

    <h3 class="text-xl font-bold mb-4" style="color: var(--text-primary);">Albums</h3>
    {#if albums.length === 0}
      <p style="color: var(--text-tertiary);">No albums found for this artist.</p>
    {:else}
      <div class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 gap-4">
        {#each albums as album (album.id)}
          <AlbumCard {album} />
        {/each}
      </div>
    {/if}
  {:else}
    <p class="text-center py-24" style="color: var(--text-tertiary);">Artist not found</p>
  {/if}
</div>
