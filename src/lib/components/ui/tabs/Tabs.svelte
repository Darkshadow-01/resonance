<script lang="ts">
  import { cn } from '$lib/utils/cn';

  export interface SegmentedTabItem {
    value: string;
    label: string;
  }

  let {
    items,
    value,
    ariaLabel = 'Tabs',
    class: className = '',
    onchange,
  }: {
    items: SegmentedTabItem[];
    value: string;
    ariaLabel?: string;
    class?: string;
    onchange: (value: string) => void;
  } = $props();

  const activeIndex = $derived(Math.max(0, items.findIndex((i) => i.value === value)));
  const count = $derived(Math.max(1, items.length));
</script>

<div
  role="tablist"
  aria-label={ariaLabel}
  class={cn(
    'relative inline-grid items-center p-1 rounded-full lg-pill select-none',
    className,
  )}
  style="grid-template-columns: repeat({count}, minmax(0, 1fr));"
>
  <span
    aria-hidden="true"
    class="pointer-events-none absolute top-1 bottom-1 left-1 rounded-full bg-[rgba(255,255,255,0.14)] border border-[rgba(255,255,255,0.2)] shadow-[inset_0_1px_0_rgba(255,255,255,0.25),0_2px_10px_rgba(0,0,0,0.28)] transition-transform duration-300 ease-[cubic-bezier(0.16,1,0.3,1)]"
    style="width: calc((100% - 0.5rem) / {count}); transform: translateX({activeIndex * 100}%);"
  ></span>
  {#each items as item (item.value)}
    {@const active = item.value === value}
    <button
      type="button"
      role="tab"
      aria-selected={active}
      onclick={() => onchange(item.value)}
      class={cn(
        'relative z-10 h-8 px-4 rounded-full text-xs font-medium whitespace-nowrap shrink-0 transition-colors duration-200 cursor-pointer flex items-center justify-center',
        active
          ? 'text-[var(--text-primary)]'
          : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]',
      )}
    >
      {item.label}
    </button>
  {/each}
</div>
