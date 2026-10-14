<script lang="ts">
  import { ArrowUp, ArrowDown, RotateCcw } from '@lucide/svelte';
  import { defaultDirForKey, type SortDirection, type SortOption } from '$lib/services/sort';

  /**
   * Sort toolbar control (P1-4) — a native `<select>` for the sort key plus
   * a direction toggle and an optional reset. Native select is deliberate:
   * free keyboard/screen-reader/mobile behaviour, no custom listbox to get
   * wrong, and it inherits the OS picker on touch.
   *
   * All targets are a real ≥44px (a `<select>` cannot take the `.touch-44`
   * `::after` halo — pseudo-elements don't exist on replaced elements).
   * Controlled component: the parent owns (value, direction) and persists it.
   */
  let {
    options,
    value,
    direction = 'asc',
    label = 'Sort',
    disabled = false,
    defaultValue,
    defaultDirection = 'asc',
    onchange,
  }: {
    options: readonly SortOption[];
    /** Active option value (parent state). */
    value: string;
    /** Active direction; the toggle button flips it. */
    direction?: SortDirection;
    /** Visible <label> text, also the accessible group name. */
    label?: string;
    /** Loading/disabled: the whole toolbar is inert while the list loads. */
    disabled?: boolean;
    /** Default choice — enables the reset button when it differs. */
    defaultValue?: string;
    defaultDirection?: SortDirection;
    onchange: (value: string, direction: SortDirection) => void;
  } = $props();

  /** Unique per page — callers pass a distinct label per list ("Sort albums"). */
  const selectId = $derived(`sc-${label.toLowerCase().replace(/[^a-z0-9]+/g, '-')}`);

  const canReset = $derived(
    defaultValue !== undefined &&
      (value !== defaultValue || direction !== defaultDirection),
  );

  const directionLabel = $derived(
    direction === 'asc' ? 'ascending' : 'descending',
  );

  // `{ value: string }` instead of `HTMLSelectElement`: that DOM global is
  // missing from eslint's .svelte globals list (config not owned here).
  //
  // Switching to a *different* key adopts that key's default direction
  // ("Title" → A→Z, never the previous key's desc); re-picking the same key
  // keeps the current direction so the toggle stays meaningful. Enforced
  // here, once, so every surface behaves identically.
  function onSelectChange(event: Event & { currentTarget: { value: string } }): void {
    const key = event.currentTarget.value;
    onchange(key, key === value ? direction : defaultDirForKey(key));
  }

  function toggleDirection(): void {
    onchange(value, direction === 'asc' ? 'desc' : 'asc');
  }

  function reset(): void {
    if (defaultValue !== undefined) onchange(defaultValue, defaultDirection);
  }
</script>

<div class="sc-row" role="group" aria-label="{label} controls">
  <label class="sc-label meta" for={selectId}>{label}</label>

  <div class="sc-field">
    <select
      id={selectId}
      class="sc-select focus-halo"
      {value}
      {disabled}
      onchange={onSelectChange}
    >
      {#each options as opt (opt.value)}
        <option value={opt.value}>{opt.label}</option>
      {/each}
    </select>
  </div>

  <button
    type="button"
    class="sc-dir focus-halo"
    {disabled}
    aria-pressed={direction === 'desc'}
    aria-label="Sorted {directionLabel} — activate to sort {direction === 'asc'
      ? 'descending'
      : 'ascending'}"
    onclick={toggleDirection}
  >
    {#if direction === 'asc'}
      <ArrowUp size={16} aria-hidden="true" />
    {:else}
      <ArrowDown size={16} aria-hidden="true" />
    {/if}
  </button>

  {#if canReset}
    <button
      type="button"
      class="sc-reset focus-halo"
      {disabled}
      aria-label="Reset {label.toLowerCase()} to default"
      onclick={reset}
    >
      <RotateCcw size={14} aria-hidden="true" />
    </button>
  {/if}
</div>

<style>
  .sc-row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .sc-label {
    color: var(--text-tertiary);
    white-space: nowrap;
  }

  /* Pill field wrapper — the select fills it; chevron is drawn here because
     pseudo-elements on <select> itself are not reliably stylable. */
  .sc-field {
    position: relative;
    display: flex;
  }

  .sc-field::after {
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

  .sc-select {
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
      color var(--transition-fast);
    touch-action: manipulation;
  }

  .sc-select:hover:not(:disabled) {
    color: var(--text-primary);
    border-color: var(--text-tertiary);
  }


  .sc-select:disabled {
    opacity: 0.5;
    cursor: default;
  }

  /* Native option list: force dark surfaces so the popup matches the app. */
  .sc-select option {
    background: var(--color-surface-2);
    color: var(--text-primary);
  }

  .sc-dir,
  .sc-reset {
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

  .sc-dir:hover:not(:disabled),
  .sc-reset:hover:not(:disabled) {
    color: var(--text-primary);
    border-color: var(--text-tertiary);
  }

  .sc-dir[aria-pressed='true'] {
    color: var(--color-amber-400);
    border-color: var(--accent-tint-border);
    background: var(--accent-tint);
  }


  .sc-dir:disabled,
  .sc-reset:disabled {
    opacity: 0.5;
    cursor: default;
  }

  @media (prefers-reduced-motion: reduce) {
    .sc-select,
    .sc-dir,
    .sc-reset {
      transition: none;
    }
  }
</style>
