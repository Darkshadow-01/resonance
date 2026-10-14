<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { commandPalette } from '$lib/stores/commandPalette.svelte';
  import { COMMANDS, type Command } from './commands';
  import { rankCommands } from './fuzzy';
  import { cycleFocus } from './focusTrap';
  import ShortcutHelp from './ShortcutHelp.svelte';
  import { paletteShortcutLabel } from './platform';
  import { Search } from '@lucide/svelte';
  import { toast } from '$lib/stores/toast.svelte';
  import { sanitizeErrorMessage } from '$lib/utils/redact';

  /**
   * Global command palette (Ctrl+K / ⌘K — hotkey handled in
   * `keyboardShortcuts.ts`, which toggles the store this renders from).
   * Mounted once per route page: the root layout is owned by another agent,
   * so the host registers itself and the store picks a single primary host.
   */
  const myId = commandPalette.allocateHostId();

  onMount(() => {
    const unregister = commandPalette.registerHost(myId);
    document.addEventListener('keydown', onDocumentKeydown, true);
    return () => {
      document.removeEventListener('keydown', onDocumentKeydown, true);
      unregister();
    };
  });

  const isPrimary = $derived(commandPalette.primaryHostId === myId);
  const open = $derived(commandPalette.isOpen && isPrimary);

  let query = $state('');
  let activeIndex = $state(0);
  let inputRef: HTMLInputElement | undefined = $state();
  let panelRef: HTMLElement | undefined = $state();

  const ranked = $derived(rankCommands(query, COMMANDS));

  /** Consecutive same-category runs, so the listbox can use valid groups. */
  const groups = $derived.by(() => {
    const out: Array<{
      category: string;
      items: Array<{ command: Command; index: number }>;
    }> = [];
    ranked.forEach((entry, index) => {
      const last = out[out.length - 1];
      const item = { command: entry.command, index };
      if (last && last.category === entry.command.category) last.items.push(item);
      else out.push({ category: entry.command.category, items: [item] });
    });
    return out;
  });

  const activeCommand = $derived(ranked[activeIndex]?.command ?? null);
  const activeId = $derived(activeCommand ? `cp-opt-${activeCommand.id}` : null);

  // Fresh query + first option selected whenever the palette opens; focus
  // moves into the input after paint (store.close() later returns it).
  $effect(() => {
    if (!open) return;
    query = '';
    activeIndex = 0;
    void tick().then(() => inputRef?.focus());
  });

  // The result list can shrink under the active index while typing.
  $effect(() => {
    if (activeIndex >= ranked.length) {
      activeIndex = ranked.length > 0 ? ranked.length - 1 : 0;
    }
  });

  // Keep the active option scrolled into view.
  $effect(() => {
    if (!open || !activeId) return;
    const el = document.getElementById(activeId);
    if (typeof el?.scrollIntoView === 'function') el.scrollIntoView({ block: 'nearest' });
  });

  function move(delta: number): void {
    const count = ranked.length;
    if (count === 0) return;
    activeIndex = (activeIndex + delta + count) % count;
  }

  async function execute(command: Command): Promise<void> {
    // Close first: focus returns to the trigger, then the command runs
    // (navigation, sync, …) against a normal, non-modal app state.
    commandPalette.close();
    try {
      await command.run();
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Command failed',
        message: sanitizeErrorMessage(e, 'That command could not run.'),
      });
    }
  }

  function runAt(index: number): void {
    const command = ranked[index]?.command;
    if (command) void execute(command);
  }

  function runActive(): void {
    if (activeCommand) void execute(activeCommand);
  }

  /**
   * Capture-phase listener: Escape must close this dialog *without* also
   * closing FullPlayer (whose document-level Escape handler would otherwise
   * see the same event), and Tab/arrows must not reach the page behind.
   */
  function onDocumentKeydown(event: KeyboardEvent): void {
    if (!open) return;

    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      commandPalette.close();
      return;
    }
    if (event.key === 'Tab') {
      event.preventDefault();
      if (panelRef) cycleFocus(panelRef, event.shiftKey);
      return;
    }
    // Let IME composition confirmations pass through untouched.
    if (event.isComposing) return;

    if (event.key === 'ArrowDown') {
      event.preventDefault();
      move(1);
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      move(-1);
    } else if (event.key === 'Home' && ranked.length > 0) {
      event.preventDefault();
      activeIndex = 0;
    } else if (event.key === 'End' && ranked.length > 0) {
      event.preventDefault();
      activeIndex = ranked.length - 1;
    } else if (event.key === 'Enter') {
      event.preventDefault();
      runActive();
    }
  }
</script>

{#if open}
  <div class="cp-overlay">
    <!-- Full-viewport backdrop button: clicking outside dismisses (keyboard
         users get Escape; Tab is cycled inside the panel below). -->
    <button
      type="button"
      class="cp-backdrop"
      tabindex="-1"
      aria-label="Close command palette"
      onclick={() => commandPalette.close()}
    ></button>

    <div
      class="cp-panel"
      role="dialog"
      aria-modal="true"
      aria-label="Command palette"
      bind:this={panelRef}
    >
      <div class="cp-input-row">
        <Search size={16} class="cp-search-icon" aria-hidden="true" />
        <input
          bind:this={inputRef}
          bind:value={query}
          class="cp-input"
          type="text"
          role="combobox"
          aria-expanded={ranked.length > 0}
          aria-controls="cp-listbox"
          aria-activedescendant={activeId ?? undefined}
          aria-autocomplete="list"
          aria-label="Type a command"
          placeholder="Type a command…"
          autocomplete="off"
          spellcheck="false"
        />
        <kbd class="meta cp-kbd">Esc</kbd>
      </div>

      {#if ranked.length === 0}
        <p class="cp-empty" role="status">No commands match &ldquo;{query}&rdquo;</p>
      {:else}
        <div class="cp-list" id="cp-listbox" role="listbox" aria-label="Commands">
          {#each groups as group (group.category)}
            <div role="group" aria-label={group.category}>
              <p class="cp-group-label eyebrow" aria-hidden="true">{group.category}</p>
              {#each group.items as item (item.command.id)}
                {@const isActive = item.index === activeIndex}
                <button
                  type="button"
                  role="option"
                  id="cp-opt-{item.command.id}"
                  aria-selected={isActive}
                  tabindex="-1"
                  class="cp-option"
                  class:cp-option-active={isActive}
                  onclick={() => runAt(item.index)}
                  onmouseenter={() => (activeIndex = item.index)}
                >
                  <item.command.icon size={16} aria-hidden="true" />
                  <span class="cp-option-title">{item.command.title}</span>
                  {#if item.command.shortcut}
                    <kbd class="meta cp-kbd">{item.command.shortcut}</kbd>
                  {/if}
                </button>
              {/each}
            </div>
          {/each}
        </div>
      {/if}

      <div class="cp-footer" aria-hidden="true">
        <span class="meta">↑↓ Navigate</span>
        <span class="meta">↵ Run</span>
        <span class="meta cp-footer-hotkey">{paletteShortcutLabel()}</span>
      </div>
    </div>
  </div>
{/if}

<!-- Same host owns the `?` overlay (ticket 32) so exactly one renders. -->
<ShortcutHelp primary={isPrimary} />

<style>
  .cp-overlay {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding: 10vh 1rem 1rem;
    padding-top: calc(10vh + env(safe-area-inset-top, 0));
    background: rgba(20, 18, 16, 0.72);
  }

  .cp-backdrop {
    position: absolute;
    inset: 0;
    padding: 0;
    border: 0;
    background: transparent;
    cursor: default;
  }

  .cp-panel {
    position: relative;
    width: min(36rem, 100%);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--color-surface-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-2xl);
    box-shadow: var(--shadow-xl);
    animation: cp-in 160ms ease-out;
  }

  .cp-input-row {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    margin: 0.75rem;
    padding: 0 1rem;
    min-height: 2.75rem;
    background: var(--color-surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-full);
    transition:
      border-color var(--transition-fast),
      box-shadow var(--transition-fast);
  }

  .cp-input-row:focus-within {
    border-color: var(--accent);
    box-shadow: 0 0 0 3px var(--focus-halo);
  }

  /* :global — the class is passed into the lucide <Search> child, so the svg
     it lands on never carries this component's scope hash. */
  :global(.cp-search-icon) {
    flex-shrink: 0;
    color: var(--text-muted);
  }

  .cp-input {
    flex: 1;
    min-width: 0;
    padding: 0.6rem 0;
    background: transparent;
    border: 0;
    outline: none;
    color: var(--input-text);
    font-size: var(--text-sm);
  }

  .cp-input::placeholder {
    color: var(--input-placeholder);
  }

  .cp-kbd {
    flex-shrink: 0;
    padding: 0.15rem 0.45rem;
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    background: var(--color-surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    white-space: nowrap;
  }

  .cp-input-row .cp-kbd {
    background: var(--color-surface-1);
  }

  .cp-list {
    max-height: min(50vh, 28rem);
    overflow-y: auto;
    padding: 0 0.5rem 0.5rem;
  }

  .cp-group-label {
    margin: 0.75rem 0.5rem 0.35rem;
    color: var(--text-muted);
  }

  .cp-option {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    width: 100%;
    min-height: 2.75rem;
    padding: 0.5rem 0.75rem;
    text-align: left;
    color: var(--text-secondary);
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--radius-lg);
    cursor: pointer;
    transition:
      background-color var(--transition-fast),
      color var(--transition-fast);
  }

  .cp-option:hover {
    background: var(--color-surface-3);
    color: var(--text-primary);
  }

  /* Active option: amber tint = "the current item" (DESIGN §4 discriminator). */
  .cp-option-active {
    background: var(--accent-tint);
    border-color: var(--accent-tint-border);
    color: var(--text-primary);
  }

  .cp-option-active :global(svg) {
    color: var(--accent);
  }

  .cp-option-title {
    flex: 1;
    min-width: 0;
    font-size: var(--text-sm);
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .cp-empty {
    margin: 0;
    padding: 1.25rem 1rem;
    text-align: center;
    font-size: var(--text-sm);
    color: var(--text-tertiary);
  }

  .cp-footer {
    display: flex;
    align-items: center;
    gap: 1rem;
    padding: 0.6rem 1rem;
    color: var(--text-muted);
    background: var(--color-surface-2);
    border-top: 1px solid var(--border-subtle);
  }

  .cp-footer-hotkey {
    margin-left: auto;
    padding: 0.15rem 0.45rem;
    background: var(--color-surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text-tertiary);
  }

  @keyframes cp-in {
    from {
      opacity: 0;
      transform: translateY(-6px) scale(0.98);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .cp-panel,
    .cp-input-row,
    .cp-option {
      animation: none;
      transition: none;
    }
  }
</style>
