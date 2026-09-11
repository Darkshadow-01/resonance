<script lang="ts">
  import '../app.css';
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { page } from '$app/stores';
  import { player } from '$lib/stores/player.svelte';
  import { auth } from '$lib/stores/auth.svelte';
  import { HtmlAudioController, NativeAudioController } from '$lib/stores/audio_controller';
  import { syncProgress } from '$lib/stores/sync-progress.svelte';
  import NowPlaying from '$lib/components/Player/NowPlaying.svelte';
  import FullPlayer from '$lib/components/Player/FullPlayer.svelte';
  import Sidebar from '$lib/components/Common/Sidebar.svelte';
  import ToastContainer from '$lib/components/Common/ToastContainer.svelte';
  import SyncProgressBar from '$lib/components/Common/SyncProgressBar.svelte';
  import { initKeyboardShortcuts } from '$lib/services/keyboardShortcuts';
  import { listen } from '@tauri-apps/api/event';

  let { children } = $props();
  let audioRef: HTMLAudioElement;
  let showFullPlayer = $state(false);

  const isLoginPage = $derived($page.url.pathname === '/login');

  $effect(() => {
    if (auth.isInitialized && !auth.isAuthenticated && !isLoginPage) {
      goto('/login');
    }
  });

  onMount(async () => {
    await auth.init();
  });

  onMount(() => {
    const isMobile = /iPhone|iPad|iPod|Android/i.test(navigator.userAgent);
    if (isMobile) {
      player.init(new NativeAudioController());
    } else {
      player.init(new HtmlAudioController(audioRef));
    }
    const cleanupShortcuts = initKeyboardShortcuts();

    const unlistenPromise = listen<string>('sync-progress', (event) => {
      if (syncProgress.isSyncing) {
        const msg = event.payload;
        const match = msg.match(/(\d+)%/);
        if (match) {
          syncProgress.updateProgress(parseInt(match[1]!, 10));
        }
      }
    });

    return () => {
      cleanupShortcuts();
      unlistenPromise.then((unlisten) => unlisten());
    };
  });
</script>

<audio bind:this={audioRef}></audio>

<ToastContainer />
<SyncProgressBar />

<div class="flex h-screen" style="background: var(--bg); color: var(--text-primary);">
  {#if auth.isAuthenticated && !isLoginPage}
    <Sidebar />
  {/if}

  <main class="flex-1 min-h-0 overflow-y-auto {player.currentTrack ? 'pb-20' : ''}">
    {@render children()}
  </main>
</div>

{#if auth.isAuthenticated}
  <button
    type="button"
    onclick={() => (showFullPlayer = true)}
    class="w-full text-left border-0 bg-transparent p-0 cursor-pointer"
  >
    <NowPlaying />
  </button>
{/if}

{#if showFullPlayer}
  <FullPlayer onClose={() => (showFullPlayer = false)} />
{/if}
