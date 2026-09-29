<script lang="ts" generics="T extends string">
  /* Callers MUST annotate their options array (`Array<{ id: MyUnion; label:
     string }>`): an unannotated $derived([...]) widens `id` to `string`, so T
     infers `string` and a narrower `onchange` value fails with TS2322. */
  type Option<T extends string> = {
    id: T;
    label: string;
    /** Quiet mono count trailing the label (decision 6 + 9) */
    count?: number;
  };

  let {
    options,
    value,
    onchange,
    label,
    class: className = '',
  }: {
    options: Option<T>[];
    /** id of the active pill */
    value: T;
    /** Generic so callers get a typed id — no `as SomeUnion` casts at the call sites */
    onchange: (id: T) => void;
    /** Accessible group name, e.g. "Filter results" */
    label: string;
    class?: string;
  } = $props();
</script>

<!--
  Pill filter row — decision 6: pill tabs above any list of >12 items.
  Observed on transitions.dev (All / Essential / … / Pro tab pills), skiper-ui's
  sticky filter toolbar, amicro's pill tabs, curated/recent chip rows and
  threeui's chip filters. Active pill = surface step + hairline (no amber —
  amber stays reserved for the one primary action, decision 7); counts are
  mono `.meta` (decision 9).
-->
<div class="flex flex-wrap gap-2 {className}" role="group" aria-label={label}>
  {#each options as opt (opt.id)}
    <button
      type="button"
      onclick={() => onchange(opt.id)}
      aria-pressed={value === opt.id}
      class="inline-flex items-center gap-1.5 rounded-full px-4 py-2.5 text-sm font-medium transition-all duration-150 btn-tactile touch-44 hover:scale-[1.02] focus-visible:scale-[1.02]"
      style={value === opt.id
        ? 'background: var(--color-surface-3); color: var(--text-primary); border: 1px solid var(--border);'
        : 'background: var(--color-surface-1); color: var(--text-secondary); border: 1px solid transparent;'}
    >
      {opt.label}
      {#if opt.count !== undefined}
        <span class="meta" style="color: var(--text-tertiary);">
          {opt.count}
        </span>
      {/if}
    </button>
  {/each}
</div>
