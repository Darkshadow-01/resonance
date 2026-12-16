<script lang="ts">
  /** Test double for FullPlayer: exposes the close wiring + prop passthrough. */
  let { onClose, isMobile = false }: { onClose: () => void; isMobile?: boolean } = $props();
</script>

<div role="dialog" aria-modal="true" aria-label="Full player">
  <span data-testid="mobile-flag">{String(isMobile)}</span>
  <button type="button" onclick={onClose}>Close stub</button>
</div>
