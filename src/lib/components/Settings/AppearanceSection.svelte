<script lang="ts">
  import {
    getVinylMode,
    setVinylMode,
    VALID_VINYL_MODES,
    type VinylMode,
    getVinylMotion,
    setVinylMotion,
    VALID_VINYL_MOTIONS,
    type VinylMotion,
    getAccentId,
    type AccentId,
    getReduceTransparency,
    setReduceTransparency,
    applyTransparencyPreference,
  } from '$lib/services/prefs';
  import { ACCENT_PRESETS, setAccentPreference } from '$lib/services/accent';
  import { Disc } from '@lucide/svelte';

  let vinylMode = $state<VinylMode>(getVinylMode());
  let vinylMotion = $state<VinylMotion>(getVinylMotion());
  let accent = $state<AccentId>(getAccentId());
  let reduceTransparency = $state(getReduceTransparency());
</script>

<section id="appearance" class="mb-8 scroll-mt-24">
  <h2 class="flex items-center gap-2 eyebrow mb-4">
    <Disc size={14} aria-hidden="true" />
    Appearance
  </h2>
  <div class="rounded-xl p-5 space-y-4 bg-[var(--color-surface-2)]">
    <label class="flex items-start gap-3 cursor-pointer">
      <div class="w-full">
        <span class="text-sm font-medium text-[var(--text-primary)]">Vinyl mode</span>
        <p class="text-sm mt-1 mb-2 text-[var(--text-tertiary)]">
          The full player shows a record beside the sleeve. Full turns while you listen, Simplified
          holds still, Off shows plain artwork.
        </p>
        <select
          bind:value={vinylMode}
          onchange={() => setVinylMode(vinylMode)}
          class="w-full rounded-lg px-3 py-3 text-sm bg-[var(--color-surface-3)] text-[var(--text-primary)] border border-[var(--border)]"
          aria-label="Vinyl mode"
        >
          {#each VALID_VINYL_MODES as mode (mode)}
            <option value={mode}>
              {mode === 'full' ? 'Full' : mode === 'simplified' ? 'Simplified' : 'Off'}
            </option>
          {/each}
        </select>
      </div>
    </label>

    <label class="flex items-start gap-3 cursor-pointer">
      <div class="w-full">
        <span class="text-sm font-medium text-[var(--text-primary)]">Record motion</span>
        <p class="text-sm mt-1 mb-2 text-[var(--text-tertiary)]">
          How the record turns in Full vinyl mode. Slow is a 33, Fast a 78, Wobble is off-centre —
          the warped-record read.
        </p>
        <select
          bind:value={vinylMotion}
          onchange={() => setVinylMotion(vinylMotion)}
          class="w-full rounded-lg px-3 py-3 text-sm bg-[var(--color-surface-3)] text-[var(--text-primary)] border border-[var(--border)]"
          aria-label="Record motion"
        >
          {#each VALID_VINYL_MOTIONS as motion (motion)}
            <option value={motion}>
              {motion === 'slow' ? 'Slow (33⅓)' : motion === 'fast' ? 'Fast (78)' : 'Wobble'}
            </option>
          {/each}
        </select>
      </div>
    </label>

    <fieldset>
      <legend class="text-sm font-medium text-[var(--text-primary)]">Accent</legend>
      <p class="text-sm mt-1 mb-2 text-[var(--text-tertiary)]">
        The room's glow: active tabs, the playing row, the primary button. Contrast is checked for
        every option, so none of them is unreadable.
      </p>
      <div class="flex flex-wrap gap-2">
        {#each ACCENT_PRESETS as preset (preset.id)}
          <label
            class="flex items-center gap-2 rounded-lg px-3 py-2 cursor-pointer transition-colors border {accent ===
            preset.id
              ? 'bg-[var(--accent-tint)] border-[var(--accent-tint-border)]'
              : 'bg-[var(--color-surface-3)] border-[var(--border)]'}"
            title={preset.blurb}
          >
            <input
              type="radio"
              name="accent"
              value={preset.id}
              checked={accent === preset.id}
              onchange={() => {
                accent = preset.id;
                setAccentPreference(preset.id);
              }}
              class="h-4 w-4"
              style:accent-color={preset.base}
            />
            <span
              aria-hidden="true"
              class="inline-block h-3 w-3 rounded-full"
              style:background={preset.base}
            ></span>
            <span class="text-sm text-[var(--text-primary)]">{preset.label}</span>
          </label>
        {/each}
      </div>
    </fieldset>

    <label class="flex items-start gap-3 cursor-pointer">
      <input
        type="checkbox"
        checked={reduceTransparency}
        onchange={(e) => {
          const val = (e.target as HTMLInputElement).checked;
          reduceTransparency = val;
          setReduceTransparency(val);
          applyTransparencyPreference();
        }}
        class="mt-0.5 h-4 w-4 rounded accent-[var(--accent)]"
      />
      <div>
        <span class="text-sm font-medium text-[var(--text-primary)]">Reduce transparency</span>
        <p class="text-sm mt-1 text-[var(--text-tertiary)]">
          Draw the player and sheets as solid surfaces instead of frosted glass. Turn this on if the
          blur reads badly over artwork, or if it costs frames on a slow device.
        </p>
      </div>
    </label>
  </div>
</section>
