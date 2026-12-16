<script lang="ts">
  /**
   * Queue as a route (ticket 25) — replaces the palette's queue dialog so the
   * queue is linkable, Back-closable, and reachable from anywhere. Layout
   * chrome (mini dock, bottom nav) stays visible around it.
   */
  import { handleBackClick } from '$lib/utils/navigation';
  import QueueList from '$lib/components/Player/QueueList.svelte';
  import QueueHeader from '$lib/components/Player/QueueHeader.svelte';
  import CommandPalette from '$lib/components/CommandPalette/CommandPalette.svelte';
</script>

<svelte:head>
  <title>Queue · Resonance</title>
</svelte:head>

<div
  class="w-full max-w-md mx-auto px-4 py-6 flex flex-col gap-4"
  style="height: min(36rem, calc(100vh - 12rem));"
>
  <div class="flex items-center gap-3 shrink-0">
    <a
      href="/"
      class="inline-flex h-11 w-11 items-center justify-center rounded-full text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--color-surface-2)] transition-colors"
      aria-label="Back to home"
      onclick={(event) => handleBackClick(event, window.history)}
    >
      <!-- ArrowLeft -->
      <svg
        xmlns="http://www.w3.org/2000/svg"
        width="20"
        height="20"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true"
      >
        <path d="m12 19-7-7 7-7" /><path d="M19 12H5" />
      </svg>
    </a>
    <h1 class="text-2xl" style="font-family: var(--font-display);">Queue</h1>
    <div class="ml-auto">
      <QueueHeader />
    </div>
  </div>

  <!-- min-h-0 so the list scrolls instead of the page. The page's chrome is the
       back link + title above; the shared list/header carry no "Up Next" — that
       heading belongs to the in-player sheet (QueuePanel). -->
  <div class="min-h-0 flex-1 flex flex-col">
    <QueueList />
  </div>
</div>

<CommandPalette />
