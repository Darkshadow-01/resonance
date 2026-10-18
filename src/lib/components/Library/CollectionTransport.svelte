<script lang="ts">
  /**
   * The Play / Shuffle transport every collection hero shares (album, playlist).
   *
   * One component so the heroes cannot drift apart. The launch review's item 8
   * found the album carrying a labelled Play + Shuffle pair while the playlist
   * carried an unlabelled icon button and no Shuffle at all — the same job,
   * two geometries. Rendering both from one place makes the parity structural
   * rather than a convention each page has to remember.
   */
  import { Play, Pause, Shuffle } from '@lucide/svelte';

  interface Props {
    /** Accessible name while stopped, e.g. "Play album". */
    playLabel: string;
    /** Accessible name while this collection is playing. Defaults to playLabel
        with a leading "Play" swapped to "Pause". */
    pauseLabel?: string;
    /** Accessible name for the shuffle control, e.g. "Shuffle play album". */
    shuffleLabel: string;
    /** This collection is the one currently playing — the button becomes Pause. */
    playing?: boolean;
    /** Nothing to play, or a request is in flight. */
    disabled?: boolean;
    /** Hide the shuffle half (a caller with no shuffle path). */
    showShuffle?: boolean;
    onPlay: () => void;
    onShuffle?: () => void;
  }

  let {
    playLabel,
    pauseLabel = playLabel.replace(/^Play/, 'Pause'),
    shuffleLabel,
    playing = false,
    disabled = false,
    showShuffle = true,
    onPlay,
    onShuffle = () => {},
  }: Props = $props();
</script>

<button
  onclick={onPlay}
  {disabled}
  class="flex items-center justify-center gap-2 rounded-full px-6 py-2.5 text-sm font-semibold hover:scale-[1.02] active:scale-[0.98] disabled:opacity-50 btn btn-primary touch-44"
  aria-label={playing ? pauseLabel : playLabel}
>
  {#if playing}
    <Pause size={16} fill="currentColor" />
    Pause
  {:else}
    <Play size={16} fill="currentColor" class="ml-0.5" />
    Play
  {/if}
</button>

{#if showShuffle}
  <button
    onclick={onShuffle}
    {disabled}
    class="btn btn-secondary flex items-center justify-center gap-2 rounded-full px-6 py-2.5 text-sm font-semibold hover:scale-[1.02] active:scale-[0.98] disabled:opacity-50 touch-44"
    aria-label={shuffleLabel}
  >
    <Shuffle size={16} />
    Shuffle
  </button>
{/if}
