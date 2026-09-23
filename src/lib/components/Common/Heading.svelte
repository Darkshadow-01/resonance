<script lang="ts">
  import type { Snippet } from 'svelte';

  let {
    level = 1,
    class: className = '',
    serif = true,
    children,
  }: {
    level?: 1 | 2 | 3 | 4;
    class?: string;
    serif?: boolean;
    children?: Snippet;
  } = $props();
</script>

<svelte:element
  this={'h' + level}
  class="heading heading-{level} {serif ? 'heading-serif' : ''} {className}"
>
  {@render children?.()}
</svelte:element>
