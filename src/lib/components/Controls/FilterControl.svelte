<script lang="ts">
  import { RotateCcw } from '@lucide/svelte';

  /**
   * Filter toolbar control (P1-4) — a native `<select>` with a mandatory
   * "All" entry (value `''`), an optional reset, and explicit loading/error
   * states. The parent derives `options` from the data already on screen
   * (filters are client-side; see `services/sort.ts` for the honesty note).
   *
   * Render contract:
   * - `loading`  → rendered, disabled, `aria-busy` (layout stays stable).
   * - `error`    → rendered, disabled, message announced via `role="alert"`.
   * - empty + no loading/error → NOT rendered (the list's EmptyState owns
   *   that moment — a filter with nothing to filter is noise).
   */
  let {
    options,
    value = '',
    label = 'Filter',
    allLabel = 'All',
    disabled = false,
    loading = false,
    error = '',
    onchange,
  }: {
    /** Options beyond the built-in "All" entry. */
    options: readonly { value: string; label: string }[];
    /** Active value; `''` = All. */
    value?: string;
    /** Visible <label> text, also the accessible group name. */
    label?: string;
    /** Label for the `''` (no filtering) entry. */
    allLabel?: string;
    disabled?: boolean;
    /** List is loading — control is inert and announced as busy. */
    loading?: boolean;
    /** Failure message — control is inert and the message is announced. */
    error?: string;
    onchange: (value: string) => void;
  } = $props();

  const visible = $derived(loading || options.length > 0 || error !== '');
  const inert = $derived(disabled || loading || error !== '');
  const selectId = $derived(`fc-${label.toLowerCase().replace(/[^a-z0-9]+/g, '-')}`);
  const canReset = $derived(value !== '');

  // `{ value: string }` instead of `HTMLSelectElement`: that DOM global is
  // missing from eslint's .svelte globals list (config not owned here).
  function onSelectChange(event: Event & { currentTarget: { value: string } }): void {
    onchange(event.currentTarget.value);
  }
</script>

{#if visible}
  <div class="fc-row" role="group" aria-label="{label} controls">
    <label class="fc-label meta" for={selectId}>{label}</label>

    <div class="fc-field">
      <select
        id={selectId}
        class="fc-select focus-halo"
        {value}
        data-active={value !== '' ? 'true' : undefined}
        disabled={inert}
        aria-busy={loading || undefined}
        onchange={onSelectChange}
      >
        <option value="">{allLabel}</option>
        {#each options as opt (opt.value)}
          <option value={opt.value}>{opt.label}</option>
        {/each}
      </select>
    </div>

    {#if canReset}
      <button
        type="button"
        class="fc-reset focus-halo"
        disabled={inert}
        aria-label="Clear {label.toLowerCase()} filter"
        onclick={() => onchange('')}
      >
        <RotateCcw size={14} aria-hidden="true" />
      </button>
    {/if}

    {#if error}
      <p class="fc-error" role="alert">{error}</p>
    {/if}
  </div>
{/if}

<style>
  .fc-row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex-wrap: wrap;
  }

  .fc-label {
    color: var(--text-tertiary);
    white-space: nowrap;
  }

  .fc-field {
    position: relative;
    display: flex;
  }

  .fc-field::after {
    content: '';
    position: absolute;
    right: 0.85rem;
    top: 50%;
    width: 0.5rem;
    height: 0.5rem;
    border-right: 1.5px solid var(--text-tertiary);
    border-bottom: 1.5px solid var(--text-tertiary);
    transform: translateY(-70%) rotate(45deg);
    pointer-events: none;
  }

  .fc-select {
    min-height: 44px;
    padding: 0 2.25rem 0 1rem;
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--text-secondary);
    background: var(--color-surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-full);
    appearance: none;
    -webkit-appearance: none;
    cursor: pointer;
    transition:
      border-color var(--transition-fast),
      color var(--transition-fast),
      background-color var(--transition-fast);
    touch-action: manipulation;
  }

  /* Amber tint = a filter is ON (DESIGN §4: amber marks the current
     selection within a list). */
  .fc-select[data-active='true'] {
    color: var(--color-amber-400);
    background: var(--accent-tint);
    border-color: var(--accent-tint-border);
  }

  .fc-select:hover:not(:disabled) {
    border-color: var(--text-tertiary);
  }


  .fc-select:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .fc-select option {
    background: var(--color-surface-2);
    color: var(--text-primary);
  }

  .fc-reset {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 44px;
    min-height: 44px;
    padding: 0;
    color: var(--text-secondary);
    background: var(--color-surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-full);
    cursor: pointer;
    transition:
      border-color var(--transition-fast),
      color var(--transition-fast);
    touch-action: manipulation;
  }

  .fc-reset:hover:not(:disabled) {
    color: var(--text-primary);
    border-color: var(--text-tertiary);
  }


  .fc-reset:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .fc-error {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--error-light);
  }

  @media (prefers-reduced-motion: reduce) {
    .fc-select,
    .fc-reset {
      transition: none;
    }
  }
</style>
