<script lang="ts">
  let {
    class: className = '',
    width = '100%',
    height = '1rem',
    radius = 'var(--radius-sm)',
  }: {
    class?: string;
    width?: string;
    height?: string;
    radius?: string;
  } = $props();
</script>

<div
  class="skeleton {className}"
  style="width: {width}; height: {height}; border-radius: {radius};"
  aria-hidden="true"
></div>
