<script lang="ts">
  import type { AlbumRow } from '$lib/services/types';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { formatAlbumDate } from '$lib/utils/format';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import { CloudDownload, Check, Disc3 } from '@lucide/svelte';
  import StarButton from '$lib/components/Common/StarButton.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';

  let { album, showDate = false }: { album: AlbumRow; showDate?: boolean } = $props();
  let isDownloading = $state(false);

  const coverUrl = $derived(getCoverArtUrl(auth, album.cover_art, '300'));
  const createdLabel = $derived(showDate ? formatAlbumDate(album.created) : '');
  // Doc card accent: a hairline across the artwork's top, rotating through the
  // design's five-step sequence so a shelf reads as varied sleeves, not one
  // template — teal, amber, clay, coral, and the warmer clay. The two clay
  // steps are the quiet ones between the loud ones, so five cards still read
  // as one family (doc frames "Mobile 01 · Home" and "Desktop 01 · Home").
  const accents = [
    'var(--color-teal-400)',
    'var(--accent)',
    'var(--color-clay-400)',
    'var(--color-coral-500)',
    'var(--color-clay-500)',
  ];
  const accent = $derived(
    accents[[...album.id].reduce((h, c) => h + c.charCodeAt(0), 0) % accents.length],
  );

  async function downloadAlbum(e: Event) {
    e.preventDefault();
    e.stopPropagation();
    if (isDownloading) return;
    isDownloading = true;
    try {
      await downloads.downloadAlbum(album.id, {
        title: album.name,
        artist: album.artist,
        coverArt: album.cover_art,
      });
    } catch (e) {
      console.error('Download failed:', sanitizeErrorMessage(e));
    } finally {
      isDownloading = false;
    }
  }
</script>

<article
  class="group relative flex flex-col w-full min-w-0 rounded-2xl p-2 border border-[rgba(255,255,255,0.08)] bg-[rgba(28,25,22,0.44)] hover:bg-[rgba(38,34,30,0.62)] hover:border-[rgba(255,255,255,0.18)] hover:-translate-y-0.5 transition-[transform,border-color,background-color] duration-300 ease-[cubic-bezier(0.16,1,0.3,1)]"
>
  <a href="/album/{album.id}" class="block rounded-xl no-underline">
    <div class="lg-jewel relative mb-2.5 overflow-hidden rounded-xl flex">
      <div class="lg-jewel-spine w-1.5 shrink-0 border-r border-[rgba(255,255,255,0.12)]" aria-hidden="true"></div>
      <div class="relative flex-1 overflow-hidden">
        <Artwork
          src={coverUrl}
          alt=""
          fallbackIcon={Disc3}
          className="aspect-square scale-[1.03] transition-transform duration-500 ease-[cubic-bezier(0.16,1,0.3,1)] group-hover:scale-[1.08]"
          showGradient
        />
        <!-- Legibility scrims for the overlaid title / meta -->
        <div
          aria-hidden="true"
          class="absolute inset-x-0 top-0 h-14 pointer-events-none bg-gradient-to-b from-[rgba(13,11,9,0.5)] to-transparent"
        ></div>
        <div
          aria-hidden="true"
          class="absolute inset-x-0 bottom-0 h-12 pointer-events-none bg-gradient-to-t from-[rgba(13,11,9,0.62)] to-transparent"
        ></div>
        <div
          aria-hidden="true"
          class="absolute inset-x-0 top-0 h-0.5 pointer-events-none"
          style:background={accent}
        ></div>
        <h3
          class="absolute top-2 left-2.5 right-9 truncate text-base leading-tight text-[var(--text-primary)]"
          title={album.name}
          style:font-family="var(--font-display)"
        >
          {album.name}
        </h3>
        <p
          class="absolute bottom-2 left-2.5 right-2.5 truncate text-[11px] text-[var(--text-secondary)]"
          title={album.year ? `${album.artist} · ${album.year}` : album.artist}
        >
          {album.artist}{album.year ? ` · ${album.year}` : ''}
        </p>
      </div>
    </div>

    <div class="min-w-0 px-0.5 pr-12">
      <p
        class="text-sm font-medium truncate leading-snug text-[var(--album-card-text)]"
        title={album.name}
      >
        {album.name}
      </p>
      <p
        class="text-xs truncate leading-snug mt-0.5 text-[var(--album-card-text-secondary)]"
        title={album.artist}
      >
        {album.artist}
      </p>
      {#if createdLabel}
        <p
          class="text-xs truncate leading-snug mt-0.5 text-[var(--text-tertiary)]"
          title={createdLabel}
        >
          {createdLabel}
        </p>
      {/if}
    </div>
  </a>

  <!-- Download button outside link -->
  <!--
    Reveal model: the card's two overlays used to be hover-only, which makes
    them invisible to keyboard users (and unreachable on touch, where there is
    no hover at all). They now show on hover, when something inside them has
    focus, and on devices that cannot hover.

    StarButton sits outside the <a> as well: a button inside an anchor is
    invalid HTML, and the browser resolves the conflict by navigating on
    activate — tapping the star would have opened the album instead of
    favouriting it.
  -->
  <div
    class="absolute bottom-2 right-2 z-20 opacity-0 group-hover:opacity-100 focus-within:opacity-100 [@media(hover:none)]:opacity-100 transition-opacity duration-base"
  >
    <button
      onclick={downloadAlbum}
      aria-disabled={isDownloading ? 'true' : undefined}
      class="p-2 rounded-full transition aria-disabled:opacity-50"
      style="background: rgba(0, 0, 0, 0.55); border: var(--border-w) solid rgba(255, 255, 255, 0.1); color: var(--text-primary);"
      aria-label="Download album {album.name}"
    >
      {#if isDownloading}
        <Check size={14} style="color: var(--success-light);" />
      {:else}
        <CloudDownload size={14} />
      {/if}
    </button>
  </div>

  <div
    class="absolute top-2 right-2 z-20 opacity-0 group-hover:opacity-100 focus-within:opacity-100 [@media(hover:none)]:opacity-100 transition-opacity duration-base"
  >
    <div
      class="flex items-center justify-center p-1.5 rounded-full"
      style="background: rgba(0, 0, 0, 0.55); border: var(--border-w) solid rgba(255, 255, 255, 0.1);"
    >
      <!-- No 44px touch halo (class=""): the wrapper only pads the star to a
           30px target, so a halo would cover the card's top-right corner and
           turn artwork taps into favourite triggers. -->
      <StarButton id={album.id} type="album" starred={!!album.starred} label={album.name} class="" />
    </div>
  </div>
</article>
