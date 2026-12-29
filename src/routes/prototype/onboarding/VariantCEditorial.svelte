<script lang="ts">
  /**
   * PROTOTYPE VARIANT C — "Editorial split".
   * A persistent editorial art/copy pane on the left and a bright task canvas
   * on the right; tour copy lives in the editorial pane, visuals in the canvas.
   */
  import {
    ArrowLeft,
    ArrowRight,
    Check,
    ChevronLeft,
    ChevronRight,
    Command,
    Disc3,
    HardDrive,
    Library,
    ListMusic,
    Lock,
    Pause,
    Play,
    RotateCcw,
    Server,
    SkipForward,
    Sparkles,
    Volume2,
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
  import covTidal from '../../../assets/images/album_tidal_rooms_1798263710871.jpg';
  import covLantern from '../../../assets/images/album_lantern_street_1798263711844.jpg';
  import covMidnight from '../../../assets/images/album_midnight_ferry_1798263711796.jpg';

  let { state }: { state: OnboardingPrototypeState } = $props();

  const tourIcons = [Library, Volume2, Disc3, Command];

  const editorial: Record<string, { title: string; body: string }> = {
    welcome: {
      title: 'Music, the way it was recorded.',
      body: 'No transcodes unless you ask. No telemetry, no pings. Just your library, shelf-ready — and a few defaults that respect your ears.',
    },
    connect: {
      title: 'Your server. Your rules.',
      body: 'Saved servers surface first. HTTPS is required by default, and every cleartext shortcut has to be acknowledged out loud.',
    },
    sync: {
      title: 'Settle in while it indexes.',
      body: 'Original-quality streams, Wi-Fi-only downloads, a 10 GB cache cap. Change any of it now — or later in Settings.',
    },
    tour: {
      title: 'A tour you can leave and retake.',
      body: 'Skip it, pause halfway, or replay it later from Settings → About. The mock app on the right shows where each step points.',
    },
  };
</script>

<div class="flex h-screen" style="background: var(--bg); color: var(--text-primary);">
  <!-- Editorial pane -->
  <aside
    class="relative hidden w-[42%] max-w-[560px] shrink-0 flex-col justify-between overflow-hidden border-r p-9 lg:flex"
    style="border-color: var(--border); background: linear-gradient(165deg, #201c17 0%, #151310 52%, #101415 100%);"
  >
    <div aria-hidden="true" class="pointer-events-none absolute inset-0 overflow-hidden">
      <div
        class="lg-ambient-orb-a absolute -top-32 -left-24 h-[30rem] w-[30rem] rounded-full opacity-30 blur-[110px]"
        style="background: radial-gradient(circle, rgba(232,164,58,0.8) 0%, transparent 70%);"
      ></div>
      <div
        class="lg-ambient-orb-b absolute -right-24 bottom-[-6rem] h-[26rem] w-[26rem] rounded-full opacity-25 blur-[110px]"
        style="background: radial-gradient(circle, rgba(91,154,139,0.8) 0%, transparent 70%);"
      ></div>
    </div>

    <div class="relative z-10">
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

      <div class="mt-14">
        {#if state.step === 'tour' && state.tourStatus === 'active'}
          <p class="eyebrow mb-3" style="color: var(--accent);">
            Tour · step {state.tourIndex + 1} of {TOUR_STEPS.length}
          </p>
          <h1 class="heading heading-serif text-[2.4rem] leading-[1.05] tracking-tight" style="text-wrap: balance;">
            {state.tourStep.title}
          </h1>
          <p class="mt-4 max-w-[38ch] text-sm leading-relaxed text-[var(--text-secondary)]">
            {state.tourStep.body}
          </p>
          <span
            class="mt-4 inline-block rounded-full px-2.5 py-1 font-mono text-[11px]"
            style="background: rgba(255,255,255,0.06); color: var(--text-tertiary);"
          >
            {state.tourStep.hint}
          </span>
        {:else}
          <p class="eyebrow mb-3" style="color: var(--accent);">
            {STEP_META[state.step].n} · {STEP_META[state.step].kicker}
          </p>
          <h1 class="heading heading-serif text-[2.4rem] leading-[1.05] tracking-tight" style="text-wrap: balance;">
            {editorial[state.step]?.title}
          </h1>
          <p class="mt-4 max-w-[38ch] text-sm leading-relaxed text-[var(--text-secondary)]">
            {editorial[state.step]?.body}
          </p>
        {/if}
      </div>

      <!-- Per-step editorial visual -->
      <div class="mt-9">
        {#if state.step === 'welcome'}
          <div class="relative h-[230px] w-full max-w-[330px]" aria-hidden="true">
            <img
              src={covMidnight}
              alt=""
              class="absolute top-6 left-0 h-[170px] w-[170px] rotate-[-9deg] rounded-xl object-cover shadow-2xl"
              style="border: 1px solid rgba(255,255,255,0.14);"
            />
            <img
              src={covLantern}
              alt=""
              class="absolute top-2 left-[88px] h-[186px] w-[186px] rotate-[4deg] rounded-xl object-cover shadow-2xl"
              style="border: 1px solid rgba(255,255,255,0.16);"
            />
            <img
              src={covTidal}
              alt=""
              class="absolute top-[42px] left-[150px] h-[176px] w-[176px] rotate-[12deg] rounded-xl object-cover shadow-2xl"
              style="border: 1px solid rgba(255,255,255,0.2);"
            />
            <div
              class="lg-cd lg-cd-spinning absolute right-[-2px] bottom-[-22px] h-[116px] w-[116px]"
              style="box-shadow: inset 0 0 0 1px rgba(255,255,255,0.24), 0 12px 30px rgba(0,0,0,0.6);"
            ></div>
          </div>
        {:else if state.step === 'connect'}
          <div
            class="max-w-[330px] rounded-2xl border p-4"
            style="border-color: rgba(255,255,255,0.12); background: rgba(0,0,0,0.22);"
          >
            <div class="flex items-center gap-2 text-sm font-medium">
              <Lock size={15} style="color: var(--accent);" />
              HTTPS required by default
            </div>
            <div class="mt-3 space-y-2 text-xs text-[var(--text-secondary)]">
              <div class="flex items-center gap-2">
                <Check size={13} style="color: var(--success-light);" />
                https:// → connects directly
              </div>
              <div class="flex items-center gap-2">
                <Check size={13} style="color: var(--warning-light);" />
                http:// private LAN → one confirm
              </div>
              <div class="flex items-center gap-2">
                <Check size={13} style="color: var(--error-light);" />
                http:// public → blocked
              </div>
            </div>
          </div>
        {:else if state.step === 'sync'}
          <div class="grid max-w-[320px] grid-cols-2 gap-2">
            {#each [
              ['Quality', state.quality === 'original' ? 'Original' : state.quality + ' kbps'],
              ['Cache cap', state.cacheCapGb + ' GB'],
              ['Wi-Fi only', state.wifiOnly ? 'On' : 'Off'],
              ['Scrobbling', state.scrobbleOptIn ? 'Opted in' : 'Off'],
            ] as [label, value] (label)}
              <div
                class="rounded-xl border px-3 py-2.5"
                style="border-color: rgba(255,255,255,0.1); background: rgba(0,0,0,0.2);"
              >
                <div class="text-[10px] uppercase tracking-wider text-[var(--text-tertiary)]">{label}</div>
                <div class="mt-0.5 font-mono text-xs">{value}</div>
              </div>
            {/each}
          </div>
        {:else if state.tourStatus === 'active'}
          <div class="flex max-w-[300px] flex-wrap gap-2">
            {#each TOUR_STEPS as step, i (step.id)}
              <span
                class="flex items-center gap-1.5 rounded-full border px-2.5 py-1 font-mono text-[10px]"
                style={i === state.tourIndex
                  ? 'border-color: var(--accent-tint-border); background: var(--accent-muted); color: var(--accent);'
                  : 'border-color: rgba(255,255,255,0.1); color: var(--text-tertiary);'}
              >
                {i + 1}. {step.id}
              </span>
            {/each}
          </div>
        {:else}
          <div class="flex items-center gap-3" style="color: var(--text-tertiary);">
            <RotateCcw size={18} style="color: var(--accent);" />
            <span class="text-xs">Your progress is kept while this prototype stays open.</span>
          </div>
        {/if}
      </div>
    </div>

    <div class="relative z-10">
      <nav class="space-y-1" aria-label="Onboarding steps">
        {#each STEP_ORDER as s, i (s)}
          {@const current = state.step === s}
          <button
            type="button"
            class="flex w-full cursor-pointer items-center gap-2.5 rounded-lg px-2 py-1.5 text-left text-xs transition-colors"
            style={current ? 'background: rgba(255,255,255,0.1); color: var(--text-primary);' : 'color: var(--text-tertiary);'}
            aria-current={current ? 'step' : undefined}
            onclick={() => state.go(s)}
          >
            <span
              class="h-1.5 rounded-full transition-all"
              style={current
                ? 'width: 1.5rem; background: var(--accent);'
                : 'width: 0.75rem; background: rgba(255,255,255,0.2);'}
            ></span>
            <span class="font-mono text-[10px] opacity-70">{STEP_META[s].n}</span>
            {STEP_META[s].label}
            {#if i < state.stepIndex}
              <Check size={12} class="ml-auto" style="color: var(--accent);" />
            {/if}
          </button>
        {/each}
      </nav>
      <p class="mt-4 font-mono text-[10px] text-[var(--text-tertiary)]">
        Prototype · variant C · no persistence
      </p>
    </div>
  </aside>

  <!-- Task canvas -->
  <section class="min-w-0 flex-1 overflow-y-auto">
    <div class="mx-auto max-w-[640px] px-7 pt-7 pb-28">
      <div class="mb-6 flex items-center justify-between gap-3 lg:hidden">
        <div class="flex items-center gap-2">
          <BrandMark size={20} />
          <span class="heading heading-serif text-lg">Resonance</span>
        </div>
        <span class="font-mono text-[10px] text-[var(--text-tertiary)]">variant C</span>
      </div>

      <div class="mb-5 flex items-center justify-between gap-3">
        <p class="eyebrow" style="color: var(--accent);">
          {STEP_META[state.step].n} · {STEP_META[state.step].label}
        </p>
        <span class="font-mono text-[10px] text-[var(--text-tertiary)]">variant C · editorial split</span>
      </div>

      {#if state.step === 'welcome'}
        <div class="animate-fade-in">
          <h2 class="heading heading-serif text-3xl">Where would you like to start?</h2>
          <p class="mt-2 text-sm leading-relaxed text-[var(--text-secondary)]">
            You can switch later. The demo library uses built-in sample music; connecting a server
            uses mock network calls in this prototype.
          </p>

          <div class="mt-6 space-y-3">
            <button
              type="button"
              class="group flex w-full cursor-pointer items-center gap-4 rounded-2xl border p-5 text-left transition-colors"
              style="border-color: var(--accent-tint-border); background: var(--color-surface-1);"
              onclick={() => state.chooseServer()}
            >
              <span
                class="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl"
                style="background: var(--accent-muted); color: var(--accent);"
              >
                <Server size={19} />
              </span>
              <span class="min-w-0 flex-1">
                <span class="flex items-center gap-2">
                  <span class="text-base font-semibold">Connect your server</span>
                  <span
                    class="rounded-full px-2 py-0.5 font-mono text-[10px]"
                    style="background: var(--accent-muted); color: var(--accent);"
                  >
                    RECOMMENDED
                  </span>
                </span>
                <span class="mt-1 block text-xs leading-relaxed text-[var(--text-secondary)]">
                  Navidrome, Gonic, or any Subsonic server. Saved servers, HTTPS gate, and a
                  simulated connection test.
                </span>
              </span>
              <ArrowRight
                size={18}
                class="shrink-0 transition-transform group-hover:translate-x-0.5"
                style="color: var(--accent);"
              />
            </button>

            <button
              type="button"
              class="group flex w-full cursor-pointer items-center gap-4 rounded-2xl border p-5 text-left transition-colors"
              style="border-color: var(--border); background: var(--color-surface-1);"
              onclick={() => state.chooseDemo()}
            >
              <span
                class="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl"
                style="background: rgba(255,255,255,0.06); color: var(--text-secondary);"
              >
                <Play size={18} />
              </span>
              <span class="min-w-0 flex-1">
                <span class="text-base font-semibold">Try the demo library</span>
                <span class="mt-1 block text-xs leading-relaxed text-[var(--text-secondary)]">
                  Built-in sample albums and a mock sync. No server or account needed.
                </span>
              </span>
              <ArrowRight
                size={18}
                class="shrink-0 transition-transform group-hover:translate-x-0.5"
                style="color: var(--text-tertiary);"
              />
            </button>
          </div>

          <div class="mt-7 grid grid-cols-3 gap-3">
            {#each [
              { icon: HardDrive, label: 'Original files', sub: 'No transcode' },
              { icon: Sparkles, label: 'Local-first', sub: 'SQLite cache' },
              { icon: Lock, label: 'Quiet', sub: 'Zero telemetry' },
            ] as item (item.label)}
              <div class="rounded-xl border p-3" style="border-color: var(--border);">
                <item.icon size={15} style="color: var(--accent);" />
                <div class="mt-2 text-xs font-medium">{item.label}</div>
                <div class="text-[10px] text-[var(--text-tertiary)]">{item.sub}</div>
              </div>
            {/each}
          </div>
        </div>
      {:else if state.step === 'connect'}
        <div class="animate-fade-in">
          <h2 class="heading heading-serif text-3xl">Choose or enter a server</h2>
          <p class="mt-2 text-sm leading-relaxed text-[var(--text-secondary)]">
            Saved servers are mock entries. Pick one to fill the form, or type an address below.
          </p>

          <div class="mt-5 grid gap-2 sm:grid-cols-3">
            {#each SAVED_SERVERS as server (server.id)}
              {@const selected = state.selectedServerId === server.id}
              <button
                type="button"
                class="cursor-pointer rounded-xl border p-3 text-left transition-colors"
                style={selected
                  ? 'background: var(--accent-tint); border-color: var(--accent-tint-border);'
                  : 'background: var(--color-surface-1); border-color: var(--border);'}
                onclick={() => state.pickSaved(server)}
              >
                <div class="flex items-center justify-between gap-2">
                  <span class="truncate text-xs font-semibold">{server.name}</span>
                  {#if server.url.startsWith('http://')}
                    <span class="font-mono text-[9px]" style="color: var(--warning-light);">HTTP</span>
                  {:else}
                    <span class="font-mono text-[9px]" style="color: var(--success-light);">HTTPS</span>
                  {/if}
                </div>
                <div class="mt-1 truncate font-mono text-[10px] text-[var(--text-secondary)]">
                  {server.url}
                </div>
              </button>
            {/each}
          </div>

          <div
            class="mt-5 space-y-3 rounded-2xl border p-4"
            style="border-color: var(--border); background: var(--color-surface-1);"
          >
            <div>
              <label for="c-url" class="mb-1 block text-xs font-medium text-[var(--text-secondary)]">
                Server URL
              </label>
              <Input
                id="c-url"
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
                <label for="c-user" class="mb-1 block text-xs font-medium text-[var(--text-secondary)]">
                  Username
                </label>
                <Input
                  id="c-user"
                  type="text"
                  placeholder="you"
                  value={state.username}
                  oninput={(e) => (state.username = e.currentTarget.value)}
                />
              </div>
              <div>
                <label for="c-pass" class="mb-1 block text-xs font-medium text-[var(--text-secondary)]">
                  Password
                </label>
                <Input
                  id="c-pass"
                  type="password"
                  placeholder="mock only"
                  value={state.password}
                  oninput={(e) => (state.password = e.currentTarget.value)}
                />
              </div>
            </div>

            <div
              class="flex items-start justify-between gap-3 rounded-xl border p-3"
              style="border-color: var(--border); background: var(--color-surface-0);"
            >
              <div>
                <div class="flex items-center gap-1.5 text-xs font-medium">
                  <Lock size={13} style="color: var(--accent);" />
                  Require HTTPS
                </div>
                <p class="mt-0.5 text-[11px] leading-relaxed text-[var(--text-tertiary)]">
                  Blocks public HTTP; private LAN HTTP asks one confirmation; turning this off asks
                  you to type the hostname for public hosts.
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
            {:else}
              <p class="text-[11px] text-[var(--text-tertiary)]">
                Mock tip: a host containing “fail” simulates an unreachable server.
              </p>
            {/if}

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
              Try the demo library instead
            </button>
          </div>
        </div>
      {:else if state.step === 'sync'}
        <div class="animate-fade-in">
          <h2 class="heading heading-serif text-3xl">Indexing &amp; defaults</h2>

          <div
            class="mt-4 rounded-2xl border p-4"
            style="border-color: var(--border); background: var(--color-surface-1);"
          >
            <div class="flex items-end justify-between gap-3">
              <div>
                <div class="text-xs font-medium">{state.syncStageLabel}</div>
                <div class="mt-0.5 text-[11px] text-[var(--text-tertiary)]">
                  {state.pathChoice === 'demo'
                    ? 'Demo library · mock sync'
                    : `${state.connectedLabel || 'Server'} · mock sync`}
                </div>
              </div>
              <div class="font-mono text-3xl leading-none" style="color: var(--accent);">
                {state.syncProgress}%
              </div>
            </div>
            <div
              class="mt-3 h-1.5 w-full overflow-hidden rounded-full"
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
            <div class="mt-2 flex gap-4 font-mono text-[10px] text-[var(--text-tertiary)]">
              {#each [['albums', 1284], ['tracks', 14902], ['playlists', 312]] as [label, total] (label)}
                <span>
                  {Math.floor(((total as number) * state.syncProgress) / 100).toLocaleString('en-US')} {label}
                </span>
              {/each}
            </div>
          </div>

          <h3 class="mt-6 mb-2 text-sm font-semibold">Streaming quality</h3>
          <div class="grid grid-cols-2 gap-2">
            {#each QUALITY_OPTIONS as option (option.value)}
              {@const active = state.quality === option.value}
              <button
                type="button"
                class="cursor-pointer rounded-xl border p-3 text-left transition-colors"
                style={active
                  ? 'background: var(--accent-tint); border-color: var(--accent-tint-border);'
                  : 'background: var(--color-surface-1); border-color: var(--border);'}
                aria-pressed={active}
                onclick={() => (state.quality = option.value)}
              >
                <div class="flex items-center justify-between gap-2">
                  <span class="text-xs font-medium" style={active ? 'color: var(--accent);' : ''}>
                    {option.label}
                  </span>
                  {#if active}
                    <Check size={13} style="color: var(--accent);" />
                  {/if}
                </div>
                <div class="mt-0.5 text-[11px] text-[var(--text-tertiary)]">{option.detail}</div>
              </button>
            {/each}
          </div>

          <div class="mt-4 grid grid-cols-2 gap-2">
            <div
              class="flex items-start justify-between gap-3 rounded-xl border p-3"
              style="border-color: var(--border); background: var(--color-surface-1);"
            >
              <div>
                <div class="flex items-center gap-1.5 text-xs font-medium">
                  <Wifi size={13} style="color: var(--accent);" />
                  Wi-Fi-only downloads
                </div>
                <div class="mt-0.5 text-[11px] text-[var(--text-tertiary)]">No cellular downloads.</div>
              </div>
              <PrototypeSwitch
                checked={state.wifiOnly}
                onchange={(v) => (state.wifiOnly = v)}
                ariaLabel="Wi-Fi-only downloads"
              />
            </div>
            <div
              class="flex items-start justify-between gap-3 rounded-xl border p-3"
              style="border-color: var(--border); background: var(--color-surface-1);"
            >
              <div>
                <div class="flex items-center gap-1.5 text-xs font-medium">
                  <Lock size={13} style="color: var(--accent);" />
                  Require HTTPS
                </div>
                <div class="mt-0.5 text-[11px] text-[var(--text-tertiary)]">Shared with connect step.</div>
              </div>
              <PrototypeSwitch
                checked={state.requireHttps}
                onchange={(v) => state.setRequireHttps(v)}
                ariaLabel="Require HTTPS"
              />
            </div>
          </div>

          <div
            class="mt-4 rounded-xl border p-3"
            style="border-color: var(--border); background: var(--color-surface-1);"
          >
            <div class="flex items-center justify-between gap-3">
              <div class="text-xs font-medium">Offline cache cap</div>
              <span class="font-mono text-sm" style="color: var(--accent);">{state.cacheCapGb} GB</span>
            </div>
            <input
              type="range"
              min="1"
              max="100"
              step="1"
              value={state.cacheCapGb}
              oninput={(e) => state.setCacheCap(Number(e.currentTarget.value))}
              class="mt-2 w-full"
              aria-label="Cache cap in gigabytes"
            />
          </div>

          <div
            class="mt-4 rounded-xl border p-3"
            style="border-color: var(--border); background: var(--color-surface-1);"
          >
            <div class="flex items-start justify-between gap-3">
              <div>
                <div class="flex items-center gap-1.5 text-xs font-medium">
                  <ListMusic size={13} style="color: var(--accent);" />
                  Scrobbling
                </div>
                <p class="mt-0.5 text-[11px] leading-relaxed text-[var(--text-tertiary)]">
                  Off by default. Turning it on is an explicit opt-in to sending plays to your
                  server's Last.fm / ListenBrainz scrobbler.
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
                Opted in — plays will be scrobbled once setup finishes.
              </p>
            {/if}
          </div>

          <div class="mt-5 flex items-center justify-between gap-3">
            <Button variant="ghost" onclick={() => state.go('connect')}>
              <ArrowLeft size={15} />
              Back
            </Button>
            <div class="flex items-center gap-2">
              {#if state.syncStatus !== 'complete'}
                <span class="text-[11px] text-[var(--text-tertiary)]">Syncing…</span>
              {/if}
              <Button disabled={state.syncStatus !== 'complete'} onclick={() => state.go('tour')}>
                Continue to tour
                <ArrowRight size={15} />
              </Button>
            </div>
          </div>
        </div>
      {:else}
        <div class="animate-fade-in">
          {#if state.tourStatus === 'active'}
            <div class="flex items-center justify-between gap-3">
              <span class="eyebrow">Step {state.tourIndex + 1} of {TOUR_STEPS.length}</span>
              <span class="font-mono text-[10px] text-[var(--text-tertiary)]">
                {Math.round(((state.tourIndex + 1) / TOUR_STEPS.length) * 100)}% through
              </span>
            </div>
            <div class="mt-2 flex gap-1.5">
              {#each TOUR_STEPS as step, i (step.id)}
                <span
                  class="h-1 flex-1 rounded-full transition-colors"
                  style={i <= state.tourIndex ? 'background: var(--accent);' : 'background: rgba(255,255,255,0.12);'}
                ></span>
              {/each}
            </div>

            <!-- Feature visual for the active tour step -->
            <div
              class="mt-5 flex min-h-[280px] items-center justify-center overflow-hidden rounded-2xl border p-5"
              style="border-color: var(--border-strong); background: radial-gradient(ellipse at 30% 20%, rgba(232,164,58,0.12), transparent 55%), var(--color-surface-1);"
            >
              {#if state.tourStep.id === 'library'}
                <div class="w-full max-w-[300px] rounded-xl border p-3" style="border-color: var(--border); background: var(--color-surface-0);">
                  <div class="mb-2 flex items-center gap-2 rounded-lg border px-2.5 py-1.5" style="border-color: var(--accent-tint-border); background: var(--accent-tint);">
                    <Library size={14} style="color: var(--accent);" />
                    <span class="text-xs font-medium">Library</span>
                    <span class="ml-auto font-mono text-[10px] text-[var(--text-tertiary)]">1,284 albums</span>
                  </div>
                  {#each ['Albums', 'Artists', 'Folders', 'Playlists'] as item, i (item)}
                    <div class="flex items-center justify-between rounded-md px-2.5 py-1.5 text-[11px]" style={i === 1 ? 'color: var(--text-primary);' : 'color: var(--text-secondary);'}>
                      {item}
                      <span class="font-mono text-[10px] text-[var(--text-tertiary)]">{['1284', '612', '38', '312'][i]}</span>
                    </div>
                  {/each}
                </div>
              {:else if state.tourStep.id === 'dock'}
                <div class="w-full max-w-[320px] rounded-2xl border p-4" style="border-color: var(--glass-border-strong); background: var(--glass-bg-solid); box-shadow: var(--shadow-xl);">
                  <div class="flex items-center gap-3">
                    <img src={covTidal} alt="" class="h-14 w-14 rounded-lg object-cover" />
                    <div class="min-w-0 flex-1">
                      <div class="truncate text-sm font-medium">Low Tide Corridor</div>
                      <div class="truncate text-[11px] text-[var(--text-tertiary)]">Aurora Harbour · Tidal Rooms</div>
                    </div>
                    <Play size={18} fill="currentColor" style="color: var(--accent);" />
                  </div>
                  <div class="mt-4 h-1 rounded-full" style="background: rgba(255,255,255,0.12);">
                    <div class="h-1 w-[38%] rounded-full" style="background: var(--accent);"></div>
                  </div>
                  <div class="mt-1 flex justify-between font-mono text-[10px] text-[var(--text-tertiary)]">
                    <span>1:42</span><span>4:58</span>
                  </div>
                </div>
              {:else if state.tourStep.id === 'shelf'}
                <div class="flex items-center gap-3">
                  {#each [covMidnight, covTidal, covLantern] as cover, i (cover)}
                    <img
                      src={cover}
                      alt=""
                      class="w-[110px] rounded-xl object-cover shadow-xl transition-transform"
                      style="aspect-ratio: 1; border: 1px solid rgba(255,255,255,0.12); transform: rotate({[-5, 0, 5][i]}deg) translateY({[8, 0, 8][i]}px);"
                    />
                  {/each}
                </div>
              {:else}
                <div class="w-full max-w-[330px] rounded-xl border p-3" style="border-color: var(--border-strong); background: var(--color-surface-0); box-shadow: var(--shadow-xl);">
                  <div class="flex items-center gap-2 rounded-lg border px-3 py-2" style="border-color: var(--accent-tint-border); background: rgba(255,255,255,0.04);">
                    <Command size={14} style="color: var(--accent);" />
                    <span class="text-xs text-[var(--text-tertiary)]">Jump to album, artist, or action…</span>
                  </div>
                  {#each ['Tidal Rooms — Aurora Harbour', 'Play all', 'Settings → Playback'] as item, i (item)}
                    <div class="mt-1.5 flex items-center justify-between rounded-md px-3 py-2 text-xs" style={i === 0 ? 'background: var(--accent-tint); color: var(--accent);' : 'color: var(--text-secondary);'}>
                      {item}
                      {#if i === 0}<span class="font-mono text-[10px]">↵</span>{/if}
                    </div>
                  {/each}
                </div>
              {/if}
            </div>

            <div class="mt-5 flex items-center justify-between gap-2">
              <button
                type="button"
                class="cursor-pointer text-xs text-[var(--text-secondary)] underline-offset-4 hover:underline"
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
                  Back
                </Button>
                <Button size="sm" onclick={() => state.tourNext()}>
                  {state.tourIndex === TOUR_STEPS.length - 1 ? 'Finish' : 'Next'}
                  <ChevronRight size={14} />
                </Button>
              </div>
            </div>
          {:else}
            <div
              class="rounded-2xl border p-6 text-center"
              style="border-color: var(--border-strong); background: var(--color-surface-1);"
            >
              <div
                class="mx-auto mb-4 flex h-14 w-14 items-center justify-center rounded-full"
                style="background: var(--accent-muted); color: var(--accent);"
              >
                {#if state.tourStatus === 'completed'}
                  <Check size={24} />
                {:else if state.tourStatus === 'skipped'}
                  <SkipForward size={22} />
                {:else}
                  <Pause size={22} />
                {/if}
              </div>
              <h2 class="heading heading-serif text-3xl">
                {#if state.tourStatus === 'completed'}
                  Tour complete
                {:else if state.tourStatus === 'skipped'}
                  Tour skipped
                {:else}
                  Tour paused at step {state.tourIndex + 1}
                {/if}
              </h2>
              <p class="mx-auto mt-2 max-w-[42ch] text-xs leading-relaxed text-[var(--text-secondary)]">
                {#if state.tourStatus === 'completed'}
                  You're ready to listen. Replay the tour any time from Settings → About.
                {:else if state.tourStatus === 'skipped'}
                  Your place was kept at {state.tourStep.title}. Resume it or start over whenever
                  you like.
                {:else}
                  Next up: {state.tourStep.title}. Pick up where you left off, or replay from step 1.
                {/if}
              </p>

              <div class="mt-5 grid grid-cols-4 gap-2">
                {#each TOUR_STEPS as step, i (step.id)}
                  {@const Icon = tourIcons[i] ?? Library}
                  <div
                    class="flex flex-col items-center gap-1.5 rounded-xl border px-2 py-3"
                    style={i === state.tourIndex && state.tourStatus !== 'completed'
                      ? 'border-color: var(--accent-tint-border); background: var(--accent-tint);'
                      : 'border-color: var(--border);'}
                  >
                    <Icon size={16} style={i === state.tourIndex ? 'color: var(--accent);' : 'color: var(--text-tertiary);'} />
                    <span class="font-mono text-[10px] text-[var(--text-tertiary)]">
                      {i + 1}. {step.id}
                    </span>
                  </div>
                {/each}
              </div>

              <div class="mt-5 flex flex-wrap items-center justify-center gap-2">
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

          <div class="mt-5 flex items-center justify-between">
            <Button variant="ghost" onclick={() => state.go('sync')}>
              <ArrowLeft size={15} />
              Back to defaults
            </Button>
            <span class="font-mono text-[11px] text-[var(--text-tertiary)]">
              tour: {state.tourStatus}
            </span>
          </div>
        </div>
      {/if}
    </div>
  </section>
</div>
