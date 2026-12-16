<script lang="ts">
  import { onMount } from 'svelte';
  import { acoustic } from '$lib/stores/acoustic.svelte';
  import { auth } from '$lib/stores/auth.svelte';
  import { player } from '$lib/stores/player.svelte';
  import { toast } from '$lib/stores/toast.svelte';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import {
    formatBufferBounds,
    formatHostLabel,
    probeDeviceAudioCapabilities,
    type DeviceAudioCapabilities,
  } from '$lib/services/audioQuality';
  import InlineError from '$lib/components/Common/InlineError.svelte';
  import {
    Radio,
    RefreshCw,
    Speaker,
    Server,
    Shuffle,
    Trash2,
    AlertTriangle,
  } from '@lucide/svelte';

  let deviceAudio = $state<DeviceAudioCapabilities | null>(null);
  let switchingTarget = $state(false);

  const isJukebox = $derived(player.outputTarget.kind === 'jukebox');
  const jukeboxTarget = $derived(
    player.outputTarget.kind === 'jukebox' ? player.outputTarget : null,
  );

  $effect(() => {
    const kind = player.controllerKind ?? 'html';
    const engineDevice = acoustic.deviceInfo;
    let active = true;
    void probeDeviceAudioCapabilities({
      controllerKind: kind,
      engineDevice,
    })
      .then((c) => {
        if (active) deviceAudio = c;
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  });

  $effect(() => {
    if (player.controllerKind === 'engine') {
      void acoustic.loadOutputDevices();
    }
  });

  onMount(() => {
    void acoustic.load();
  });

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

  async function selectOutputDevice(deviceId: string | null) {
    const prevName = acoustic.deviceInfo?.name ?? 'previous output device';
    const updated = await acoustic.setOutputDevice(deviceId);
    if (!updated) {
      toast.showToast({
        type: 'error',
        title: 'Output switch failed',
        message: acoustic.outputError
          ? sanitizeErrorMessage(acoustic.outputError)
          : `Could not switch output device; kept ${prevName}.`,
      });
    }
  }

  function formatOptionBuffer(minFrames: number | null, maxFrames: number | null): string {
    return formatBufferBounds(minFrames, maxFrames) ?? 'OS default buffer';
  }
</script>

<section id="output" class="mb-8 scroll-mt-24" aria-label="Output">
  <div class="flex flex-wrap items-center justify-between gap-2 mb-4">
    <h2 class="flex items-center gap-2 eyebrow">
      <Radio size={14} aria-hidden="true" />
      Output
    </h2>
    {#if player.controllerKind === 'engine'}
      <div class="flex items-center gap-2">
        <button
          type="button"
          onclick={() => void selectOutputDevice(null)}
          disabled={acoustic.switchingDevice}
          class="inline-flex items-center gap-1.5 text-xs font-medium px-2.5 py-1.5 rounded-lg transition-colors text-[var(--text-secondary)] hover:bg-[var(--color-surface-2)] disabled:opacity-50"
        >
          Use System Default
        </button>
        <button
          type="button"
          onclick={() => void acoustic.loadOutputDevices()}
          disabled={acoustic.loadingDevices || acoustic.switchingDevice}
          class="inline-flex items-center gap-1.5 text-xs font-medium px-2.5 py-1.5 rounded-lg transition-colors text-[var(--text-secondary)] hover:bg-[var(--color-surface-2)] disabled:opacity-50"
          aria-label="Refresh audio output devices"
        >
          <RefreshCw
            size={12}
            class={acoustic.loadingDevices ? 'animate-spin' : ''}
            aria-hidden="true"
          />
          {acoustic.loadingDevices ? 'Refreshing…' : 'Refresh devices'}
        </button>
      </div>
    {/if}
  </div>

  <div class="rounded-xl p-5 space-y-4 bg-[var(--color-surface-2)]">
    <!-- Playback Output Target: This Device vs Server Jukebox -->
    <div class="space-y-2.5 pb-4 border-b border-[var(--border-subtle)]">
      <div>
        <span class="text-sm font-medium text-[var(--text-primary)]">Playback Target</span>
        <p class="text-xs mt-1 text-[var(--text-tertiary)]">
          Play locally on this device or control audio hardware attached directly to your
          Subsonic/Navidrome server via Jukebox Mode.
        </p>
      </div>

      <div
        class="grid grid-cols-1 sm:grid-cols-2 gap-2"
        role="radiogroup"
        aria-label="Playback output target"
      >
        <button
          type="button"
          role="radio"
          aria-checked={!isJukebox}
          onclick={selectLocalTarget}
          class="flex items-center gap-2.5 rounded-lg px-4 py-3 text-left transition-colors border cursor-pointer {!isJukebox
            ? 'bg-[var(--accent-tint)] border-[var(--accent-tint-border)] text-[var(--text-primary)]'
            : 'bg-[var(--color-surface-3)] border-[var(--border)] text-[var(--text-secondary)] hover:border-[var(--text-tertiary)]'}"
        >
          <Speaker
            size={16}
            class={!isJukebox ? 'text-[var(--accent)] shrink-0' : 'shrink-0'}
            aria-hidden="true"
          />
          <div class="min-w-0">
            <p class="text-sm font-medium truncate">This Device</p>
            <p class="text-xs truncate text-[var(--text-tertiary)]">
              {deviceAudio?.deviceName || 'Local audio output'}
            </p>
          </div>
        </button>

        <button
          type="button"
          role="radio"
          aria-checked={isJukebox}
          disabled={switchingTarget || !auth.isAuthenticated}
          onclick={() => void selectJukeboxTarget()}
          class="flex items-center gap-2.5 rounded-lg px-4 py-3 text-left transition-colors border cursor-pointer disabled:opacity-50 {isJukebox
            ? 'bg-[var(--color-surface-4)] border-[var(--border-strong)] text-[var(--text-primary)]'
            : 'bg-[var(--color-surface-3)] border-[var(--border)] text-[var(--text-secondary)] hover:border-[var(--text-tertiary)]'}"
        >
          <Server
            size={16}
            class={isJukebox ? 'text-[var(--color-teal-400)] shrink-0' : 'shrink-0'}
            aria-hidden="true"
          />
          <div class="min-w-0">
            <p class="text-sm font-medium truncate">
              {switchingTarget ? 'Connecting Jukebox…' : 'Server Jukebox'}
            </p>
            <p class="text-xs truncate text-[var(--text-tertiary)]">
              {jukeboxTarget
                ? `Active on ${jukeboxTarget.serverName}`
                : auth.isAuthenticated
                  ? 'Remote server speaker output'
                  : 'Sign in to enable'}
            </p>
          </div>
        </button>
      </div>

      {#if isJukebox && jukeboxTarget}
        <div
          class="rounded-lg p-3.5 space-y-3 bg-[var(--color-surface-3)] border border-[var(--border)]"
        >
          <div class="flex flex-wrap items-center justify-between gap-2">
            <span class="meta text-[var(--color-teal-400)]">
              Jukebox · {jukeboxTarget.status?.playing ? 'Playing on server' : 'Paused'}
            </span>
            <span class="meta text-[var(--text-secondary)]">
              {jukeboxTarget.status?.entries.length ?? 0} queued tracks
            </span>
          </div>

          <div>
            <div class="flex items-center justify-between text-xs mb-1">
              <label for="settings-jukebox-gain" class="text-[var(--text-secondary)]">
                Server Gain
              </label>
              <span class="meta tabular-nums text-[var(--text-primary)]">
                {Math.round((jukeboxTarget.status?.gain ?? player.volume) * 100)}%
              </span>
            </div>
            <input
              id="settings-jukebox-gain"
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

          <div class="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onclick={() => void player.syncLocalQueueToJukebox()}
              class="btn btn-secondary px-3 py-1.5 text-xs inline-flex items-center gap-1.5"
            >
              <RefreshCw size={12} aria-hidden="true" />
              Sync Device Queue
            </button>
            <button
              type="button"
              onclick={() => void player.shuffleJukebox()}
              class="btn btn-secondary px-3 py-1.5 text-xs inline-flex items-center gap-1.5"
            >
              <Shuffle size={12} aria-hidden="true" />
              Shuffle
            </button>
            <button
              type="button"
              onclick={() => void player.clearJukebox()}
              class="btn btn-secondary px-3 py-1.5 text-xs inline-flex items-center gap-1.5"
            >
              <Trash2 size={12} aria-hidden="true" />
              Clear Jukebox
            </button>
          </div>

          {#if jukeboxTarget.lastError}
            <div
              class="rounded-lg p-3 flex flex-col gap-2 bg-[var(--error-muted)] border border-[var(--border)]"
              role="alert"
            >
              <div class="flex items-start gap-2">
                <AlertTriangle
                  size={14}
                  class="shrink-0 mt-0.5 text-[var(--error-light)]"
                  aria-hidden="true"
                />
                <p class="text-xs text-[var(--text-primary)]">
                  {sanitizeErrorMessage(jukeboxTarget.lastError, 'Server Jukebox unreachable.')}
                </p>
              </div>
              <button
                type="button"
                onclick={selectLocalTarget}
                class="self-start text-xs font-medium text-[var(--accent)] hover:underline cursor-pointer"
              >
                Return to This Device
              </button>
            </div>
          {/if}
        </div>
      {/if}
    </div>

    {#if acoustic.fallbackNotice}
      <div
        class="rounded-lg p-3 text-xs bg-[var(--warning-muted)] border border-[var(--warning)] text-[var(--warning-light)]"
        role="status"
      >
        {acoustic.fallbackNotice}
      </div>
    {/if}

    {#if player.controllerKind === 'engine'}
      <div class="space-y-2" role="radiogroup" aria-label="Audio output device">
        {#if acoustic.outputDevices.length === 0}
          <button
            type="button"
            role="radio"
            aria-checked={true}
            disabled={acoustic.switchingDevice}
            onclick={() => void selectOutputDevice(null)}
            class="flex items-center justify-between gap-3 w-full rounded-lg px-4 py-3 text-left transition-colors border disabled:opacity-60 bg-[var(--accent-tint)] border-[var(--accent-tint-border)]"
          >
            <div class="min-w-0">
              <div class="flex items-center gap-2">
                <span class="text-sm font-medium text-[var(--text-primary)]">System Default</span>
                <span
                  class="inline-flex items-center gap-1.5 text-xs font-medium text-[var(--accent)]"
                >
                  <span class="h-2 w-2 rounded-full bg-[var(--accent)]" aria-hidden="true"></span>
                  Active
                </span>
              </div>
              <p class="text-xs mt-0.5 text-[var(--text-tertiary)]">
                Follows your operating system default audio output device
              </p>
            </div>
          </button>
        {:else}
          {#each acoustic.outputDevices as device (device.id)}
            {@const isActive = acoustic.deviceInfo?.id === device.id}
            {@const hostLabel = formatHostLabel(device.host, device.sharedMode)}
            <button
              type="button"
              role="radio"
              aria-checked={isActive}
              disabled={acoustic.switchingDevice}
              onclick={() => void selectOutputDevice(device.id)}
              class="flex items-center justify-between gap-3 w-full rounded-lg px-4 py-3 text-left transition-colors border disabled:opacity-60 {isActive
                ? 'bg-[var(--accent-tint)] border-[var(--accent-tint-border)]'
                : 'bg-[var(--color-surface-3)] border-[var(--border)] hover:border-[var(--text-tertiary)]'}"
            >
              <div class="min-w-0">
                <div class="flex flex-wrap items-center gap-2">
                  <span class="text-sm font-medium text-[var(--text-primary)] truncate">
                    {device.name}
                  </span>
                  {#if isActive}
                    <span
                      class="inline-flex items-center gap-1.5 text-xs font-medium text-[var(--accent)]"
                    >
                      <span class="h-2 w-2 rounded-full bg-[var(--accent)]" aria-hidden="true"
                      ></span>
                      Active
                    </span>
                  {/if}
                  {#if device.isDefault}
                    <span class="text-xs text-[var(--text-tertiary)]">OS Default</span>
                  {/if}
                </div>
                <p class="text-xs mt-0.5 tabular-nums text-[var(--text-tertiary)]">
                  {(device.sampleRate / 1000).toFixed(1)} kHz · {device.channels}ch · {formatOptionBuffer(
                    device.minBufferFrames,
                    device.maxBufferFrames,
                  )}{#if hostLabel}
                    · {hostLabel}{/if}
                </p>
              </div>
            </button>
          {/each}
        {/if}
      </div>
    {/if}

    {#if player.controllerKind === 'engine' && acoustic.outputError}
      <InlineError message={acoustic.outputError} />
    {/if}

    {#if deviceAudio}
      <dl class="grid grid-cols-1 sm:grid-cols-2 gap-2.5 text-xs">
        <div class="rounded-lg p-3 bg-[var(--color-surface-3)] border border-[var(--border)]">
          <dt class="meta text-[var(--text-tertiary)]">Active Engine</dt>
          <dd class="mt-0.5 font-medium text-[var(--text-primary)]">
            {player.controllerKind === 'engine'
              ? 'Native Rust Audio Engine'
              : player.controllerKind === 'native'
                ? 'Mobile Native Audio'
                : 'Browser Web Audio'}
          </dd>
        </div>
        <div class="rounded-lg p-3 bg-[var(--color-surface-3)] border border-[var(--border)]">
          <dt class="meta text-[var(--text-tertiary)]">Device Output</dt>
          <dd class="mt-0.5 font-medium text-[var(--text-primary)] tabular-nums">
            {deviceAudio.deviceName ? `${deviceAudio.deviceName} · ` : ''}{deviceAudio.sampleRate
              ? `${(deviceAudio.sampleRate / 1000).toFixed(1)} kHz`
              : 'Default rate'} · {deviceAudio.maxChannelCount}ch
          </dd>
        </div>
        <div class="rounded-lg p-3 bg-[var(--color-surface-3)] border border-[var(--border)]">
          <dt class="meta text-[var(--text-tertiary)]">Buffer Size</dt>
          <dd class="mt-0.5 font-medium text-[var(--text-primary)] tabular-nums">
            {#if player.controllerKind === 'engine'}
              {deviceAudio.bufferSummary ?? 'OS default buffer'}
            {:else}
              Browser / OS managed
            {/if}
          </dd>
        </div>
        <div class="rounded-lg p-3 bg-[var(--color-surface-3)] border border-[var(--border)]">
          <dt class="meta text-[var(--text-tertiary)]">Output Path</dt>
          <dd class="mt-0.5 font-medium text-[var(--text-primary)]">
            {#if deviceAudio.sharedMode || deviceAudio.host === 'wasapi'}
              WASAPI · Shared mode (Windows mixer)
            {:else}
              {deviceAudio.outputSummary}
            {/if}
          </dd>
        </div>
      </dl>

      {#if player.controllerKind === 'engine' && (deviceAudio.sharedMode || deviceAudio.host === 'wasapi')}
        <p class="text-xs text-[var(--text-tertiary)]">
          Windows playback uses WASAPI shared mode through the Windows audio mixer; host sample-rate
          conversion may apply and exclusive mode is not used.
        </p>
      {:else if player.controllerKind !== 'engine'}
        <p class="text-xs text-[var(--text-tertiary)]">
          Hardware device switching is active when running the native desktop audio engine. Current
          playback follows your browser or OS default output.
        </p>
      {/if}
    {:else}
      <p class="meta text-[var(--text-tertiary)]">Inspecting active audio device…</p>
    {/if}
  </div>
</section>
