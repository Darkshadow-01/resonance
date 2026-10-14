<script lang="ts">
  import { ArrowRight } from '@lucide/svelte';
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
<div class="flex items-end justify-between gap-4 mb-4 {className}">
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
      <ArrowRight size={12} aria-hidden="true" />
    </button>
  {/if}
</div>
