<script lang="ts">
  import {
    ArrowRight,
    Database,
    HardDrive,
    Headphones,
    Keyboard,
    ListMusic,
    Lock,
    Server,
    Shield,
    Star,
    Waves,
  } from '@lucide/svelte';
  import BrandMark from '$lib/components/Common/BrandMark.svelte';

  // Deterministic waveform — no Math.random (SSR-safe, stable between renders).
  const bars = Array.from({ length: 64 }, (_, i) => {
    const a = Math.abs(Math.sin(i * 1.7));
    const b = Math.abs(Math.sin(i * 0.41 + 1.2));
    return Math.round(18 + 62 * (a * 0.65 + b * 0.35));
  });
  const playhead = 0.42;

  const features = [
    {
      icon: HardDrive,
      title: 'Local-first metadata',
      body: 'Artists, albums, tracks and playlists live in SQLite on your machine. Search, browse and save favorites without waiting on the network.',
    },
    {
      icon: Waves,
      title: 'Original files, not transcodes',
      body: 'Streams the file your server stores — FLAC, ALAC, Opus or MP3 — with ReplayGain applied at playback.',
    },
    {
      icon: Lock,
      title: 'No telemetry of any kind',
      body: 'No analytics, no crash reporter, no update pings. Credentials stay in the OS keychain; scrobbles are opt-in and only leave if you switch them on.',
    },
    {
      icon: Keyboard,
      title: 'Built for the keyboard',
      body: 'Queue, search, save favorites and navigate without touching the mouse. The queue snapshot survives a restart.',
    },
  ];

  const steps = [
    {
      n: '01',
      title: 'Point it at your server',
      body: 'Server URL, username, password. Works with Navidrome, Gonic and any Subsonic-compatible server.',
    },
    {
      n: '02',
      title: 'Sync once',
      body: 'Library metadata is pulled into the local cache. Audio is not downloaded — only streamed on demand.',
    },
    {
      n: '03',
      title: 'Listen',
      body: 'Browse and play at cache speed. Download albums when you want them offline.',
    },
  ];
</script>

<div class="min-h-full" style="background: var(--bg);">
  <!-- ── Nav ─────────────────────────────────────────────── -->
  <header
    class="sticky top-0 z-40"
    style="background: var(--bg-surface); border-bottom: var(--border-w) solid var(--border-subtle); top: env(safe-area-inset-top, 0);"
  >
    <div class="mx-auto max-w-6xl px-5 sm:px-8 h-14 flex items-center justify-between">
      <a href="/" class="flex items-center gap-2.5 no-underline btn-tactile group touch-44">
        <BrandMark size={24} />
        <span class="text-base font-semibold tracking-tight" style="color: var(--text-primary);">
          Resonance
        </span>
      </a>

      <nav class="hidden sm:flex items-center gap-7" aria-label="Landing">
        <a
          href="#features"
          class="text-sm no-underline transition-colors duration-fast touch-44 text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)]"
        >
          Features</a
        >
        <a
          href="#how"
          class="text-sm no-underline transition-colors duration-fast touch-44 text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)]"
        >
          How it works</a
        >
      </nav>

      <a href="/login" class="btn btn-primary btn-sm no-underline">Connect server</a>
    </div>
  </header>

  <!-- ── Hero ────────────────────────────────────────────── -->
  <section class="mx-auto max-w-6xl px-5 sm:px-8 pt-16 sm:pt-24 pb-14">
    <div class="grid gap-12 lg:grid-cols-[1.05fr_0.95fr] lg:items-center">
      <div class="animate-fade-in">
        <p class="eyebrow mb-5" style="color: var(--accent);">Local-first Subsonic client</p>

        <h1 class="display">
          Your library.<br />
          Your server.
        </h1>

        <p
          class="mt-6 max-w-[46ch] text-base leading-relaxed"
          style="color: var(--text-secondary);"
        >
          Connects to your Navidrome server, caches the metadata locally, streams lossless audio. No
          cloud, no telemetry.
        </p>

        <div class="mt-8 flex flex-wrap items-center gap-3">
          <a href="/login" class="btn btn-primary btn-lg no-underline">
            Connect your server
            <ArrowRight size={16} />
          </a>
          <a href="#how" class="btn btn-secondary btn-lg no-underline">See how it works</a>
        </div>

        <p class="eyebrow mt-8" style="color: var(--text-muted);">
          Linux desktop · Android in the works
        </p>
      </div>

      <!-- Live UI fragment — real components, not a screenshot -->
      <div
        class="animate-fade-in-up rounded-2xl p-5 sm:p-6"
        style="background: var(--bg-surface); border: var(--border-w) solid var(--border);"
        aria-hidden="true"
      >
        <div class="flex items-center justify-between mb-5">
          <span class="eyebrow" style="color: var(--text-tertiary);">Now playing</span>
          <span class="eyebrow" style="color: var(--accent);">FLAC 24/96</span>
        </div>

        <!-- Waveform -->
        <div class="flex items-end gap-[3px] h-24 mb-5">
          {#each bars as h, i (i)}
            <span
              class="flex-1 rounded-[1px] transition-opacity duration-fast"
              style="
                height: {h}%;
                background: {i / bars.length < playhead
                ? 'var(--accent)'
                : 'rgba(255,255,255,0.13)'};
                opacity: {i / bars.length < playhead ? 0.9 : 1};
              "
            ></span>
          {/each}
        </div>

        <div class="flex justify-between eyebrow mb-5" style="color: var(--text-muted);">
          <span>02:14</span>
          <span>05:19</span>
        </div>

        <!-- Track rows — hairline list, active row marked -->
        <div style="border-top: var(--border-w) solid var(--border-subtle);">
          {#each [{ t: 'Blue in Green', a: 'Miles Davis', on: false }, { t: 'Flamenco Sketches', a: 'Miles Davis', on: true }, { t: 'All Blues', a: 'Miles Davis', on: false }] as row (row.t)}
            <div
              class="flex items-center gap-3 py-3 transition-colors duration-fast"
              style="border-bottom: var(--border-w) solid var(--border-subtle);"
            >
              <span class="w-4 shrink-0 text-center">
                {#if row.on}
                  <span class="now-playing-indicator justify-center">
                    <span></span><span></span><span></span>
                  </span>
                {:else}
                  <span class="font-mono-num text-2xs" style="color: var(--text-muted);">3</span>
                {/if}
              </span>
              <span
                class="text-sm font-medium truncate"
                style="color: {row.on ? 'var(--accent)' : 'var(--text-primary)'};"
              >
                {row.t}
              </span>
              <span class="ml-auto text-xs truncate" style="color: var(--text-tertiary);">
                {row.a}
              </span>
            </div>
          {/each}
        </div>
      </div>
    </div>
  </section>

  <!-- ── Trust strip ─────────────────────────────────────── -->
  <section
    class="py-5 overflow-hidden"
    style="border-top: var(--border-w) solid var(--border-subtle); border-bottom: var(--border-w) solid var(--border-subtle); background: var(--bg-surface);"
  >
    <div class="mx-auto max-w-6xl px-5 sm:px-8 flex flex-wrap items-center gap-x-8 gap-y-3">
      <span class="eyebrow" style="color: var(--text-primary);">Built for Navidrome</span>
      {#each ['Subsonic API', 'OpenSubsonic', 'FLAC · ALAC · Opus', 'Self-hosted', 'No account required'] as item (item)}
        <span class="eyebrow" style="color: var(--text-muted);">{item}</span>
      {/each}
    </div>
  </section>

  <!-- ── Features ────────────────────────────────────────── -->
  <section id="features" class="mx-auto max-w-6xl px-5 sm:px-8 py-16 sm:py-24">
    <p class="eyebrow mb-4">What you get</p>
    <h2 class="heading heading-1 heading-serif max-w-[18ch] mb-12">
      A client that behaves like it owns the library.
    </h2>

    <div class="grid gap-10 lg:grid-cols-[0.9fr_1.1fr] lg:items-start">
      <!-- Lead block -->
      <div
        class="rounded-[var(--album-card-radius)] p-6 sm:p-8 transition-colors duration-fast"
        style="background: var(--bg-surface); border: var(--border-w) solid var(--border);"
      >
        <div
          class="w-10 h-10 rounded-lg flex items-center justify-center mb-6"
          style="background: var(--accent-muted); border: var(--border-w) solid rgba(232, 164, 58, 0.25);"
        >
          <Database size={18} style="color: var(--accent);" />
        </div>
        <h3 class="heading heading-2 mb-3">Speed over spinners</h3>
        <p class="text-base leading-relaxed" style="color: var(--text-secondary);">
          After the first sync, every title, cover and playlist is a local read. Resonance draws
          skeletons only while the database warms — then stops asking you to wait.
        </p>
        <div class="mt-7 flex flex-wrap gap-2">
          {#each ['SQLite cache', 'Offline outbox', 'Opt-in scrobbling'] as chip (chip)}
            <span
              class="eyebrow px-2.5 py-1.5 rounded-full"
              style="background: rgba(255,255,255,0.05); border: var(--border-w) solid var(--border); color: var(--text-secondary);"
            >
              {chip}
            </span>
          {/each}
        </div>
      </div>

      <!-- Hairline feature rows -->
      <div style="border-top: var(--border-w) solid var(--border-subtle);">
        {#each features as f (f.title)}
          <div
            class="group flex gap-4 py-5 px-3 -mx-3 rounded-lg transition-colors duration-fast hover:bg-white/[0.03]"
            style="border-bottom: var(--border-w) solid var(--border-subtle);"
          >
            <div class="shrink-0 pt-0.5">
              <f.icon
                size={18}
                strokeWidth={1.7}
                class="text-[color:var(--text-tertiary)] transition-colors duration-fast group-hover:text-[color:var(--accent)]"
              />
            </div>
            <div class="min-w-0">
              <h3
                class="text-base font-semibold tracking-tight mb-1.5"
                style="color: var(--text-primary);"
              >
                {f.title}
              </h3>
              <p class="text-sm leading-relaxed" style="color: var(--text-secondary);">
                {f.body}
              </p>
            </div>
          </div>
        {/each}
      </div>
    </div>
  </section>

  <!-- ── How it works ────────────────────────────────────── -->
  <section
    id="how"
    class="py-16 sm:py-24"
    style="background: var(--bg-surface); border-top: var(--border-w) solid var(--border-subtle);"
  >
    <div class="mx-auto max-w-6xl px-5 sm:px-8">
      <p class="eyebrow mb-4">How it works</p>
      <h2 class="heading heading-1 heading-serif max-w-[16ch] mb-12">
        Three steps, then it stays out of the way.
      </h2>

      <ol
        class="grid gap-px sm:grid-cols-3"
        style="background: var(--border-subtle); border: var(--border-w) solid var(--border-subtle); border-radius: 1rem; overflow: hidden;"
      >
        {#each steps as step (step.n)}
          <li
            class="p-6 sm:p-7 transition-colors duration-fast"
            style="background: var(--bg-surface);"
          >
            <span class="eyebrow block mb-5" style="color: var(--accent);">{step.n}</span>
            <h3
              class="text-base font-semibold tracking-tight mb-2"
              style="color: var(--text-primary);"
            >
              {step.title}
            </h3>
            <p class="text-sm leading-relaxed" style="color: var(--text-secondary);">
              {step.body}
            </p>
          </li>
        {/each}
      </ol>

      <div class="mt-8 flex flex-wrap items-center gap-x-6 gap-y-3">
        {#each [{ icon: Server, label: 'Any Subsonic server' }, { icon: Shield, label: 'Credentials in the keychain' }, { icon: Headphones, label: 'Original file, no transcode' }, { icon: Star, label: 'Favorites sync both ways' }, { icon: ListMusic, label: 'Playlists stay on the server' }] as item (item.label)}
          <span class="flex items-center gap-2 text-sm" style="color: var(--text-tertiary);">
            <item.icon size={15} strokeWidth={1.7} />
            {item.label}
          </span>
        {/each}
      </div>
    </div>
  </section>

  <!-- ── Final CTA ───────────────────────────────────────── -->
  <section class="mx-auto max-w-6xl px-5 sm:px-8 py-20 sm:py-28 text-center">
    <p class="eyebrow mb-5" style="color: var(--accent);">Ready when you are</p>
    <h2 class="display-sm">Open your own library.</h2>
    <p class="mt-5 text-base mx-auto max-w-[42ch]" style="color: var(--text-secondary);">
      One connection away from the collection you already host.
    </p>
    <div class="mt-8 flex flex-wrap justify-center gap-3">
      <a href="/login" class="btn btn-primary btn-lg no-underline">
        Connect your server
        <ArrowRight size={16} />
      </a>
    </div>
  </section>

  <!-- ── Footer ──────────────────────────────────────────── -->
  <footer style="border-top: var(--border-w) solid var(--border-subtle);">
    <div
      class="mx-auto max-w-6xl px-5 sm:px-8 py-7 flex flex-col sm:flex-row items-start sm:items-center justify-between gap-4"
    >
      <p class="text-sm" style="color: var(--text-tertiary);">
        Resonance — local-first client for self-hosted music.
      </p>
      <div class="flex items-center gap-6">
        <a
          href="#features"
          class="text-sm no-underline transition-colors duration-fast touch-44"
          style="color: var(--text-tertiary);">Features</a
        >
        <a
          href="#how"
          class="text-sm no-underline transition-colors duration-fast touch-44"
          style="color: var(--text-tertiary);">How it works</a
        >
        <a
          href="/login"
          class="text-sm no-underline transition-colors duration-fast touch-44"
          style="color: var(--text-tertiary);">Sign in</a
        >
      </div>
    </div>
  </footer>
</div>
