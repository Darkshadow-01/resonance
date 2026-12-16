<script lang="ts">
  import { ChevronLeft } from '@lucide/svelte';
  import type { Snippet } from 'svelte';

  let {
    backHref = '/',
    backLabel = 'Back',
    backText,
    onBack,
    actions,
    contained = false,
  }: {
    backHref?: string;
    backLabel?: string;
    backText?: string;
    onBack?: (event: MouseEvent) => void;
    actions?: Snippet;
    contained?: boolean;
  } = $props();

  const resolvedText = $derived(backText ?? (backLabel === 'Back' ? 'Back' : 'Back to playlists'));
</script>

<div
  class="sticky top-3 md:static z-30 flex items-center justify-between gap-2 {contained
    ? 'px-0 pt-2 md:pt-0 pb-3 md:pb-5'
    : 'px-4 md:px-8 pt-3 md:pt-6 pb-1 md:pb-4'} pointer-events-none md:pointer-events-auto"
>
  <a
    href={backHref}
    onclick={onBack}
    aria-label={backLabel}
    class="pointer-events-auto glass glass-liquid-circle w-11 h-11 md:w-auto md:h-9 md:px-3.5 min-w-11 min-h-11 md:min-h-9 rounded-full flex items-center justify-center gap-1.5 text-sm font-medium text-[var(--text-primary)] no-underline btn-tactile"
  >
    <ChevronLeft size={20} strokeWidth={2.2} aria-hidden="true" />
    <span class="hidden md:inline">{resolvedText}</span>
  </a>

  {#if actions}
    <div
      class="pointer-events-auto glass glass-liquid-pill h-11 md:h-10 px-1.5 rounded-full flex items-center gap-0.5"
    >
      {@render actions()}
    </div>
  {/if}
</div>
