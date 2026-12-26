<script lang="ts">
  import { player } from '$lib/stores/player.svelte';
  import { auth } from '$lib/stores/auth.svelte';
  import { layoutPrefs } from '$lib/stores/layout.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { extractAmbientColor } from '$lib/utils/ambient_color';

  let ambientRgb = $state('232, 164, 58');

  const coverUrl = $derived(
    player.currentTrack ? getCoverArtUrl(auth, player.currentTrack.cover_art, '120') : null,
  );

  function parseToRgb(input: string | null): string {
    if (!input) return '232, 164, 58';
    const rgbMatch = input.match(/(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/);
    if (rgbMatch) return `${rgbMatch[1]}, ${rgbMatch[2]}, ${rgbMatch[3]}`;
    const hexMatch = input.match(/^#?([0-9a-f]{6})$/i);
    if (hexMatch && hexMatch[1]) {
      const hex = hexMatch[1];
      const r = parseInt(hex.slice(0, 2), 16);
      const g = parseInt(hex.slice(2, 4), 16);
      const b = parseInt(hex.slice(4, 6), 16);
      return `${r}, ${g}, ${b}`;
    }
    return '232, 164, 58';
  }

  $effect(() => {
    const src = coverUrl;
    if (!src) {
      ambientRgb = '232, 164, 58';
      return;
    }
    let cancelled = false;
    void extractAmbientColor(src).then((color) => {
      if (!cancelled) ambientRgb = parseToRgb(color);
    });
    return () => {
      cancelled = true;
    };
  });
</script>

{#if layoutPrefs.ambientGlow}
  <div
    aria-hidden="true"
    class="pointer-events-none fixed inset-0 z-0 overflow-hidden select-none"
  >
    <div
      class="lg-ambient-orb-a absolute -top-32 -left-24 h-[46rem] w-[46rem] rounded-full opacity-[0.26] blur-[120px] transition-[background-color] duration-1000 ease-out"
      style="background: radial-gradient(circle, rgba({ambientRgb}, 0.85) 0%, rgba({ambientRgb}, 0.25) 45%, transparent 72%);"
    ></div>
    <div
      class="lg-ambient-orb-b absolute -bottom-40 -right-24 h-[50rem] w-[50rem] rounded-full opacity-[0.2] blur-[130px] transition-[background-color] duration-1000 ease-out"
      style="background: radial-gradient(circle, rgba(91, 154, 139, 0.72) 0%, rgba({ambientRgb}, 0.22) 52%, transparent 74%);"
    ></div>
    <div
      class="absolute inset-0 opacity-[0.14] transition-opacity duration-700"
      style="background: radial-gradient(ellipse 80% 50% at 50% -10%, rgba({ambientRgb}, 0.35), transparent 70%);"
    ></div>
  </div>
{/if}
