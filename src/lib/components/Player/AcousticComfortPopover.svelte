<script lang="ts">
  import { onMount } from 'svelte';
  import { RotateCcw, X } from '@lucide/svelte';
  import {
    acoustic,
    EQ_BANDS_HZ,
    EQ_BAND_LABELS,
    EQ_PRESETS,
    type EqPresetId,
  } from '$lib/stores/acoustic.svelte';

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

  onMount(() => {
    void acoustic.load();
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

  function formatGain(db: number): string {
    if (Math.abs(db) < 0.05) return '0';
    return db > 0 ? `+${db}` : `${db}`;
  }

  function handlePreset(id: Exclude<EqPresetId, 'custom'>) {
    void acoustic.selectPreset(id);
  }
</script>

<div
  bind:this={dialogRef}
  class="w-[22rem] max-w-[calc(100vw-2rem)] rounded-2xl p-4 shadow-2xl z-50 bg-[var(--color-surface-3)] border border-[var(--border)] {className}"
  role="dialog"
  aria-label="Acoustic Comfort"
>
  <div class="flex items-center justify-between gap-2 pb-3 border-b border-[var(--border-subtle)]">
    <div>
      <p class="eyebrow">Acoustic Comfort</p>
      <p class="text-xs mt-0.5 text-[var(--text-secondary)]">Warm, low-fatigue equalization</p>
    </div>
    <div class="flex items-center gap-1">
      <button
        type="button"
        onclick={() => void acoustic.reset()}
        class="p-1.5 rounded-full transition-colors duration-fast text-[var(--text-secondary)] hover:bg-[var(--track-row-bg-hover)]"
        aria-label="Reset equalizer"
        title="Reset to Flat Reference"
      >
        <RotateCcw size={14} />
      </button>
      <button
        type="button"
        onclick={onClose}
        class="p-1.5 rounded-full transition-colors duration-fast text-[var(--text-secondary)] hover:bg-[var(--track-row-bg-hover)]"
        aria-label="Close Acoustic Comfort"
      >
        <X size={14} />
      </button>
    </div>
  </div>

  <!-- Presets -->
  <div class="flex flex-wrap gap-1.5 py-3">
    {#each EQ_PRESETS as preset (preset.id)}
      {@const active = acoustic.presetId === preset.id}
      <button
        type="button"
        onclick={() => handlePreset(preset.id)}
        aria-pressed={active}
        class="px-2.5 py-1 rounded-full text-xs font-medium transition-colors duration-fast cursor-pointer border {active
          ? 'bg-[var(--accent-tint)] text-[var(--accent)] border-[var(--accent-tint-border)]'
          : 'bg-[var(--color-surface-2)] text-[var(--text-secondary)] border-[var(--border)]'}"
      >
        {preset.label}
      </button>
    {/each}
    {#if acoustic.presetId === 'custom'}
      <span
        class="px-2.5 py-1 rounded-full text-xs font-medium bg-[var(--accent-tint)] text-[var(--accent)] border border-[var(--accent-tint-border)]"
      >
        Custom
      </span>
    {/if}
  </div>

  <!-- 10-band EQ sliders -->
  <div class="grid grid-cols-10 gap-1 pt-2 pb-1">
    {#each EQ_BANDS_HZ as hz, i (hz)}
      {@const val = acoustic.bands[i] ?? 0}
      {@const label = EQ_BAND_LABELS[i] ?? String(hz)}
      <div class="flex flex-col items-center gap-1.5">
        <span class="meta tabular-nums text-[var(--text-secondary)]">
          {formatGain(val)}
        </span>
        <div class="h-24 flex items-center justify-center w-6">
          <input
            type="range"
            min="-12"
            max="12"
            step="0.5"
            value={val}
            oninput={(e) => void acoustic.setBand(i, Number((e.target as HTMLInputElement).value))}
            aria-label="{label} Hz"
            class="eq-slider w-24 -rotate-90 cursor-pointer accent-[var(--accent)]"
          />
        </div>
        <span class="meta text-[var(--text-secondary)]">
          {label}
        </span>
      </div>
    {/each}
  </div>

  <!-- Preamp & Headroom Clip Guard -->
  <div class="pt-3 mt-2 border-t border-[var(--border-subtle)] space-y-2">
    <div class="flex items-center justify-between gap-2">
      <label for="acoustic-preamp" class="meta text-[var(--text-secondary)]">Preamp headroom</label>
      <span class="meta tabular-nums text-[var(--text-primary)]">
        {formatGain(acoustic.effectivePreampDb)} dB
      </span>
    </div>
    <input
      id="acoustic-preamp"
      type="range"
      min="-12"
      max="0"
      step="0.5"
      value={acoustic.preampDb}
      oninput={(e) => acoustic.setPreamp(Number((e.target as HTMLInputElement).value))}
      aria-label="Preamp headroom"
      class="w-full cursor-pointer accent-[var(--accent)]"
    />
    <label class="flex items-center justify-between gap-2 cursor-pointer">
      <span class="meta text-[var(--text-secondary)]">Auto clip guard (match peak boost)</span>
      <input
        type="checkbox"
        checked={acoustic.clipGuard}
        onchange={(e) => acoustic.setClipGuard((e.target as HTMLInputElement).checked)}
        aria-label="Auto clip guard"
        class="h-3.5 w-3.5 rounded accent-[var(--accent)]"
      />
    </label>
  </div>

  {#if acoustic.deviceInfo}
    <div
      class="pt-2 mt-2 border-t border-[var(--border-subtle)] flex items-center justify-between gap-2"
    >
      <span class="meta text-[var(--text-secondary)] truncate">
        {acoustic.deviceInfo.name || 'Output device'}
      </span>
      <span class="meta tabular-nums text-[var(--text-secondary)] shrink-0">
        {acoustic.deviceInfo.sampleRate} Hz · {acoustic.deviceInfo.channels}ch
        {#if acoustic.deviceInfo.sharedMode}· Shared{/if}
      </span>
    </div>
  {/if}
</div>
