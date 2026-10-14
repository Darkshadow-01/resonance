<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { commandPalette } from '$lib/stores/commandPalette.svelte';
  import { shortcutBindings } from '$lib/services/keyboardShortcuts';
  import { cycleFocus } from './focusTrap';
  import { X } from '@lucide/svelte';

  /**
   * Shortcut help overlay (ticket 32) — opened with `?`, closed with Esc,
   * `?` again, the backdrop or the close button.
   *
   * Rendered by the same per-page host as the palette (`<CommandPalette />`),
   * so it inherits that host registry: `primary` keeps exactly one overlay on
   * screen while two pages transiently mount during a navigation.
   */
  let { primary }: { primary: boolean } = $props();

  const open = $derived(primary && commandPalette.isHelpOpen);

  // Built once per mount: the bindings are a pure function of the key tables
  // in keyboardShortcuts.ts, which never change while a page is mounted.
  const bindings = shortcutBindings();

  let panelRef: HTMLElement | undefined = $state();
  let closeButton: HTMLButtonElement | undefined = $state();

  // Focus lands on the close button so the trap has a starting point, and
  // closing returns focus to whatever opened the overlay (store-side).
  $effect(() => {
    if (!open) return;
    void tick().then(() => closeButton?.focus());
  });

  /**
   * Capture-phase listener (mirrors the palette): Escape/`?` must close this
   * dialog without also reaching FullPlayer's document-level Escape, and Tab
   * must cycle inside the panel rather than walking the page behind it.
   */
  function onDocumentKeydown(event: KeyboardEvent): void {
    if (!open) return;

    if (event.key === 'Escape' || event.key === '?') {
      event.preventDefault();
      event.stopPropagation();
      commandPalette.closeHelp();
      return;
    }
    if (event.key === 'Tab') {
      event.preventDefault();
      if (panelRef) cycleFocus(panelRef, event.shiftKey);
    }
  }

  onMount(() => {
    document.addEventListener('keydown', onDocumentKeydown, true);
    return () => document.removeEventListener('keydown', onDocumentKeydown, true);
  });
</script>

{#if open}
  <div class="sh-overlay">
    <button
      type="button"
      class="sh-backdrop"
      tabindex="-1"
      aria-label="Close keyboard shortcuts"
      onclick={() => commandPalette.closeHelp()}
    ></button>

    <div
      class="sh-panel"
      role="dialog"
      aria-modal="true"
      aria-labelledby="sh-title"
      bind:this={panelRef}
    >
      <div class="sh-head">
        <h2 id="sh-title" class="eyebrow">Keyboard shortcuts</h2>
        <button
          bind:this={closeButton}
          type="button"
          class="sh-close focus-halo"
          aria-label="Close"
          onclick={() => commandPalette.closeHelp()}
        >
          <X size={16} aria-hidden="true" />
        </button>
      </div>

      <dl class="sh-list">
        {#each bindings as binding (binding.keys)}
          <div class="sh-row">
            <dt><kbd class="meta sh-kbd">{binding.keys}</kbd></dt>
            <dd>{binding.description}</dd>
          </div>
        {/each}
      </dl>

      <div class="sh-foot" aria-hidden="true">
        <span class="meta">Esc or ? to close</span>
      </div>
    </div>
  </div>
{/if}

<style>
  .sh-overlay {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding: 10vh 1rem 1rem;
    padding-top: calc(10vh + env(safe-area-inset-top, 0));
  }

  .sh-backdrop {
    position: absolute;
    inset: 0;
    border: 0;
    padding: 0;
    cursor: default;
    background: rgba(0, 0, 0, 0.55);
    backdrop-filter: blur(2px);
  }

  .sh-panel {
    position: relative;
    width: 100%;
    max-width: 30rem;
    max-height: 80vh;
    overflow-y: auto;
    padding: 1rem 1.25rem;
    border-radius: var(--radius-xl, 16px);
    background: var(--color-surface-2);
    border: 1px solid var(--border);
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.45);
  }

  .sh-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    margin-bottom: 0.75rem;
  }

  .sh-close {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 44px;
    min-height: 44px;
    border-radius: var(--radius-full, 999px);
    color: var(--text-secondary);
    background: transparent;
    border: 1px solid transparent;
    cursor: pointer;
  }

  .sh-close:hover {
    color: var(--text-primary);
    border-color: var(--border);
  }

  .sh-list {
    display: grid;
    gap: 0.15rem;
    margin: 0;
  }

  .sh-row {
    display: grid;
    grid-template-columns: 7.5rem 1fr;
    align-items: center;
    gap: 0.75rem;
    padding: 0.4rem 0.25rem;
    border-radius: var(--radius-md, 8px);
  }

  .sh-row:hover {
    background: rgba(255, 255, 255, 0.04);
  }

  .sh-row dt,
  .sh-row dd {
    margin: 0;
  }

  .sh-row dd {
    font-size: var(--text-sm);
    color: var(--text-secondary);
  }

  .sh-kbd {
    display: inline-block;
    min-width: 2.5rem;
    padding: 0.15rem 0.45rem;
    text-align: center;
    border-radius: var(--radius-sm, 6px);
    border: 1px solid var(--border);
    background: var(--color-surface-1);
    color: var(--text-primary);
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: var(--text-xs);
  }

  .sh-foot {
    margin-top: 0.85rem;
    padding-top: 0.65rem;
    border-top: 1px solid var(--border);
    text-align: right;
    color: var(--text-muted);
  }
</style>
