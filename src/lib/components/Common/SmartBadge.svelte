<script lang="ts">
  /**
   * Ticket 36 — the "Smart" chip that marks a server-owned playlist.
   *
   * Navidrome derives these from a saved query, so the row is browsable and
   * playable but never editable from here (rename / delete / reorder / add
   * would be dead-lettered by the server). The hint (`title`) spells that
   * out on hover; the visible word is what screen readers announce, so no
   * ARIA role is stacked on top of it — same contract as SourceBadge.
   *
   * Nothing to render when the server does not report smart playlists at
   * all: `smart` is simply false everywhere, so this chip never appears.
   */
  const label = 'Smart';
  const hint = 'Server-managed playlist — opens read-only';
</script>

<span class="smart-badge" title={hint}>{label}</span>

<style>
  .smart-badge {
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
    border: 1px solid rgba(96, 165, 250, 0.3);
    color: var(--color-blue-400);
    background: rgba(96, 165, 250, 0.12);
  }
</style>
