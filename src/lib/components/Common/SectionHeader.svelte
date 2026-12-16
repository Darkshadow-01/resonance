<script lang="ts">
  import SourceBadge from './SourceBadge.svelte';

  let {
    title,
    count,
    action,
    onaction,
    badge,
    class: className = '',
  }: {
    title: string;
    /** Total items in the section — rendered as a quiet mono count */
    count?: number;
    /** Trailing action label; renders a button when both `action` and `onaction` are set */
    action?: string;
    onaction?: () => void;
    /** Provenance chip (ticket 34) — server vs local data, next to the title. */
    badge?: 'server' | 'local';
    class?: string;
  } = $props();
</script>

<!--
  Section header = label + trailing count + optional action.
  Pattern observed on aicss.dev ("N components", 16/16), 21st.dev section rows
  with counts, skiper-ui section titles with counts, threeui search counts.
-->
<!--
  The doc's shelf head: a serif title, the trailing action, and a hairline
  under the row that runs the full width of the shelf (doc frames "Mobile 01 ·
  Home" and "Desktop 01 · Home"). The rule is what makes a shelf read as a
  shelf — without it the next row's cards float.
-->
<div class="flex items-end justify-between gap-4 mb-4 pb-3 border-b border-[var(--border)] {className}">
  <div class="flex items-baseline gap-2.5 min-w-0">
    <h2 class="heading heading-2 heading-serif truncate" title={title}>{title}</h2>
    {#if badge}
      <SourceBadge source={badge} />
    {/if}
    {#if count !== undefined}
      <!-- Counts are meaningful content (Search announces its own equivalent);
           hiding them from AT left Home/Artist section counts sighted-only. -->
      <span class="meta shrink-0" style="color: var(--text-tertiary);">
        {count}
      </span>
    {/if}
  </div>

  {#if action && onaction}
    <button
      type="button"
      onclick={onaction}
      class="flex shrink-0 items-center gap-1 text-sm font-medium transition-colors btn-tactile touch-44 text-[var(--text-secondary)] hover:text-[var(--accent)] focus-visible:text-[var(--accent)]"
    >
      {action}
      <!-- The doc's arrow is a glyph in the label's own face ("View all  →"),
           not an icon beside it: one run of type, and the arrow inherits the
           label's weight and colour. -->
      <span aria-hidden="true">→</span>
    </button>
  {/if}
</div>
