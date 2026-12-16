<script lang="ts" generics="T">
  import VirtualList from '$lib/components/Library/VirtualList.svelte';

  /**
   * Test harness: VirtualList takes a snippet prop, which can only be authored
   * in Svelte markup — so this wrapper owns the row snippet and forwards the
   * windowing knobs a test needs to drive.
   */
  let {
    items,
    threshold = 50,
    itemHeight = 56,
    overscan = 6,
    gap = 2,
    ariaLabel = 'Harness rows',
    gridClass = '',
    columns = 1,
  }: {
    items: T[];
    threshold?: number;
    itemHeight?: number;
    overscan?: number;
    gap?: number;
    ariaLabel?: string;
    gridClass?: string;
    columns?: number;
  } = $props();
</script>

{#snippet row(item: T, index: number)}
  <div data-testid="harness-row">
    <button type="button" data-testid="row-primary">{index}: {String(item)}</button>
    <button type="button" data-testid="row-action">act</button>
  </div>
{/snippet}

<div style="overflow-y: auto;" data-testid="harness-scroller">
  <VirtualList
    {items}
    {threshold}
    {itemHeight}
    {overscan}
    {gap}
    {ariaLabel}
    {gridClass}
    {columns}
    {row}
  />
</div>
