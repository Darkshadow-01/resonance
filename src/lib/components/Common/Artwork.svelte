<script lang="ts">
  import { Music } from '@lucide/svelte';
  import type { Component } from 'svelte';

  let {
    src,
    alt = '',
    fallbackIcon: FallbackIcon = Music,
    letterFallback,
    fadeIn = true,
    showGradient = false,
    showPlayAffordance = false,
    aspect = 'square',
    className = '',
    ariaLabel,
  }: {
    src?: string | null;
    alt?: string;
    fallbackIcon?: Component;
    letterFallback?: string;
    fadeIn?: boolean;
    showGradient?: boolean;
    showPlayAffordance?: boolean;
    /**
     * The reserved slot, and the reason a cover can be dropped into a grid
     * without reflowing it: the container carries an intrinsic aspect ratio, so
     * the box exists *before* the bytes arrive — and the fallback icon has a
     * box to sit in rather than a zero-height one.
     *
     * `'square'` is the default because every cover here is square: albums,
     * playlists, and artists (circular, which is still 1:1). It is inert
     * wherever the caller already fixes both axes — a `w-* h-*` class, or a
     * sized or `aspect-*` parent — since a resolved width *and* height win over
     * `aspect-ratio`; it only fills in the case that was previously
     * unreserved. `'video'` is for a 16:9 slot; `'none'` is the escape hatch
     * for a non-square, self-sizing caller.
     */
    aspect?: 'square' | 'video' | 'none';
    className?: string;
    ariaLabel?: string;
  } = $props();

  const ASPECT_CLASS = {
    square: 'aspect-square',
    video: 'aspect-video',
    none: '',
  } as const;

  let isImageLoaded = $state(false);
  let hasError = $state(false);

  function handleImageError() {
    hasError = true;
    isImageLoaded = false;
  }
</script>

<div
  class="{ASPECT_CLASS[aspect]} relative overflow-hidden bg-[var(--bg-elevated)] {className}"
  role={ariaLabel ? 'img' : undefined}
  aria-label={ariaLabel || undefined}
>
  {#if src && !hasError}
    <img
      {src}
      {alt}
      class="w-full h-full object-cover {fadeIn ? 'transition-opacity duration-slow ease-in' : ''}"
      style="opacity: {isImageLoaded ? 1 : 0};"
      onload={() => (isImageLoaded = true)}
      loading="lazy"
      onerror={handleImageError}
    />
  {/if}

  {#if !isImageLoaded}
    <div
      class="absolute inset-0 -z-10 flex items-center justify-center"
      style="color: var(--text-muted);"
      aria-hidden="true"
    >
      {#if letterFallback}
        <span class="font-bold" style="font-size: min(2.5em, 40%);">
          {letterFallback}
        </span>
      {:else}
        <FallbackIcon size={40} strokeWidth={1.5} />
      {/if}
    </div>
  {/if}

  {#if showGradient}
    <div
      class="absolute inset-x-0 bottom-0 h-16 pointer-events-none opacity-0 group-hover:opacity-100 transition-opacity duration-base z-10"
      style="background: linear-gradient(to top, rgba(0, 0, 0, 0.6), transparent);"
      aria-hidden="true"
    ></div>
  {/if}

  {#if showPlayAffordance}
    <div
      class="absolute inset-0 flex items-center justify-center opacity-0 group-hover:opacity-100 transition-opacity duration-base z-10"
      aria-hidden="true"
    >
      <div
        class="rounded-full p-3"
        style="background: var(--accent); box-shadow: var(--shadow-md);"
      >
        <svg
          xmlns="http://www.w3.org/2000/svg"
          width="24"
          height="24"
          viewBox="0 0 24 24"
          style="fill: var(--color-surface-0);"
          stroke="none"
        >
          <polygon points="6 3 20 12 6 21 6 3" />
        </svg>
      </div>
    </div>
  {/if}
</div>
