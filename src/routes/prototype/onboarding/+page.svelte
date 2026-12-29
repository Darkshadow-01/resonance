<script lang="ts">
  /**
   * PROTOTYPE ONLY — /prototype/onboarding
   *
   * Question: "What should Premium onboarding look and feel like on Resonance desktop?"
   *
   * Three structurally different variants, switchable via ?variant=A|B|C (floating
   * bottom bar or ←/→ keys). All state is in-memory mock data: no persistence, no
   * network, no Tauri invoke. Reload resets everything. Delete this folder after
   * a direction is picked.
   */
  import { onDestroy } from 'svelte';
  import { page } from '$app/stores';
  import { goto } from '$app/navigation';
  import { dev } from '$app/environment';
  import { auth } from '$lib/stores/auth.svelte';
  import { OnboardingPrototypeState } from './prototypeState.svelte';
  import VariantAStage from './VariantAStage.svelte';
  import VariantBWorkbench from './VariantBWorkbench.svelte';
  import VariantCEditorial from './VariantCEditorial.svelte';
  import PrototypeSwitcher from './PrototypeSwitcher.svelte';
  import PrototypeStatePanel from './PrototypeStatePanel.svelte';

  const VARIANTS = [
    { key: 'A', name: 'Cinematic stage' },
    { key: 'B', name: 'Workbench' },
    { key: 'C', name: 'Editorial split' },
  ];

  const state = new OnboardingPrototypeState();

  // PROTOTYPE ONLY: the root layout redirects unauthenticated routes to /login
  // and renders the app shell once authenticated. Keeping its init promise
  // pending (never persisted) leaves the guard dormant and the shell hidden, so
  // this throwaway route is reachable full-screen straight from `npm run dev`.
  // Restored on leave so the real auth flow runs normally afterwards.
  let patchedInit = false;
  let originalInit: typeof auth.init | null = null;
  if (typeof window !== 'undefined' && !auth.isAuthenticated) {
    originalInit = auth.init;
    auth.init = async () => {};
    auth.isInitialized = false;
    patchedInit = true;
  }

  let variant = $derived.by<'A' | 'B' | 'C'>(() => {
    const raw = $page.url.searchParams.get('variant')?.toUpperCase();
    return raw === 'B' || raw === 'C' ? raw : 'A';
  });

  function setVariant(key: string) {
    const url = new URL($page.url);
    url.searchParams.set('variant', key);
    void goto(url, { replaceState: true, noScroll: true, keepFocus: true });
  }

  onDestroy(() => {
    state.destroy();
    if (patchedInit && originalInit) {
      auth.init = originalInit;
      void auth.init();
    }
  });
</script>

<svelte:head>
  <title>PROTOTYPE · Premium onboarding — Resonance</title>
</svelte:head>

<div class="fixed inset-0 z-[150] flex" style="background: var(--bg); color: var(--text-primary);">
  <div class="min-w-0 flex-1 overflow-y-auto">
    {#if variant === 'A'}
      <VariantAStage {state} />
    {:else if variant === 'B'}
      <VariantBWorkbench {state} />
    {:else}
      <VariantCEditorial {state} />
    {/if}
  </div>
  <PrototypeStatePanel {state} {variant} />
</div>

{#if dev}
  <PrototypeSwitcher variants={VARIANTS} current={variant} onchange={setVariant} />
{/if}
