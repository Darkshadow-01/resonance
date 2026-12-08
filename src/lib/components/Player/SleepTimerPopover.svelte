<script lang="ts">
  import { onMount } from 'svelte';
  import { Moon, Plus, X } from '@lucide/svelte';
  import { sleepTimer, type SleepPreset } from '$lib/stores/sleepTimer.svelte';
  import { getDefaultSleepMinutes } from '$lib/services/prefs';

  let {
    onClose,
    triggerEl = null,
    className = '',
  }: {
    onClose: () => void;
    triggerEl?: HTMLElement | null;
    className?: string;
  } = $props();

  let dialogRef: HTMLElement | null = $state(null);
  const defaultMinutes = getDefaultSleepMinutes();

  const PRESETS: Array<{ value: SleepPreset; label: string }> = [
    { value: 15, label: '15 min' },
    { value: 30, label: '30 min' },
    { value: 45, label: '45 min' },
    { value: 60, label: '60 min' },
    { value: 'end_of_track', label: 'End of track' },
  ];

  onMount(() => {
    const onKeydown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        onClose();
      }
    };
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (!target) return;
      if (dialogRef?.contains(target)) return;
      if (triggerEl?.contains(target)) return;
      onClose();
    };
    window.addEventListener('keydown', onKeydown);
    window.addEventListener('pointerdown', onPointerDown, true);
    return () => {
      window.removeEventListener('keydown', onKeydown);
      window.removeEventListener('pointerdown', onPointerDown, true);
    };
  });

  function choosePreset(preset: SleepPreset) {
    sleepTimer.start(preset);
    onClose();
  }
</script>

<div
  bind:this={dialogRef}
  class="w-72 max-w-[calc(100vw-2rem)] rounded-2xl p-4 shadow-2xl z-50 bg-[var(--color-surface-3)] border border-[var(--border)] {className}"
  role="dialog"
  aria-label="Sleep Timer"
>
  <div class="flex items-center justify-between gap-2 pb-3 border-b border-[var(--border-subtle)]">
    <div class="flex items-center gap-2">
      <Moon size={15} class="text-[var(--accent)]" />
      <p class="eyebrow">Sleep Wind-Down</p>
    </div>
    <button
      type="button"
      onclick={onClose}
      class="p-1.5 rounded-full transition-colors duration-fast text-[var(--text-secondary)] hover:bg-[var(--track-row-bg-hover)]"
      aria-label="Close Sleep Timer"
    >
      <X size={14} />
    </button>
  </div>

  {#if sleepTimer.active}
    <div
      class="mt-3 rounded-xl p-3 flex items-center justify-between bg-[var(--color-surface-2)] border border-[var(--border)]"
    >
      <div>
        <p class="text-xs text-[var(--text-tertiary)]">
          {sleepTimer.isFading ? 'Fading volume softly…' : 'Active timer'}
        </p>
        <p class="text-base font-medium tabular-nums mt-0.5 text-[var(--accent)]">
          {sleepTimer.formattedRemaining}
        </p>
      </div>
      <div class="flex items-center gap-1.5">
        <button
          type="button"
          onclick={() => sleepTimer.extend(15)}
          class="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-full text-xs font-medium btn-secondary cursor-pointer"
        >
          <Plus size={12} />
          15 min
        </button>
        <button
          type="button"
          onclick={() => {
            sleepTimer.cancel();
            onClose();
          }}
          class="px-2.5 py-1.5 rounded-full text-xs font-medium transition-colors duration-fast text-[var(--text-secondary)] hover:bg-[var(--track-row-bg-hover)] cursor-pointer"
        >
          Cancel
        </button>
      </div>
    </div>
  {/if}

  <div class="grid grid-cols-2 gap-2 mt-3">
    {#each PRESETS as p (String(p.value))}
      {@const active = sleepTimer.active && sleepTimer.preset === p.value}
      {@const isDefault = p.value === defaultMinutes}
      <button
        type="button"
        onclick={() => choosePreset(p.value)}
        aria-pressed={active}
        class="px-3 py-2 rounded-xl text-xs font-medium text-left transition-colors duration-fast cursor-pointer flex items-center justify-between border {p.value ===
        'end_of_track'
          ? 'col-span-2'
          : ''} {active
          ? 'bg-[var(--accent-tint)] text-[var(--accent)] border-[var(--accent-tint-border)]'
          : 'bg-[var(--color-surface-2)] text-[var(--text-secondary)] border-[var(--border)]'}"
      >
        <span>{p.label}</span>
        {#if isDefault && !active}
          <span class="meta text-[var(--text-secondary)]">Default</span>
        {/if}
      </button>
    {/each}
  </div>

  <p class="meta mt-3 text-[var(--text-secondary)]">
    Fades volume gently in the final 15 seconds before pausing.
  </p>
</div>
