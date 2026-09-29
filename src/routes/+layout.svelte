<script lang="ts">
  import '../app.css';
  import { onMount } from 'svelte';
  import { goto, onNavigate } from '$app/navigation';
  import { page } from '$app/stores';
  import { player } from '$lib/stores/player.svelte';
  import { auth } from '$lib/stores/auth.svelte';
  import { HtmlAudioController, NativeAudioController } from '$lib/stores/audio_controller';
  import { syncProgress } from '$lib/stores/sync-progress.svelte';
  import NowPlaying from '$lib/components/Player/NowPlaying.svelte';
  import FullPlayer from '$lib/components/Player/FullPlayer.svelte';
  import Sidebar from '$lib/components/Common/Sidebar.svelte';
  import BottomNav from '$lib/components/Common/BottomNav.svelte';
  import ToastContainer from '$lib/components/Common/ToastContainer.svelte';
  import SyncProgressBar from '$lib/components/Common/SyncProgressBar.svelte';
  import { initKeyboardShortcuts } from '$lib/services/keyboardShortcuts';
  import { migrateLegacyKeys } from '$lib/services/prefs';
  import { listen } from '@tauri-apps/api/event';

  migrateLegacyKeys();

  let { children } = $props();
  let audioRef: HTMLAudioElement;
  let showFullPlayer = $state(false);
  let isMobile = $state(false);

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
      void document.startViewTransition(async () => {
        resolve();
        await navigation.complete;
      });
    });
  });

  $effect(() => {
    if (auth.isInitialized && !auth.isAuthenticated && !isLoginPage && !isPublicPage) {
      goto('/login');
    }
  });

  onMount(async () => {
    const initPromise = auth.init();
    const timeoutPromise = new Promise<void>((resolve) => setTimeout(resolve, 3000));
    await Promise.race([initPromise, timeoutPromise]);
  });

  onMount(() => {
    isMobile = /iPhone|iPad|iPod|Android/i.test(navigator.userAgent) || window.innerWidth < 768;
    if (isMobile) {
      player.init(new NativeAudioController());
    } else {
      player.init(new HtmlAudioController(audioRef));
    }
    const cleanupShortcuts = initKeyboardShortcuts();

    let unlistenCleanup: (() => void) | null = null;
    try {
      const unlistenPromise = listen<string>('sync-progress', (event) => {
        if (syncProgress.isSyncing) {
          const msg = event.payload;
          const match = msg.match(/(\d+)%/);
          if (match) {
            syncProgress.updateProgress(parseInt(match[1]!, 10));
          }
        }
      });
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
  {#if auth.isAuthenticated && !isLoginPage && !isMobile}
    <Sidebar />
  {/if}

  <main
    id="main-content"
    class="flex-1 min-h-0 overflow-y-auto scroll-smooth overscroll-none"
    style={player.currentTrack
      ? isMobile
        ? 'padding-bottom: calc(11rem + env(safe-area-inset-bottom, 0px));'
        : 'padding-bottom: 5rem;'
      : isMobile && auth.isAuthenticated && !isLoginPage
        ? 'padding-bottom: calc(5.5rem + env(safe-area-inset-bottom, 0px));'
        : ''}
  >
    {@render children()}
  </main>
</div>

{#if auth.isAuthenticated && !isLoginPage}
  {#if isMobile}
    <BottomNav />
  {/if}

  <button
    onclick={() => (showFullPlayer = true)}
    onkeydown={(e) => {
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        showFullPlayer = true;
      }
    }}
    class="cursor-pointer w-full text-left"
    aria-label="Open full player"
  >
    <NowPlaying {isMobile} />
  </button>
{/if}

{#if showFullPlayer}
  <FullPlayer onClose={() => (showFullPlayer = false)} {isMobile} />
{/if}
