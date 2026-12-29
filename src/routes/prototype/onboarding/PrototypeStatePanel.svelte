<script lang="ts">
  // PROTOTYPE ONLY — visible state readout + review jumps.
  import {
    STEP_ORDER,
    STEP_META,
    TOUR_STEPS,
    type OnboardingPrototypeState,
  } from './prototypeState.svelte';

  let { state: proto, variant }: { state: OnboardingPrototypeState; variant: string } = $props();
  let open = $state(true);

  const statusColor: Record<string, string> = {
    idle: 'var(--text-tertiary)',
    testing: 'var(--warning-light)',
    success: 'var(--success-light)',
    failed: 'var(--error-light)',
    blocked: 'var(--error-light)',
  };
</script>

<aside
  class="flex h-screen w-[276px] shrink-0 flex-col overflow-hidden text-xs"
  style="background: var(--color-surface-2); border-left: 1px solid var(--border-strong); color: var(--text-primary);"
  aria-label="Prototype state readout"
>
  <button
    type="button"
    class="flex w-full cursor-pointer items-center justify-between gap-2 px-3.5 py-2.5 text-left"
    style="border-bottom: 1px solid var(--border);"
    onclick={() => (open = !open)}
    aria-expanded={open}
  >
    <span class="flex items-center gap-2">
      <span
        class="inline-block h-2 w-2 rounded-full"
        style="background: var(--accent);"
        aria-hidden="true"
      ></span>
      <span class="font-mono text-[10px] font-semibold uppercase tracking-[0.12em]">
        Prototype state
      </span>
    </span>
    <span class="font-mono text-[10px] text-[var(--text-tertiary)]">{open ? 'hide' : 'show'}</span>
  </button>

  {#if open}
    <div class="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-3.5">
      <div class="rounded-lg p-2.5 font-mono text-[11px] leading-relaxed" style="background: var(--color-surface-0);">
        <div class="flex justify-between gap-2">
          <span class="text-[var(--text-tertiary)]">variant</span>
          <span class="text-[var(--accent)]">{variant}</span>
        </div>
        <div class="flex justify-between gap-2">
          <span class="text-[var(--text-tertiary)]">step</span>
          <span>{proto.stepIndex + 1} / {STEP_ORDER.length} · {proto.step}</span>
        </div>
        <div class="flex justify-between gap-2">
          <span class="text-[var(--text-tertiary)]">path</span>
          <span>{proto.pathChoice ?? '—'}</span>
        </div>
      </div>

      <section>
        <p class="eyebrow mb-1.5">Connection</p>
        <div class="space-y-1 rounded-lg p-2.5 font-mono text-[11px] leading-relaxed" style="background: var(--color-surface-0);">
          <div class="flex justify-between gap-2">
            <span class="text-[var(--text-tertiary)]">status</span>
            <span style="color: {statusColor[proto.connectionStatus] ?? 'var(--text-primary)'};">
              {proto.connectionStatus}
            </span>
          </div>
          <div class="flex justify-between gap-2">
            <span class="text-[var(--text-tertiary)]">requireHttps</span>
            <span>{proto.requireHttps ? 'ON' : 'OFF'}</span>
          </div>
          <div class="truncate" title={proto.serverUrl}>
            <span class="text-[var(--text-tertiary)]">url </span>
            {proto.serverUrl || '—'}
          </div>
          <div class="flex justify-between gap-2">
            <span class="text-[var(--text-tertiary)]">httpGate</span>
            <span>{proto.httpGate}</span>
          </div>
          <div class="flex justify-between gap-2">
            <span class="text-[var(--text-tertiary)]">connected</span>
            <span>{proto.connectedLabel || '—'}</span>
          </div>
          <p class="pt-1 text-[10px] leading-snug text-[var(--text-tertiary)]">
            mock: host containing “fail” simulates failure
          </p>
        </div>
      </section>

      <section>
        <p class="eyebrow mb-1.5">Preferences</p>
        <div class="space-y-1 rounded-lg p-2.5 font-mono text-[11px] leading-relaxed" style="background: var(--color-surface-0);">
          <div class="flex justify-between gap-2">
            <span class="text-[var(--text-tertiary)]">quality</span>
            <span>{proto.quality === 'original' ? 'original (no transcode)' : proto.quality + ' kbps'}</span>
          </div>
          <div class="flex justify-between gap-2">
            <span class="text-[var(--text-tertiary)]">wifiOnly</span>
            <span>{proto.wifiOnly ? 'ON' : 'OFF'}</span>
          </div>
          <div class="flex justify-between gap-2">
            <span class="text-[var(--text-tertiary)]">cacheCap</span>
            <span>{proto.cacheCapGb} GB</span>
          </div>
          <div class="flex justify-between gap-2">
            <span class="text-[var(--text-tertiary)]">requireHttps</span>
            <span>{proto.requireHttps ? 'ON' : 'OFF'}</span>
          </div>
          <div class="flex justify-between gap-2">
            <span class="text-[var(--text-tertiary)]">scrobble</span>
            <span style={proto.scrobbleOptIn ? 'color: var(--accent);' : ''}>
              {proto.scrobbleOptIn ? 'OPTED IN' : 'OFF'}
            </span>
          </div>
        </div>
      </section>

      <section>
        <p class="eyebrow mb-1.5">Sync &amp; tour</p>
        <div class="space-y-1 rounded-lg p-2.5 font-mono text-[11px] leading-relaxed" style="background: var(--color-surface-0);">
          <div class="flex justify-between gap-2">
            <span class="text-[var(--text-tertiary)]">sync</span>
            <span>{proto.syncStatus} · {proto.syncProgress}%</span>
          </div>
          <div class="flex justify-between gap-2">
            <span class="text-[var(--text-tertiary)]">tour</span>
            <span>{proto.tourStatus}</span>
          </div>
          <div class="flex justify-between gap-2">
            <span class="text-[var(--text-tertiary)]">tour step</span>
            <span>
              {proto.tourIndex + 1} / {TOUR_STEPS.length} · {proto.tourStep.id}
            </span>
          </div>
        </div>
      </section>

      <section>
        <p class="eyebrow mb-1.5">Review jump</p>
        <div class="grid grid-cols-2 gap-1.5">
          {#each STEP_ORDER as s (s)}
            <button
              type="button"
              class="cursor-pointer rounded-lg px-2 py-1.5 text-left text-[11px] transition-colors"
              style={proto.step === s
                ? 'background: var(--accent-muted); border: 1px solid var(--accent-tint-border); color: var(--accent);'
                : 'background: var(--color-surface-0); border: 1px solid var(--border); color: var(--text-secondary);'}
              onclick={() => proto.go(s)}
            >
              <span class="font-mono text-[10px] opacity-70">{STEP_META[s].n}</span>
              {STEP_META[s].label}
            </button>
          {/each}
        </div>
        <div class="mt-1.5 flex gap-1.5">
          <button
            type="button"
            class="btn btn-secondary btn-sm flex-1"
            onclick={() => proto.replaySync()}
          >
            Replay sync
          </button>
          <button type="button" class="btn btn-secondary btn-sm flex-1" onclick={() => proto.reset()}>
            Reset
          </button>
        </div>
      </section>

      <p class="text-[10px] leading-snug text-[var(--text-tertiary)]">
        In-memory only — reload resets. No network, no Tauri, no persistence.
      </p>
    </div>
  {/if}
</aside>
