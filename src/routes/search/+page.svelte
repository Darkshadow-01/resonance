<script lang="ts">
  import { searchLocal } from '$lib/services/queries';
  import type { SearchResults } from '$lib/services/types';
  import { getCoverArtUrl, handleImageError } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import TrackRowComponent from '$lib/components/Library/TrackRow.svelte';
  import { Search, Music } from '@lucide/svelte';

  let query = $state('');
  let results: SearchResults = $state({ artists: [], albums: [], tracks: [] });
  let isSearching = $state(false);
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;

  $effect(() => {
    const q = query;
    if (debounceTimer) clearTimeout(debounceTimer);

    if (!q.trim()) {
      results = { artists: [], albums: [], tracks: [] };
      return;
    }

    debounceTimer = setTimeout(async () => {
      isSearching = true;
      try {
        results = await searchLocal(q);
      } catch (e: unknown) {
        console.error(e instanceof Error ? e.message : String(e));
      } finally {
        isSearching = false;
      }
    }, 150);
  });

  const hasResults = $derived(
    results.artists.length > 0 || results.albums.length > 0 || results.tracks.length > 0,
  );
</script>

<div class="p-6 max-w-4xl mx-auto">
  <div class="relative mb-6 max-w-lg">
    <Search
      size={18}
      class="absolute left-3 top-1/2 -translate-y-1/2"
      style="color: var(--text-tertiary);"
    />
    <input
      type="search"
      bind:value={query}
      placeholder="Artists, albums, tracks…"
      class="w-full rounded-full pl-10 pr-4 py-2.5 transition-all"
      style="background: var(--input-bg); border: 1px solid var(--input-border); color: var(--input-text);"
      aria-label="Search library"
    />
    {#if isSearching}
      <div
        class="absolute right-3 top-1/2 -translate-y-1/2 w-4 h-4 border-2 rounded-full animate-spin"
        style="border-color: var(--border-strong); border-top-color: var(--color-white);"
      ></div>
    {/if}
  </div>

  {#if !query.trim()}
    <div class="flex flex-col items-center justify-center py-32" style="color: var(--text-muted);">
      <Search size={48} class="mb-4" />
      <p class="text-lg">Search your library</p>
      <p class="text-sm mt-1">Artists, albums, tracks, genres</p>
    </div>
  {:else if !hasResults && !isSearching}
    <div class="flex flex-col items-center justify-center py-32" style="color: var(--text-muted);">
      <p class="text-lg">No results for "{query}"</p>
      <p class="text-sm mt-1">Try a different search term</p>
    </div>
  {:else}
    <!-- Artists -->
    {#if results.artists.length > 0}
      <section class="mb-8">
        <h2
          class="text-xs font-semibold uppercase tracking-wider mb-3"
          style="color: var(--text-secondary);"
        >
          Artists
        </h2>
        <div class="flex flex-col gap-1">
          {#each results.artists as artist (artist.id)}
            <a
              href="/artist/{artist.id}"
              class="flex items-center gap-3 p-3 rounded-lg transition-colors"
              style="background: transparent;"
              onmouseenter={(e) => (e.currentTarget.style.background = 'var(--track-row-bg-hover)')}
              onmouseleave={(e) => (e.currentTarget.style.background = 'transparent')}
            >
              <div
                class="w-10 h-10 rounded-full flex items-center justify-center shrink-0 font-semibold"
                style="background: var(--bg-elevated); color: var(--text-secondary);"
              >
                {artist.name[0]?.toUpperCase()}
              </div>
              <div class="min-w-0">
                <p class="text-sm font-medium truncate" style="color: var(--text-primary);">
                  {artist.name}
                </p>
                {#if artist.album_count}
                  <p class="text-xs" style="color: var(--text-tertiary);">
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
    {#if results.albums.length > 0}
      <section class="mb-8">
        <h2
          class="text-xs font-semibold uppercase tracking-wider mb-3"
          style="color: var(--text-secondary);"
        >
          Albums
        </h2>
        <div class="flex flex-col gap-1">
          {#each results.albums as album (album.id)}
            {@const albumCover = getCoverArtUrl(auth, album.cover_art, '100')}
            <a
              href="/album/{album.id}"
              class="flex items-center gap-3 p-3 rounded-lg transition-colors"
              style="background: transparent;"
              onmouseenter={(e) => (e.currentTarget.style.background = 'var(--track-row-bg-hover)')}
              onmouseleave={(e) => (e.currentTarget.style.background = 'transparent')}
            >
              <div
                class="w-10 h-10 rounded-lg overflow-hidden shrink-0 flex items-center justify-center"
                style="background: var(--bg-elevated);"
              >
                {#if albumCover}
                  <img
                    src={albumCover}
                    alt={album.name}
                    class="w-full h-full object-cover"
                    loading="lazy"
                    onerror={handleImageError}
                  />
                {:else}
                  <Music size={14} style="color: var(--text-muted);" />
                {/if}
              </div>
              <div class="min-w-0">
                <p class="text-sm font-medium truncate" style="color: var(--text-primary);">
                  {album.name}
                </p>
                <p class="text-xs truncate" style="color: var(--text-tertiary);">
                  {album.artist}{album.year ? ` · ${album.year}` : ''}
                </p>
              </div>
            </a>
          {/each}
        </div>
      </section>
    {/if}

    <!-- Tracks -->
    {#if results.tracks.length > 0}
      <section>
        <h2
          class="text-xs font-semibold uppercase tracking-wider mb-3"
          style="color: var(--text-secondary);"
        >
          Tracks
        </h2>
        <div class="flex flex-col gap-0.5">
          {#each results.tracks as track (track.id)}
            <TrackRowComponent {track} queue={results.tracks} />
          {/each}
        </div>
      </section>
    {/if}
  {/if}
</div>
