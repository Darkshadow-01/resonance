<script lang="ts">
  import { getShortcuts } from '$lib/services/keyboardShortcuts';

  let { open = $bindable(false) } = $props();
  const shortcuts = getShortcuts();
</script>

{#if open}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center"
    style="background: rgba(0, 0, 0, 0.5);"
    onclick={() => (open = false)}
    onkeydown={(e) => {
      if (e.key === 'Escape') open = false;
    }}
    role="dialog"
    aria-modal="true"
    tabindex="-1"
  >
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div
      class="rounded-xl p-6 max-w-md w-full mx-4"
      style="background: var(--bg-surface); border: 1px solid var(--border);"
      onclick={(e) => e.stopPropagation()}
      role="document"
    >
      <div class="flex justify-between items-center mb-4">
        <h2 class="text-lg font-bold" style="color: var(--text-primary);">Keyboard Shortcuts</h2>
        <button onclick={() => (open = false)} style="color: var(--text-secondary);">✕</button>
      </div>

      <div class="space-y-2">
        {#each shortcuts as shortcut (shortcut.key)}
          <div class="flex justify-between items-center py-1">
            <span style="color: var(--text-secondary);">{shortcut.description}</span>
            <kbd
              class="px-2 py-1 rounded text-sm"
              style="background: var(--bg-elevated); color: var(--text-secondary);"
            >
              {shortcut.key === 'Space'
                ? 'Space'
                : shortcut.key.replace('Key', '').replace('Arrow', '')}
            </kbd>
          </div>
        {/each}

        <div class="mt-4 pt-4" style="border-top: 1px solid var(--border);">
          <div class="text-sm mb-2" style="color: var(--text-muted);">Sequences:</div>
          <div class="flex justify-between items-center py-1">
            <span style="color: var(--text-secondary);">Go to Library</span>
            <div class="flex gap-1">
              <kbd
                class="px-2 py-1 rounded text-sm"
                style="background: var(--bg-elevated); color: var(--text-secondary);">g</kbd
              >
              <kbd
                class="px-2 py-1 rounded text-sm"
                style="background: var(--bg-elevated); color: var(--text-secondary);">l</kbd
              >
            </div>
          </div>
          <div class="flex justify-between items-center py-1">
            <span style="color: var(--text-secondary);">Go to Queue</span>
            <div class="flex gap-1">
              <kbd
                class="px-2 py-1 rounded text-sm"
                style="background: var(--bg-elevated); color: var(--text-secondary);">g</kbd
              >
              <kbd
                class="px-2 py-1 rounded text-sm"
                style="background: var(--bg-elevated); color: var(--text-secondary);">q</kbd
              >
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>
{/if}
