<script lang="ts">
  import { getShortcuts } from '$lib/services/keyboardShortcuts';

  let { open = $bindable(false) } = $props();
  const shortcuts = getShortcuts();
</script>

{#if open}
  <!-- svelte-ignore a11y_no_static_element_interactions a11y_click_events_have_key_events a11y_no_noninteractive_element_interactions -->
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" onclick={() => (open = false)} role="dialog" aria-modal="true" tabindex="-1">
    <!-- svelte-ignore a11y_no_static_element_interactions a11y_click_events_have_key_events -->
    <div
      class="bg-zinc-900 rounded-xl p-6 max-w-md w-full mx-4 border border-zinc-800"
      onclick={(e) => e.stopPropagation()}
      role="document"
    >
      <div class="flex justify-between items-center mb-4">
        <h2 class="text-lg font-bold text-white">Keyboard Shortcuts</h2>
        <button onclick={() => (open = false)} class="text-zinc-400 hover:text-white">
          {'\u2715'}
        </button>
      </div>

      <div class="space-y-2">
        {#each shortcuts as shortcut}
          <div class="flex justify-between items-center py-1">
            <span class="text-zinc-300">{shortcut.description}</span>
            <kbd class="px-2 py-1 bg-zinc-800 rounded text-sm text-zinc-400">
              {shortcut.key === 'Space' ? 'Space' : shortcut.key.replace('Key', '').replace('Arrow', '')}
            </kbd>
          </div>
        {/each}

        <div class="border-t border-zinc-800 mt-4 pt-4">
          <div class="text-sm text-zinc-500 mb-2">Sequences:</div>
          <div class="flex justify-between items-center py-1">
            <span class="text-zinc-300">Go to Library</span>
            <div class="flex gap-1">
              <kbd class="px-2 py-1 bg-zinc-800 rounded text-sm text-zinc-400">g</kbd>
              <kbd class="px-2 py-1 bg-zinc-800 rounded text-sm text-zinc-400">l</kbd>
            </div>
          </div>
          <div class="flex justify-between items-center py-1">
            <span class="text-zinc-300">Go to Queue</span>
            <div class="flex gap-1">
              <kbd class="px-2 py-1 bg-zinc-800 rounded text-sm text-zinc-400">g</kbd>
              <kbd class="px-2 py-1 bg-zinc-800 rounded text-sm text-zinc-400">q</kbd>
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>
{/if}
