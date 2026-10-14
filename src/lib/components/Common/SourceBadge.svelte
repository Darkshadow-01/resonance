<script lang="ts">
  /**
   * Ticket 34 — provenance chip for every discovery surface.
   *
   * Server-backed data says "Server", the Fisher–Yates local stand-in says
   * "Local" — never the other way round, and never a fake server label. The
   * hint (`title`) spells the guarantee out on hover; the visible word is what
   * screen readers announce, so no ARIA role is needed on top of it.
   */
  let { source }: { source: 'server' | 'local' } = $props();

  const label = $derived(source === 'server' ? 'Server' : 'Local');
  const hint = $derived(
    source === 'server'
      ? 'Answered by your music server'
      : 'Sampled on this device — not from the server',
  );
</script>

<span class="src-badge" data-source={source} title={hint}>{label}</span>

<style>
  .src-badge {
    display: inline-flex;
    align-items: center;
    flex-shrink: 0;
    padding: 0.1rem 0.45rem;
    font-size: var(--text-2xs);
    font-weight: 600;
    line-height: 1.35;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    border-radius: var(--radius-full);
    border: 1px solid var(--border);
    color: var(--text-tertiary);
    background: var(--color-surface-2);
  }

  .src-badge[data-source='server'] {
    color: var(--color-amber-400);
    border-color: var(--accent-tint-border);
    background: var(--accent-tint);
  }
</style>
