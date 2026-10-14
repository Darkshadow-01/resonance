<script lang="ts">
  /**
   * Full player as a route (ticket 25).
   *
   * Mounting FullPlayer here — instead of a state flag in the root layout —
   * means history Back (button, gesture, Escape) closes the player like any
   * other overlay: the route unmounts, focus returns to the opener that
   * launched it, and playback state (owned by the store) is untouched.
   * `onClose` covers the in-player close paths (button, Escape, swipe).
   */
  import { onDestroy } from 'svelte';
  import FullPlayer from '$lib/components/Player/FullPlayer.svelte';
  import CommandPalette from '$lib/components/CommandPalette/CommandPalette.svelte';
  import { viewport } from '$lib/navigation/viewport.svelte';
  import { closeNowPlaying, restorePlayerFocus } from '$lib/navigation/full_player';

  const onClose = () => closeNowPlaying();

  // Fires on EVERY unmount path — button, Escape, swipe, system Back, route
  // away — so focus restoration needs no per-path wiring above.
  onDestroy(restorePlayerFocus);
</script>

<svelte:head>
  <title>Now Playing · Resonance</title>
</svelte:head>

<FullPlayer {onClose} isMobile={viewport.isMobile} />

<!-- Palette must stay reachable over the player (per-route host pattern). -->
<CommandPalette />
