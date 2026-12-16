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
    Menu,
    Mic2,
    Play,
    Search,
    Server,
    Shield,
    Star,
    Waves,
    X,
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

  const ritualBeats = [
    { n: '01', t: 'Kind of Blue', y: '1959' },
    { n: '02', t: 'Blue Train', y: '1957' },
    { n: '03', t: "Somethin' Else", y: '1955' },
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
      span: 'sm:col-span-5',
    },
    {
      icon: Search,
      title: 'Search',
      body: 'Titles, albums and artists found as fast as you can type.',
      span: 'sm:col-span-4',
    },
    {
      icon: Disc3,
      title: 'Now Playing',
      body: 'The record, the artwork, and every control within reach.',
      span: 'sm:col-span-3',
    },
    {
      icon: ListMusic,
      title: 'Queue',
      body: 'Reorder, shuffle, repeat — restored exactly after a restart.',
      span: 'sm:col-span-3',
    },
    {
      icon: CloudDownload,
      title: 'Downloads',
      body: 'Whole albums kept on disk, under a size cap you set.',
      span: 'sm:col-span-4',
    },
    {
      icon: Mic2,
      title: 'Lyrics',
      body: 'Time-synced lyrics when your server sends them.',
      span: 'sm:col-span-5',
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

  // ─── Mobile menu (open/escape/choose) ────────────────
  let menuOpen = $state(false);
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape') menuOpen = false;
  }}
/>

<div class="min-h-full bg-[var(--bg)] overflow-x-clip">
  <!-- ──────────────────────────────────────────────────────── -->
  <!--  Header                                                  -->
  <!--  `glass` (ADR-0008 addendum): a sticky child of the
       scroller, so the landing sections scroll beneath it — the same
       property the shelf header qualifies on. The opaque `background` is
       deleted; `.glass` owns the fill (its opaque fallback is the *same*
       surface-1 this carried before, so degradation is a no-op). The
       hairline edge is kept.                                     -->
  <!-- ──────────────────────────────────────────────────────── -->
  <header
    class="glass sticky top-0 z-40"
    style="border-bottom: var(--border-w) solid var(--border-subtle); top: env(safe-area-inset-top, 0);"
  >
    <div
      class="mx-auto max-w-6xl px-5 sm:px-8 h-14 flex items-center justify-between"
      style="top: env(safe-area-inset-top, 0);"
    >
      <a href="/" class="flex items-center gap-2.5 no-underline btn-tactile group touch-44">
        <BrandMark size={24} />
        <span class="text-base font-semibold tracking-tight text-[color:var(--text-primary)]">
          Resonance
        </span>
      </a>

      <nav class="hidden sm:flex items-center gap-7" aria-label="Landing primary">
        <a
          href="#ritual"
          class="text-sm no-underline transition-colors duration-fast touch-44 text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)]"
        >
          The ritual
        </a>
        <a
          href="#features"
          class="text-sm no-underline transition-colors duration-fast touch-44 text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)]"
        >
          Features
        </a>
        <a
          href="#trust"
          class="text-sm no-underline transition-colors duration-fast touch-44 text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)]"
        >
          Trust
        </a>
        <a
          href="#how"
          class="text-sm no-underline transition-colors duration-fast touch-44 text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)]"
        >
          How it works
        </a>
      </nav>

      <div class="flex items-center gap-2">
        <a href="/login" class="btn btn-primary btn-sm no-underline hidden sm:inline-flex">
          Connect server
        </a>
        <button
          type="button"
          class="sm:hidden flex items-center justify-center min-w-11 min-h-11 rounded-full text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)] transition-colors duration-fast touch-44"
          aria-expanded={menuOpen}
          aria-controls="landing-menu"
          aria-label={menuOpen ? 'Close menu' : 'Open menu'}
          onclick={() => (menuOpen = !menuOpen)}
        >
          {#if menuOpen}
            <X size={20} />
          {:else}
            <Menu size={20} />
          {/if}
        </button>
      </div>
    </div>

    <!-- Mobile menu — a plain surface panel under the sticky bar; every
         link closes it, Escape collapses back to the button. The floating
         pill (below) opens the same panel at every breakpoint. -->
    {#if menuOpen}
      <nav
        id="landing-menu"
        class="flex flex-col px-5 pb-4"
        style="background: var(--glass-bg-solid); border-top: var(--border-w) solid var(--border-subtle);"
        aria-label="Landing sections"
      >
        <a
          href="#ritual"
          class="text-sm no-underline py-3 text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)] transition-colors duration-fast"
          onclick={() => (menuOpen = false)}
        >
          The ritual
        </a>
        <a
          href="#features"
          class="text-sm no-underline py-3 text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)] transition-colors duration-fast"
          style="border-top: var(--border-w) solid var(--border-subtle);"
          onclick={() => (menuOpen = false)}
        >
          Features
        </a>
        <a
          href="#trust"
          class="text-sm no-underline py-3 text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)] transition-colors duration-fast"
          style="border-top: var(--border-w) solid var(--border-subtle);"
          onclick={() => (menuOpen = false)}
        >
          Trust
        </a>
        <a
          href="#how"
          class="text-sm no-underline py-3 text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)] transition-colors duration-fast"
          style="border-top: var(--border-w) solid var(--border-subtle);"
          onclick={() => (menuOpen = false)}
        >
          How it works
        </a>
        <a
          href="/login"
          class="btn btn-primary btn-sm no-underline mt-3 self-start"
          onclick={() => (menuOpen = false)}
        >
          Connect server
        </a>
      </nav>
    {/if}
  </header>

  <!-- ──────────────────────────────────────────────────────── -->
  <!--  Hero                                                    -->
  <!--  Copy on one side, the machine on the other: a record
       card with the queue panel lerping over its lower edge
       — two surface steps and one hairline between them,
       nothing about spinning, nothing fabricated.             -->
  <!-- ──────────────────────────────────────────────────────── -->
  <section class="mx-auto max-w-6xl px-5 sm:px-8 pt-16 sm:pt-24 pb-16 sm:pb-20">
    <div class="grid gap-14 lg:grid-cols-[1.05fr_0.95fr] lg:items-center lg:gap-10">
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
          and plays your files as they are — or capped to your bandwidth, your choice.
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
        class="animate-fade-in-up stagger-6 mt-2 sm:mt-0 w-full flex justify-center"
        aria-hidden="true"
      >
        <div class="relative w-full max-w-[26rem] sm:max-w-[28rem]">
          <!-- Groove rings — the record's own motif, faint behind the card
               (design doc 07 · Landing hero texture; pure hairline borders). -->
          <span
            class="ring hidden sm:block"
            style="width: 32.5rem; height: 32.5rem; left: 50%; top: 50%; transform: translate(-50%, -50%); opacity: 0.06;"
          ></span>
          <span
            class="ring hidden sm:block"
            style="width: 22.5rem; height: 22.5rem; left: 50%; top: 50%; transform: translate(-50%, -50%); opacity: 0.08;"
          ></span>
          <!-- Record card -->
          <div
            class="rounded-2xl p-5 sm:p-6"
            style="background: var(--bg-surface); border: var(--border-w) solid var(--border);"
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
                 wrapper must be a bounded box — see the vinyl-stage note. -->
            <div class="w-56 mx-auto pb-2" style="height: 10.5rem;">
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
          </div>

          <!-- Queue panel — leans over the record card's lower edge, carrying
               the same data the real queue does: hairlines, one marked row. -->
          <div
            class="relative mx-auto sm:ml-10 -mt-14 rounded-xl p-5"
            style="background: var(--color-surface-2); border: var(--border-w) solid var(--border);"
          >
            <div class="h-0.5 w-full mb-2 bg-[var(--border-subtle)]">
              <div class="h-0.5" style="width: 42%; background: var(--accent);"></div>
            </div>
            <div class="flex justify-between eyebrow mb-4" style="color: var(--text-muted);">
              <span>02:14</span>
              <span>05:19</span>
            </div>

            <div style="border-top: var(--border-w) solid var(--border-subtle);">
              {#each heroTracks as row (row.n)}
                <div
                  class="flex items-center gap-3 py-3 transition-colors duration-fast"
                  style="border-bottom: var(--border-w) solid var(--border-subtle);"
                >
                  {#if row.on}
                    <span class="now-playing-indicator justify-center">
                      <span></span><span></span><span></span>
                    </span>
                  {:else}
                    <span
                      class="w-9 shrink-0 text-center font-mono-num text-2xs text-[color:var(--text-muted)]"
                    >
                      {row.n}
                    </span>
                  {/if}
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

            <div class="flex justify-between eyebrow mt-4" style="color: var(--text-muted);">
              <span>3 of 8 · 45 min</span>
              <span class="text-[color:var(--text-secondary)]">Queue →</span>
            </div>
          </div>
        </div>
      </div>
    </div>
  </section>

  <!-- ──────────────────────────────────────────────────────── -->
  <!--  Statement band — the Editions-style chapter breath:      -->
  <!--  one giant serif statement, the three denials under it,   -->
  <!--  and the record's groove rings bleeding off the right     -->
  <!--  edge. Static by design (no reveal): it is the pause      -->
  <!--  between movements, not content to unpack.                -->
  <!-- ──────────────────────────────────────────────────────── -->
  <section
    aria-label="Nothing between you and the record"
    class="relative overflow-hidden"
    style="background: var(--bg-surface); border-top: var(--border-w) solid var(--border-subtle); border-bottom: var(--border-w) solid var(--border-subtle);"
  >
    <!-- Groove rings, right side, clipped by the band (design doc texture). -->
    <span
      class="ring"
      style="width: 20.5rem; height: 20.5rem; right: 7.75rem; top: 50%; transform: translateY(-50%); opacity: 0.14;"
      aria-hidden="true"
    ></span>
    <span
      class="ring"
      style="width: 13.75rem; height: 13.75rem; right: 11.25rem; top: 50%; transform: translateY(-50%); opacity: 0.1;"
      aria-hidden="true"
    ></span>
    <span
      class="ring"
      style="width: 7.5rem; height: 7.5rem; right: 14.375rem; top: 50%; transform: translateY(-50%); opacity: 0.14;"
      aria-hidden="true"
    ></span>
    <span
      class="absolute rounded-full"
      style="width: 1rem; height: 1rem; right: 17.5rem; top: 50%; transform: translateY(-50%); background: var(--accent); opacity: 0.3;"
      aria-hidden="true"
    ></span>

    <div class="mx-auto max-w-6xl px-5 sm:px-8 py-16 sm:py-24">
      <p class="band-statement">
        <span style="color: var(--text-muted);">Nothing between you</span><br />
        <span style="color: var(--text-primary);">and the record.</span>
      </p>
      <p class="mt-6 text-sm sm:text-base text-[color:var(--text-secondary)]">
        No cloud. No account. No telemetry.
      </p>
      <p class="eyebrow mt-10" style="color: var(--accent);">Local first</p>
    </div>
  </section>

  <!-- ──────────────────────────────────────────────────────── -->
  <!--  Listening ritual — a session narrated on a thread:      -->
  <!--  dot-marker beats running down one wide column, the      -->
  <!--  shelf / the record / the transport each on their own    -->
  <!--  scale instead of three identical cards.                 -->
  <!-- ──────────────────────────────────────────────────────── -->
  <section
    id="ritual"
    use:reveal
    class="py-16 sm:py-28"
    style="background: var(--bg-surface); border-top: var(--border-w) solid var(--border-subtle);"
  >
    <div class="mx-auto max-w-6xl px-5 sm:px-8">
      <div class="grid gap-12 lg:grid-cols-[0.62fr_1.38fr] lg:gap-16">
        <div>
          <p class="eyebrow mb-4">The listening ritual</p>
          <h2 class="heading heading-1 heading-serif max-w-[16ch] mb-6">
            Three beats, every time you sit down.
          </h2>
          <p class="text-base leading-relaxed text-[color:var(--text-secondary)] max-w-[40ch]">
            The same three moves, in the same order, every session. Resonance walks you through them
            without a single spinner.
          </p>
        </div>

        <ol>
          <!-- Beat 1 — Browse -->
          <li class="relative pl-10 pb-12">
            <span
              class="absolute left-0 top-2 w-2.5 h-2.5 rounded-full"
              style="background: var(--accent);"
              aria-hidden="true"
            ></span>
            <span
              class="absolute left-[4px] top-6 bottom-0 w-px"
              style="background: var(--border-subtle);"
              aria-hidden="true"
            ></span>
            <div
              class="rounded-xl p-4 sm:p-5 mb-5 max-w-[30rem]"
              style="background: var(--bg); border: var(--border-w) solid var(--border-subtle);"
            >
              {#each ritualBeats as album (album.n)}
                <div
                  class="flex items-baseline gap-3 py-2.5"
                  style="border-bottom: var(--border-w) solid var(--border-subtle);"
                >
                  <span
                    class="font-mono-num text-lg sm:text-xl font-medium w-8 text-[color:var(--accent)]"
                  >
                    {album.n}
                  </span>
                  <span class="text-sm truncate text-[color:var(--text-primary)]">{album.t}</span>
                  <span class="ml-auto font-mono-num text-2xs text-[color:var(--text-tertiary)]">
                    {album.y}
                  </span>
                </div>
              {/each}
            </div>
            <h3
              class="text-base font-semibold tracking-tight mb-2 text-[color:var(--text-primary)]"
            >
              Browse — the shelf, already here
            </h3>
            <p class="text-sm leading-relaxed text-[color:var(--text-secondary)] max-w-[52ch]">
              Albums and artists come from the database on this machine. Nothing waits on a spinner.
            </p>
          </li>

          <!-- Beat 2 — Sleeve -->
          <li class="relative pl-10 pb-12">
            <span
              class="absolute left-0 top-2 w-2.5 h-2.5 rounded-full"
              style="background: var(--accent);"
              aria-hidden="true"
            ></span>
            <span
              class="absolute left-[4px] top-6 bottom-0 w-px"
              style="background: var(--border-subtle);"
              aria-hidden="true"
            ></span>
            <!-- Bounded box — the stage sizes from its parent's width (see hero). -->
            <div class="w-40 pb-2 mb-5" style="height: 7.5rem;">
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
            <h3
              class="text-base font-semibold tracking-tight mb-2 text-[color:var(--text-primary)]"
            >
              Sleeve — the record comes out
            </h3>
            <p class="text-sm leading-relaxed text-[color:var(--text-secondary)] max-w-[52ch]">
              Pick a record and the player opens on its artwork — the record and its colors, not a
              dialog.
            </p>
          </li>

          <!-- Beat 3 — Play -->
          <li class="relative pl-10">
            <span
              class="absolute left-0 top-2 w-2.5 h-2.5 rounded-full"
              style="background: var(--accent);"
              aria-hidden="true"
            ></span>
            <div
              class="flex items-center gap-4 rounded-xl p-4 sm:p-5 mb-5 max-w-[24rem]"
              style="background: var(--bg); border: var(--border-w) solid var(--border-subtle);"
            >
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
            <h3
              class="text-base font-semibold tracking-tight mb-2 text-[color:var(--text-primary)]"
            >
              Play — needle down
            </h3>
            <p class="text-sm leading-relaxed text-[color:var(--text-secondary)] max-w-[52ch]">
              Plays from the server, fades into the next track where you enabled it, and keeps the
              queue if you quit.
            </p>
          </li>
        </ol>
      </div>
    </div>
  </section>

  <!-- ──────────────────────────────────────────────────────── -->
  <!--  Product promises — one statement band, then the         -->
  <!--  four promises as quiet two-column text.                 -->
  <!-- ──────────────────────────────────────────────────────── -->
  <section id="features" use:reveal class="mx-auto max-w-6xl px-5 sm:px-8 py-16 sm:py-28">
    <p class="eyebrow mb-4">What you get</p>
    <h2 class="heading heading-1 heading-serif max-w-[18ch] mb-12">
      A client that behaves like it owns the library.
    </h2>

    <!-- Lead promise — the one full-width band, big type, chips for the
         mechanism words. -->
    <div
      class="rounded-[var(--album-card-radius)] p-6 sm:p-10 mb-12 sm:mb-16 transition-colors duration-fast"
      style="background: var(--bg-surface); border: var(--border-w) solid var(--border);"
    >
      <div
        class="w-10 h-10 rounded-lg flex items-center justify-center mb-6"
        style="background: var(--accent-muted); border: var(--border-w) solid rgba(232, 164, 58, 0.25);"
      >
        <Database size={18} class="text-[color:var(--accent)]" />
      </div>
      <h3 class="heading heading-2 mb-3">Speed over spinners</h3>
      <p class="text-base leading-relaxed max-w-[62ch] text-[color:var(--text-secondary)]">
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

    <!-- The feature set, two open columns — no boxes, nothing to align.
         One hairline between the rows on wide screens (Editions roadmap
         rhythm, design doc 07 · Landing). -->
    <div class="row-grid grid gap-x-14 gap-y-10 sm:grid-cols-2">
      {#each features as f (f.title)}
        <div class="group flex flex-col gap-3">
          <f.icon
            size={20}
            strokeWidth={1.6}
            class="text-[color:var(--text-tertiary)] transition-colors duration-fast group-hover:text-[color:var(--accent)]"
          />
          <h3 class="text-base font-semibold tracking-tight text-[color:var(--text-primary)]">
            {f.title}
          </h3>
          <p class="text-sm leading-relaxed text-[color:var(--text-secondary)] max-w-[52ch]">
            {f.body}
          </p>
        </div>
      {/each}
    </div>

    <!-- Underlined secondary link — the Editions chapter-opener pattern. -->
    <a
      href="#trust"
      class="inline-block mt-12 text-sm underline underline-offset-4 transition-colors duration-fast touch-44 text-[color:var(--text-primary)] hover:text-[color:var(--accent)]"
    >
      See trust &amp; privacy
    </a>
  </section>

  <!-- ──────────────────────────────────────────────────────── -->
  <!--  Surfaces — one console, uneven cells: the two rows      -->
  <!--  breathe at different weights instead of six twins.      -->
  <!-- ──────────────────────────────────────────────────────── -->
  <section
    id="surfaces"
    use:reveal
    class="py-16 sm:py-28"
    style="background: var(--bg-surface); border-top: var(--border-w) solid var(--border-subtle);"
  >
    <div class="mx-auto max-w-6xl px-5 sm:px-8">
      <div class="flex flex-wrap items-end justify-between gap-6 mb-12">
        <div>
          <p class="eyebrow mb-4">What's inside</p>
          <h2 class="heading heading-1 heading-serif max-w-[18ch]">
            Six surfaces. Nothing hidden.
          </h2>
        </div>
        <p class="eyebrow" style="color: var(--text-muted);">
          Browse ↔ Search ↔ Now Playing ↔ Queue ↔ Downloads ↔ Lyrics
        </p>
      </div>

      <div
        class="grid gap-px sm:grid-cols-12 rounded-2xl overflow-hidden"
        style="background: var(--border-subtle); border: var(--border-w) solid var(--border-subtle);"
      >
        {#each surfaces as s (s.title)}
          <div class="p-6 sm:p-8 bg-[var(--bg)] {s.span}">
            <s.icon size={18} strokeWidth={1.7} class="mb-4 text-[color:var(--text-tertiary)]" />
            <h3
              class="text-base font-semibold tracking-tight mb-2 text-[color:var(--text-primary)]"
            >
              {s.title}
            </h3>
            <p class="text-sm leading-relaxed text-[color:var(--text-secondary)]">{s.body}</p>
          </div>
        {/each}
      </div>
    </div>
  </section>

  <!-- ──────────────────────────────────────────────────────── -->
  <!--  Trust — the affirmation, then four quiet facts.          -->
  <!-- ──────────────────────────────────────────────────────── -->
  <section id="trust" use:reveal class="mx-auto max-w-6xl px-5 sm:px-8 py-16 sm:py-28">
    <p class="eyebrow mb-4">Trust &amp; privacy</p>
    <h2 class="heading heading-1 heading-serif max-w-[20ch] mb-6">
      Nothing leaves this machine but the requests you allow.
    </h2>
    <p
      class="text-base leading-relaxed max-w-[58ch] mb-12 sm:mb-16 text-[color:var(--text-secondary)]"
    >
      Resonance speaks the Subsonic protocol — the same open API Navidrome, Gonic and friends expose
      — and uses OpenSubsonic extensions when the server offers them (synced lyrics, ratings,
      ReplayGain). That is the entire surface it talks to.
    </p>

    <div class="row-grid grid gap-x-14 gap-y-10 sm:grid-cols-2">
      {#each trust as t (t.title)}
        <div class="group flex flex-col gap-3">
          <t.icon
            size={20}
            strokeWidth={1.6}
            class="text-[color:var(--text-tertiary)] transition-colors duration-fast group-hover:text-[color:var(--accent)]"
          />
          <h3 class="text-base font-semibold tracking-tight text-[color:var(--text-primary)]">
            {t.title}
          </h3>
          <p class="text-sm leading-relaxed text-[color:var(--text-secondary)] max-w-[52ch]">
            {t.body}
          </p>
        </div>
      {/each}
    </div>

    <div
      class="mt-12 pt-8 flex flex-wrap items-center gap-x-8 gap-y-3"
      style="border-top: var(--border-w) solid var(--border-subtle);"
    >
      <span class="eyebrow" style="color: var(--text-primary);">Works with</span>
      {#each ['Subsonic API', 'OpenSubsonic', formatBadges(), 'Self-hosted', 'No account required'] as item (item)}
        <span class="eyebrow" style="color: var(--text-muted);">{item}</span>
      {/each}
    </div>
  </section>

  <!-- ──────────────────────────────────────────────────────── -->
  <!--  Connection flow — one protocol panel, three stops.      -->
  <!-- ──────────────────────────────────────────────────────── -->
  <section
    id="how"
    use:reveal
    class="py-16 sm:py-28"
    style="background: var(--bg-surface); border-top: var(--border-w) solid var(--border-subtle);"
  >
    <div class="mx-auto max-w-6xl px-5 sm:px-8">
      <div class="mb-12">
        <p class="eyebrow mb-4">Getting connected</p>
        <h2 class="heading heading-1 heading-serif max-w-[16ch]">
          Three steps, then it stays out of the way.
        </h2>
      </div>

      <div
        class="rounded-2xl overflow-hidden mb-8"
        style="background: var(--bg); border: var(--border-w) solid var(--border-subtle);"
      >
        <ol class="grid gap-px sm:grid-cols-3" style="background: var(--border-subtle);">
          {#each steps as step (step.n)}
            <li class="p-6 sm:p-8" style="background: var(--bg);">
              <span
                class="font-mono-num text-3xl font-medium block mb-5"
                style="color: var(--accent);"
              >
                {step.n}
              </span>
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
      </div>

      <div class="flex flex-wrap items-center gap-x-6 gap-y-3">
        {#each [{ icon: Server, label: 'Any Subsonic server' }, { icon: Shield, label: 'Credentials in the keychain' }, { icon: Headphones, label: 'Original files by default' }, { icon: Star, label: 'Favorites sync both ways' }, { icon: ListMusic, label: 'Playlists stay on the server' }] as item (item.label)}
          <span class="flex items-center gap-2 text-sm text-[color:var(--text-tertiary)]">
            <item.icon size={15} strokeWidth={1.7} />
            {item.label}
          </span>
        {/each}
      </div>
    </div>
  </section>

  <!-- ──────────────────────────────────────────────────────── -->
  <!--  Final CTA                                               -->
  <!-- ──────────────────────────────────────────────────────── -->
  <section use:reveal class="mx-auto max-w-6xl px-5 sm:px-8 py-20 sm:py-28 text-center">
    <div class="flex justify-center mb-7">
      <BrandMark size={32} />
    </div>
    <p class="eyebrow mb-5" style="color: var(--accent);">Ready when you are</p>
    <h2 class="display-sm">Open your own library.</h2>
    <p class="mt-5 text-base mx-auto max-w-[42ch] text-[color:var(--text-secondary)]">
      One connection away from the collection you already host.
    </p>
    <div class="mt-9 flex flex-wrap justify-center gap-3">
      <a href="/login" class="btn btn-primary btn-lg no-underline">
        Connect your server
        <ArrowRight size={16} />
      </a>
    </div>
    <p class="eyebrow mt-10" style="color: var(--text-muted);">
      Linux desktop · Android in the works
    </p>
  </section>

  <!-- ──────────────────────────────────────────────────────── -->
  <!--  Footer                                                  -->
  <!-- ──────────────────────────────────────────────────────── -->
  <footer style="border-top: var(--border-w) solid var(--border-subtle);">
    <div
      class="mx-auto max-w-6xl px-5 sm:px-8 py-10 flex flex-col sm:flex-row items-start sm:items-center justify-between gap-6"
    >
      <div>
        <a href="/" class="flex items-center gap-2.5 no-underline mb-2 btn-tactile touch-44">
          <BrandMark size={20} />
          <span class="text-sm font-semibold tracking-tight text-[color:var(--text-primary)]">
            Resonance
          </span>
        </a>
        <p class="text-sm text-[color:var(--text-tertiary)]">
          Local-first client for self-hosted music.
        </p>
        <p class="mt-4 text-xs text-[color:var(--text-tertiary)]">
          © 2026 Resonance · MIT licensed
        </p>
      </div>
      <div class="flex items-center gap-6">
        <a
          href="#features"
          class="text-sm no-underline transition-colors duration-fast touch-44 text-[color:var(--text-tertiary)]"
        >
          Features
        </a>
        <a
          href="#trust"
          class="text-sm no-underline transition-colors duration-fast touch-44 text-[color:var(--text-tertiary)]"
        >
          Trust
        </a>
        <a
          href="#how"
          class="text-sm no-underline transition-colors duration-fast touch-44 text-[color:var(--text-tertiary)]"
        >
          How it works
        </a>
        <a
          href="/login"
          class="text-sm no-underline transition-colors duration-fast touch-44 text-[color:var(--text-tertiary)]"
        >
          Sign in
        </a>
      </div>
    </div>
  </footer>

  <!-- ──────────────────────────────────────────────────────── -->
  <!--  Floating pill nav — the Editions signature: a light pill -->
  <!--  docked bottom-center that opens the section menu at any  -->
  <!--  breakpoint. Same panel, same state, as the header toggle. -->
  <!-- ──────────────────────────────────────────────────────── -->
  <button
    type="button"
    class="fixed z-40 left-1/2 -translate-x-1/2 flex items-center gap-3 rounded-full ps-5 pe-4 shadow-lg btn-tactile touch-44"
    style="bottom: calc(env(safe-area-inset-bottom, 0) + 1rem); background: var(--text-primary); color: var(--bg);"
    aria-expanded={menuOpen}
    aria-controls="landing-menu"
    aria-label={menuOpen ? 'Resonance — close menu' : 'Resonance — open menu'}
    onclick={() => (menuOpen = !menuOpen)}
  >
    <span class="text-sm font-medium tracking-tight">Resonance</span>
    {#if menuOpen}
      <X size={16} />
    {:else}
      <Menu size={16} />
    {/if}
  </button>
</div>

<style>
  /* 07 · Landing (Editions adaptation, design doc 07 · Landing): the landing
     runs one scale louder than the app shell — display type up, eyebrows in
     sentence case, roadmap hairlines between promise rows. Scoped to this
     component so the app-wide contract §5 tiers stay untouched. */
  .display {
    font-size: clamp(3rem, 7.5vw, 5.5rem);
  }

  .display-sm {
    font-size: clamp(2.25rem, 5.5vw, 4rem);
  }

  .heading-1 {
    font-size: clamp(2rem, 4.5vw, 4rem);
    line-height: 1.05;
  }

  .eyebrow {
    text-transform: none;
    letter-spacing: 0.08em;
  }

  /* Statement band voice — display serif, non-italic, at band scale. */
  .band-statement {
    font-family: var(--font-display);
    font-weight: 400;
    font-size: clamp(2.5rem, 6vw, 5rem);
    line-height: 1.05;
    letter-spacing: -0.02em;
    margin: 0;
  }

  /* Groove rings — the record's own motif as hairline circles; pure
     borders, no gradients (design contract §4: no gradient backgrounds). */
  .ring {
    position: absolute;
    border: 1px solid var(--accent);
    border-radius: 9999px;
    pointer-events: none;
  }

  /* Editions roadmap rhythm: one hairline between the two rows of each
     promise grid on wide screens. */
  @media (min-width: 640px) {
    .row-grid > div:nth-child(n + 3) {
      border-top: var(--border-w) solid var(--border-subtle);
      padding-top: 2.5rem;
    }
  }
</style>
