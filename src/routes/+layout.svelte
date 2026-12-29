<script lang="ts">
  import '../app.css';
  import { onMount } from 'svelte';
  import { goto, onNavigate } from '$app/navigation';
  import { page } from '$app/stores';
  import { player } from '$lib/stores/player.svelte';
  import { auth } from '$lib/stores/auth.svelte';
  import { connectivity } from '$lib/stores/connectivity.svelte';
  import { acoustic } from '$lib/stores/acoustic.svelte';
  import { capabilities } from '$lib/stores/capabilities.svelte';
  import {
    HtmlAudioController,
    NativeAudioController,
    RustAudioController,
    type AudioController,
  } from '$lib/stores/audio_controller';
  import { toast } from '$lib/stores/toast.svelte';
  import { updater } from '$lib/stores/updater.svelte';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import NowPlaying from '$lib/components/Player/NowPlaying.svelte';
  import CompanionStage from '$lib/components/Player/CompanionStage.svelte';
  import Sidebar from '$lib/components/Common/Sidebar.svelte';
  import TopNav from '$lib/components/Common/TopNav.svelte';
  import BottomNav from '$lib/components/Common/BottomNav.svelte';
  import ToastContainer from '$lib/components/Common/ToastContainer.svelte';
  import AppFooter from '$lib/components/Common/AppFooter.svelte';
  import SyncProgressBar from '$lib/components/Common/SyncProgressBar.svelte';
  import AmbientBackdrop from '$lib/components/Common/AmbientBackdrop.svelte';
  import { layoutPrefs } from '$lib/stores/layout.svelte';
  import { initKeyboardShortcuts } from '$lib/services/keyboardShortcuts';
  import { installGlobalErrorHandlers } from '$lib/services/errorLog';
  import { applyTransparencyPreference, migrateLegacyKeys } from '$lib/services/prefs';
  import {
    getOnboardingState,
    consumeTourPending,
    ONBOARDING_TOUR_EVENT,
  } from '$lib/services/onboarding';
  import { tour } from '$lib/stores/tour.svelte';
  import GuidedTour from '$lib/components/Tour/GuidedTour.svelte';
  import { applyAccentPreference } from '$lib/services/accent';
  import { flushScrobbles } from '$lib/services/scrobble';
  import { flushOfflineMutations } from '$lib/services/offline-outbox';
  import { applySyncProgress, onSyncProgress, runSync } from '$lib/services/sync';
  import {
    markInteractive,
    recordEngineStartFailure,
    sampleScrollActivity,
  } from '$lib/services/metrics';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { viewport } from '$lib/navigation/viewport.svelte';
  import { isMobileOs } from '$lib/navigation/platform';
  import { openNowPlaying } from '$lib/navigation/full_player';
  import { installWebTauriShim } from '$lib/tauri-web-shim';
  import { WifiOff } from '@lucide/svelte';

  installWebTauriShim();
  migrateLegacyKeys();
  layoutPrefs.hydrate();
  // ADR-0008 — reflect the "Reduce transparency" opt-out onto
  // `<html data-transparency>` before first paint of any glass surface, so the
  // tier never flashes frosted on a reload where the user opted out.
  applyTransparencyPreference();
  // DESIGN.md §9.1 — write the stored accent preset onto `<html>` as custom
  // properties, for the same reason and at the same point: before any surface
  // paints, so a non-default preset never flashes amber on load.
  applyAccentPreference();
  // Ticket 23F: global unhandledrejection/error handlers — installed here
  // because the root layout's script is the earliest client-side code that
  // can import modules (before onMount/effects). Idempotent + SSR-guarded.
  installGlobalErrorHandlers();

  let { children } = $props();
  let audioRef: HTMLAudioElement;
  // Viewport tiers (≤767px mobile, 768–1099px tablet, ≥1100px desktop) drive
  // UI shell chrome only. Audio controller selection follows OS identity below.
  let isMobile = $derived(viewport.isMobile);
  // The design's three shells: a bottom tab bar, a top nav bar, and a left
  // rail. The tablet tier keeps the content full width, so its nav sits in
  // the top edge instead of taking a column.
  let isTablet = $derived(viewport.isTablet);
  // The desktop rail. The tablet tier gets the top nav instead: a 248px rail
  // would eat a quarter of an 834px window, which is what the design's
  // tablet frame does not do.
  let isDesktop = $derived(!isMobile && !isTablet);

  const isLoginPage = $derived($page.url.pathname === '/login');
  const isOnboardingPage = $derived($page.url.pathname === '/onboarding');
  // `/` is public: signed-out visitors get the landing page, not a redirect.
  // `/onboarding` is public so a fresh launch can show setup before login.
  const isPublicPage = $derived($page.url.pathname === '/' || isOnboardingPage);
  const isAppPage = $derived(!isLoginPage && !isOnboardingPage);

  // Page transition: native view transition, fade + 6px slide (see app.css).
  onNavigate((navigation) => {
    if (
      typeof document === 'undefined' ||
      !('startViewTransition' in document) ||
      window.matchMedia('(prefers-reduced-motion: reduce)').matches
    ) {
      return;
    }
    return new Promise<void>((resolve) => {
      try {
        const transition = document.startViewTransition(async () => {
          resolve();
          await navigation.complete;
        });
        // A rejected/skipped transition must never abort the navigation.
        void transition.finished.catch(() => {});
      } catch {
        resolve();
      }
    });
  });

  $effect(() => {
    if (!auth.isInitialized || isLoginPage || isOnboardingPage) return;
    const onboarding = getOnboardingState();
    const onboardingDone = onboarding.status !== 'pending';
    const onboardingInProgress = onboarding.step !== 'welcome' || onboarding.path !== null;
    // Fresh launch (no session) or a relaunch mid-flow resumes onboarding.
    if (!onboardingDone && (!auth.isAuthenticated || onboardingInProgress)) {
      goto('/onboarding');
      return;
    }
    if (!auth.isAuthenticated && !isPublicPage) goto('/login');
  });

  // Ticket 15: onboarding completion queues the guided tour; start it once the
  // authenticated app shell is on screen (also covers a reload with the flag).
  let tourRequested = $state(0);
  $effect(() => {
    const requested = tourRequested;
    if (!auth.isInitialized || !auth.isAuthenticated || !isAppPage) return;
    if (requested > 0) tourRequested = 0;
    if (consumeTourPending() || requested > 0) tour.replay();
  });

  // Discover OpenSubsonic capabilities once per active server; reset on logout/switch.
  $effect(() => {
    if (auth.isAuthenticated && auth.serverUrl) {
      void capabilities.load();
    } else {
      capabilities.reset();
    }
  });

  onMount(async () => {
    connectivity.init();
    const initPromise = auth.init();
    const timeoutPromise = new Promise<void>((resolve) => setTimeout(resolve, 3000));
    await Promise.race([initPromise, timeoutPromise]);
    // Retry any scrobbles queued while the app was closed.
    void flushScrobbles();
    // Apply saved EQ bands and preamp headroom before playback begins.
    void acoustic.load();
    // One opt-out update check per launch (desktop only). The toast is the
    // prompt; Settings → About owns the install and the persisted toggle.
    if (updater.checkOnStartup) {
      void updater.check().then((found) => {
        if (found && updater.available) {
          toast.showToast({
            type: 'info',
            title: 'Update available',
            message: `Resonance v${updater.available.version} is ready — install it from Settings → About.`,
            timeout: 0,
          });
        }
      });
    }
  });

  // Replay durable outbox rows (offline star/playlist mutations) once the
  // active server is known — at startup and after a mid-session login.
  let outboxFlushed = false;
  $effect(() => {
    if (!auth.isAuthenticated) {
      outboxFlushed = false;
      return;
    }
    if (outboxFlushed || !auth.isInitialized) return;
    outboxFlushed = true;
    void flushOfflineMutations();
  });

  // Download state is needed globally for offline availability and play/queue
  // gating, not only on the Downloads page.
  $effect(() => {
    if (auth.isInitialized && auth.isAuthenticated) {
      void downloads.init();
    }
  });

  // Reconnect: replay the outbox and scrobbles, then reconcile the synced
  // catalog with a delta sync. Stays quiet while offline.
  let offlineWhileSignedIn = false;
  let reconnecting = false;
  $effect(() => {
    const online = connectivity.online;
    if (!auth.isInitialized || !auth.isAuthenticated) {
      offlineWhileSignedIn = !online;
      return;
    }
    if (!online) {
      offlineWhileSignedIn = true;
      return;
    }
    if (!offlineWhileSignedIn || reconnecting) return;
    offlineWhileSignedIn = false;
    reconnecting = true;
    void (async () => {
      try {
        await flushOfflineMutations();
        await flushScrobbles();
        await runSync();
      } finally {
        reconnecting = false;
      }
    })();
  });

  // Controller follows host platform identity, NEVER viewport width:
  // - Android / iOS → `NativeAudioController` (`tauri-plugin-native-audio`, per ADR-0006)
  // - Desktop (Linux / macOS / Windows, including narrow <768px windows) →
  //   `RustAudioController`, falling back to `HtmlAudioController` only if
  //   `start()` fails to open an audio device.
  // Wait for `auth.isInitialized` so `restoreQueue` reads the active server's queue.
  let controllerTarget: 'native' | 'engine' | null = null;
  let controllerSeq = 0;
  let playerBound = false;
  $effect(() => {
    if (!auth.isInitialized) return;
    const target: 'native' | 'engine' = isMobileOs() ? 'native' : 'engine';
    if (target === controllerTarget) return;
    controllerTarget = target;
    const seq = ++controllerSeq;

    const bind = (controller: AudioController) => {
      if (seq !== controllerSeq) {
        controller.dispose?.();
        return;
      }
      if (playerBound) player.setController(controller);
      else {
        player.init(controller);
        playerBound = true;
      }
    };

    if (target === 'native') {
      bind(new NativeAudioController());
      return;
    }

    // Desktop (all viewport sizes): native Rust engine first, <audio> fallback on failure.
    const engine = new RustAudioController();
    void engine.start().then(
      () => bind(engine),
      (error) => {
        if (seq !== controllerSeq) {
          engine.dispose?.();
          return;
        }
        const isWebShim = typeof window !== 'undefined' && '__RESONANCE_WEB_SHIM__' in window;
        if (!isWebShim) {
          console.warn('Native audio engine could not start:', sanitizeErrorMessage(error));
          recordEngineStartFailure();
        }
        engine.dispose();
        if (!isWebShim) {
          toast.showToast({
            type: 'warning',
            title: 'Audio engine unavailable',
            message: 'Playing through the browser player instead.',
          });
        }
        bind(new HtmlAudioController(audioRef));
      },
    );
  });

  onMount(() => {
    // Ticket 40 — cold start → interactive: the shell has mounted and this
    // layout's effects are about to run. First call wins (metrics keeps it).
    markInteractive();
    // Re-reads the query + attaches the change listener (idempotent).
    viewport.init();
    const cleanupShortcuts = initKeyboardShortcuts();
    const onTourRequested = () => {
      tourRequested += 1;
      if (auth.isAuthenticated) consumeTourPending();
    };
    window.addEventListener(ONBOARDING_TOUR_EVENT, onTourRequested);
    // Ticket 15: the global download-progress listener lives here, so active
    // downloads keep ticking while the user navigates away from /downloads
    // (startProgress is idempotent — the downloads page may call it too).
    void downloads.startProgress();

    let unlistenCleanup: (() => void) | null = null;
    try {
      // Structured payload — no string parsing. applySyncProgress only ticks
      // in-progress phases: terminal complete/error events stay with runSync's
      // completeSync/failSync, so completion never fires twice.
      const unlistenPromise = onSyncProgress(applySyncProgress);
      unlistenPromise
        .then((unlisten) => {
          unlistenCleanup = unlisten;
        })
        .catch(() => {});
    } catch {
      // Tauri API not available in browser context
    }

    return () => {
      cleanupShortcuts();
      window.removeEventListener(ONBOARDING_TOUR_EVENT, onTourRequested);
      viewport.destroy();
      connectivity.destroy();
      downloads.destroy();
      unlistenCleanup?.();
    };
  });
</script>

<audio bind:this={audioRef} aria-hidden="true" tabindex="-1"></audio>

<ToastContainer />
{#if auth.isAuthenticated && isAppPage}
  <GuidedTour />
{/if}
{#if !isOnboardingPage}
  <SyncProgressBar />
{/if}

{#if !connectivity.online}
  <div
    role="status"
    aria-live="polite"
    class="fixed top-2 left-1/2 -translate-x-1/2 z-[950] flex items-center gap-1.5 rounded-full px-3 py-1 text-xs font-medium shadow-lg pointer-events-none"
    style="background: var(--color-surface-2); color: var(--text-primary); border: 1px solid var(--border);"
  >
    <WifiOff size={13} aria-hidden="true" />
    Offline
  </div>
{/if}

<a
  href="#main-content"
  class="sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-[999] focus:px-4 focus:py-2 focus:rounded-lg focus:font-medium focus:text-sm btn-primary"
>
  Skip to content
</a>

<div
  class="relative flex h-screen overflow-hidden"
  style="background: var(--bg); color: var(--text-primary);"
>
  <AmbientBackdrop />

  {#if auth.isAuthenticated && isAppPage && isDesktop}
    <Sidebar />
  {/if}

  <div class="relative z-10 flex-1 min-w-0 min-h-0 flex flex-col">
    {#if auth.isAuthenticated && isAppPage && isTablet}
      <TopNav />
    {/if}

    {#if auth.isAuthenticated && isAppPage && !isMobile && layoutPrefs.dockPosition === 'top'}
      <div
        class="pointer-events-none absolute top-3 left-0 right-0 z-40 px-4 sm:px-8 flex justify-center animate-lg-pop"
      >
        <NowPlaying
          {isMobile}
          dockPosition="top"
          onExpand={(trigger) => openNowPlaying(trigger)}
        />
      </div>
    {/if}

    <main
      id="main-content"
      class="flex-1 min-w-0 overflow-y-auto overflow-x-hidden scroll-smooth overscroll-none"
      onscroll={sampleScrollActivity}
      style={player.currentTrack
        ? isMobile
          ? 'padding-bottom: calc(9rem + env(safe-area-inset-bottom, 0));'
          : layoutPrefs.dockPosition === 'top'
            ? 'padding-top: 5.5rem; padding-bottom: 2rem;'
            : 'padding-bottom: 6.75rem;'
        : isMobile && auth.isAuthenticated && isAppPage
          ? 'padding-bottom: calc(4.75rem + env(safe-area-inset-bottom, 0));'
          : ''}
    >
      {@render children()}

      <!-- The doc's closing frame: a hairline, the wordmark, the link columns.
           It lives inside the scroller, at the end of the content — on a phone
           it is where the wordmark is, because the tab bar has no room for
           one. -->
      {#if auth.isAuthenticated && isAppPage}
        <div class="px-4 sm:px-10 pb-8">
          <AppFooter />
        </div>
      {/if}
    </main>

    {#if auth.isAuthenticated && isAppPage && !isMobile && layoutPrefs.dockPosition === 'bottom'}
      <div
        class="pointer-events-none absolute bottom-4 left-0 right-0 z-40 px-4 sm:px-8 flex justify-center"
      >
        <NowPlaying
          {isMobile}
          dockPosition="bottom"
          onExpand={(trigger) => openNowPlaying(trigger)}
        />
      </div>
    {/if}
  </div>

  {#if auth.isAuthenticated && isAppPage && (isDesktop || isTablet)}
    <CompanionStage {isTablet} />
  {/if}
</div>

{#if auth.isAuthenticated && isAppPage && isMobile}
  <BottomNav />

  <!-- Non-interactive container: NowPlaying owns a dedicated expand control,
       so no interactive element is nested inside another one and transport
       controls need no stopPropagation guards. Pushing /now-playing mounts
       FullPlayer, and focus returns to this trigger on close. -->
  <div class="w-full">
    <NowPlaying {isMobile} onExpand={(trigger) => openNowPlaying(trigger)} />
  </div>
{/if}
