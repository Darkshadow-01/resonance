<script lang="ts">
  import {
    ArrowRight,
    CloudDownload,
    Database,
    Disc3,
    EyeOff,
    HardDrive,
    Headphones,
    Keyboard,
    LayoutGrid,
    ListMusic,
    Lock,
    Mic2,
    Play,
    Search,
    Server,
    Shield,
    Star,
    Waves,
  } from '@lucide/svelte';
  import BrandMark from '$lib/components/Common/BrandMark.svelte';
  import { formatBadges, formatProse } from '$lib/services/formats';

  // Hero fragment data — real, consistent numbers (ticket 43: no hardcoded
  // track numbers; every row carries its own position).
  const heroTracks = [
    { n: '01', t: 'Blue in Green', a: 'Miles Davis', on: false },
    { n: '02', t: 'Flamenco Sketches', a: 'Miles Davis', on: true },
    { n: '03', t: 'All Blues', a: 'Miles Davis', on: false },
  ];

  const features = [
    {
      icon: HardDrive,
      title: 'Local-first metadata',
      body: 'Artists, albums, tracks and playlists live in SQLite on your machine. Search, browse and save favorites without waiting on the network.',
    },
    {
      icon: Waves,
      title: 'Originals by default',
      body: `Streams the very file your server stores — ${formatProse()} — with ReplayGain applied at playback. Prefer smaller streams? Cap the bitrate and only that changes.`,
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

  const surfaces = [
    {
      icon: LayoutGrid,
      title: 'Browse',
      body: 'Albums, artists and genres with sort orders that stick.',
    },
    {
      icon: Search,
      title: 'Search',
      body: 'Titles, albums and artists found as fast as you can type.',
    },
    {
      icon: Disc3,
      title: 'Now Playing',
      body: 'The record, the artwork, and every control within reach.',
    },
    {
      icon: ListMusic,
      title: 'Queue',
      body: 'Reorder, shuffle, repeat — restored exactly after a restart.',
    },
    {
      icon: CloudDownload,
      title: 'Downloads',
      body: 'Whole albums kept on disk, under a size cap you set.',
    },
    {
      icon: Mic2,
      title: 'Lyrics',
      body: 'Time-synced lyrics when your server sends them.',
    },
  ];

  const trust = [
    {
      icon: Lock,
      title: 'Your password stays in the keychain',
      body: 'Stored by the operating system itself, used to sign requests, never written to a file or a log.',
    },
    {
      icon: Shield,
      title: 'Encrypted, and optionally strict',
      body: 'HTTPS when your server has it — and one switch that refuses plain HTTP to public hosts outright.',
    },
    {
      icon: EyeOff,
      title: 'Nothing is phoned home',
      body: 'No analytics, no crash reporter, no update pings. The app talks to your server and nobody else.',
    },
    {
      icon: Star,
      title: 'Scrobbles stay off until you want them',
      body: 'Playback reporting is opt-in; favorites and playlists sync only with your own server.',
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

  // Scroll reveals for the below-fold sections (DESIGN §6). Arming is
  // guarded: without IntersectionObserver (jsdom, or a browser that lost it)
  // the sections are never hidden — content visibility never depends on the
  // observer firing. One intersection reveals that section and stops.
  function reveal(node: HTMLElement) {
    if (typeof IntersectionObserver === 'undefined') return;
    node.classList.add('scroll-reveal');
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          node.classList.add('is-visible');
          io.disconnect();
        }
      },
      // Start the reveal once the section is ~100px into the viewport, not
      // from its first pixel (RECIPES: sections reveal as they enter).
      { rootMargin: '0px 0px -100px 0px' },
    );
    io.observe(node);
    return { destroy: () => io.disconnect() };
  }
</script>

<div class="min-h-full bg-[var(--bg)]">
  <!-- ── Nav ─────────────────────────────────────────────── -->
  <!-- `glass` (ADR-0008 addendum): a sticky child of the scroller, so the
       landing sections scroll beneath it — the same property the shelf header
       qualifies on. The opaque `background` is deleted; `.glass` owns the fill
       (its opaque fallback is the *same* surface-1 this carried before, so
       degradation is a no-op). The hairline edge is kept. -->
  <header
    class="glass sticky top-0 z-40"
    style="border-bottom: var(--border-w) solid var(--border-subtle); top: env(safe-area-inset-top, 0);"
  >
    <div class="mx-auto max-w-6xl px-5 sm:px-8 h-14 flex items-center justify-between">
      <a href="/" class="flex items-center gap-2.5 no-underline btn-tactile group touch-44">
        <BrandMark size={24} />
        <span class="text-base font-semibold tracking-tight text-[color:var(--text-primary)]">
          Resonance
        </span>
      </a>

      <nav class="hidden sm:flex items-center gap-7" aria-label="Landing">
        <a
          href="#ritual"
          class="text-sm no-underline transition-colors duration-fast touch-44 text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)]"
        >
          The ritual</a
        >
        <a
          href="#features"
          class="text-sm no-underline transition-colors duration-fast touch-44 text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)]"
        >
          Features</a
        >
        <a
          href="#trust"
          class="text-sm no-underline transition-colors duration-fast touch-44 text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)]"
        >
          Trust</a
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
      <div>
        <p class="eyebrow mb-5 animate-fade-in stagger-1" style="color: var(--accent);">
          For the music you already own
        </p>

        <h1 class="display animate-fade-in stagger-2">
          Your library.<br />
          Your server.
        </h1>

        <p
          class="mt-6 max-w-[46ch] text-base leading-relaxed text-[color:var(--text-secondary)] animate-fade-in stagger-3"
        >
          Resonance connects to the music server you already run, keeps the library on this machine,
          and plays your files as they are — or capped to your bandwidth, your choice. No cloud, no
          telemetry.
        </p>

        <div class="mt-8 flex flex-wrap items-center gap-3 animate-fade-in stagger-4">
          <a href="/login" class="btn btn-primary btn-lg no-underline">
            Connect your server
            <ArrowRight size={16} />
          </a>
          <a href="#how" class="btn btn-secondary btn-lg no-underline">See how it works</a>
        </div>

        <p class="eyebrow mt-8 animate-fade-in stagger-5" style="color: var(--text-muted);">
          Linux desktop · Android in the works
        </p>
      </div>

      <!-- The crate + the record — the player's own object, seen dry.
           Real components (sleeve, disc, catalog strip, queue rows), static:
           the disc never turns here, only on /now-playing while playing.
           Lands after the copy on the 40ms stagger rhythm (stagger-6). -->
      <div
        class="animate-fade-in-up stagger-6 rounded-2xl p-5 sm:p-6"
        style="background: var(--bg-surface); border: var(--border-w) solid var(--border);"
        aria-hidden="true"
      >
        <div
          class="flex items-center justify-between eyebrow mb-5"
          style="color: var(--text-muted);"
        >
          <span>RR-001 · KIND OF BLUE</span>
          <span class="text-[color:var(--accent)]">FLAC 24/96</span>
        </div>

        <!-- Sleeve with the disc peeking out. The stage sizes from its
             parent's WIDTH (sleeve 65% + disc 55% − 20% overlap), so the
             wrapper must be a bounded box — a full-width parent makes the
             square sleeve taller than any fixed height and overflows it. -->
        <div class="w-52 pb-4" style="height: 10rem;">
          <div class="vinyl-stage">
            <div class="vinyl-sleeve">
              <div
                class="w-full h-full rounded-lg flex flex-col items-center justify-center gap-3 overflow-hidden"
                style="background: var(--bg-elevated); border: var(--border-w) solid var(--border-subtle);"
              >
                <BrandMark size={30} />
                <span class="font-mono-num text-2xs text-[color:var(--text-tertiary)]">
                  RR-001
                </span>
              </div>
            </div>
            <div class="vinyl-disc">
              <span class="vinyl-label bg-[var(--accent-muted)]"></span>
              <span class="vinyl-hole"></span>
            </div>
          </div>
        </div>

        <!-- Progress hairline + position -->
        <div class="h-0.5 w-full mb-2 bg-[var(--border-subtle)]">
          <div class="h-0.5" style="width: 42%; background: var(--accent);"></div>
        </div>
        <div class="flex justify-between eyebrow mb-5" style="color: var(--text-muted);">
          <span>02:14</span>
          <span>05:19</span>
        </div>

        <!-- Queue rows — hairline list, current row marked -->
        <div style="border-top: var(--border-w) solid var(--border-subtle);">
          {#each heroTracks as row (row.n)}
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
                  <span class="font-mono-num text-2xs text-[color:var(--text-muted)]">{row.n}</span>
                {/if}
              </span>
              <span
                class="text-sm font-medium truncate"
                style="color: {row.on ? 'var(--accent)' : 'var(--text-primary)'};"
              >
                {row.t}
              </span>
              <span class="ml-auto text-xs truncate text-[color:var(--text-tertiary)]">
                {row.a}
              </span>
            </div>
          {/each}
        </div>
      </div>
    </div>
  </section>

  <!-- ── Listening ritual ────────────────────────────────── -->
  <section
    id="ritual"
    use:reveal
    class="py-16 sm:py-24"
    style="background: var(--bg-surface); border-top: var(--border-w) solid var(--border-subtle);"
  >
    <div class="mx-auto max-w-6xl px-5 sm:px-8">
      <p class="eyebrow mb-4">The listening ritual</p>
      <h2 class="heading heading-1 heading-serif max-w-[18ch] mb-12">
        Three beats, every time you sit down.
      </h2>

      <ol
        class="grid gap-px sm:grid-cols-3"
        style="background: var(--border-subtle); border: var(--border-w) solid var(--border-subtle); border-radius: 1rem; overflow: hidden;"
      >
        <!-- Beat 1 — Browse -->
        <li class="p-6 sm:p-7 bg-[var(--bg)]">
          <div class="mb-6" style="border-top: var(--border-w) solid var(--border-subtle);">
            {#each [{ n: '01', t: 'Kind of Blue', y: '1959' }, { n: '02', t: 'Blue Train', y: '1957' }, { n: '03', t: "Somethin' Else", y: '1955' }] as album (album.n)}
              <div
                class="flex items-baseline gap-3 py-2.5"
                style="border-bottom: var(--border-w) solid var(--border-subtle);"
              >
                <span class="font-mono-num text-2xs text-[color:var(--text-muted)]">{album.n}</span>
                <span class="text-sm truncate text-[color:var(--text-primary)]">{album.t}</span>
                <span class="ml-auto font-mono-num text-2xs text-[color:var(--text-tertiary)]"
                  >{album.y}</span
                >
              </div>
            {/each}
          </div>
          <span class="eyebrow block mb-3" style="color: var(--accent);">01 · Browse</span>
          <h3 class="text-base font-semibold tracking-tight mb-2 text-[color:var(--text-primary)]">
            The shelf, already here
          </h3>
          <p class="text-sm leading-relaxed text-[color:var(--text-secondary)]">
            Albums and artists come from the database on this machine. Nothing waits on a spinner.
          </p>
        </li>

        <!-- Beat 2 — Sleeve -->
        <li class="p-6 sm:p-7 bg-[var(--bg)]">
          <!-- Bounded box — the stage sizes from its parent's width (see hero). -->
          <div class="mb-6 w-40" style="height: 7.5rem;">
            <div class="vinyl-stage">
              <div class="vinyl-sleeve">
                <div
                  class="w-full h-full rounded-lg flex items-center justify-center overflow-hidden"
                  style="background: var(--bg-elevated); border: var(--border-w) solid var(--border-subtle);"
                >
                  <BrandMark size={22} />
                </div>
              </div>
              <div class="vinyl-disc">
                <span class="vinyl-label"></span>
                <span class="vinyl-hole"></span>
              </div>
            </div>
          </div>
          <span class="eyebrow block mb-3" style="color: var(--accent);">02 · Sleeve</span>
          <h3 class="text-base font-semibold tracking-tight mb-2 text-[color:var(--text-primary)]">
            The record comes out
          </h3>
          <p class="text-sm leading-relaxed text-[color:var(--text-secondary)]">
            Pick a record and the player opens on its artwork — the record and its colors, not a
            dialog.
          </p>
        </li>

        <!-- Beat 3 — Play -->
        <li class="p-6 sm:p-7 bg-[var(--bg)]">
          <div class="mb-6 flex items-center gap-4">
            <span
              class="w-10 h-10 rounded-full flex items-center justify-center shrink-0"
              style="background: var(--accent-muted); border: var(--border-w) solid var(--border);"
            >
              <Play size={16} class="text-[color:var(--accent)]" />
            </span>
            <span class="flex-1">
              <span class="block h-0.5 w-full mb-2 bg-[var(--border-subtle)]">
                <span class="block h-0.5" style="width: 42%; background: var(--accent);"></span>
              </span>
              <span class="flex justify-between eyebrow" style="color: var(--text-muted);">
                <span>02:14</span>
                <span>05:19</span>
              </span>
            </span>
          </div>
          <span class="eyebrow block mb-3" style="color: var(--accent);">03 · Play</span>
          <h3 class="text-base font-semibold tracking-tight mb-2 text-[color:var(--text-primary)]">
            Needle down
          </h3>
          <p class="text-sm leading-relaxed text-[color:var(--text-secondary)]">
            Plays from the server, fades into the next track where you enabled it, and keeps the
            queue if you quit.
          </p>
        </li>
      </ol>
    </div>
  </section>

  <!-- ── Product promises ────────────────────────────────── -->
  <section id="features" use:reveal class="mx-auto max-w-6xl px-5 sm:px-8 py-16 sm:py-24">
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
          <Database size={18} class="text-[color:var(--accent)]" />
        </div>
        <h3 class="heading heading-2 mb-3">Speed over spinners</h3>
        <p class="text-base leading-relaxed text-[color:var(--text-secondary)]">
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
                class="text-base font-semibold tracking-tight mb-1.5 text-[color:var(--text-primary)]"
              >
                {f.title}
              </h3>
              <p class="text-sm leading-relaxed text-[color:var(--text-secondary)]">
                {f.body}
              </p>
            </div>
          </div>
        {/each}
      </div>
    </div>
  </section>

  <!-- ── Product surfaces ────────────────────────────────── -->
  <section
    id="surfaces"
    use:reveal
    class="py-16 sm:py-24"
    style="background: var(--bg-surface); border-top: var(--border-w) solid var(--border-subtle);"
  >
    <div class="mx-auto max-w-6xl px-5 sm:px-8">
      <p class="eyebrow mb-4">What's inside</p>
      <h2 class="heading heading-1 heading-serif max-w-[18ch] mb-12">
        Six surfaces. Nothing hidden.
      </h2>

      <ul
        class="grid gap-px sm:grid-cols-2 lg:grid-cols-3"
        style="background: var(--border-subtle); border: var(--border-w) solid var(--border-subtle); border-radius: 1rem; overflow: hidden;"
      >
        {#each surfaces as s (s.title)}
          <li class="p-6 sm:p-7 bg-[var(--bg)]">
            <s.icon size={18} strokeWidth={1.7} class="mb-4 text-[color:var(--text-tertiary)]" />
            <h3
              class="text-base font-semibold tracking-tight mb-2 text-[color:var(--text-primary)]"
            >
              {s.title}
            </h3>
            <p class="text-sm leading-relaxed text-[color:var(--text-secondary)]">{s.body}</p>
          </li>
        {/each}
      </ul>
    </div>
  </section>

  <!-- ── Trust & privacy ─────────────────────────────────── -->
  <section id="trust" use:reveal class="mx-auto max-w-6xl px-5 sm:px-8 py-16 sm:py-24">
    <p class="eyebrow mb-4">Trust &amp; privacy</p>
    <h2 class="heading heading-1 heading-serif max-w-[20ch] mb-6">
      Nothing leaves this machine but the requests you allow.
    </h2>
    <p class="text-base leading-relaxed max-w-[58ch] mb-12 text-[color:var(--text-secondary)]">
      Resonance speaks the Subsonic protocol — the same open API Navidrome, Gonic and friends expose
      — and uses OpenSubsonic extensions when the server offers them (synced lyrics, ratings,
      ReplayGain). That is the entire surface it talks to.
    </p>

    <div style="border-top: var(--border-w) solid var(--border-subtle);">
      {#each trust as t (t.title)}
        <div
          class="flex gap-4 py-5 px-3 -mx-3 transition-colors duration-fast"
          style="border-bottom: var(--border-w) solid var(--border-subtle);"
        >
          <div class="shrink-0 pt-0.5">
            <t.icon size={18} strokeWidth={1.7} class="text-[color:var(--text-tertiary)]" />
          </div>
          <div class="min-w-0">
            <h3
              class="text-base font-semibold tracking-tight mb-1.5 text-[color:var(--text-primary)]"
            >
              {t.title}
            </h3>
            <p class="text-sm leading-relaxed text-[color:var(--text-secondary)]">{t.body}</p>
          </div>
        </div>
      {/each}
    </div>

    <div class="mt-8 flex flex-wrap items-center gap-x-8 gap-y-3">
      <span class="eyebrow" style="color: var(--text-primary);">Works with</span>
      {#each ['Subsonic API', 'OpenSubsonic', formatBadges(), 'Self-hosted', 'No account required'] as item (item)}
        <span class="eyebrow" style="color: var(--text-muted);">{item}</span>
      {/each}
    </div>
  </section>

  <!-- ── Connection flow ─────────────────────────────────── -->
  <section
    id="how"
    use:reveal
    class="py-16 sm:py-24"
    style="background: var(--bg-surface); border-top: var(--border-w) solid var(--border-subtle);"
  >
    <div class="mx-auto max-w-6xl px-5 sm:px-8">
      <p class="eyebrow mb-4">Getting connected</p>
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
              class="text-base font-semibold tracking-tight mb-2 text-[color:var(--text-primary)]"
            >
              {step.title}
            </h3>
            <p class="text-sm leading-relaxed text-[color:var(--text-secondary)]">
              {step.body}
            </p>
          </li>
        {/each}
      </ol>

      <div class="mt-8 flex flex-wrap items-center gap-x-6 gap-y-3">
        {#each [{ icon: Server, label: 'Any Subsonic server' }, { icon: Shield, label: 'Credentials in the keychain' }, { icon: Headphones, label: 'Original files by default' }, { icon: Star, label: 'Favorites sync both ways' }, { icon: ListMusic, label: 'Playlists stay on the server' }] as item (item.label)}
          <span class="flex items-center gap-2 text-sm text-[color:var(--text-tertiary)]">
            <item.icon size={15} strokeWidth={1.7} />
            {item.label}
          </span>
        {/each}
      </div>
    </div>
  </section>

  <!-- ── Final CTA ───────────────────────────────────────── -->
  <section use:reveal class="mx-auto max-w-6xl px-5 sm:px-8 py-20 sm:py-28 text-center">
    <p class="eyebrow mb-5" style="color: var(--accent);">Ready when you are</p>
    <h2 class="display-sm">Open your own library.</h2>
    <p class="mt-5 text-base mx-auto max-w-[42ch] text-[color:var(--text-secondary)]">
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
      <p class="text-sm text-[color:var(--text-tertiary)]">
        Resonance — local-first client for self-hosted music.
      </p>
      <div class="flex items-center gap-6">
        <a
          href="#features"
          class="text-sm no-underline transition-colors duration-fast touch-44 text-[color:var(--text-tertiary)]"
          >Features</a
        >
        <a
          href="#trust"
          class="text-sm no-underline transition-colors duration-fast touch-44 text-[color:var(--text-tertiary)]"
          >Trust</a
        >
        <a
          href="#how"
          class="text-sm no-underline transition-colors duration-fast touch-44 text-[color:var(--text-tertiary)]"
          >How it works</a
        >
        <a
          href="/login"
          class="text-sm no-underline transition-colors duration-fast touch-44 text-[color:var(--text-tertiary)]"
          >Sign in</a
        >
      </div>
    </div>
  </footer>
</div>
