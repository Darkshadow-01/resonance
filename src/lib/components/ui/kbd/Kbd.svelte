<script lang="ts">
  import { cn } from '$lib/utils/cn';
  import type { Snippet } from 'svelte';

  let { class: className = '', children }: { class?: string; children?: Snippet } = $props();
</script>

<kbd
  class={cn(
    'inline-flex h-5 items-center justify-center rounded-md border border-[rgba(255,255,255,0.14)] bg-[rgba(255,255,255,0.06)] px-1.5 font-mono text-[10px] font-medium text-[var(--text-tertiary)] shadow-[inset_0_1px_0_rgba(255,255,255,0.12)] whitespace-nowrap shrink-0',
    className,
  )}
>
  {@render children?.()}
</kbd>
