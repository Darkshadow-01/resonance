<script lang="ts">
  import '../app.css';
  import { onMount } from 'svelte';
  import { goto, onNavigate } from '$app/navigation';
  import { page } from '$app/stores';
  import { player } from '$lib/stores/player.svelte';
  import { auth } from '$lib/stores/auth.svelte';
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
  import { initKeyboardShortcuts } from '$lib/services/keyboardShortcuts';
  import { installGlobalErrorHandlers } from '$lib/services/errorLog';
  import { applyTransparencyPreference, migrateLegacyKeys } from '$lib/services/prefs';
  import { applyAccentPreference } from '$lib/services/accent';
  import { flushScrobbles } from '$lib/services/scrobble';
  import { flushOfflineMutations } from '$lib/services/offline-outbox';
  import { applySyncProgress, onSyncProgress } from '$lib/services/sync';
  import { markInteractive, recordEngineStartFailure } from '$lib/services/metrics';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { viewport } from '$lib/navigation/viewport.svelte';
  import { openNowPlaying } from '$lib/navigation/full_player';
  import { installWebTauriShim } from '$lib/tauri-web-shim';

  installWebTauriShim();
  migrateLegacyKeys();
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
  // One media query (≤767px) drives both the shell and the controller; the
  // store reacts to resize in either direction.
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
  // `/` is public: signed-out visitors get the landing page, not a redirect.
  const isPublicPage = $derived($page.url.pathname === '/');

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
    if (auth.isInitialized && !auth.isAuthenticated && !isLoginPage && !isPublicPage) {
      goto('/login');
    }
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

  // Controller follows the viewport: native plugin on mobile, the native Rust
  // **engine** on desktop — falling back to the `<audio>` element when the engine
  // cannot open a device — init once auth has pushed the active server id to the
  // backend (restoreQueue would otherwise read the previous server's queue during
  // the auth.init() race) AND the media query is known, then swap on every
  // crossing of 768px in either direction (continuity lives in
  // player.setController). `controllerViewport` is the plain — non-reactive —
  // re-entrancy guard: the effect only acts when the viewport kind actually
  // changes, which also matters because the engine path below is asynchronous.
  let controllerViewport: 'mobile' | 'desktop' | null = null;
  let controllerSeq = 0;
  let playerBound = false;
  $effect(() => {
    if (!auth.isInitialized || !viewport.isReady) return;
    const kind = isMobile ? 'mobile' : 'desktop';
    if (kind === controllerViewport) return;
    controllerViewport = kind;
    const seq = ++controllerSeq;

    const bind = (controller: AudioController) => {
      // A crossing that superseded this one owns the player now: the controller
      // prepared here never went live, so it must not keep a device either.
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

    if (kind === 'mobile') {
      bind(new NativeAudioController());
      return;
    }

    // Desktop: the native engine first, the element only if it will not start.
    // `start()` is the one thing that can tell us the device is unusable, and a
    // rejection here is exactly what this fallback is made of — an engine that
    // played silence would be worse than the browser player it replaced, which
    // is the failure mode the engine was built to return rather than hide.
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
          // The engine refused to open a device; count it. This is the one number
          // that tells us whether the buffered browser fallback is a rare safety
          // net or a daily reality (it decides if a streaming loopback server is
          // worth building — see docs/operations).
          recordEngineStartFailure();
        }
        // A failed `start()` already released its own subscriptions (the
        // controller does that before throwing); disposing here is the same rule
        // the superseded path follows — a controller that never went live must
        // not be holding anything.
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
      viewport.destroy();
      downloads.destroy();
      unlistenCleanup?.();
    };
  });
</script>

<audio bind:this={audioRef} aria-hidden="true" tabindex="-1"></audio>

<ToastContainer />
<SyncProgressBar />

<a
  href="#main-content"
  class="sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-[999] focus:px-4 focus:py-2 focus:rounded-lg focus:font-medium focus:text-sm btn-primary"
>
  Skip to content
</a>

<div
  class="flex h-screen overflow-hidden"
  style="background: var(--bg); color: var(--text-primary);"
>
  {#if auth.isAuthenticated && !isLoginPage && isDesktop}
    <Sidebar />
  {/if}

  <div class="flex-1 min-w-0 min-h-0 flex flex-col relative">
    {#if auth.isAuthenticated && !isLoginPage && isTablet}
      <TopNav />
    {/if}

    <main
      id="main-content"
      class="flex-1 min-w-0 overflow-y-auto overflow-x-hidden scroll-smooth overscroll-none"
      style={player.currentTrack
        ? isMobile
          ? 'padding-bottom: calc(8.5rem + env(safe-area-inset-bottom, 0));'
          : 'padding-bottom: 6.5rem;'
        : isMobile && auth.isAuthenticated && !isLoginPage
          ? 'padding-bottom: calc(3.5rem + env(safe-area-inset-bottom, 0));'
          : ''}
    >
      {@render children()}

      <!-- The doc's closing frame: a hairline, the wordmark, the link columns.
           It lives inside the scroller, at the end of the content — on a phone
           it is where the wordmark is, because the tab bar has no room for
           one. -->
      {#if auth.isAuthenticated && !isLoginPage}
        <div class="px-4 sm:px-10 pb-8">
          <AppFooter />
        </div>
      {/if}
    </main>

    {#if auth.isAuthenticated && !isLoginPage && !isMobile}
      <div
        class="pointer-events-none absolute bottom-4 left-0 right-0 z-40 px-4 sm:px-8 flex justify-center"
      >
        <NowPlaying {isMobile} onExpand={(trigger) => openNowPlaying(trigger)} />
      </div>
    {/if}
  </div>

  {#if auth.isAuthenticated && !isLoginPage && (isDesktop || isTablet)}
    <CompanionStage {isTablet} />
  {/if}
</div>

{#if auth.isAuthenticated && !isLoginPage && isMobile}
  <BottomNav />

  <!-- Non-interactive container: NowPlaying owns a dedicated expand control,
       so no interactive element is nested inside another one and transport
       controls need no stopPropagation guards. Pushing /now-playing mounts
       FullPlayer, and focus returns to this trigger on close. -->
  <div class="w-full">
    <NowPlaying {isMobile} onExpand={(trigger) => openNowPlaying(trigger)} />
  </div>
{/if}
