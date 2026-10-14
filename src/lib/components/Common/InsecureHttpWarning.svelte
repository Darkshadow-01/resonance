<script lang="ts">
  import { tick } from 'svelte';
  import { goto } from '$app/navigation';
  import { ShieldAlert, X } from '@lucide/svelte';
  import { auth } from '$lib/stores/auth.svelte';

  /**
   * Persistent cleartext-HTTP security indicator (P0-4).
   *
   * Renders ONLY while the active server connection is insecure
   * (`auth.isInsecureConnection`), so an HTTPS session has zero visual change.
   *
   * Accessibility contract:
   * - visible at rest (never hover-only) — it is a security signal;
   * - a `role="status"` live region announces it when it appears;
   * - the trigger's accessible name states the risk in plain words and starts
   *   with the visible label (WCAG 2.5.3 label-in-name);
   * - activating it opens an explanation panel (aria-expanded/aria-controls,
   *   focus moves into the panel, Escape/Close returns focus to the trigger)
   *   with an explicit "reconnect over HTTPS" action.
   */
  let { variant = 'sidebar' }: { variant?: 'sidebar' | 'dock' } = $props();

  const STATUS = 'Insecure connection: this server connection is not encrypted (HTTP).';
  const TITLE =
    'Connection to this server is not encrypted (HTTP). Open explanation and HTTPS options.';
  const RISK =
    'Connection to this server is not encrypted (HTTP). Anyone on this network can read your sign-in key, library requests, and listening activity in transit. This warning stays visible for every session while you stay on HTTP. If you acknowledged this cleartext connection at login, that acknowledgement can be withdrawn in Settings → Security.';
  /** Completes the trigger's accessible name after its visible label. */
  const NAME_TAIL =
    '— connection to this server is not encrypted. Open explanation and HTTPS options.';

  const panelId = $derived(`insecure-http-panel-${variant}`);
  const titleId = $derived(`insecure-http-title-${variant}`);
  const descId = $derived(`insecure-http-desc-${variant}`);

  let open = $state(false);
  let busy = $state(false);
  let triggerEl: HTMLElement | undefined = $state();
  let panelEl: HTMLElement | undefined = $state();

  /** The dock panel sits above the pill; the sidebar panel flows below it. */
  const panelWidth = $derived(
    variant === 'sidebar' ? 'width: 100%;' : 'width: min(20rem, calc(100vw - 1.5rem));',
  );

  /** Live-region text: empty while the connection is secure. */
  const statusText = $derived(auth.isInsecureConnection ? STATUS : '');

  async function toggle(): Promise<void> {
    if (open) {
      close();
      return;
    }
    open = true;
    await tick();
    // Focus lands inside the panel so keyboard/SR users reach the explanation
    // and its action directly (the trigger sits visually below it in the dock).
    panelEl?.focus();
  }

  function close(): void {
    if (!open) return;
    open = false;
    triggerEl?.focus();
  }

  // Escape closes from wherever focus is (trigger or panel). A document-level
  // listener keeps the keydown off static wrapper elements (a11y) and works
  // even when focus has moved into the panel.
  $effect(() => {
    if (!open) return;
    const onKeydown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        close();
      }
    };
    document.addEventListener('keydown', onKeydown);
    return () => document.removeEventListener('keydown', onKeydown);
  });

  /**
   * The "reconnect over HTTPS" action: sign out of this server (its saved
   * credentials leave the keychain) and land on the login screen, where the
   * default path is HTTPS. Deliberately explicit — the user asked for it.
   */
  async function reconnectSecurely(): Promise<void> {
    if (busy) return;
    busy = true;
    open = false;
    try {
      await auth.logout();
    } catch {
      // logout() clears the in-memory session even when the keychain write
      // fails; the layout routes signed-out users to /login either way.
    }
    try {
      await goto('/login');
    } finally {
      busy = false;
    }
  }
</script>

{#snippet trigger(cls: string)}
  <button
    bind:this={triggerEl}
    type="button"
    class={cls}
    style="background: var(--accent-muted); border: var(--border-w) solid var(--accent); color: var(--accent-light);"
    aria-expanded={open}
    aria-controls={open ? panelId : undefined}
    title={TITLE}
    onclick={toggle}
  >
    <ShieldAlert size={variant === 'sidebar' ? 16 : 14} strokeWidth={2.25} aria-hidden="true" />
    {variant === 'sidebar' ? 'Unencrypted (HTTP)' : 'HTTP'}
    <!-- Extends the accessible name to the full plain-word risk statement
         while keeping the visible label as its prefix (WCAG 2.5.3). -->
    <span class="sr-only">{NAME_TAIL}</span>
  </button>
{/snippet}

{#snippet panel(cls: string)}
  <!-- Programmatic focus target for the opened panel: tabindex="-1" makes it
       focusable without adding a tab stop (standard popover focus pattern). -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div
    bind:this={panelEl}
    id={panelId}
    class="rounded-xl p-3 text-sm {cls}"
    style="background: var(--bg-surface); border: var(--border-w) solid var(--accent); color: var(--text-secondary); box-shadow: var(--shadow-lg); {panelWidth}"
    role="group"
    aria-labelledby={titleId}
    aria-describedby={descId}
    tabindex={-1}
  >
    <p id={titleId} class="font-semibold mb-1" style="color: var(--accent-light);">
      Connection not encrypted
    </p>
    <p id={descId} class="leading-relaxed mb-3">{RISK}</p>
    <div class="flex flex-col gap-2">
      <button
        type="button"
        class="btn btn-primary touch-44 whitespace-normal"
        onclick={reconnectSecurely}
        disabled={busy}
      >
        Sign out and reconnect with HTTPS
      </button>
      <p class="text-xs leading-relaxed" style="color: var(--text-tertiary);">
        This removes this server's saved credentials from your keychain — you'll sign in again with
        the <span class="whitespace-nowrap">https://</span> address.
      </p>
      <button
        type="button"
        class="btn btn-secondary touch-44 whitespace-normal"
        onclick={close}
        disabled={busy}
      >
        <X size={14} aria-hidden="true" />
        Close
      </button>
    </div>
  </div>
{/snippet}

<!-- Always-mounted live region (empty while secure): screen readers announce
     the content change; mounting the region together with its text is
     unreliable. sr-only, so an HTTPS session has zero visual change. -->
<span class="sr-only" role="status" aria-live="polite">{statusText}</span>

{#if auth.isInsecureConnection}
  {#if variant === 'sidebar'}
    <div class="mb-2">
      {@render trigger(
        'w-full flex items-center gap-2 px-3 py-2.5 rounded-xl text-xs font-semibold touch-44',
      )}
      {#if open}
        {@render panel('mt-2')}
      {/if}
    </div>
  {:else}
    <!-- Anchored above the floating pill (the fixed <nav> is its containing
         block); out of flow, so the five destinations never shift. -->
    <div
      class="absolute right-0 flex flex-col-reverse items-end gap-2"
      style="bottom: calc(100% + 0.5rem); max-width: calc(100vw - 1.5rem);"
    >
      {@render trigger(
        'flex items-center gap-1.5 rounded-full px-3 min-h-11 text-xs font-semibold touch-44',
      )}
      {#if open}
        {@render panel('')}
      {/if}
    </div>
  {/if}
{/if}
