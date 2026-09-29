<script lang="ts">
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { getArtist, getAlbumsByArtist, getArtistInfo } from '$lib/services/queries';
  import type { ArtistRow, AlbumRow } from '$lib/services/types';
  import type { ArtistInfo as ArtistInfoData } from '$lib/services/queries';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import AlbumCard from '$lib/components/Library/AlbumCard.svelte';
  import StarButton from '$lib/components/Common/StarButton.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import Skeleton from '$lib/components/Common/Skeleton.svelte';
  import SectionHeader from '$lib/components/Common/SectionHeader.svelte';
  import { ArrowLeft, Users } from '@lucide/svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import { Disc3 } from '@lucide/svelte';

  let artistId = $page.params.id;
  let artist: ArtistRow | null = $state(null);
  let albums: AlbumRow[] = $state([]);
  let info: ArtistInfoData | null = $state(null);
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
    // Non-fatal enrichment: bio/image when server supports getArtistInfo2.
    if (artistId) {
      try {
        info = await getArtistInfo(artistId);
      } catch {
        info = null;
      }
    }
  });

  /**
   * `info.image_url` comes from the remote server (`get_artist_info`) and is
   * rendered straight into `<img src>` — allowlist schemes at the sink so a
   * hostile/on-path server can't hand us `javascript:`/`data:`/`file:`.
   * `http:` kept (plain-HTTP Navidrome is supported), `cover:` is our local
   * protocol, leading `/` is same-origin. Everything else → default artwork.
   */
  const safeRemoteImage = (u: string | null | undefined): string | null =>
    u && /^(https?:|cover:|\/)/i.test(u.trim()) ? u : null;

  const coverUrl = $derived.by(() => {
    const remote = safeRemoteImage(info?.image_url);
    if (remote) return remote;
    const a = artist;
    return a ? getCoverArtUrl(auth, a.cover_art, '600') : null;
  });
</script>

<div class="min-h-full">
  {#if isLoading}
    <div class="px-8 pt-6 pb-8" role="status" aria-busy="true" aria-label="Loading artist">
      <Skeleton width="4rem" height="1rem" class="mb-6" />
      <div class="flex flex-col md:flex-row items-center md:items-end gap-8">
        <Skeleton width="13rem" height="13rem" radius="9999px" />
        <div class="flex flex-col gap-3 items-center md:items-start flex-1">
          <Skeleton width="5rem" height="0.7rem" />
          <Skeleton width="14rem" height="2.5rem" />
          <Skeleton width="6rem" height="0.85rem" />
        </div>
      </div>
      <div class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 gap-5 mt-10">
        {#each Array.from({ length: 6 }) as _, i (i)}
          <div class="flex flex-col gap-2.5">
            <Skeleton width="100%" height="auto" radius="var(--radius-lg)" class="aspect-square" />
            <Skeleton width="70%" height="0.85rem" />
            <Skeleton width="50%" height="0.7rem" />
          </div>
        {/each}
      </div>
      <span class="sr-only">Loading artist...</span>
    </div>
  {:else if artist}
    <!-- Hero Section with Blurred Background -->
    <div class="relative">
      <!-- Blurred background -->
      {#if coverUrl}
        <div class="absolute inset-0 overflow-hidden" style="height: 340px;">
          <img
            src={coverUrl}
            alt=""
            class="w-full h-full object-cover scale-110 blur-[60px] opacity-30"
          />
          <div
            class="absolute inset-0"
            style="background: linear-gradient(to bottom, transparent 0%, var(--bg) 100%);"
          ></div>
        </div>
      {/if}

      <div class="relative px-8 pt-6 pb-8">
        <!-- Back button -->
        <a
          href="/"
          class="inline-flex items-center gap-1.5 text-sm font-medium mb-6 transition-colors no-underline touch-44"
          style="color: var(--text-secondary);"
        >
          <ArrowLeft size={16} />
          Back
        </a>

        <!-- Artist hero -->
        <div class="flex flex-col md:flex-row items-center md:items-end gap-8">
          <!-- Avatar -->
          <div class="w-48 h-48 md:w-52 md:h-52 shrink-0 animate-scale-in">
            <Artwork
              src={coverUrl}
              alt={artist.name}
              letterFallback={artist.name[0]?.toUpperCase()}
              fadeIn={false}
              className="w-full h-full rounded-full shadow-2xl"
            />
          </div>

          <!-- Info -->
          <div class="flex flex-col justify-end text-center md:text-left pb-2 animate-fade-in">
            <p class="eyebrow mb-3">Artist</p>
            <div class="flex items-center gap-3 justify-center md:justify-start">
              <h1 class="heading heading-1 heading-serif">{artist.name}</h1>
              <StarButton id={artist.id} type="artist" starred={!!artist.starred} />
            </div>
            {#if artist.album_count}
              <p class="meta mt-3" style="color: var(--text-secondary);">
                {artist.album_count}
                {artist.album_count === 1 ? 'album' : 'albums'}
              </p>
            {/if}
          </div>
        </div>
      </div>
    </div>

    <!-- Bio (getArtistInfo2 — plain text, never {@html}) -->
    {#if info?.bio}
      <div class="px-8 pb-8 max-w-3xl">
        <p class="text-sm leading-relaxed" style="color: var(--text-secondary);">
          {info.bio}
        </p>
      </div>
    {/if}

    <!-- Albums Grid -->
    <div class="px-8 pb-12">
      <SectionHeader title="Albums" count={albums.length} />
      {#if albums.length === 0}
        <EmptyState
          icon={Disc3}
          title="No albums found"
          description="This artist doesn't have any albums in your library."
        />
      {:else}
        <div class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 gap-5">
          {#each albums as album, i (album.id)}
            <div class="animate-fade-in-up" style="animation-delay: {Math.min(i * 30, 300)}ms;">
              <AlbumCard {album} />
            </div>
          {/each}
        </div>
      {/if}
    </div>
  {:else}
    <div class="px-8 py-16">
      <EmptyState
        icon={Users}
        title="Artist not found"
        description="This artist may have been removed."
      />
    </div>
  {/if}
</div>
