<script lang="ts">
  // PROTOTYPE ONLY — shared toggle primitive for /prototype/onboarding.
  let {
    checked,
    onchange,
    ariaLabel,
    disabled = false,
  }: {
    checked: boolean;
    onchange: (value: boolean) => void;
    ariaLabel: string;
    disabled?: boolean;
  } = $props();
</script>

<button
  type="button"
  role="switch"
  aria-checked={checked}
  aria-label={ariaLabel}
  {disabled}
  onclick={() => onchange(!checked)}
  class="relative inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full border transition-colors duration-200 disabled:cursor-not-allowed disabled:opacity-50"
  style={checked
    ? 'background: var(--accent); border-color: var(--accent);'
    : 'background: rgba(255,255,255,0.08); border-color: var(--border-strong);'}
>
  <span
    aria-hidden="true"
    class="block h-4 w-4 rounded-full shadow-sm transition-transform duration-200"
    style={checked
      ? 'transform: translateX(1.35rem); background: var(--color-surface-0);'
      : 'transform: translateX(0.2rem); background: var(--text-tertiary);'}
  ></span>
</button>
