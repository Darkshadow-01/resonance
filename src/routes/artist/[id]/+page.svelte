<script lang="ts">
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { getArtist, getAlbumsByArtist } from '$lib/services/queries';
  import type { ArtistRow, AlbumRow } from '$lib/services/types';
  import { handleError } from '$lib/services/error';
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
      console.error(handleError(e));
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
    <a href="/" class="text-zinc-400 hover:text-white transition-colors">
      <ArrowLeft size={20} />
    </a>
    <h1 class="text-lg font-bold tracking-tight truncate">
      {artist ? artist.name : 'Loading...'}
    </h1>
  </header>

  {#if isLoading}
    <div class="flex justify-center py-24">
      <div class="w-8 h-8 border-2 border-white/30 border-t-white rounded-full animate-spin"></div>
    </div>
  {:else if artist}
    <div class="flex flex-col md:flex-row items-center md:items-end gap-6 mb-12">
      <div
        class="w-48 h-48 rounded-full overflow-hidden bg-zinc-800 shrink-0 shadow-xl border-4 border-zinc-900 flex items-center justify-center"
      >
        {#if coverUrl}
          <img
            src={coverUrl}
            alt={artist.name}
            class="w-full h-full object-cover"
            onerror={handleImageError}
          />
        {:else}
          <span class="text-4xl font-bold text-zinc-500">{artist.name[0]?.toUpperCase()}</span>
        {/if}
      </div>
      <div class="text-center md:text-left">
        <p class="text-xs font-semibold text-zinc-400 uppercase tracking-wider mb-2">Artist</p>
        <div class="flex items-center gap-3">
          <h2 class="text-5xl font-bold tracking-tight mb-2">{artist.name}</h2>
          <StarButton id={artist.id} type="artist" starred={!!artist.starred} />
        </div>
        {#if artist.album_count}
          <p class="text-zinc-400">{artist.album_count} Albums</p>
        {/if}
      </div>
    </div>

    <h3 class="text-xl font-bold mb-4">Albums</h3>
    {#if albums.length === 0}
      <p class="text-zinc-500">No albums found for this artist.</p>
    {:else}
      <div class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 gap-4">
        {#each albums as album (album.id)}
          <AlbumCard {album} />
        {/each}
      </div>
    {/if}
  {:else}
    <p class="text-center text-zinc-500 py-24">Artist not found</p>
  {/if}
</div>
