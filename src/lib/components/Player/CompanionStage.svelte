<script lang="ts">
  import { onMount } from 'svelte';
  import { PanelRightClose, ListMusic, Mic2 } from '@lucide/svelte';
  import { companion } from '$lib/stores/companion.svelte';
  import { player } from '$lib/stores/player.svelte';
  import QueuePanel from './QueuePanel.svelte';
  import LyricsView from './LyricsView.svelte';

  let { isTablet = false }: { isTablet?: boolean } = $props();

  onMount(() => {
    const onKeydown = (e: KeyboardEvent) => {
      if (isTablet && companion.isOpen && e.key === 'Escape') {
        companion.close();
      }
    };
    window.addEventListener('keydown', onKeydown);
    return () => window.removeEventListener('keydown', onKeydown);
  });
</script>

{#if companion.isOpen}
  <section
    aria-label="Companion panel"
    class="sticky top-0 h-screen shrink-0 w-[290px] desktop:w-[340px] max-w-full flex flex-col border-l border-[var(--border)] bg-[var(--color-surface-1)] select-none"
  >
    <div class="flex items-center justify-between px-4 py-3 border-b border-[var(--border)]">
      <div
        class="inline-flex items-center gap-1 p-1 rounded-lg bg-[var(--color-surface-0)] border border-[var(--border-subtle)]"
        role="tablist"
        aria-label="Companion sections"
      >
        <button
          type="button"
          role="tab"
          aria-selected={companion.activeTab === 'queue'}
          onclick={() => companion.setTab('queue')}
          class="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium transition-colors duration-fast {companion.activeTab ===
          'queue'
            ? 'bg-[var(--color-surface-2)] text-[var(--text-primary)]'
            : 'text-[var(--text-tertiary)]'}"
        >
          <ListMusic size={13} />
          Up Next
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={companion.activeTab === 'lyrics'}
          onclick={() => companion.setTab('lyrics')}
          class="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md text-xs font-medium transition-colors duration-fast {companion.activeTab ===
          'lyrics'
            ? 'bg-[var(--color-surface-2)] text-[var(--text-primary)]'
            : 'text-[var(--text-tertiary)]'}"
        >
          <Mic2 size={13} />
          Lyrics
        </button>
      </div>

      <button
        type="button"
        onclick={() => companion.close()}
        class="p-2 rounded-lg transition-colors duration-fast text-[var(--text-tertiary)] hover:bg-[var(--track-row-bg-hover)] touch-44"
        aria-label="Close companion panel"
      >
        <PanelRightClose size={16} />
      </button>
    </div>

    <div class="flex-1 min-h-0 p-4 flex flex-col">
      {#if companion.activeTab === 'queue'}
        <QueuePanel />
      {:else}
        <LyricsView track={player.currentTrack} compact={true} />
      {/if}
    </div>
  </section>
{/if}
