<script lang="ts">
  /**
   * The one volume control (design contract §8 — one vocabulary per control
   * type). Extracted in ticket 42 because the destination route
   * (`/now-playing`) needs a volume slider too, and duplicating the
   * `appearance: none` rebuild in a second file would put the track/thumb
   * rules in two places to drift apart.
   *
   * The wrapper owns its own width via `className`: the mini dock pins
   * `w-24`, the full player lets it fill the row.
   *
   * `idPrefix` exists because the dock and the destination route are mounted
   * simultaneously — a shared `aria-describedby` target id would collide and
   * make both notes point at the same node.
   */
  import { player } from '$lib/stores/player.svelte';
  import { Volume2, VolumeX } from '@lucide/svelte';

  let {
    idPrefix,
    className = 'flex items-center gap-2 w-24',
  }: {
    idPrefix: string;
    className?: string;
  } = $props();

  const volumeUnavailableNote =
    "Volume isn't available with the native audio player on this device";
  // `$derived`, not a plain const: `idPrefix` is a prop, and a template
  // literal at init time would freeze the first value (Svelte's
  // state_referenced_locally warning) if a caller ever changed it.
  const noteId = $derived(`${idPrefix}-volume-unavailable-note`);
</script>

<div class={className} title={!player.supportsVolume ? volumeUnavailableNote : undefined}>
  {#if player.supportsVolume}
    <Volume2
      size={14}
      strokeWidth={2}
      class="shrink-0"
      style="color: var(--text-muted);"
      aria-hidden="true"
    />
  {:else}
    <!-- Honest affordance: a disabled slider with no explanation is a dead
         control. The icon changes too, so the state is not colour-only. -->
    <VolumeX
      size={14}
      strokeWidth={2}
      class="shrink-0"
      style="color: var(--text-disabled);"
      aria-hidden="true"
    />
  {/if}

  <input
    type="range"
    min="0"
    max="1"
    step="0.01"
    value={player.volume}
    oninput={(e) => player.setVolume(Number(e.currentTarget.value))}
    class="volume flex-1 min-w-0 cursor-pointer"
    style="--vol: {player.volume}"
    aria-label="Volume"
    disabled={!player.supportsVolume}
    aria-describedby={!player.supportsVolume ? noteId : undefined}
  />

  {#if !player.supportsVolume}
    <span id={noteId} class="sr-only">{volumeUnavailableNote}</span>
  {/if}
</div>

<style>
  /*
   * The control ships `appearance: none` (Tailwind's reset), which strips the
   * user-agent track *and* thumb — so without these rules what renders is a
   * dead grey bar with no knob, no fill and no sign of the current level.
   * Built back up here because `appearance: none` kills both:
   *
   *   - WebKit/Blink paints the fill as a gradient on the input, driven by the
   *     inline `--vol` custom property, and needs an explicit thumb (and a
   *     negative margin-top to sit it on the 4px track);
   *   - Firefox uses ::-moz-range-progress for the fill instead.
   *
   * The 16px input height is the hit area only — the visible track stays 4px,
   * matching the seek bars above it.
   */
  .volume {
    -webkit-appearance: none;
    appearance: none;
    height: 16px;
    background: transparent;
    border: 0;
    border-radius: 9999px;
  }

  .volume::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 9999px;
    background: linear-gradient(
      to right,
      var(--accent) 0%,
      var(--accent) calc(var(--vol, 0) * 100%),
      var(--range-track) calc(var(--vol, 0) * 100%)
    );
  }

  .volume::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 12px;
    height: 12px;
    margin-top: -4px;
    border: 0;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 6px rgba(232, 164, 58, 0.4);
  }

  .volume::-moz-range-track {
    height: 4px;
    border-radius: 9999px;
    background: var(--range-track);
  }

  .volume::-moz-range-progress {
    height: 4px;
    border-radius: 9999px;
    background: var(--accent);
  }

  .volume::-moz-range-thumb {
    width: 12px;
    height: 12px;
    border: 0;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 6px rgba(232, 164, 58, 0.4);
  }

  /* Mirrors the global :focus-visible treatment for a control whose thumb
     would otherwise show no ring at all (the outline is clipped by the
     appearance:none track). */
  .volume:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
    border-radius: 9999px;
  }

  .volume:disabled {
    cursor: not-allowed;
    opacity: 0.55;
  }
</style>
