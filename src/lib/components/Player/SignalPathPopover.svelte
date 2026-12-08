<script lang="ts">
  import { onMount } from 'svelte';
  import { Radio, Info, X } from '@lucide/svelte';
  import { player } from '$lib/stores/player.svelte';
  import { acoustic } from '$lib/stores/acoustic.svelte';
  import {
    buildSignalPathReport,
    parseTrackAudioFormat,
    probeDeviceAudioCapabilities,
    type DeviceAudioCapabilities,
  } from '$lib/services/audioQuality';

  let {
    onClose,
    onNavigate,
    triggerEl = null,
    className = '',
  }: {
    onClose: () => void;
    onNavigate?: () => void;
    triggerEl?: HTMLElement | null;
    className?: string;
  } = $props();

  let dialogRef: HTMLElement | null = $state(null);
  let caps = $state<DeviceAudioCapabilities>({
    maxChannelCount: 2,
    sampleRate: null,
    supportsFlac: true,
    supportsAac: true,
    outputSource: 'html',
    outputSummary: 'Inspecting active audio output…',
  });

  const controllerKind = $derived(player.controllerKind ?? 'html');
  const trackMeta = $derived(player.getTrackMeta?.(player.currentTrack?.id) ?? null);
  const trackFormat = $derived(player.liveTrackFormat ?? parseTrackAudioFormat(trackMeta));
  const report = $derived(
    buildSignalPathReport({
      source: trackFormat,
      track: trackMeta,
      capabilities: caps,
      acousticPreset: acoustic.presetId,
      acousticActive: acoustic.isNonFlat,
      preampDb: acoustic.effectivePreampDb,
      clipGuardActive: acoustic.clipGuard && acoustic.peakBoostDb > 0,
      controllerKind,
      isLocalOffline: player.currentIsLocal ?? false,
    }),
  );

  $effect(() => {
    const kind = controllerKind;
    const engineDevice = acoustic.deviceInfo;
    let active = true;
    void probeDeviceAudioCapabilities({
      controllerKind: kind,
      engineDevice,
    }).then((detected) => {
      if (active) caps = detected;
    });
    return () => {
      active = false;
    };
  });

  onMount(() => {
    void acoustic.refreshDeviceInfo();
    const onKeydown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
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
</script>

<div
  bind:this={dialogRef}
  class="w-[22rem] max-w-[calc(100vw-2rem)] rounded-2xl p-4 shadow-2xl z-50 bg-[var(--color-surface-3)] border border-[var(--border)] text-left {className}"
  role="dialog"
  aria-label="Audio signal path"
>
  <div class="flex items-center justify-between gap-2 pb-3 border-b border-[var(--border-subtle)]">
    <div class="flex items-center gap-2 min-w-0">
      <Radio size={15} class="shrink-0 text-[var(--accent)]" aria-hidden="true" />
      <div class="min-w-0">
        <p class="eyebrow">Signal Path</p>
        <p class="text-xs mt-0.5 truncate text-[var(--text-secondary)]">
          {trackFormat.detailLabel}
        </p>
      </div>
    </div>
    <button
      type="button"
      onclick={onClose}
      class="p-1.5 rounded-full transition-colors duration-fast text-[var(--text-secondary)] hover:bg-[var(--track-row-bg-hover)]"
      aria-label="Close signal path"
    >
      <X size={14} />
    </button>
  </div>

  <ol class="mt-3 space-y-2.5">
    {#each report.stages as stage (stage.label)}
      <li class="rounded-xl p-2.5 bg-[var(--color-surface-2)] border border-[var(--border-subtle)]">
        <div class="flex items-center justify-between gap-2">
          <span class="meta uppercase tracking-wider text-[var(--text-tertiary)]">
            {stage.label}
          </span>
          <span class="text-xs font-medium text-right text-[var(--text-primary)]">
            {stage.value}
          </span>
        </div>
        {#if stage.note}
          <p class="meta mt-1 text-[var(--text-secondary)]">{stage.note}</p>
        {/if}
      </li>
    {/each}
  </ol>

  {#if report.note}
    <div
      class="mt-3 rounded-xl p-2.5 flex items-start gap-2 bg-[var(--color-surface-2)] border border-[var(--border-subtle)]"
    >
      <Info size={14} class="shrink-0 mt-0.5 text-[var(--text-secondary)]" aria-hidden="true" />
      <p class="meta text-[var(--text-secondary)]">{report.note}</p>
    </div>
  {/if}

  <div class="mt-3 pt-2.5 border-t border-[var(--border-subtle)] flex items-center justify-between">
    <span class="meta text-[var(--text-tertiary)]">
      FLAC: {caps.supportsFlac ? 'Direct' : 'Fallback'} · AAC: {caps.supportsAac
        ? 'Direct'
        : 'Fallback'}
    </span>
    <a
      href="/settings"
      onclick={() => {
        onClose();
        onNavigate?.();
      }}
      class="text-xs font-medium text-[var(--accent)] hover:underline"
    >
      Playback settings
    </a>
  </div>
</div>
