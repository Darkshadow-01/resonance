<script lang="ts">
  import { onMount } from 'svelte';
  import { getAllAlbums } from '$lib/services/queries';
  import type { AlbumRow } from '$lib/services/types';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import CdShelfDeck from '$lib/components/Home/CdShelfDeck.svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import CommandPalette from '$lib/components/CommandPalette/CommandPalette.svelte';
  import { Tabs, Card } from '$lib/components/ui';
  import { Disc3, Play } from '@lucide/svelte';
  import { auth } from '$lib/stores/auth.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { formatDuration } from '$lib/utils/format';

  let albums = $state<AlbumRow[]>([]);
  let loading = $state(true);
  let genre = $state('all');

  const genres = $derived.by(() => {
    const unique = [...new Set(albums.map((a) => a.genre).filter((g): g is string => Boolean(g)))].sort();
    return [{ value: 'all', label: 'All' }, ...unique.slice(0, 5).map((g) => ({ value: g, label: g }))];
  });

  const filteredAlbums = $derived(
    genre === 'all' ? albums : albums.filter((a) => a.genre === genre),
  );

  onMount(async () => {
    try {
      albums = await getAllAlbums(60, 0, { key: 'created', dir: 'desc' });
    } catch (e: unknown) {
      console.error('Failed to load shelf albums:', sanitizeErrorMessage(e));
    } finally {
      loading = false;
    }
  });
</script>

<div class="px-4 sm:px-10 pt-6 sm:pt-8 pb-8 max-w-[1440px] mx-auto animate-lg-pop">
  <header class="flex flex-wrap items-end justify-between gap-4 mb-7">
    <div>
      <p class="text-xs text-[var(--text-tertiary)] mb-1">Chilpa-style listening space</p>
      <h1
        class="text-4xl sm:text-5xl tracking-tight text-[var(--text-primary)] leading-none"
        style:font-family="var(--font-display)"
      >
        Shelf &amp; Deck
      </h1>
    </div>

    {#if genres.length > 1}
      <Tabs
        ariaLabel="Filter shelf by genre"
        items={genres}
        value={genre}
        onchange={(val) => (genre = val)}
      />
    {/if}
  </header>

  {#if loading}
    <Card class="p-8 h-64 animate-pulse" sheen={false}></Card>
  {:else if filteredAlbums.length === 0}
    <EmptyState
      icon={Disc3}
      title="No releases on your shelf"
      description="Sync your server library to arrange albums onto the glass listening deck."
      action={{ label: 'Go to library', href: '/' }}
    />
  {:else}
    <CdShelfDeck albums={filteredAlbums} />

    <!-- Secondary editorial sleeve grid -->
    <section class="mt-10" aria-label="Full collection sleeves">
      <div class="flex items-center justify-between mb-4">
        <h2
          class="text-2xl tracking-tight text-[var(--text-primary)]"
          style:font-family="var(--font-display)"
        >
          Collection
        </h2>
        <span class="text-xs text-[var(--text-tertiary)] tabular-nums">
          {filteredAlbums.length} {filteredAlbums.length === 1 ? 'album' : 'albums'}
        </span>
      </div>

      <div class="grid grid-cols-2 sm:grid-cols-3 desktop:grid-cols-4 gap-5">
        {#each filteredAlbums as album (album.id)}
          {@const cover = getCoverArtUrl(auth, album.cover_art, '300')}
          <a href="/album/{album.id}" class="no-underline group block">
            <Card interactive class="p-3.5 h-full flex flex-col">
              <div class="lg-jewel aspect-square w-full overflow-hidden flex mb-3 bg-[var(--color-surface-2)]">
                <div class="lg-jewel-spine w-2 shrink-0 h-full border-r border-[rgba(255,255,255,0.14)]" aria-hidden="true"></div>
                <div class="relative flex-1 h-full overflow-hidden">
                  {#if cover}
                    <img
                      src={cover}
                      alt={album.name}
                      referrerpolicy="no-referrer"
                      class="w-full h-full object-cover scale-[1.03] transition-transform duration-500 ease-[cubic-bezier(0.16,1,0.3,1)] group-hover:scale-[1.08]"
                    />
                  {:else}
                    <div class="w-full h-full flex items-center justify-center bg-[var(--color-surface-3)] text-[var(--text-muted)]">
                      <Disc3 size={28} />
                    </div>
                  {/if}
                  <span class="absolute bottom-2.5 right-2.5 z-10 w-8 h-8 rounded-full bg-[var(--accent)] text-[var(--color-surface-0)] flex items-center justify-center opacity-0 translate-y-1 group-hover:opacity-100 group-hover:translate-y-0 transition-all duration-200 shadow-lg">
                    <Play size={13} fill="currentColor" class="ml-0.5" />
                  </span>
                </div>
              </div>
              <p class="text-sm font-medium text-[var(--text-primary)] truncate">{album.name}</p>
              <p class="text-xs text-[var(--text-tertiary)] truncate mt-0.5">
                {album.artist}
                {#if album.year}
                  · {album.year}
                {/if}
                · {formatDuration(album.duration ?? 0)}
              </p>
            </Card>
          </a>
        {/each}
      </div>
    </section>
  {/if}
</div>

<CommandPalette />
