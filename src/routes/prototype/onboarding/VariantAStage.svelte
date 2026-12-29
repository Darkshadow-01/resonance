<script lang="ts">
  /**
   * PROTOTYPE VARIANT A — "Cinematic stage".
   * One centered column, ambient glow, horizontal numbered stepper,
   * big serif statements, choice cards, coachmark tour over a mock app preview.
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
    SkipForward,
    Sparkles,
    Wifi,
  } from '@lucide/svelte';
  import BrandMark from '$lib/components/Common/BrandMark.svelte';
  import { Button, Card, Input } from '$lib/components/ui';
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
  import covHarbor from '../../../assets/images/album_harbor_lights_1798263711603.jpg';
  import covTidal from '../../../assets/images/album_tidal_rooms_1798263710871.jpg';
  import covGlass from '../../../assets/images/album_glass_hours_1798263711161.jpg';

  let { state }: { state: OnboardingPrototypeState } = $props();

  const previewAlbums = [
    { title: 'Tidal Rooms', artist: 'Aurora Harbour', cover: covTidal },
    { title: 'Harbor Lights', artist: 'Neon Meridian', cover: covHarbor },
    { title: 'Glass Hours', artist: 'Clara Lind', cover: covGlass },
  ];

  const valueProps = [
    { icon: HardDrive, title: 'Original files', body: 'No transcode by default — the exact FLAC/ALAC your server stores.' },
    { icon: Sparkles, title: 'Local-first', body: 'Albums, tracks and artwork cached locally for instant browsing.' },
    { icon: Lock, title: 'Zero telemetry', body: 'No analytics, no pings. Scrobbling stays off unless you opt in.' },
  ];
</script>

<div class="relative min-h-full overflow-hidden" style="background: var(--bg); color: var(--text-primary);">
  <div aria-hidden="true" class="pointer-events-none absolute inset-0 overflow-hidden">
    <div
      class="lg-ambient-orb-a absolute -top-40 left-[8%] h-[38rem] w-[38rem] rounded-full opacity-25 blur-[120px]"
      style="background: radial-gradient(circle, rgba(232,164,58,0.75) 0%, transparent 70%);"
    ></div>
    <div
      class="lg-ambient-orb-b absolute -right-24 bottom-[-10rem] h-[40rem] w-[40rem] rounded-full opacity-20 blur-[120px]"
      style="background: radial-gradient(circle, rgba(91,154,139,0.75) 0%, transparent 70%);"
    ></div>
  </div>

  <div class="relative z-10 mx-auto flex min-h-screen w-full max-w-[860px] flex-col px-6 pt-7 pb-28">
    <header class="flex flex-wrap items-center justify-between gap-4">
      <div class="flex items-center gap-2.5">
        <BrandMark size={24} />
        <span class="heading heading-serif text-xl">Resonance</span>
        <span
          class="rounded-full px-2 py-0.5 font-mono text-[10px] uppercase tracking-[0.12em]"
          style="background: var(--accent-muted); color: var(--accent);"
        >
          Premium
        </span>
      </div>
      <div class="eyebrow" style="color: var(--text-tertiary);">Prototype · Variant A</div>
    </header>

    {#if state.step !== 'tour'}
      <ol class="mt-7 flex items-center gap-1.5 sm:gap-2" aria-label="Onboarding progress">
        {#each STEP_ORDER as s, i (s)}
          {@const current = state.step === s}
          {@const done = i < state.stepIndex}
          <li class="flex min-w-0 flex-1 items-center gap-1.5 sm:gap-2">
            <button
              type="button"
              class="group flex min-w-0 cursor-pointer items-center gap-2 rounded-full py-1 pr-2 text-left text-xs transition-colors"
              aria-current={current ? 'step' : undefined}
              onclick={() => state.go(s)}
            >
              <span
                class="flex h-6 w-6 shrink-0 items-center justify-center rounded-full font-mono text-[11px] transition-colors"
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
              <span
                class="hidden truncate sm:inline"
                style={current ? 'color: var(--text-primary);' : 'color: var(--text-secondary);'}
              >
                {STEP_META[s].label}
              </span>
            </button>
            {#if i < STEP_ORDER.length - 1}
              <span
                class="h-px flex-1"
                style={done ? 'background: var(--accent-tint-border);' : 'background: var(--border);'}
              ></span>
            {/if}
          </li>
        {/each}
      </ol>
    {/if}

    <div class="flex flex-1 flex-col justify-center py-8">
      {#if state.step === 'welcome'}
        <div class="animate-fade-in">
          <p class="eyebrow mb-3" style="color: var(--accent);">Welcome to Resonance Premium</p>
          <h1 class="heading heading-serif text-[2.75rem] leading-[1.05] tracking-tight sm:text-[3.25rem]" style="text-wrap: balance;">
            Your music, settled in before the first track.
          </h1>
          <p class="mt-4 max-w-[56ch] text-base leading-relaxed text-[var(--text-secondary)]">
            Connect a Navidrome, Gonic or Subsonic server — or take the built-in demo library for a
            spin first. A few quiet defaults, then a short tour.
          </p>

          <div class="mt-8 grid gap-4 sm:grid-cols-3">
            {#each valueProps as item (item.title)}
              <div class="border-t pt-3" style="border-color: var(--border);">
                <div class="mb-1.5 flex items-center gap-2" style="color: var(--accent);">
                  <item.icon size={16} />
                  <span class="text-sm font-medium text-[var(--text-primary)]">{item.title}</span>
                </div>
                <p class="text-xs leading-relaxed text-[var(--text-secondary)]">{item.body}</p>
              </div>
            {/each}
          </div>

          <div class="mt-9 grid gap-4 sm:grid-cols-2">
            <Card class="flex flex-col p-6">
              <div
                class="mb-3 flex h-9 w-9 items-center justify-center rounded-full"
                style="background: rgba(255,255,255,0.06); color: var(--text-secondary);"
              >
                <Play size={16} />
              </div>
              <h2 class="heading heading-serif text-2xl">Try the demo library</h2>
              <p class="mt-1.5 mb-5 text-sm leading-relaxed text-[var(--text-secondary)]">
                Poke around immediately with sample albums, playlists and a mock sync. No server or
                account needed.
              </p>
              <Button variant="secondary" class="mt-auto w-full" onclick={() => state.chooseDemo()}>
                Open demo library
                <ArrowRight size={15} />
              </Button>
            </Card>

            <Card class="flex flex-col border-[var(--accent-tint-border)] p-6">
              <div
                class="mb-3 flex h-9 w-9 items-center justify-center rounded-full"
                style="background: var(--accent-muted); color: var(--accent);"
              >
                <Server size={16} />
              </div>
              <h2 class="heading heading-serif text-2xl">Connect your server</h2>
              <p class="mt-1.5 mb-5 text-sm leading-relaxed text-[var(--text-secondary)]">
                Point Resonance at your own music. HTTPS required by default; saved servers are
                right there when you come back.
              </p>
              <Button class="mt-auto w-full" onclick={() => state.chooseServer()}>
                Connect server
                <ArrowRight size={15} />
              </Button>
            </Card>
          </div>
          <p class="mt-4 text-center text-[11px] text-[var(--text-tertiary)]">
            Prototype: both buttons use mock data only — nothing leaves this page.
          </p>
        </div>
      {:else if state.step === 'connect'}
        <div class="animate-fade-in">
          <p class="eyebrow mb-2" style="color: var(--accent);">Step 02 · Connect</p>
          <h1 class="heading heading-serif text-4xl sm:text-5xl">Where does your music live?</h1>
          <p class="mt-2 mb-6 max-w-[58ch] text-sm leading-relaxed text-[var(--text-secondary)]">
            Pick a saved server or type a new address. Connections are simulated in this prototype.
          </p>

          <Card class="p-5 sm:p-6">
            <div class="grid gap-6 md:grid-cols-[0.92fr_1.08fr]">
              <div>
                <p class="eyebrow mb-2">Saved servers (mock)</p>
                <div class="space-y-2">
                  {#each SAVED_SERVERS as server (server.id)}
                    {@const selected = state.selectedServerId === server.id}
                    <button
                      type="button"
                      class="w-full cursor-pointer rounded-xl border p-3 text-left transition-colors"
                      style={selected
                        ? 'background: var(--accent-tint); border-color: var(--accent-tint-border);'
                        : 'background: rgba(255,255,255,0.025); border-color: var(--border);'}
                      onclick={() => state.pickSaved(server)}
                    >
                      <div class="flex items-center justify-between gap-2">
                        <span class="text-sm font-medium">{server.name}</span>
                        {#if server.url.startsWith('http://')}
                          <span
                            class="rounded px-1.5 py-0.5 font-mono text-[10px]"
                            style="background: var(--warning-muted); color: var(--warning-light);"
                          >
                            HTTP
                          </span>
                        {:else}
                          <span
                            class="rounded px-1.5 py-0.5 font-mono text-[10px]"
                            style="background: var(--success-muted); color: var(--success-light);"
                          >
                            HTTPS
                          </span>
                        {/if}
                      </div>
                      <div class="mt-0.5 truncate font-mono text-[11px] text-[var(--text-secondary)]">
                        {server.url}
                      </div>
                      <div class="mt-1 text-[11px] text-[var(--text-tertiary)]">{server.detail}</div>
                    </button>
                  {/each}
                </div>
                <p class="mt-2 text-[11px] leading-snug text-[var(--text-tertiary)]">
                  Tip for review: a host containing “fail” simulates an unreachable server.
                </p>
              </div>

              <div class="space-y-3">
                <div>
                  <label for="a-url" class="mb-1 block text-xs font-medium text-[var(--text-secondary)]">
                    Server URL
                  </label>
                  <Input
                    id="a-url"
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
                <div class="grid grid-cols-2 gap-3">
                  <div>
                    <label for="a-user" class="mb-1 block text-xs font-medium text-[var(--text-secondary)]">
                      Username
                    </label>
                    <Input
                      id="a-user"
                      type="text"
                      placeholder="you"
                      value={state.username}
                      oninput={(e) => (state.username = e.currentTarget.value)}
                    />
                  </div>
                  <div>
                    <label for="a-pass" class="mb-1 block text-xs font-medium text-[var(--text-secondary)]">
                      Password
                    </label>
                    <Input
                      id="a-pass"
                      type="password"
                      placeholder="mock only"
                      value={state.password}
                      oninput={(e) => (state.password = e.currentTarget.value)}
                    />
                  </div>
                </div>

                <div
                  class="flex items-start justify-between gap-3 rounded-xl border p-3"
                  style="border-color: var(--border); background: rgba(255,255,255,0.025);"
                >
                  <div>
                    <div class="flex items-center gap-1.5 text-sm font-medium">
                      <Lock size={14} style="color: var(--accent);" />
                      Require HTTPS
                    </div>
                    <p class="mt-1 text-[11px] leading-relaxed text-[var(--text-tertiary)]">
                      Public HTTP is blocked. Private LAN HTTP asks for one confirmation; with this
                      off, public hosts require typing the hostname.
                    </p>
                  </div>
                  <PrototypeSwitch
                    checked={state.requireHttps}
                    onchange={(v) => state.setRequireHttps(v)}
                    ariaLabel="Require HTTPS"
                  />
                </div>

                <PrototypeHttpGate {state} />

                {#if state.connectionStatus === 'blocked' || state.connectionStatus === 'failed'}
                  <div
                    role="alert"
                    class="rounded-xl border p-3 text-xs leading-relaxed"
                    style="background: var(--error-muted); border-color: var(--error); color: var(--error-light);"
                  >
                    {state.connectionMessage}
                  </div>
                {:else if state.connectionStatus === 'success'}
                  <div
                    role="status"
                    class="flex items-start gap-2 rounded-xl border p-3 text-xs leading-relaxed"
                    style="background: var(--success-muted); border-color: var(--success); color: var(--success-light);"
                  >
                    <Check size={15} class="mt-0.5 shrink-0" />
                    <span>{state.connectionMessage}</span>
                  </div>
                {:else if state.connectionStatus === 'testing'}
                  <div
                    class="flex items-center gap-2 rounded-xl border p-3 text-xs"
                    style="border-color: var(--border); color: var(--text-secondary);"
                    role="status"
                  >
                    <span class="spinner h-4 w-4" aria-hidden="true"></span>
                    {state.connectionMessage}
                  </div>
                {/if}

                <div class="flex flex-wrap gap-2">
                  <Button
                    variant="secondary"
                    class="flex-1"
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
                  <Button
                    class="flex-1"
                    disabled={!state.canContinueConnect}
                    onclick={() => state.go('sync')}
                  >
                    Continue
                    <ArrowRight size={15} />
                  </Button>
                </div>
              </div>
            </div>
          </Card>

          <div class="mt-5 flex items-center justify-between">
            <Button variant="ghost" onclick={() => state.go('welcome')}>
              <ArrowLeft size={15} />
              Back
            </Button>
            <button
              type="button"
              class="cursor-pointer text-xs text-[var(--text-secondary)] underline-offset-4 hover:underline"
              onclick={() => state.chooseDemo()}
            >
              Skip and try the demo library instead
            </button>
          </div>
        </div>
      {:else if state.step === 'sync'}
        <div class="animate-fade-in">
          <p class="eyebrow mb-2" style="color: var(--accent);">Step 03 · Sync &amp; defaults</p>
          <h1 class="heading heading-serif text-4xl sm:text-5xl">Bringing your library in.</h1>
          <p class="mt-2 mb-6 max-w-[58ch] text-sm leading-relaxed text-[var(--text-secondary)]">
            {state.pathChoice === 'demo'
              ? 'Indexing the mock demo library while you tune the defaults below.'
              : `Indexing from ${state.connectedLabel || 'your server'} while you tune the defaults below.`}
          </p>

          <Card class="p-5 sm:p-6">
            <div class="rounded-xl border p-4" style="border-color: var(--border); background: rgba(0,0,0,0.18);">
              <div class="mb-2 flex items-baseline justify-between gap-3">
                <div class="text-sm font-medium">{state.syncStageLabel}</div>
                <div class="font-mono text-lg" style="color: var(--accent);">
                  {state.syncProgress}%
                </div>
              </div>
              <div
                class="h-2 w-full overflow-hidden rounded-full"
                style="background: rgba(255,255,255,0.08);"
                role="progressbar"
                aria-valuemin="0"
                aria-valuemax="100"
                aria-valuenow={state.syncProgress}
                aria-label="Mock library sync progress"
              >
                <div
                  class="h-full rounded-full transition-[width] duration-150"
                  style="width: {state.syncProgress}%; background: var(--accent);"
                ></div>
              </div>
              <div class="mt-3 grid grid-cols-3 gap-3 text-center">
                {#each [['Albums', 1284], ['Tracks', 14902], ['Playlists', 312]] as [label, total] (label)}
                  <div>
                    <div class="font-mono text-sm">
                      {Math.floor(((total as number) * state.syncProgress) / 100).toLocaleString('en-US')}
                    </div>
                    <div class="text-[10px] uppercase tracking-wider text-[var(--text-tertiary)]">
                      {label}
                    </div>
                  </div>
                {/each}
              </div>
            </div>

            <h2 class="mt-6 mb-3 text-sm font-semibold">Defaults for this device</h2>

            <div class="space-y-4">
              <div class="border-t pt-4" style="border-color: var(--border);">
                <div class="mb-2 flex items-center justify-between gap-2">
                  <div>
                    <div class="text-sm font-medium">Streaming quality</div>
                    <div class="text-[11px] text-[var(--text-tertiary)]">
                      {QUALITY_OPTIONS.find((o) => o.value === state.quality)?.detail}
                    </div>
                  </div>
                  <span class="font-mono text-xs" style="color: var(--accent);">
                    {state.quality === 'original' ? 'ORIGINAL' : state.quality + ' kbps'}
                  </span>
                </div>
                <div class="grid grid-cols-2 gap-2 sm:grid-cols-4">
                  {#each QUALITY_OPTIONS as option (option.value)}
                    {@const active = state.quality === option.value}
                    <button
                      type="button"
                      class="cursor-pointer rounded-full border px-3 py-1.5 text-xs transition-colors"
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

              <div class="flex items-start justify-between gap-4 border-t pt-4" style="border-color: var(--border);">
                <div>
                  <div class="flex items-center gap-1.5 text-sm font-medium">
                    <Wifi size={14} style="color: var(--accent);" />
                    Wi-Fi-only downloads
                  </div>
                  <p class="mt-0.5 text-[11px] text-[var(--text-tertiary)]">
                    Keep offline downloads off cellular data. Recommended.
                  </p>
                </div>
                <PrototypeSwitch
                  checked={state.wifiOnly}
                  onchange={(v) => (state.wifiOnly = v)}
                  ariaLabel="Wi-Fi-only downloads"
                />
              </div>

              <div class="border-t pt-4" style="border-color: var(--border);">
                <div class="mb-2 flex items-center justify-between gap-4">
                  <div>
                    <div class="text-sm font-medium">Offline cache cap</div>
                    <p class="mt-0.5 text-[11px] text-[var(--text-tertiary)]">
                      Oldest downloads are evicted past this limit.
                    </p>
                  </div>
                  <span class="font-mono text-sm" style="color: var(--accent);">
                    {state.cacheCapGb} GB
                  </span>
                </div>
                <input
                  type="range"
                  min="1"
                  max="100"
                  step="1"
                  value={state.cacheCapGb}
                  oninput={(e) => state.setCacheCap(Number(e.currentTarget.value))}
                  class="w-full"
                  aria-label="Cache cap in gigabytes"
                />
                <div class="flex justify-between font-mono text-[10px] text-[var(--text-tertiary)]">
                  <span>1 GB</span><span>100 GB</span>
                </div>
              </div>

              <div class="flex items-start justify-between gap-4 border-t pt-4" style="border-color: var(--border);">
                <div>
                  <div class="flex items-center gap-1.5 text-sm font-medium">
                    <Lock size={14} style="color: var(--accent);" />
                    Require HTTPS
                  </div>
                  <p class="mt-0.5 text-[11px] text-[var(--text-tertiary)]">
                    Same security preference as the connect step.
                  </p>
                </div>
                <PrototypeSwitch
                  checked={state.requireHttps}
                  onchange={(v) => state.setRequireHttps(v)}
                  ariaLabel="Require HTTPS"
                />
              </div>

              <div class="border-t pt-4" style="border-color: var(--border);">
                <div class="flex items-start justify-between gap-4">
                  <div>
                    <div class="text-sm font-medium">Scrobbling</div>
                    <p class="mt-0.5 text-[11px] leading-relaxed text-[var(--text-tertiary)]">
                      Off by default. Turning this on is an explicit opt-in to submitting plays to
                      your server's Last.fm / ListenBrainz scrobbler.
                    </p>
                  </div>
                  <PrototypeSwitch
                    checked={state.scrobbleOptIn}
                    onchange={(v) => (state.scrobbleOptIn = v)}
                    ariaLabel="Opt in to scrobbling"
                  />
                </div>
                {#if state.scrobbleOptIn}
                  <p
                    class="mt-2 rounded-lg border px-3 py-2 text-[11px]"
                    style="background: var(--warning-muted); border-color: var(--warning); color: var(--warning-light);"
                  >
                    Opted in — plays will be scrobbled once you finish setup.
                  </p>
                {/if}
              </div>
            </div>

            <div class="mt-6 flex items-center justify-between gap-3">
              <Button variant="ghost" onclick={() => state.go('connect')}>
                <ArrowLeft size={15} />
                Back
              </Button>
              <div class="flex items-center gap-2">
                {#if state.syncStatus !== 'complete'}
                  <span class="text-[11px] text-[var(--text-tertiary)]">Sync finishes in a moment…</span>
                {/if}
                <Button disabled={state.syncStatus !== 'complete'} onclick={() => state.go('tour')}>
                  Continue to tour
                  <ArrowRight size={15} />
                </Button>
              </div>
            </div>
          </Card>
        </div>
      {:else}
        <div class="animate-fade-in">
          <div class="mb-4 flex items-end justify-between gap-4">
            <div>
              <p class="eyebrow mb-2" style="color: var(--accent);">Step 04 · Tour</p>
              <h1 class="heading heading-serif text-4xl sm:text-5xl">A quick look around.</h1>
            </div>
            <span class="font-mono text-xs text-[var(--text-tertiary)]">
              {state.tourStatus === 'active'
                ? `Step ${state.tourIndex + 1} of ${TOUR_STEPS.length}`
                : state.tourStatus}
            </span>
          </div>

          <!-- Mock app preview behind the tour card -->
          <div
            class="relative overflow-hidden rounded-2xl border"
            style="border-color: var(--border-strong); background: var(--color-surface-1);"
          >
            <div class="flex min-h-[330px]">
              <div
                class="hidden w-[150px] shrink-0 flex-col gap-1 border-r p-3 sm:flex"
                style="border-color: var(--border); background: var(--color-surface-0);"
              >
                <div class="mb-3 flex items-center gap-2">
                  <BrandMark size={18} />
                  <span class="heading heading-serif text-sm">Resonance</span>
                </div>
                {#each ['Home', 'Library', 'Folders', 'Playlists', 'Settings'] as item, i (item)}
                  <div
                    class="rounded-lg px-2 py-1.5 text-[11px]"
                    style={i === 0
                      ? 'background: var(--accent-tint); color: var(--accent);'
                      : 'color: var(--text-secondary);'}
                  >
                    {item}
                  </div>
                {/each}
              </div>
              <div class="min-w-0 flex-1 p-4">
                <div class="mb-3 flex items-center justify-between">
                  <span class="heading heading-serif text-lg">Good evening, Alex.</span>
                  <span
                    class="rounded-full border px-2 py-0.5 font-mono text-[10px] text-[var(--text-tertiary)]"
                    style="border-color: var(--border);"
                  >
                    ⌘K / :
                  </span>
                </div>
                <div class="grid grid-cols-3 gap-3">
                  {#each previewAlbums as album (album.title)}
                    <div>
                      <img
                        src={album.cover}
                        alt=""
                        class="aspect-square w-full rounded-lg object-cover"
                        style="border: 1px solid rgba(255,255,255,0.08);"
                      />
                      <div class="mt-1.5 truncate text-[11px] font-medium">{album.title}</div>
                      <div class="truncate text-[10px] text-[var(--text-tertiary)]">{album.artist}</div>
                    </div>
                  {/each}
                </div>
              </div>
            </div>
            <div
              class="flex items-center gap-3 border-t px-4 py-2.5"
              style="border-color: var(--border); background: var(--glass-bg-solid);"
            >
              <img src={covTidal} alt="" class="h-8 w-8 rounded object-cover" />
              <div class="min-w-0 flex-1">
                <div class="truncate text-[11px] font-medium">Low Tide Corridor</div>
                <div class="truncate text-[10px] text-[var(--text-tertiary)]">Aurora Harbour</div>
              </div>
              <div class="flex items-center gap-2" style="color: var(--accent);">
                <Play size={14} fill="currentColor" />
              </div>
            </div>

            {#if state.tourStatus === 'active'}
              <div
                class="absolute inset-x-3 bottom-3 rounded-2xl p-4 sm:inset-x-6 sm:bottom-6 sm:p-5"
                style="background: var(--color-surface-2); border: 1px solid var(--accent-tint-border); box-shadow: var(--shadow-2xl);"
                role="dialog"
                aria-label="Feature tour"
              >
                <div class="mb-2 flex items-center justify-between gap-3">
                  <div class="flex items-center gap-1.5" aria-label="Tour step {state.tourIndex + 1} of {TOUR_STEPS.length}">
                    {#each TOUR_STEPS as t, i (t.id)}
                      <span
                        class="h-1.5 rounded-full transition-all"
                        style={i === state.tourIndex
                          ? 'width: 1.25rem; background: var(--accent);'
                          : i < state.tourIndex
                            ? 'width: 0.375rem; background: var(--accent-tint-border);'
                            : 'width: 0.375rem; background: rgba(255,255,255,0.16);'}
                      ></span>
                    {/each}
                    <span class="ml-1.5 font-mono text-[10px] text-[var(--text-tertiary)]">
                      {state.tourIndex + 1} / {TOUR_STEPS.length}
                    </span>
                  </div>
                  <button
                    type="button"
                    class="cursor-pointer text-[11px] text-[var(--text-secondary)] underline-offset-4 hover:text-[var(--text-primary)] hover:underline"
                    onclick={() => state.skipTour()}
                  >
                    Skip tour
                  </button>
                </div>
                <h2 class="heading heading-serif text-2xl">{state.tourStep.title}</h2>
                <p class="mt-1 max-w-[60ch] text-xs leading-relaxed text-[var(--text-secondary)]">
                  {state.tourStep.body}
                </p>
                <div class="mt-3 flex flex-wrap items-center justify-between gap-2">
                  <span
                    class="rounded-full px-2 py-0.5 font-mono text-[10px]"
                    style="background: rgba(255,255,255,0.06); color: var(--text-tertiary);"
                  >
                    {state.tourStep.hint}
                  </span>
                  <div class="flex items-center gap-1.5">
                    <button
                      type="button"
                      class="btn btn-ghost btn-sm"
                      onclick={() => state.pauseTour()}
                    >
                      <Pause size={13} />
                      Pause
                    </button>
                    <Button
                      variant="ghost"
                      size="sm"
                      disabled={state.tourIndex === 0}
                      onclick={() => state.tourPrev()}
                    >
                      <ChevronLeft size={14} />
                      Back
                    </Button>
                    <Button size="sm" onclick={() => state.tourNext()}>
                      {state.tourIndex === TOUR_STEPS.length - 1 ? 'Finish' : 'Next'}
                      <ChevronRight size={14} />
                    </Button>
                  </div>
                </div>
              </div>
            {:else}
              <div
                class="absolute inset-0 flex items-center justify-center p-6"
                style="background: rgba(20,18,16,0.78);"
              >
                <div
                  class="w-full max-w-sm rounded-2xl p-5 text-center"
                  style="background: var(--color-surface-2); border: 1px solid var(--border-strong); box-shadow: var(--shadow-xl);"
                >
                  {#if state.tourStatus === 'paused'}
                    <Pause size={20} class="mx-auto mb-2" style="color: var(--accent);" />
                    <h2 class="heading heading-serif text-2xl">Tour paused</h2>
                    <p class="mt-1 text-xs text-[var(--text-secondary)]">
                      You stopped at step {state.tourIndex + 1} of {TOUR_STEPS.length}:
                      {state.tourStep.title}.
                    </p>
                  {:else if state.tourStatus === 'skipped'}
                    <SkipForward size={20} class="mx-auto mb-2" style="color: var(--accent);" />
                    <h2 class="heading heading-serif text-2xl">Tour skipped</h2>
                    <p class="mt-1 text-xs text-[var(--text-secondary)]">
                      You can pick it back up any time — your place is saved for this session.
                    </p>
                  {:else}
                    <Check size={22} class="mx-auto mb-2" style="color: var(--success-light);" />
                    <h2 class="heading heading-serif text-2xl">Tour complete</h2>
                    <p class="mt-1 text-xs text-[var(--text-secondary)]">
                      You're ready to listen. Replay the tour any time from Settings → About.
                    </p>
                  {/if}
                  <div class="mt-4 flex flex-wrap items-center justify-center gap-2">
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
              </div>
            {/if}
          </div>

          <div class="mt-5 flex items-center justify-between">
            <Button variant="ghost" onclick={() => state.go('sync')}>
              <ArrowLeft size={15} />
              Back to defaults
            </Button>
            {#if state.tourStatus === 'active'}
              <span class="text-[11px] text-[var(--text-tertiary)]">
                You can skip or pause at any time; replay lives in Settings → About.
              </span>
            {:else}
              <span class="text-[11px] text-[var(--text-tertiary)]">
                Tour state: <span class="font-mono">{state.tourStatus}</span>
              </span>
            {/if}
          </div>
        </div>
      {/if}
    </div>
  </div>
</div>
