<script lang="ts">
  import Skeleton from './Skeleton.svelte';

  let {
    count = 6,
    aspect = 'square',
  }: {
    count?: number;
    aspect?: 'square' | 'wide';
  } = $props();
</script>

<div
  class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 gap-5"
  role="status"
  aria-busy="true"
  aria-label="Loading albums"
>
  {#each Array.from({ length: count }) as _, i (i)}
    <div class="flex flex-col gap-2.5">
      <Skeleton
        width="100%"
        height={aspect === 'square' ? 'auto' : '7rem'}
        radius="var(--radius-lg)"
        class={aspect === 'square' ? 'aspect-square' : ''}
      />
      <Skeleton width="70%" height="0.85rem" />
      <Skeleton width="50%" height="0.7rem" />
    </div>
  {/each}
  <span class="sr-only">Loading…</span>
</div>
