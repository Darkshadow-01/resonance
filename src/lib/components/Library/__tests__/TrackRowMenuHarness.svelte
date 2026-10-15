<script lang="ts">
  import TrackRow from '../TrackRow.svelte';
  import type { TrackRow as TrackRowData } from '$lib/services/types';

  /**
   * Test harness for the `menuActions` snippet prop: a real `{#snippet}`
   * (a raw JS function can't stand in for one) carrying two injected menu
   * items, the way the playlist route injects Move up / Move down / Remove.
   * `onAction` lets the test observe which item ran and whether the
   * component's close callback fired first.
   */
  let { track, onAction }: { track: TrackRowData; onAction: (label: string) => void } = $props();
</script>

{#snippet rowMenu(close: () => void)}
  <button
    type="button"
    role="menuitem"
    class="track-row-menu-item"
    onclick={() => {
      close();
      onAction('move-up');
    }}
  >
    Move up
  </button>
  <button
    type="button"
    role="menuitem"
    class="track-row-menu-item"
    onclick={() => {
      close();
      onAction('remove');
    }}
  >
    Remove from playlist
  </button>
{/snippet}

<TrackRow {track} index={0} queue={[track]} menuActions={rowMenu} />
