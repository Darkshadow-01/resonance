<script lang="ts">
  /**
   * PROTOTYPE VARIANT B — "Workbench".
   * A persistent left setup rail + dense right workspace: settings-pane rows,
   * table-like lists, monospace status console, docked tour checklist.
   */
  import {
    ArrowLeft,
    ArrowRight,
    Check,
    ChevronLeft,
    ChevronRight,
    HardDrive,
    Lock,
    Pause,
    Play,
    RotateCcw,
    Server,
    ShieldCheck,
    SkipForward,
    Sparkles,
    Wifi,
  } from '@lucide/svelte';
  import BrandMark from '$lib/components/Common/BrandMark.svelte';
  import { Button, Input } from '$lib/components/ui';
  import PrototypeSwitch from './PrototypeSwitch.svelte';
  import PrototypeHttpGate from './PrototypeHttpGate.svelte';
  import {
    QUALITY_OPTIONS,
    SAVED_SERVERS,
    STEP_META,
    STEP_ORDER,
    TOUR_STEPS,
    type OnboardingPrototypeState,
  } from './prototypeState.svelte';

  let { state }: { state: OnboardingPrototypeState } = $props();

  const demoPoints = [
    'Sample albums, playlists and covers are built in',
    'Mock sync runs locally — no account or server',
    'Everything resets when you reload the prototype',
  ];

  const serverPoints = [
    'Works with Navidrome, Gonic, and Subsonic servers',
    'Require HTTPS is on by default',
    'Credentials stay in the OS keychain (mock in prototype)',
  ];

  function tourHighlight(target: string): boolean {
    if (state.tourStatus !== 'active' && state.tourStatus !== 'paused') return false;
    return state.tourStep.id === target;
  }
</script>

<div class="flex h-screen" style="background: var(--bg); color: var(--text-primary);">
  <!-- Setup rail -->
  <aside
    class="flex w-[248px] shrink-0 flex-col border-r px-4 py-6"
    style="background: var(--color-surface-1); border-color: var(--border);"
  >
    <div class="flex items-center gap-2.5 px-2">
      <BrandMark size={22} />
      <span class="heading heading-serif text-xl">Resonance</span>
    </div>
    <p class="eyebrow mt-5 px-2">Premium onboarding · Prototype</p>

    <nav class="mt-4 flex flex-col gap-1" aria-label="Onboarding steps">
      {#each STEP_ORDER as s, i (s)}
        {@const current = state.step === s}
        {@const done = i < state.stepIndex}
        <button
          type="button"
          class="flex w-full cursor-pointer items-center gap-3 rounded-xl px-2.5 py-2.5 text-left transition-colors"
          style={current
            ? 'background: var(--accent-tint); color: var(--accent);'
            : 'color: var(--text-secondary);'}
          aria-current={current ? 'step' : undefined}
          onclick={() => state.go(s)}
        >
          <span
            class="flex h-6 w-6 shrink-0 items-center justify-center rounded-md font-mono text-[11px]"
            style={current
              ? 'background: var(--accent); color: var(--color-surface-0);'
              : done
                ? 'background: var(--accent-muted); color: var(--accent);'
                : 'background: var(--color-surface-3); color: var(--text-tertiary);'}
          >
            {#if done}
              <Check size={13} strokeWidth={2.5} />
            {:else}
              {i + 1}
            {/if}
          </span>
          <span class="min-w-0">
            <span class="block truncate text-sm font-medium">{STEP_META[s].label}</span>
            <span class="block truncate text-[10px] opacity-70">{STEP_META[s].kicker}</span>
          </span>
        </button>
      {/each}
    </nav>

    <div class="mt-auto space-y-2 px-2">
      <div
        class="rounded-lg border p-2.5 text-[11px] leading-relaxed"
        style="border-color: var(--border); background: var(--color-surface-0);"
      >
        <div class="eyebrow mb-1">Current path</div>
        <div class="font-mono">
          {state.pathChoice === 'demo'
            ? 'demo library'
            : state.pathChoice === 'server'
              ? state.connectedLabel || 'server (not connected)'
              : 'not chosen'}
        </div>
      </div>
      <p class="text-[10px] leading-snug text-[var(--text-tertiary)]">
        Throwaway prototype. No persistence, no network, resets on reload.
      </p>
    </div>
  </aside>

  <!-- Workspace -->
  <div class="min-w-0 flex-1 overflow-y-auto">
    <div class="mx-auto max-w-[1040px] px-8 pt-7 pb-28">
      <div class="mb-6 flex items-end justify-between gap-4">
        <div>
          <p class="eyebrow mb-2" style="color: var(--accent);">
            {STEP_META[state.step].n} · {STEP_META[state.step].kicker}
          </p>
          <h1 class="heading heading-serif text-3xl sm:text-4xl">
            {#if state.step === 'welcome'}
              Set up Resonance
            {:else if state.step === 'connect'}
              Connect your server
            {:else if state.step === 'sync'}
              Sync &amp; defaults
            {:else}
              Guided tour
            {/if}
          </h1>
        </div>
        <span class="font-mono text-[11px] text-[var(--text-tertiary)]">variant B · workbench</span>
      </div>

      {#if state.step === 'welcome'}
        <div class="space-y-4">
          <p class="max-w-[68ch] text-sm leading-relaxed text-[var(--text-secondary)]">
            A setup assistant, not a slideshow: pick how you want to start, then work through the
            steps on the left whenever you're ready. Every step can be revisited.
          </p>

          <div class="grid gap-3">
            <div
              class="flex flex-col gap-4 rounded-xl border p-4 sm:flex-row sm:items-center"
              style="border-color: var(--border); background: var(--color-surface-1);"
            >
              <div
                class="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg"
                style="background: rgba(255,255,255,0.06); color: var(--text-secondary);"
              >
                <Play size={17} />
              </div>
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-2">
                  <h2 class="text-base font-semibold">Demo library</h2>
                  <span
                    class="rounded px-1.5 py-0.5 font-mono text-[10px]"
                    style="background: rgba(255,255,255,0.06); color: var(--text-tertiary);"
                  >
                    NO SERVER
                  </span>
                </div>
                <p class="mt-1 text-xs leading-relaxed text-[var(--text-secondary)]">
                  Open a sample shelf with 6 mock albums and run the mock sync. Best for looking
                  around first.
                </p>
                <ul class="mt-2 grid gap-1 sm:grid-cols-3">
                  {#each demoPoints as point (point)}
                    <li class="flex items-start gap-1.5 text-[11px] text-[var(--text-tertiary)]">
                      <Check size={12} class="mt-0.5 shrink-0" style="color: var(--success-light);" />
                      {point}
                    </li>
                  {/each}
                </ul>
              </div>
              <Button variant="secondary" class="shrink-0" onclick={() => state.chooseDemo()}>
                Open demo
                <ArrowRight size={15} />
              </Button>
            </div>

            <div
              class="flex flex-col gap-4 rounded-xl border p-4 sm:flex-row sm:items-center"
              style="border-color: var(--accent-tint-border); background: var(--color-surface-1);"
            >
              <div
                class="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg"
                style="background: var(--accent-muted); color: var(--accent);"
              >
                <Server size={17} />
              </div>
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-2">
                  <h2 class="text-base font-semibold">Your own server</h2>
                  <span
                    class="rounded px-1.5 py-0.5 font-mono text-[10px]"
                    style="background: var(--accent-muted); color: var(--accent);"
                  >
                    RECOMMENDED
                  </span>
                </div>
                <p class="mt-1 text-xs leading-relaxed text-[var(--text-secondary)]">
                  Connect to Navidrome, Gonic, or any Subsonic-compatible server. Saved servers and
                  the URL form live in the next step.
                </p>
                <ul class="mt-2 grid gap-1 sm:grid-cols-3">
                  {#each serverPoints as point (point)}
                    <li class="flex items-start gap-1.5 text-[11px] text-[var(--text-tertiary)]">
                      <ShieldCheck size={12} class="mt-0.5 shrink-0" style="color: var(--accent);" />
                      {point}
                    </li>
                  {/each}
                </ul>
              </div>
              <Button class="shrink-0" onclick={() => state.chooseServer()}>
                Connect server
                <ArrowRight size={15} />
              </Button>
            </div>
          </div>

          <div class="grid gap-3 sm:grid-cols-3">
            {#each [
              { icon: HardDrive, title: 'Original audio', body: 'No transcode unless you pick a cap later.' },
              { icon: Sparkles, title: 'Local index', body: 'Browsing stays fast; artwork cached once.' },
              { icon: Lock, title: 'Quiet by default', body: 'HTTPS on, scrobbling off, zero telemetry.' },
            ] as item (item.title)}
              <div class="rounded-xl border p-3.5" style="border-color: var(--border);">
                <div class="mb-1 flex items-center gap-2 text-sm font-medium">
                  <item.icon size={15} style="color: var(--accent);" />
                  {item.title}
                </div>
                <p class="text-[11px] leading-relaxed text-[var(--text-secondary)]">{item.body}</p>
              </div>
            {/each}
          </div>
        </div>
      {:else if state.step === 'connect'}
        <div class="space-y-4">
          <p class="max-w-[68ch] text-sm leading-relaxed text-[var(--text-secondary)]">
            Choose a saved server or enter an address. Testing is a local simulation; no request
            leaves the page.
          </p>

          <div class="grid gap-4 lg:grid-cols-[0.9fr_1.1fr]">
            <section
              class="overflow-hidden rounded-xl border"
              style="border-color: var(--border); background: var(--color-surface-1);"
            >
              <header
                class="flex items-center justify-between border-b px-4 py-2.5"
                style="border-color: var(--border);"
              >
                <h2 class="eyebrow">Saved servers (mock)</h2>
                <span class="font-mono text-[10px] text-[var(--text-tertiary)]">
                  {SAVED_SERVERS.length} entries
                </span>
              </header>
              <ul>
                {#each SAVED_SERVERS as server (server.id)}
                  {@const selected = state.selectedServerId === server.id}
                  <li style="border-top: 1px solid var(--border);">
                    <button
                      type="button"
                      class="flex w-full cursor-pointer items-center gap-3 px-4 py-3 text-left transition-colors hover:bg-white/5"
                      style={selected ? 'background: var(--accent-tint);' : ''}
                      onclick={() => state.pickSaved(server)}
                    >
                      <Server size={15} class="shrink-0" style="color: var(--accent);" />
                      <span class="min-w-0 flex-1">
                        <span class="block truncate text-sm font-medium">{server.name}</span>
                        <span class="block truncate font-mono text-[11px] text-[var(--text-secondary)]">
                          {server.url}
                        </span>
                        <span class="block truncate text-[10px] text-[var(--text-tertiary)]">
                          {server.detail}
                        </span>
                      </span>
                      {#if selected}
                        <Check size={15} style="color: var(--accent);" />
                      {/if}
                    </button>
                  </li>
                {/each}
              </ul>
              <p class="border-t px-4 py-2.5 text-[10px] leading-snug text-[var(--text-tertiary)]" style="border-color: var(--border);">
                A host containing “fail” simulates a failed connection test.
              </p>
            </section>

            <section
              class="space-y-3 rounded-xl border p-4"
              style="border-color: var(--border); background: var(--color-surface-1);"
            >
              <h2 class="eyebrow">Enter server address</h2>
              <div class="grid gap-3 sm:grid-cols-2">
                <div class="sm:col-span-2">
                  <label for="b-url" class="mb-1 block text-xs font-medium text-[var(--text-secondary)]">
                    Server URL
                  </label>
                  <Input
                    id="b-url"
                    type="url"
                    placeholder="https://music.yourdomain.com"
                    value={state.serverUrl}
                    oninput={(e) => {
                      state.serverUrl = e.currentTarget.value;
                      state.selectedServerId = null;
                      if (state.connectionStatus !== 'idle') state.resetConnection();
                    }}
                  />
                </div>
                <div>
                  <label for="b-user" class="mb-1 block text-xs font-medium text-[var(--text-secondary)]">
                    Username
                  </label>
                  <Input
                    id="b-user"
                    type="text"
                    placeholder="you"
                    value={state.username}
                    oninput={(e) => (state.username = e.currentTarget.value)}
                  />
                </div>
                <div>
                  <label for="b-pass" class="mb-1 block text-xs font-medium text-[var(--text-secondary)]">
                    Password
                  </label>
                  <Input
                    id="b-pass"
                    type="password"
                    placeholder="mock only"
                    value={state.password}
                    oninput={(e) => (state.password = e.currentTarget.value)}
                  />
                </div>
              </div>

              <div
                class="flex items-start justify-between gap-3 rounded-lg border px-3 py-2.5"
                style="border-color: var(--border); background: var(--color-surface-0);"
              >
                <div>
                  <div class="flex items-center gap-1.5 text-xs font-medium">
                    <Lock size={13} style="color: var(--accent);" />
                    Require HTTPS
                  </div>
                  <p class="mt-0.5 text-[11px] leading-relaxed text-[var(--text-tertiary)]">
                    Blocks public HTTP. Private LAN HTTP asks to confirm; turning this off asks for
                    a typed hostname on public hosts.
                  </p>
                </div>
                <PrototypeSwitch
                  checked={state.requireHttps}
                  onchange={(v) => state.setRequireHttps(v)}
                  ariaLabel="Require HTTPS"
                />
              </div>

              <PrototypeHttpGate {state} />

              <div
                class="rounded-lg border px-3 py-2.5 font-mono text-[11px] leading-relaxed"
                style="border-color: var(--border); background: #0e0d0b;"
              >
                <div class="mb-1 text-[10px] uppercase tracking-wider text-[var(--text-tertiary)]">
                  connection log · mock
                </div>
                <div style="color: var(--text-tertiary);">
                  &gt; target: {state.serverUrl || '(empty)'}
                </div>
                <div style="color: var(--text-tertiary);">
                  &gt; require-https: {state.requireHttps ? 'on' : 'off'}
                </div>
                {#if state.connectionStatus === 'idle'}
                  <div>&gt; status: waiting for test</div>
                {:else if state.connectionStatus === 'testing'}
                  <div style="color: var(--warning-light);">&gt; status: testing…</div>
                {:else if state.connectionStatus === 'success'}
                  <div style="color: var(--success-light);">&gt; status: success</div>
                  <div style="color: var(--success-light);">{state.connectionMessage}</div>
                {:else}
                  <div style="color: var(--error-light);">
                    &gt; status: {state.connectionStatus === 'blocked' ? 'blocked by Require HTTPS' : 'failed'}
                  </div>
                  <div style="color: var(--error-light);">{state.connectionMessage}</div>
                {/if}
              </div>

              <div class="flex flex-wrap gap-2">
                <Button
                  variant="secondary"
                  disabled={state.connectionStatus === 'testing' || !state.serverUrl.trim()}
                  onclick={() => state.testConnection()}
                >
                  {#if state.connectionStatus === 'testing'}
                    <span class="spinner h-4 w-4" aria-hidden="true"></span>
                    Testing…
                  {:else}
                    Test connection
                  {/if}
                </Button>
                <Button disabled={!state.canContinueConnect} onclick={() => state.go('sync')}>
                  Continue
                  <ArrowRight size={15} />
                </Button>
              </div>
            </section>
          </div>

          <div class="flex items-center justify-between">
            <Button variant="ghost" onclick={() => state.go('welcome')}>
              <ArrowLeft size={15} />
              Back
            </Button>
            <button
              type="button"
              class="cursor-pointer text-xs text-[var(--text-secondary)] underline-offset-4 hover:underline"
              onclick={() => state.chooseDemo()}
            >
              Use the demo library instead
            </button>
          </div>
        </div>
      {:else if state.step === 'sync'}
        <div class="space-y-4">
          <p class="max-w-[68ch] text-sm leading-relaxed text-[var(--text-secondary)]">
            {state.pathChoice === 'demo'
              ? 'Mock-indexing the demo library. Defaults below are editable and shared across the flow.'
              : `Mock-indexing ${state.connectedLabel || 'your server'}. Defaults below are editable and shared across the flow.`}
          </p>

          <section
            class="rounded-xl border p-4"
            style="border-color: var(--border); background: var(--color-surface-1);"
          >
            <div class="mb-2 flex items-center justify-between gap-3">
              <h2 class="text-sm font-semibold">{state.syncStageLabel}</h2>
              <span class="font-mono text-sm" style="color: var(--accent);">{state.syncProgress}%</span>
            </div>
            <div
              class="h-2.5 w-full overflow-hidden rounded-full"
              style="background: rgba(255,255,255,0.08);"
              role="progressbar"
              aria-valuemin="0"
              aria-valuemax="100"
              aria-valuenow={state.syncProgress}
              aria-label="Mock library sync progress"
            >
              <div
                class="h-full rounded-full transition-[width] duration-150"
                style="width: {state.syncProgress}%; background: linear-gradient(90deg, var(--accent), var(--color-coral-400));"
              ></div>
            </div>
            <div class="mt-3 grid grid-cols-3 divide-x text-center" style="border-color: var(--border);">
              {#each [['Albums', 1284], ['Tracks', 14902], ['Playlists', 312]] as [label, total] (label)}
                <div class="px-2">
                  <div class="font-mono text-base">
                    {Math.floor(((total as number) * state.syncProgress) / 100).toLocaleString('en-US')}
                  </div>
                  <div class="text-[10px] uppercase tracking-wider text-[var(--text-tertiary)]">{label}</div>
                </div>
              {/each}
            </div>
          </section>

          <section
            class="overflow-hidden rounded-xl border"
            style="border-color: var(--border); background: var(--color-surface-1);"
          >
            <header
              class="flex items-center justify-between border-b px-4 py-2.5"
              style="border-color: var(--border);"
            >
              <h2 class="eyebrow">Defaults for this device</h2>
              <span class="font-mono text-[10px] text-[var(--text-tertiary)]">editable</span>
            </header>

            <div class="divide-y" style="border-color: var(--border);">
              <div class="grid gap-3 px-4 py-3 sm:grid-cols-[220px_1fr] sm:items-center">
                <div>
                  <div class="text-sm font-medium">Audio quality</div>
                  <div class="text-[11px] text-[var(--text-tertiary)]">
                    {QUALITY_OPTIONS.find((o) => o.value === state.quality)?.detail}
                  </div>
                </div>
                <div class="flex flex-wrap gap-1.5">
                  {#each QUALITY_OPTIONS as option (option.value)}
                    {@const active = state.quality === option.value}
                    <button
                      type="button"
                      class="cursor-pointer rounded-lg border px-3 py-1.5 text-xs transition-colors"
                      style={active
                        ? 'background: var(--accent-tint); border-color: var(--accent-tint-border); color: var(--accent);'
                        : 'border-color: var(--border); color: var(--text-secondary);'}
                      aria-pressed={active}
                      onclick={() => (state.quality = option.value)}
                    >
                      {option.label}
                    </button>
                  {/each}
                </div>
              </div>

              <div class="grid gap-3 px-4 py-3 sm:grid-cols-[220px_1fr] sm:items-center">
                <div>
                  <div class="flex items-center gap-1.5 text-sm font-medium">
                    <Wifi size={14} style="color: var(--accent);" />
                    Wi-Fi-only downloads
                  </div>
                  <div class="text-[11px] text-[var(--text-tertiary)]">
                    Don't spend cellular data on offline files.
                  </div>
                </div>
                <div class="flex items-center justify-between gap-3 sm:justify-start">
                  <PrototypeSwitch
                    checked={state.wifiOnly}
                    onchange={(v) => (state.wifiOnly = v)}
                    ariaLabel="Wi-Fi-only downloads"
                  />
                  <span class="font-mono text-[11px] text-[var(--text-tertiary)]">
                    {state.wifiOnly ? 'ON' : 'OFF'}
                  </span>
                </div>
              </div>

              <div class="grid gap-3 px-4 py-3 sm:grid-cols-[220px_1fr] sm:items-center">
                <div>
                  <div class="text-sm font-medium">Cache cap</div>
                  <div class="text-[11px] text-[var(--text-tertiary)]">
                    Evict oldest downloads past this size.
                  </div>
                </div>
                <div class="flex flex-wrap items-center gap-2">
                  <div class="flex items-center rounded-lg border" style="border-color: var(--border);">
                    <button
                      type="button"
                      class="h-8 w-8 cursor-pointer text-base hover:bg-white/5"
                      aria-label="Decrease cache cap"
                      onclick={() => state.setCacheCap(state.cacheCapGb - 5)}
                    >
                      −
                    </button>
                    <span class="min-w-[4.5rem] text-center font-mono text-sm">{state.cacheCapGb} GB</span>
                    <button
                      type="button"
                      class="h-8 w-8 cursor-pointer text-base hover:bg-white/5"
                      aria-label="Increase cache cap"
                      onclick={() => state.setCacheCap(state.cacheCapGb + 5)}
                    >
                      +
                    </button>
                  </div>
                  {#each [5, 10, 25, 50] as preset (preset)}
                    <button
                      type="button"
                      class="cursor-pointer rounded-md border px-2 py-1 font-mono text-[11px]"
                      style={state.cacheCapGb === preset
                        ? 'background: var(--accent-tint); border-color: var(--accent-tint-border); color: var(--accent);'
                        : 'border-color: var(--border); color: var(--text-tertiary);'}
                      onclick={() => state.setCacheCap(preset)}
                    >
                      {preset}G
                    </button>
                  {/each}
                </div>
              </div>

              <div class="grid gap-3 px-4 py-3 sm:grid-cols-[220px_1fr] sm:items-center">
                <div>
                  <div class="flex items-center gap-1.5 text-sm font-medium">
                    <Lock size={14} style="color: var(--accent);" />
                    Require HTTPS
                  </div>
                  <div class="text-[11px] text-[var(--text-tertiary)]">
                    Shared with the connect security check.
                  </div>
                </div>
                <div class="flex items-center justify-between gap-3 sm:justify-start">
                  <PrototypeSwitch
                    checked={state.requireHttps}
                    onchange={(v) => state.setRequireHttps(v)}
                    ariaLabel="Require HTTPS"
                  />
                  <span class="font-mono text-[11px] text-[var(--text-tertiary)]">
                    {state.requireHttps ? 'ON' : 'OFF'}
                  </span>
                </div>
              </div>

              <div class="grid gap-3 px-4 py-3 sm:grid-cols-[220px_1fr] sm:items-start">
                <div>
                  <div class="text-sm font-medium">Scrobbling</div>
                  <div class="text-[11px] text-[var(--text-tertiary)]">
                    Off by default. Explicit opt-in only.
                  </div>
                </div>
                <div>
                  <div class="flex items-center gap-3">
                    <PrototypeSwitch
                      checked={state.scrobbleOptIn}
                      onchange={(v) => (state.scrobbleOptIn = v)}
                      ariaLabel="Opt in to scrobbling"
                    />
                    <span
                      class="font-mono text-[11px]"
                      style={state.scrobbleOptIn ? 'color: var(--accent);' : 'color: var(--text-tertiary);'}
                    >
                      {state.scrobbleOptIn ? 'OPTED IN' : 'OFF'}
                    </span>
                  </div>
                  {#if state.scrobbleOptIn}
                    <p
                      class="mt-2 rounded-lg border px-3 py-2 text-[11px]"
                      style="background: var(--warning-muted); border-color: var(--warning); color: var(--warning-light);"
                    >
                      Opted in — plays will be submitted to your server's Last.fm / ListenBrainz
                      scrobbler.
                    </p>
                  {/if}
                </div>
              </div>
            </div>
          </section>

          <div class="flex items-center justify-between gap-3">
            <Button variant="ghost" onclick={() => state.go('connect')}>
              <ArrowLeft size={15} />
              Back
            </Button>
            <div class="flex items-center gap-2">
              {#if state.syncStatus !== 'complete'}
                <span class="text-[11px] text-[var(--text-tertiary)]">Waiting for mock sync…</span>
              {/if}
              <Button disabled={state.syncStatus !== 'complete'} onclick={() => state.go('tour')}>
                Continue to tour
                <ArrowRight size={15} />
              </Button>
            </div>
          </div>
        </div>
      {:else}
        <div class="space-y-4">
          <p class="max-w-[68ch] text-sm leading-relaxed text-[var(--text-secondary)]">
            A docked checklist tour: the mock app highlights the area each step is talking about.
            Skip, pause, resume, or replay from the panel.
          </p>

          <div class="flex flex-col gap-4 xl:flex-row">
            <!-- Mock app window -->
            <div
              class="relative min-h-[380px] flex-1 overflow-hidden rounded-xl border"
              style="border-color: var(--border-strong); background: var(--color-surface-1);"
            >
              <div class="flex h-full min-h-[380px]">
                <div
                  class="flex w-[140px] shrink-0 flex-col gap-1 border-r p-3 transition-all"
                  style="border-color: var(--border); background: var(--color-surface-0);
                    {tourHighlight('library')
                      ? 'box-shadow: inset 0 0 0 2px var(--accent);'
                      : ''}"
                >
                  <div class="mb-2 flex items-center gap-2">
                    <BrandMark size={17} />
                    <span class="heading heading-serif text-sm">Resonance</span>
                  </div>
                  {#each ['Home', 'Library', 'Folders', 'Playlists', 'Settings'] as item, i (item)}
                    <div
                      class="rounded-md px-2 py-1.5 text-[11px]"
                      style={i === 1
                        ? 'background: var(--accent-tint); color: var(--accent);'
                        : 'color: var(--text-secondary);'}
                    >
                      {item}
                    </div>
                  {/each}
                </div>

                <div class="flex min-w-0 flex-1 flex-col p-4">
                  <div
                    class="mb-3 flex items-center justify-between gap-2 rounded-lg border px-3 py-2 transition-all"
                    style="border-color: var(--border); background: var(--color-surface-0);
                      {tourHighlight('palette') ? 'box-shadow: 0 0 0 2px var(--accent);' : ''}"
                  >
                    <span class="flex items-center gap-2 text-[11px] text-[var(--text-tertiary)]">
                      <span class="font-mono">:</span> Jump to anything…
                    </span>
                    <span class="font-mono text-[10px] text-[var(--text-tertiary)]">⌘K</span>
                  </div>

                  <div
                    class="flex-1 rounded-lg border p-3 transition-all"
                    style="border-color: var(--border);
                      {tourHighlight('shelf') ? 'box-shadow: 0 0 0 2px var(--accent);' : ''}"
                  >
                    <div class="mb-2 text-xs font-medium">Made for you</div>
                    <div class="grid grid-cols-2 gap-2 sm:grid-cols-3">
                      {#each ['Tidal Rooms', 'Glass Hours', 'Harbor Lights', 'Midnight Ferry', 'Lantern Street', 'Static Bloom'] as album, i (album)}
                        <div
                          class="flex aspect-square items-end rounded-lg p-2 text-[10px] font-medium"
                          style="background: linear-gradient(145deg,
                            {['#5b3a1e', '#2e3d4f', '#31463f', '#3b2f4d', '#4d3528', '#2f3f44'][i]},
                            #1c1a17); color: var(--text-primary);"
                        >
                          {album}
                        </div>
                      {/each}
                    </div>
                  </div>

                  <div
                    class="mt-3 flex items-center gap-2 rounded-lg border px-3 py-2 transition-all"
                    style="border-color: var(--border); background: var(--glass-bg-solid);
                      {tourHighlight('dock') ? 'box-shadow: 0 0 0 2px var(--accent);' : ''}"
                  >
                    <Play size={13} fill="currentColor" style="color: var(--accent);" />
                    <div class="min-w-0 flex-1">
                      <div class="truncate text-[11px] font-medium">Low Tide Corridor</div>
                      <div class="h-1 rounded-full" style="background: rgba(255,255,255,0.12);">
                        <div class="h-1 w-1/3 rounded-full" style="background: var(--accent);"></div>
                      </div>
                    </div>
                    <span class="font-mono text-[10px] text-[var(--text-tertiary)]">1:42 / 4:58</span>
                  </div>
                </div>
              </div>
            </div>

            <!-- Docked tour panel -->
            <div
              class="flex w-full shrink-0 flex-col rounded-xl border p-4 xl:w-[310px]"
              style="border-color: var(--border); background: var(--color-surface-1);"
            >
              {#if state.tourStatus === 'active'}
                <div class="mb-3 flex items-center justify-between gap-2">
                  <span class="eyebrow">Step {state.tourIndex + 1} of {TOUR_STEPS.length}</span>
                  <span class="font-mono text-[10px] text-[var(--text-tertiary)]">
                    {Math.round(((state.tourIndex + 1) / TOUR_STEPS.length) * 100)}%
                  </span>
                </div>
                <div class="mb-4 h-1 overflow-hidden rounded-full" style="background: rgba(255,255,255,0.1);">
                  <div
                    class="h-full rounded-full transition-[width] duration-200"
                    style="width: {((state.tourIndex + 1) / TOUR_STEPS.length) * 100}%; background: var(--accent);"
                  ></div>
                </div>

                <ol class="mb-4 space-y-1">
                  {#each TOUR_STEPS as step, i (step.id)}
                    {@const active = i === state.tourIndex}
                    {@const done = i < state.tourIndex}
                    <li>
                      <button
                        type="button"
                        class="flex w-full cursor-pointer items-center gap-2 rounded-lg px-2 py-1.5 text-left text-xs"
                        style={active
                          ? 'background: var(--accent-tint); color: var(--accent);'
                          : 'color: var(--text-secondary);'}
                        onclick={() => {
                          state.tourIndex = i;
                        }}
                      >
                        <span
                          class="flex h-5 w-5 shrink-0 items-center justify-center rounded-full font-mono text-[10px]"
                          style="background: {active
                            ? 'var(--accent)'
                            : done
                              ? 'var(--accent-muted)'
                              : 'var(--color-surface-3)'}; color: {active
                            ? 'var(--color-surface-0)'
                            : done
                              ? 'var(--accent)'
                              : 'var(--text-tertiary)'};"
                        >
                          {#if done}
                            <Check size={11} strokeWidth={2.5} />
                          {:else}
                            {i + 1}
                          {/if}
                        </span>
                        {step.title}
                      </button>
                    </li>
                  {/each}
                </ol>

                <div class="rounded-lg border p-3" style="border-color: var(--border); background: var(--color-surface-0);">
                  <h2 class="heading heading-serif text-xl">{state.tourStep.title}</h2>
                  <p class="mt-1 text-xs leading-relaxed text-[var(--text-secondary)]">
                    {state.tourStep.body}
                  </p>
                  <span class="mt-2 inline-block rounded px-2 py-0.5 font-mono text-[10px] text-[var(--text-tertiary)]" style="background: rgba(255,255,255,0.06);">
                    {state.tourStep.hint}
                  </span>
                </div>

                <div class="mt-4 flex items-center justify-between gap-2">
                  <button
                    type="button"
                    class="cursor-pointer text-[11px] text-[var(--text-secondary)] underline-offset-4 hover:underline"
                    onclick={() => state.skipTour()}
                  >
                    Skip tour
                  </button>
                  <div class="flex items-center gap-1.5">
                    <Button variant="ghost" size="sm" onclick={() => state.pauseTour()}>
                      <Pause size={13} />
                      Pause
                    </Button>
                    <Button
                      variant="secondary"
                      size="sm"
                      disabled={state.tourIndex === 0}
                      onclick={() => state.tourPrev()}
                    >
                      <ChevronLeft size={14} />
                    </Button>
                    <Button size="sm" onclick={() => state.tourNext()}>
                      {state.tourIndex === TOUR_STEPS.length - 1 ? 'Finish' : 'Next'}
                      <ChevronRight size={14} />
                    </Button>
                  </div>
                </div>
              {:else}
                <div class="flex h-full flex-col justify-center text-center">
                  {#if state.tourStatus === 'paused'}
                    <Pause size={20} class="mx-auto mb-2" style="color: var(--accent);" />
                    <h2 class="heading heading-serif text-2xl">Paused at step {state.tourIndex + 1}</h2>
                    <p class="mt-1 text-xs text-[var(--text-secondary)]">
                      Resume right where you left off ({state.tourStep.title}), or replay from the
                      beginning.
                    </p>
                  {:else if state.tourStatus === 'skipped'}
                    <SkipForward size={20} class="mx-auto mb-2" style="color: var(--accent);" />
                    <h2 class="heading heading-serif text-2xl">Tour skipped</h2>
                    <p class="mt-1 text-xs text-[var(--text-secondary)]">
                      You can pick it up at step {state.tourIndex + 1} or restart any time.
                    </p>
                  {:else}
                    <Check size={22} class="mx-auto mb-2" style="color: var(--success-light);" />
                    <h2 class="heading heading-serif text-2xl">Tour complete</h2>
                    <p class="mt-1 text-xs text-[var(--text-secondary)]">
                      Replay any time from Settings → About.
                    </p>
                  {/if}
                  <div class="mt-4 flex flex-col gap-2">
                    {#if state.tourStatus !== 'completed'}
                      <Button size="sm" onclick={() => state.resumeTour()}>
                        <Play size={13} />
                        {state.tourEntryLabel}
                      </Button>
                    {/if}
                    <Button variant="secondary" size="sm" onclick={() => state.replayTour()}>
                      <RotateCcw size={13} />
                      Replay from start
                    </Button>
                  </div>
                </div>
              {/if}
            </div>
          </div>

          <div class="flex items-center justify-between">
            <Button variant="ghost" onclick={() => state.go('sync')}>
              <ArrowLeft size={15} />
              Back to defaults
            </Button>
            <span class="font-mono text-[11px] text-[var(--text-tertiary)]">
              tour: {state.tourStatus} · {state.tourIndex + 1}/{TOUR_STEPS.length}
            </span>
          </div>
        </div>
      {/if}
    </div>
  </div>
</div>
