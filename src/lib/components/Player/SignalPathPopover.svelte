<script lang="ts">
  import { onMount } from 'svelte';
  import {
    Radio,
    Info,
    X,
    Server,
    Speaker,
    Shuffle,
    Trash2,
    RefreshCw,
    AlertTriangle,
  } from '@lucide/svelte';
  import { player } from '$lib/stores/player.svelte';
  import { acoustic } from '$lib/stores/acoustic.svelte';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import {
    buildSignalPathReport,
    classifyBufferHealth,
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
  let switchingTarget = $state(false);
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
  const bufferStatus = $derived(classifyBufferHealth(player.bufferHealth, player.bufferProfile));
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
      bufferTelemetry: player.bufferHealth,
    }),
  );

  const isJukebox = $derived(player.outputTarget?.kind === 'jukebox');
  const jukeboxTarget = $derived(
    player.outputTarget?.kind === 'jukebox' ? player.outputTarget : null,
  );

  async function selectJukeboxTarget() {
    if (switchingTarget || isJukebox) return;
    switchingTarget = true;
    try {
      await player.switchToJukebox();
    } finally {
      switchingTarget = false;
    }
  }

  function selectLocalTarget() {
    if (!isJukebox) return;
    player.switchToLocal();
  }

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
      const target = e.target instanceof Node ? e.target : null;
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
  class="w-[23rem] max-w-[calc(100vw-2rem)] rounded-2xl p-4 shadow-2xl z-50 bg-[var(--color-surface-3)] border border-[var(--border)] text-left {className}"
  role="dialog"
  aria-label="Audio signal path"
>
  <div class="flex items-center justify-between gap-2 pb-3 border-b border-[var(--border-subtle)]">
    <div class="flex items-center gap-2 min-w-0">
      <Radio
        size={15}
        class="shrink-0 {isJukebox ? 'text-[var(--color-teal-400)]' : 'text-[var(--accent)]'}"
        aria-hidden="true"
      />
      <div class="min-w-0">
        <p class="eyebrow">Signal Path & Output</p>
        <p class="text-xs mt-0.5 truncate text-[var(--text-secondary)]">
          {isJukebox && jukeboxTarget
            ? `Server Jukebox · ${jukeboxTarget.serverName}`
            : trackFormat.detailLabel}
        </p>
      </div>
    </div>
    <button
      type="button"
      onclick={onClose}
      class="min-w-11 min-h-11 inline-flex items-center justify-center rounded-full transition-colors duration-fast text-[var(--text-secondary)] hover:bg-[var(--track-row-bg-hover)] cursor-pointer shrink-0"
      aria-label="Close signal path"
    >
      <X size={16} />
    </button>
  </div>

  <!-- Output Target Switcher -->
  <div class="mt-3">
    <p class="meta uppercase tracking-wider text-[var(--text-tertiary)] mb-1.5">Output Target</p>
    <div
      class="grid grid-cols-2 gap-1.5 p-1 rounded-xl bg-[var(--color-surface-2)] border border-[var(--border-subtle)]"
      role="radiogroup"
      aria-label="Playback output target"
    >
      <button
        type="button"
        role="radio"
        aria-checked={!isJukebox}
        onclick={selectLocalTarget}
        class="flex items-center justify-center gap-1.5 px-2.5 min-h-11 rounded-lg text-xs font-medium transition-colors duration-fast cursor-pointer {!isJukebox
          ? 'bg-[var(--accent-tint)] text-[var(--accent)] border border-[var(--accent-tint-border)]'
          : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
      >
        <Speaker size={13} aria-hidden="true" />
        <span>This Device</span>
      </button>
      <button
        type="button"
        role="radio"
        aria-checked={isJukebox}
        disabled={switchingTarget}
        onclick={() => void selectJukeboxTarget()}
        class="flex items-center justify-center gap-1.5 px-2.5 min-h-11 rounded-lg text-xs font-medium transition-colors duration-fast cursor-pointer disabled:opacity-50 {isJukebox
          ? 'bg-[var(--color-surface-4)] text-[var(--color-teal-400)] border border-[var(--border-strong)]'
          : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
      >
        <Server size={13} aria-hidden="true" />
        <span>{switchingTarget ? 'Connecting…' : 'Server Jukebox'}</span>
      </button>
    </div>
  </div>

  {#if isJukebox && jukeboxTarget}
    <div
      class="mt-3 rounded-xl p-3 space-y-2.5 bg-[var(--color-surface-2)] border border-[var(--border-subtle)]"
    >
      <div class="flex items-center justify-between gap-2">
        <span class="meta uppercase tracking-wider text-[var(--color-teal-400)]">
          {jukeboxTarget.status?.playing ? 'Playing on server' : 'Jukebox paused'}
        </span>
        <span class="meta text-[var(--text-secondary)]">
          {jukeboxTarget.status?.entries.length ?? 0} queued
        </span>
      </div>

      <div>
        <div class="flex items-center justify-between text-xs mb-1">
          <label for="signal-jukebox-gain" class="text-[var(--text-secondary)]">
            Server Gain
          </label>
          <span class="meta tabular-nums text-[var(--text-primary)]">
            {Math.round((jukeboxTarget.status?.gain ?? player.volume) * 100)}%
          </span>
        </div>
        <input
          id="signal-jukebox-gain"
          type="range"
          min="0"
          max="1"
          step="0.02"
          value={jukeboxTarget.status?.gain ?? player.volume}
          oninput={(e) => player.setVolume(Number(e.currentTarget.value))}
          class="w-full accent-[var(--color-teal-400)] cursor-pointer"
          aria-label="Server Jukebox gain"
        />
      </div>

      <div class="flex items-center gap-1.5 pt-1">
        <button
          type="button"
          onclick={() => void player.syncLocalQueueToJukebox()}
          class="flex-1 inline-flex items-center justify-center gap-1 px-2 min-h-11 rounded-lg text-xs font-medium bg-[var(--color-surface-3)] text-[var(--text-primary)] hover:bg-[var(--color-surface-4)] transition-colors duration-fast cursor-pointer"
        >
          <RefreshCw size={12} aria-hidden="true" />
          <span>Sync Queue</span>
        </button>
        <button
          type="button"
          onclick={() => void player.shuffleJukebox()}
          class="inline-flex items-center justify-center gap-1 px-2.5 min-h-11 min-w-11 rounded-lg text-xs font-medium bg-[var(--color-surface-3)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors duration-fast cursor-pointer"
          aria-label="Shuffle server jukebox queue"
        >
          <Shuffle size={12} aria-hidden="true" />
        </button>
        <button
          type="button"
          onclick={() => void player.clearJukebox()}
          class="inline-flex items-center justify-center gap-1 px-2.5 min-h-11 min-w-11 rounded-lg text-xs font-medium bg-[var(--color-surface-3)] text-[var(--text-secondary)] hover:text-[var(--error-light)] transition-colors duration-fast cursor-pointer"
          aria-label="Clear server jukebox queue"
        >
          <Trash2 size={12} aria-hidden="true" />
        </button>
      </div>

      {#if jukeboxTarget.lastError}
        <div
          class="rounded-lg p-2.5 flex flex-col gap-2 bg-[var(--error-muted)] border border-[var(--border)]"
          role="alert"
        >
          <div class="flex items-start gap-2">
            <AlertTriangle
              size={14}
              class="shrink-0 mt-0.5 text-[var(--error-light)]"
              aria-hidden="true"
            />
            <p class="meta text-[var(--text-primary)]">
              {sanitizeErrorMessage(jukeboxTarget.lastError, 'Server Jukebox unreachable.')}
            </p>
          </div>
          <button
            type="button"
            onclick={selectLocalTarget}
            class="self-start inline-flex items-center min-h-11 text-xs font-medium text-[var(--accent)] hover:underline cursor-pointer"
          >
            Return to This Device
          </button>
        </div>
      {/if}
    </div>
  {/if}

  <ol class="mt-3 space-y-2.5">
    {#each report.stages as stage (stage.label)}
      <li class="rounded-xl p-2.5 bg-[var(--color-surface-2)] border border-[var(--border-subtle)]">
        <div class="flex items-center justify-between gap-2">
          <span class="meta uppercase tracking-wider text-[var(--text-tertiary)]">
            {stage.label}
          </span>
          <span class="text-xs font-medium text-right text-[var(--text-primary)]">
            {#if isJukebox && stage.label === 'Output' && jukeboxTarget}
              Server Hardware ({jukeboxTarget.serverName})
            {:else if isJukebox && stage.label === 'Processing'}
              Server-managed
            {:else}
              {stage.value}
            {/if}
          </span>
        </div>
        {#if isJukebox && stage.label === 'Processing'}
          <p class="meta mt-1 text-[var(--text-secondary)]">Subsonic Jukebox playback</p>
        {:else if stage.note && !(isJukebox && stage.label === 'Output')}
          <p class="meta mt-1 text-[var(--text-secondary)]">{stage.note}</p>
        {/if}
      </li>
    {/each}
  </ol>

  {#if !isJukebox}
    <div
      class="mt-2.5 rounded-xl p-2.5 bg-[var(--color-surface-2)] border border-[var(--border-subtle)]"
    >
      <div class="flex items-center justify-between gap-2">
        <span class="meta uppercase tracking-wider text-[var(--text-tertiary)]">
          Buffer Stability
        </span>
        <span
          class="text-xs font-medium text-right {bufferStatus.kind === 'critical'
            ? 'text-[var(--error-light)]'
            : bufferStatus.kind === 'low'
              ? 'text-[var(--accent)]'
              : 'text-[var(--text-primary)]'}"
        >
          {bufferStatus.label}
        </span>
      </div>
      {#if bufferStatus.kind !== 'unavailable' && (bufferStatus.underruns > 0 || bufferStatus.streamErrors > 0)}
        <p class="meta mt-1 text-[var(--text-secondary)]">
          Underruns: {bufferStatus.underruns} · Stream errors: {bufferStatus.streamErrors}
        </p>
      {/if}
    </div>
  {/if}

  {#if report.note && !isJukebox}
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
      href="/settings#output"
      onclick={() => {
        onClose();
        onNavigate?.();
      }}
      class="inline-flex items-center min-h-11 text-xs font-medium text-[var(--accent)] hover:underline"
    >
      Output settings
    </a>
  </div>
</div>
