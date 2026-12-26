<script lang="ts">
  import { cn } from '$lib/utils/cn';
  import type { HTMLInputAttributes } from 'svelte/elements';

  let {
    class: className = '',
    value = $bindable(''),
    ...rest
  }: HTMLInputAttributes & { class?: string; value?: string } = $props();
</script>

<input
  bind:value
  class={cn(
    'flex h-11 w-full rounded-xl bg-[rgba(255,255,255,0.04)] border border-[rgba(255,255,255,0.12)] px-4 py-2 text-sm text-[var(--text-primary)] placeholder:text-[var(--text-muted)] shadow-[inset_0_1px_2px_rgba(0,0,0,0.2)] transition-[border-color,box-shadow,background-color] duration-200 focus-visible:outline-none focus-visible:border-[var(--accent)] focus-visible:bg-[rgba(255,255,255,0.07)] focus-visible:shadow-[0_0_0_3px_var(--focus-halo)] disabled:cursor-not-allowed disabled:opacity-50',
    className,
  )}
  {...rest}
/>
