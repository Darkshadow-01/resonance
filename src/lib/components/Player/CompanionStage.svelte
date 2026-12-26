<script lang="ts">
  import { onMount } from 'svelte';
  import { PanelRightClose } from '@lucide/svelte';
  import { companion } from '$lib/stores/companion.svelte';
  import { player } from '$lib/stores/player.svelte';
  import { Tabs, Button } from '$lib/components/ui';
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
    class="relative z-20 shrink-0 w-[300px] desktop:w-[344px] h-[calc(100vh-1.5rem)] my-3 mr-3 rounded-2xl max-w-full flex flex-col lg-panel select-none animate-lg-pop overflow-hidden"
  >
    <div class="flex items-center justify-between gap-2 px-4 py-3 border-b border-[rgba(255,255,255,0.08)]">
      <Tabs
        ariaLabel="Companion sections"
        value={companion.activeTab}
        items={[
          { value: 'queue', label: 'Up Next' },
          { value: 'lyrics', label: 'Lyrics' },
        ]}
        onchange={(val) => companion.setTab(val === 'lyrics' ? 'lyrics' : 'queue')}
      />

      <Button
        variant="ghost"
        size="icon-sm"
        onclick={() => companion.close()}
        aria-label="Close companion panel"
      >
        <PanelRightClose size={16} />
      </Button>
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

