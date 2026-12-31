<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { goto } from '$app/navigation';
  import {
    ArrowRight,
    ChevronLeft,
    ChevronRight,
    Disc3,
    EyeOff,
    HardDrive,
    Headphones,
    Keyboard,
    ListMusic,
    Lock,
    Menu,
    Play,
    Server,
    Shield,
    Star,
    Waves,
    X,
  } from '@lucide/svelte';
  import BrandMark from '$lib/components/Common/BrandMark.svelte';
  import { Button, Card, Kbd, Separator } from '$lib/components/ui';
  import { liquidSheen } from '$lib/actions/liquidGlass';
  import { formatBadges, formatProse } from '$lib/services/formats';
  import {
    generateSalt,
    saveCredentials,
    updateAuth,
    type TokenDerivation,
  } from '$lib/services/auth';
  import { auth } from '$lib/stores/auth.svelte';
  import { toast } from '$lib/stores/toast.svelte';
  import {
    DEMO_PASSWORD,
    DEMO_SERVER_URL,
    DEMO_USERNAME,
    setDemoMode,
  } from '$lib/services/demoMode';
  import { installWebTauriShim } from '$lib/tauri-web-shim';
  import { getOnboardingState, saveOnboardingState } from '$lib/services/onboarding';

  import covTidal from '../../assets/images/album_tidal_rooms_1798263710871.jpg';
  import covGlass from '../../assets/images/album_glass_hours_1798263711161.jpg';
  import covHarbor from '../../assets/images/album_harbor_lights_1798263711603.jpg';
  import covMidnight from '../../assets/images/album_midnight_ferry_1798263711796.jpg';
  import covLantern from '../../assets/images/album_lantern_street_1798263711844.jpg';
  import covStatic from '../../assets/images/album_static_bloom_1798263712227.jpg';

  interface DeckAlbum {
    id: string;
    title: string;
    artist: string;
    year: string;
    format: string;
    cover: string;
    orbA: string;
    orbB: string;
    duration: string;
    tracks: string[];
  }

  const FIRST_ALBUM: DeckAlbum = {
    id: 'tidal',
    title: 'Tidal Rooms',
    artist: 'Aurora Harbour',
    year: '2025',
    format: 'FLAC 24/96',
    cover: covTidal,
    orbA: 'rgba(232, 164, 58, 0.72)',
    orbB: 'rgba(72, 134, 158, 0.62)',
    duration: '41:18',
    tracks: ['Low Tide Corridor', 'Salt & Cedar', 'Breakwater Hum'],
  };

  const deckAlbums: DeckAlbum[] = [
    FIRST_ALBUM,
    {
      id: 'glass',
      title: 'Glass Hours',
      artist: 'Clara Lind',
      year: '2024',
      format: 'FLAC 24/88',
      cover: covGlass,
      orbA: 'rgba(130, 178, 212, 0.68)',
      orbB: 'rgba(218, 170, 114, 0.56)',
      duration: '38:04',
      tracks: ['Morning Condensation', 'Prism Hallway', 'Refraction Study'],
    },
    {
      id: 'harbor',
      title: 'Harbor Lights',
      artist: 'Neon Meridian',
      year: '2025',
      format: 'ALAC 24/48',
      cover: covHarbor,
      orbA: 'rgba(84, 154, 139, 0.70)',
      orbB: 'rgba(232, 148, 86, 0.58)',
      duration: '44:52',
      tracks: ['Pier Nine', 'Signal Flare', 'Amber Foghorn'],
    },
    {
      id: 'midnight',
      title: 'Midnight Ferry',
      artist: 'Tomasz Kowal',
      year: '2023',
      format: 'FLAC 16/44.1',
      cover: covMidnight,
      orbA: 'rgba(92, 116, 178, 0.68)',
      orbB: 'rgba(208, 154, 96, 0.54)',
      duration: '49:10',
      tracks: ['Upper Deck Rain', 'Bow Wake', 'East Crossing'],
    },
    {
      id: 'lantern',
      title: 'Lantern Street',
      artist: 'Paper Almanac',
      year: '2024',
      format: 'FLAC 24/96',
      cover: covLantern,
      orbA: 'rgba(224, 132, 74, 0.70)',
      orbB: 'rgba(148, 92, 118, 0.56)',
      duration: '36:27',
      tracks: ['Warm Paper Windows', 'Night Noodle Cart', 'Tram Bell'],
    },
    {
      id: 'static',
      title: 'Static Bloom',
      artist: 'Sora Takahashi',
      year: '2025',
      format: 'Opus 256',
      cover: covStatic,
      orbA: 'rgba(176, 118, 168, 0.64)',
      orbB: 'rgba(96, 158, 164, 0.58)',
      duration: '42:40',
      tracks: ['Warm Tape Hiss', 'Petal Feedback', 'Quiet Decay'],
    },
  ];

  const features = [
    {
      icon: HardDrive,
      title: 'Offline-first library cache',
      body: 'Artists, albums, tracks, and playlists sit in SQLite on your machine so browsing and search return without waiting on a spinner.',
    },
    {
      icon: Waves,
      title: 'Original files by default',
      body: `Plays the exact file your server stores — ${formatProse()} — with ReplayGain applied on playback and optional bitrate caps when traveling.`,
    },
    {
      icon: Keyboard,
      title: 'Command line & shelf deck',
      body: 'Press : anywhere to jump, queue, or switch layouts. Flip through jewel-case artwork with arrow keys and keep the player docked top or bottom.',
    },
    {
      icon: Lock,
      title: 'Zero telemetry',
      body: 'No analytics, crash reporters, or background pings. Credentials stay in the OS keychain and scrobbling stays off unless you enable it.',
    },
  ];

  const trust = [
    {
      icon: Lock,
      title: 'Keychain-backed auth',
      body: 'Passwords are used only to derive your signed Subsonic token and never written to plain-text files or logs.',
    },
    {
      icon: Shield,
      title: 'HTTPS by default',
      body: 'Encrypted transport everywhere your server supports it, with an explicit strict mode that refuses cleartext public hosts.',
    },
    {
      icon: EyeOff,
      title: 'Talks only to your server',
      body: 'No third-party trackers, remote fonts, or external API calls. Everything stays between this device and the library you own.',
    },
    {
      icon: Star,
      title: 'Opt-in sync',
      body: 'Playback reporting is disabled until you switch it on; favorites and playlists stay under your own Subsonic account.',
    },
  ];

  const steps = [
    {
      n: '01',
      title: 'Connect your server',
      body: 'Enter your Navidrome, Gonic, or Subsonic URL and sign in — or jump straight into the built-in demo library.',
    },
    {
      n: '02',
      title: 'Cache metadata once',
      body: 'Albums, artists, and covers index locally while audio streams on demand straight from your storage.',
    },
    {
      n: '03',
      title: 'Shape your listening deck',
      body: 'Pin the playback bar top or bottom, collapse the glass rail, and flip through your shelf with ambient album-art glow.',
    },
  ];

  let activeIndex = $state(0);
  let menuOpen = $state(false);
  let launchingDemo = $state(false);

  const activeAlbum = $derived(deckAlbums[activeIndex] ?? FIRST_ALBUM);

  function stepDeck(delta: number) {
    activeIndex = (activeIndex + delta + deckAlbums.length) % deckAlbums.length;
  }

  async function launchDemoPlayer() {
    launchingDemo = true;
    try {
      setDemoMode(true);
      installWebTauriShim();
      const serverUrl = DEMO_SERVER_URL;
      const username = DEMO_USERNAME;
      const salt = generateSalt();
      const { token } = await invoke<TokenDerivation>('derive_subsonic_token', {
        password: DEMO_PASSWORD,
        salt,
      });
      await saveCredentials(serverUrl, username, token, salt, false);
      auth.serverUrl = serverUrl;
      auth.username = username;
      auth.token = token;
      auth.salt = salt;
      auth.allowInsecure = false;
      await updateAuth(serverUrl, username, token, salt);
      if (getOnboardingState().status === 'pending') {
        saveOnboardingState({ status: 'completed', step: 'sync', path: 'demo' });
      }
      await goto('/shelf');
    } catch {
      setDemoMode(false);
      toast.showToast({
        type: 'error',
        title: 'Could not launch demo',
        message: 'Try opening the sign-in screen instead.',
      });
      await goto('/login');
    } finally {
      launchingDemo = false;
    }
  }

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
      { rootMargin: '0px 0px -80px 0px' },
    );
    io.observe(node);
    return { destroy: () => io.disconnect() };
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape') menuOpen = false;
  }}
/>

<div class="relative min-h-full overflow-x-clip" style="background: var(--bg); color: var(--text-primary);">
  <!-- Adaptive ambient color-bleed tied to active hero jewel case -->
  <div aria-hidden="true" class="pointer-events-none fixed inset-0 overflow-hidden z-0">
    <div
      class="lg-ambient-orb-a absolute -top-36 left-[8%] h-[42rem] w-[42rem] rounded-full opacity-[0.22] blur-[130px] transition-[background] duration-700"
      style="background: radial-gradient(circle, {activeAlbum.orbA} 0%, transparent 70%);"
    ></div>
    <div
      class="lg-ambient-orb-b absolute top-[18%] -right-28 h-[38rem] w-[38rem] rounded-full opacity-[0.18] blur-[130px] transition-[background] duration-700"
      style="background: radial-gradient(circle, {activeAlbum.orbB} 0%, transparent 70%);"
    ></div>
  </div>

  <!-- ──────────────────────────────────────────────────────── -->
  <!--  Floating 3-zone Liquid Glass Header                     -->
  <!-- ──────────────────────────────────────────────────────── -->
  <header class="sticky top-0 z-40 px-4 sm:px-6 pt-3">
    <div
      use:liquidSheen
      class="lg-panel mx-auto max-w-6xl h-14 px-4 sm:px-5 rounded-full flex items-center justify-between gap-4"
    >
      <a href="/" class="flex items-center gap-2.5 no-underline whitespace-nowrap shrink-0">
        <BrandMark size={22} />
        <span class="text-sm sm:text-base font-semibold tracking-tight text-[var(--text-primary)]">
          Resonance
        </span>
      </a>

      <nav class="hidden md:flex items-center gap-7" aria-label="Landing primary">
        <a
          href="#deck"
          class="text-sm whitespace-nowrap no-underline text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors"
        >
          Deck
        </a>
        <a
          href="#features"
          class="text-sm whitespace-nowrap no-underline text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors"
        >
          Features
        </a>
        <a
          href="#trust"
          class="text-sm whitespace-nowrap no-underline text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors"
        >
          Trust
        </a>
        <a
          href="#setup"
          class="text-sm whitespace-nowrap no-underline text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors"
        >
          Setup
        </a>
      </nav>

      <div class="flex items-center gap-2 shrink-0">
        <Button
          size="sm"
          onclick={launchDemoPlayer}
          disabled={launchingDemo}
          class="hidden sm:inline-flex"
        >
          Open demo
        </Button>
        <Button
          variant="ghost"
          size="icon-sm"
          class="md:hidden"
          aria-expanded={menuOpen}
          aria-controls="landing-menu"
          aria-label={menuOpen ? 'Close menu' : 'Open menu'}
          onclick={() => (menuOpen = !menuOpen)}
        >
          {#if menuOpen}
            <X size={18} />
          {:else}
            <Menu size={18} />
          {/if}
        </Button>
      </div>
    </div>

    {#if menuOpen}
      <nav
        id="landing-menu"
        class="lg-panel md:hidden mx-auto max-w-6xl mt-2 p-3 rounded-2xl flex flex-col gap-1 animate-lg-pop"
        aria-label="Landing sections"
      >
        {#each [{ href: '#deck', label: 'Deck' }, { href: '#features', label: 'Features' }, { href: '#trust', label: 'Trust' }, { href: '#setup', label: 'Setup' }] as item (item.href)}
          <a
            href={item.href}
            onclick={() => (menuOpen = false)}
            class="px-3 py-2.5 rounded-xl text-sm no-underline text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[rgba(255,255,255,0.06)] transition-colors"
          >
            {item.label}
          </a>
        {/each}
        <Separator class="my-1.5" />
        <Button
          size="sm"
          class="w-full"
          onclick={() => {
            menuOpen = false;
            launchDemoPlayer();
          }}
        >
          Open demo player
        </Button>
      </nav>
    {/if}
  </header>

  <main class="relative z-10">
    <!-- ──────────────────────────────────────────────────────── -->
    <!--  Hero — Split copy + Interactive Chilpa Jewel-Case Deck  -->
    <!-- ──────────────────────────────────────────────────────── -->
    <section
      id="deck"
      class="mx-auto max-w-6xl px-5 sm:px-8 pt-12 sm:pt-20 pb-16 sm:pb-24"
    >
      <div class="grid gap-12 lg:grid-cols-[0.95fr_1.05fr] lg:items-center lg:gap-12">
        <div class="min-w-0">
          <p class="eyebrow mb-4 text-[var(--accent)] animate-fade-in stagger-1">
            Self-hosted music · Liquid glass interface
          </p>

          <h1
            class="landing-display heading-serif text-[var(--text-primary)] animate-fade-in stagger-2"
            style="text-wrap: balance;"
          >
            Your records, on a glass shelf.
          </h1>

          <p
            class="mt-6 max-w-[44ch] text-base leading-relaxed text-[var(--text-secondary)] animate-fade-in stagger-3"
          >
            Resonance connects to Navidrome, Gonic, or any Subsonic server with offline-first speed,
            hi-res original streams, and a tactile CD deck inspired by physical listening.
          </p>

          <div class="mt-8 flex flex-wrap items-center gap-3 animate-fade-in stagger-4">
            <Button size="lg" onclick={launchDemoPlayer} disabled={launchingDemo}>
              Open demo player
              <ArrowRight size={16} />
            </Button>
            <Button variant="glass" size="lg" href="/login">
              Connect server
            </Button>
          </div>

          <p class="mt-7 text-xs font-mono tracking-wide text-[var(--text-tertiary)] animate-fade-in stagger-5">
            {formatBadges()} · ReplayGain · Gapless · Local SQLite
          </p>
        </div>

        <!-- Interactive Chilpa Listening Deck -->
        <div class="animate-fade-in-up stagger-6 min-w-0">
          <div
            use:liquidSheen
            class="lg-panel rounded-[2rem] p-5 sm:p-7"
          >
            <div class="flex items-center justify-between gap-4 mb-5">
              <div class="min-w-0">
                <p class="text-xs font-mono uppercase tracking-[0.14em] text-[var(--text-tertiary)] truncate">
                  {activeAlbum.artist} · {activeAlbum.year}
                </p>
                <h2 class="text-xl sm:text-2xl font-medium heading-serif tracking-tight text-[var(--text-primary)] truncate">
                  {activeAlbum.title}
                </h2>
              </div>

              <div class="flex items-center gap-1.5 shrink-0">
                <Button
                  variant="glass"
                  size="icon-sm"
                  aria-label="Previous album"
                  onclick={() => stepDeck(-1)}
                >
                  <ChevronLeft size={16} />
                </Button>
                <Button
                  variant="glass"
                  size="icon-sm"
                  aria-label="Next album"
                  onclick={() => stepDeck(1)}
                >
                  <ChevronRight size={16} />
                </Button>
              </div>
            </div>

            <!-- Active jewel case + peeking optical compact disc -->
            <div class="flex flex-col sm:flex-row items-center gap-6 sm:gap-8 py-2">
              <div class="relative w-[13.5rem] h-[13.5rem] sm:w-[14.5rem] sm:h-[14.5rem] shrink-0">
                <!-- Optical spinning CD behind sleeve -->
                <div
                  class="lg-cd lg-cd-spinning absolute top-1/2 -right-7 -translate-y-1/2 w-[11.2rem] h-[11.2rem] hidden sm:block"
                  aria-hidden="true"
                ></div>

                <!-- Hinged glass jewel case -->
                <div class="lg-jewel relative z-10 w-full h-full rounded-[0.85rem] overflow-hidden">
                  <div class="lg-jewel-spine"></div>
                  <img
                    src={activeAlbum.cover}
                    alt={`${activeAlbum.title} by ${activeAlbum.artist}`}
                    class="w-full h-full object-cover scale-[1.04] transition-transform duration-500 ease-[cubic-bezier(0.16,1,0.3,1)]"
                  />
                </div>
              </div>

              <!-- Track preview & quick launch -->
              <div class="w-full min-w-0 flex-1 sm:pl-4">
                <div class="flex items-center justify-between text-xs font-mono text-[var(--text-tertiary)] mb-3 tabular-nums">
                  <span>{activeAlbum.format}</span>
                  <span>{activeAlbum.duration}</span>
                </div>

                <ul class="divide-y divide-[rgba(255,255,255,0.08)]">
                  {#each activeAlbum.tracks as track, i (track)}
                    <li class="flex items-center gap-3 py-2.5 text-sm">
                      <span class="font-mono text-xs text-[var(--text-tertiary)] tabular-nums w-5">
                        0{i + 1}
                      </span>
                      <span
                        class="truncate {i === 0 ? 'text-[var(--accent)] font-medium' : 'text-[var(--text-primary)]'}"
                      >
                        {track}
                      </span>
                    </li>
                  {/each}
                </ul>

                <div class="mt-4 flex items-center justify-between gap-3">
                  <Button size="sm" onclick={launchDemoPlayer} disabled={launchingDemo}>
                    <Play size={14} class="fill-current" />
                    Play on shelf
                  </Button>
                  <span class="hidden sm:inline-flex items-center gap-1.5 text-xs text-[var(--text-tertiary)]">
                    <Kbd>:</Kbd>
                    command bar
                  </span>
                </div>
              </div>
            </div>

            <Separator class="my-5" />

            <!-- Mini shelf selector strip using all 6 generated covers -->
            <div class="grid grid-cols-6 gap-2 sm:gap-2.5" role="tablist" aria-label="Featured records">
              {#each deckAlbums as album, idx (album.id)}
                <button
                  type="button"
                  role="tab"
                  aria-selected={idx === activeIndex}
                  aria-label={`${album.title} by ${album.artist}`}
                  onclick={() => (activeIndex = idx)}
                  class="group relative aspect-square rounded-lg overflow-hidden cursor-pointer transition-all duration-300 ease-[cubic-bezier(0.16,1,0.3,1)] focus-visible:outline-2 focus-visible:outline-[var(--accent)] {idx === activeIndex
                    ? 'ring-2 ring-[var(--accent)] -translate-y-1 shadow-[0_12px_24px_-8px_rgba(0,0,0,0.6)]'
                    : 'opacity-65 hover:opacity-100 hover:-translate-y-0.5'}"
                >
                  <img
                    src={album.cover}
                    alt=""
                    class="w-full h-full object-cover scale-[1.05]"
                  />
                </button>
              {/each}
            </div>
          </div>
        </div>
      </div>
    </section>

    <!-- ──────────────────────────────────────────────────────── -->
    <!--  Features — Open typography + lead glass panel           -->
    <!-- ──────────────────────────────────────────────────────── -->
    <section
      id="features"
      use:reveal
      class="mx-auto max-w-6xl px-5 sm:px-8 py-16 sm:py-24"
    >
      <div class="max-w-2xl mb-12">
        <p class="eyebrow mb-3 text-[var(--accent)]">Designed for focused listening</p>
        <h2 class="landing-h2 heading-serif text-[var(--text-primary)]" style="text-wrap: balance;">
          A player that stays fast and out of the way.
        </h2>
      </div>

      <Card class="p-7 sm:p-10 mb-12 rounded-[1.75rem]">
        <div class="flex flex-col md:flex-row md:items-end justify-between gap-6">
          <div class="max-w-2xl">
            <Disc3 size={22} class="text-[var(--accent)] mb-4" strokeWidth={1.6} />
            <h3 class="text-xl sm:text-2xl font-medium heading-serif text-[var(--text-primary)] mb-2.5">
              Chilpa-inspired workspace, tuned for the browser and desktop
            </h3>
            <p class="text-sm sm:text-base leading-relaxed text-[var(--text-secondary)]">
              Collapse the floating glass rail to icons, move the playback dock from bottom to top,
              flip through hinged CD jewel cases in the Shelf view, and let each cover softly wash
              the background in its own palette.
            </p>
          </div>
          <p class="text-xs font-mono text-[var(--text-tertiary)] shrink-0">
            SQLite cache · Keyboard-first · Adaptive glow
          </p>
        </div>
      </Card>

      <div class="grid gap-x-14 gap-y-10 sm:grid-cols-2">
        {#each features as f (f.title)}
          <div class="group flex flex-col gap-3">
            <f.icon
              size={20}
              strokeWidth={1.6}
              class="text-[var(--text-tertiary)] transition-colors group-hover:text-[var(--accent)]"
            />
            <h3 class="text-base font-semibold tracking-tight text-[var(--text-primary)]">
              {f.title}
            </h3>
            <p class="text-sm leading-relaxed text-[var(--text-secondary)] max-w-[52ch]">
              {f.body}
            </p>
          </div>
        {/each}
      </div>
    </section>

    <div class="mx-auto max-w-6xl px-5 sm:px-8">
      <Separator />
    </div>

    <!-- ──────────────────────────────────────────────────────── -->
    <!--  Trust & Privacy                                         -->
    <!-- ──────────────────────────────────────────────────────── -->
    <section
      id="trust"
      use:reveal
      class="mx-auto max-w-6xl px-5 sm:px-8 py-16 sm:py-24"
    >
      <div class="max-w-2xl mb-12">
        <p class="eyebrow mb-3 text-[var(--accent)]">Trust &amp; privacy</p>
        <h2 class="landing-h2 heading-serif text-[var(--text-primary)]" style="text-wrap: balance;">
          Your credentials and listening stay yours.
        </h2>
      </div>

      <div class="grid gap-x-14 gap-y-10 sm:grid-cols-2">
        {#each trust as t (t.title)}
          <div class="group flex flex-col gap-3">
            <t.icon
              size={20}
              strokeWidth={1.6}
              class="text-[var(--text-tertiary)] transition-colors group-hover:text-[var(--accent)]"
            />
            <h3 class="text-base font-semibold tracking-tight text-[var(--text-primary)]">
              {t.title}
            </h3>
            <p class="text-sm leading-relaxed text-[var(--text-secondary)] max-w-[52ch]">
              {t.body}
            </p>
          </div>
        {/each}
      </div>

      <div class="mt-12 pt-6 border-t border-[var(--border-subtle)] flex flex-wrap items-center gap-x-6 gap-y-2 text-xs font-mono text-[var(--text-tertiary)]">
        <span class="text-[var(--text-primary)]">Open standards</span>
        <span>Subsonic API</span>
        <span>OpenSubsonic</span>
        <span>Navidrome &amp; Gonic</span>
        <span>Self-hosted</span>
      </div>
    </section>

    <!-- ──────────────────────────────────────────────────────── -->
    <!--  Setup Steps — 3 single-elevation glass cards            -->
    <!-- ──────────────────────────────────────────────────────── -->
    <section
      id="setup"
      use:reveal
      class="mx-auto max-w-6xl px-5 sm:px-8 py-16 sm:py-24"
    >
      <div class="mb-12">
        <p class="eyebrow mb-3 text-[var(--accent)]">Getting started</p>
        <h2 class="landing-h2 heading-serif text-[var(--text-primary)]" style="text-wrap: balance;">
          Three steps, then just listen.
        </h2>
      </div>

      <div class="grid gap-5 md:grid-cols-3">
        {#each steps as step (step.n)}
          <Card class="p-6 sm:p-7 flex flex-col h-full">
            <span class="font-mono text-2xl font-medium text-[var(--accent)] tabular-nums mb-5">
              {step.n}
            </span>
            <h3 class="text-base font-semibold tracking-tight text-[var(--text-primary)] mb-2">
              {step.title}
            </h3>
            <p class="text-sm leading-relaxed text-[var(--text-secondary)]">
              {step.body}
            </p>
          </Card>
        {/each}
      </div>

      <div class="mt-8 flex flex-wrap items-center gap-x-6 gap-y-3 text-sm text-[var(--text-tertiary)]">
        <span class="inline-flex items-center gap-2">
          <Server size={15} strokeWidth={1.6} />
          Any Subsonic server
        </span>
        <span class="inline-flex items-center gap-2">
          <Headphones size={15} strokeWidth={1.6} />
          Bit-transparent originals
        </span>
        <span class="inline-flex items-center gap-2">
          <ListMusic size={15} strokeWidth={1.6} />
          Persistent playback queue
        </span>
      </div>
    </section>

    <!-- ──────────────────────────────────────────────────────── -->
    <!--  Closing CTA                                             -->
    <!-- ──────────────────────────────────────────────────────── -->
    <section
      use:reveal
      class="mx-auto max-w-6xl px-5 sm:px-8 py-16 sm:py-24 text-center"
    >
      <Card class="px-6 py-14 sm:py-18 rounded-[2rem]">
        <div class="flex justify-center mb-6">
          <BrandMark size={30} />
        </div>
        <h2 class="landing-h2 heading-serif text-[var(--text-primary)] mx-auto max-w-[16ch]" style="text-wrap: balance;">
          Open your own library.
        </h2>
        <p class="mt-4 text-sm sm:text-base text-[var(--text-secondary)] mx-auto max-w-[42ch]">
          Explore the interactive shelf right now or connect directly to your own server.
        </p>
        <div class="mt-8 flex flex-wrap justify-center gap-3">
          <Button size="lg" onclick={launchDemoPlayer} disabled={launchingDemo}>
            Open demo player
            <ArrowRight size={16} />
          </Button>
          <Button variant="glass" size="lg" href="/login">
            Sign in to server
          </Button>
        </div>
      </Card>
    </section>
  </main>

  <!-- ──────────────────────────────────────────────────────── -->
  <!--  Footer                                                  -->
  <!-- ──────────────────────────────────────────────────────── -->
  <footer class="relative z-10 border-t border-[var(--border-subtle)]">
    <div class="mx-auto max-w-6xl px-5 sm:px-8 py-10 flex flex-col sm:flex-row items-start sm:items-center justify-between gap-6">
      <div>
        <a href="/" class="inline-flex items-center gap-2 no-underline mb-1.5">
          <BrandMark size={18} />
          <span class="text-sm font-semibold tracking-tight text-[var(--text-primary)]">
            Resonance
          </span>
        </a>
        <p class="text-xs text-[var(--text-tertiary)]">
          Offline-first client for self-hosted music · MIT licensed
        </p>
      </div>
      <div class="flex flex-wrap items-center gap-6 text-sm">
        <a href="#deck" class="no-underline text-[var(--text-tertiary)] hover:text-[var(--text-primary)] transition-colors">
          Deck
        </a>
        <a href="#features" class="no-underline text-[var(--text-tertiary)] hover:text-[var(--text-primary)] transition-colors">
          Features
        </a>
        <a href="#trust" class="no-underline text-[var(--text-tertiary)] hover:text-[var(--text-primary)] transition-colors">
          Trust
        </a>
        <a href="/login" class="no-underline text-[var(--text-tertiary)] hover:text-[var(--text-primary)] transition-colors">
          Sign in
        </a>
      </div>
    </div>
  </footer>
</div>

<style>
  .landing-display {
    font-size: clamp(2.75rem, 6.2vw, 4.75rem);
    line-height: 1.03;
    letter-spacing: -0.025em;
  }

  .landing-h2 {
    font-size: clamp(2rem, 4.2vw, 3.25rem);
    line-height: 1.08;
    letter-spacing: -0.02em;
  }

  .eyebrow {
    text-transform: none;
    letter-spacing: 0.06em;
  }
</style>
