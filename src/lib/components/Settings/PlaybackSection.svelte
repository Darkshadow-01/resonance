<script lang="ts">
  import {
    getRestoreQueueOnStartup,
    setRestoreQueueOnStartup,
    getScrobbleEnabled,
    setScrobbleEnabled,
    getWifiMaxBitRate,
    setWifiMaxBitRate,
    getMeteredMaxBitRate,
    setMeteredMaxBitRate,
    getTranscodeFormat,
    setTranscodeFormat,
    VALID_BITRATES,
    VALID_TRANSCODE_FORMATS,
    type MaxBitRate,
    type TranscodeFormat,
    getCrossfadeSeconds,
    setCrossfadeSeconds,
    VALID_CROSSFADE_SECONDS,
    getReplayGainMode,
    setReplayGainMode,
    VALID_REPLAYGAIN_MODES,
    type ReplayGainMode,
    getLrclibEnabled,
    setLrclibEnabled,
    getDefaultSleepMinutes,
    setDefaultSleepMinutes,
    VALID_SLEEP_MINUTES,
    type SleepMinutes,
    getAutoBitrateEnabled,
    setAutoBitrateEnabled,
    getAutoplayEnabled,
    setAutoplayEnabled,
    VALID_BUFFER_PROFILES,
    type BufferProfileMode,
  } from '$lib/services/prefs';
  import { acoustic, EQ_PRESETS, type EqPresetId } from '$lib/stores/acoustic.svelte';
  import { player } from '$lib/stores/player.svelte';
  import { capabilities } from '$lib/stores/capabilities.svelte';
  import { ListMusic } from '@lucide/svelte';

  let restoreQueue = $state(getRestoreQueueOnStartup());
  let scrobbleEnabled = $state(getScrobbleEnabled());
  let wifiMaxBitRate = $state<MaxBitRate>(getWifiMaxBitRate());
  let meteredMaxBitRate = $state<MaxBitRate>(getMeteredMaxBitRate());
  let transcodeFormat = $state<TranscodeFormat>(getTranscodeFormat());
  let crossfade = $state(getCrossfadeSeconds());
  let replayGain = $state<ReplayGainMode>(getReplayGainMode());
  let lrclibEnabled = $state(getLrclibEnabled());
  let defaultSleepMinutes = $state<SleepMinutes>(getDefaultSleepMinutes());
  let autoBitrateEnabled = $state(getAutoBitrateEnabled());
  let autoplayEnabled = $state(getAutoplayEnabled());
</script>

<section id="playback" class="mb-8 scroll-mt-24">
  <h2 class="flex items-center gap-2 eyebrow mb-4">
    <ListMusic size={14} aria-hidden="true" />
    Playback
  </h2>
  <div class="rounded-xl p-5 space-y-4 bg-[var(--color-surface-2)]">
    <label class="flex items-start gap-3 cursor-pointer">
      <input
        type="checkbox"
        checked={restoreQueue}
        onchange={(e) => {
          const val = (e.target as HTMLInputElement).checked;
          restoreQueue = val;
          setRestoreQueueOnStartup(val);
        }}
        class="mt-0.5 h-4 w-4 rounded accent-[var(--accent)]"
      />
      <div>
        <span class="text-sm font-medium text-[var(--text-primary)]">
          Restore queue on startup
        </span>
        <p class="text-sm mt-1 text-[var(--text-tertiary)]">
          When enabled, your last queue is restored when you open the app.
        </p>
      </div>
    </label>

    <label class="flex items-start gap-3 cursor-pointer">
      <input
        type="checkbox"
        checked={scrobbleEnabled}
        onchange={(e) => {
          const val = (e.target as HTMLInputElement).checked;
          scrobbleEnabled = val;
          setScrobbleEnabled(val);
        }}
        class="mt-0.5 h-4 w-4 rounded accent-[var(--accent)]"
      />
      <div>
        <span class="text-sm font-medium text-[var(--text-primary)]">Scrobble plays</span>
        <p class="text-sm mt-1 text-[var(--text-tertiary)]">
          Off by default. Enabling this is an explicit opt-in to submitting plays to your server's
          scrobbler (Last.fm / play counts) after half the track or 4 minutes.
        </p>
      </div>
    </label>

    <label class="flex items-start gap-3 cursor-pointer">
      <div class="w-full">
        <span class="text-sm font-medium text-[var(--text-primary)]">
          Max bitrate (Wi-Fi / unmetered)
        </span>
        <p class="text-sm mt-1 mb-2 text-[var(--text-tertiary)]">
          Transcode streams above this rate on Wi-Fi or wired connections. Original keeps full
          lossless quality.
        </p>
        <select
          bind:value={wifiMaxBitRate}
          onchange={() => setWifiMaxBitRate(wifiMaxBitRate)}
          class="w-full rounded-lg px-3 py-3 text-sm bg-[var(--color-surface-3)] text-[var(--text-primary)] border border-[var(--border)]"
          aria-label="Max bitrate"
        >
          {#each VALID_BITRATES as rate (rate)}
            <option value={rate}>{rate === 0 ? 'Original' : `${rate} kbps`}</option>
          {/each}
        </select>
      </div>
    </label>

    <label class="flex items-start gap-3 cursor-pointer">
      <div class="w-full">
        <span class="text-sm font-medium text-[var(--text-primary)]">
          Metered / Cellular max bitrate
        </span>
        <p class="text-sm mt-1 mb-2 text-[var(--text-tertiary)]">
          Stream cap applied automatically on cellular connections or when Data Saver is active.
        </p>
        <select
          bind:value={meteredMaxBitRate}
          onchange={() => setMeteredMaxBitRate(meteredMaxBitRate)}
          class="w-full rounded-lg px-3 py-3 text-sm bg-[var(--color-surface-3)] text-[var(--text-primary)] border border-[var(--border)]"
          aria-label="Metered max bitrate"
        >
          {#each VALID_BITRATES as rate (rate)}
            <option value={rate}>{rate === 0 ? 'Original' : `${rate} kbps`}</option>
          {/each}
        </select>
      </div>
    </label>

    <label class="flex items-start gap-3 cursor-pointer">
      <div class="w-full">
        <span class="text-sm font-medium text-[var(--text-primary)]">Transcode format</span>
        <p class="text-sm mt-1 mb-2 text-[var(--text-tertiary)]">
          Preferred codec when the server transcodes for a bitrate cap or unsupported container.
        </p>
        <select
          bind:value={transcodeFormat}
          onchange={() => setTranscodeFormat(transcodeFormat)}
          class="w-full rounded-lg px-3 py-3 text-sm bg-[var(--color-surface-3)] text-[var(--text-primary)] border border-[var(--border)]"
          aria-label="Transcode format"
        >
          {#each VALID_TRANSCODE_FORMATS as fmt (fmt)}
            <option value={fmt}>
              {fmt === 'opus'
                ? 'Opus (higher efficiency at low bitrates)'
                : 'MP3 (broad compatibility)'}
            </option>
          {/each}
        </select>
      </div>
    </label>

    <label class="flex items-start gap-3 cursor-pointer">
      <input
        type="checkbox"
        checked={autoBitrateEnabled}
        onchange={(e) => {
          const val = (e.target as HTMLInputElement).checked;
          autoBitrateEnabled = val;
          setAutoBitrateEnabled(val);
        }}
        class="mt-0.5 h-4 w-4 rounded accent-[var(--accent)]"
      />
      <div>
        <span class="text-sm font-medium text-[var(--text-primary)]">
          Network-aware quality (Auto)
        </span>
        <p class="text-sm mt-1 text-[var(--text-tertiary)]">
          Automatically step down stream bitrate on slower cellular connections (2G/3G) or when data
          saver is active.
        </p>
      </div>
    </label>

    <label class="flex items-start gap-3 cursor-pointer">
      <input
        type="checkbox"
        checked={autoplayEnabled}
        onchange={(e) => {
          const val = (e.target as HTMLInputElement).checked;
          autoplayEnabled = val;
          setAutoplayEnabled(val);
        }}
        class="mt-0.5 h-4 w-4 rounded accent-[var(--accent)]"
      />
      <div>
        <span class="text-sm font-medium text-[var(--text-primary)]">
          Autoplay similar tracks
        </span>
        <p class="text-sm mt-1 text-[var(--text-tertiary)]">
          Continue listening seamlessly with similar tracks when the queue reaches its end.
        </p>
      </div>
    </label>

    <div class="flex items-start gap-3">
      <div class="w-full">
        <span class="text-sm font-medium text-[var(--text-primary)]">Crossfade</span>
        <p class="text-sm mt-1 mb-2 text-[var(--text-tertiary)]">
          Fade between tracks — 2s by default. Choose Off to cut straight to the next track.
        </p>
        <select
          bind:value={crossfade}
          onchange={() => setCrossfadeSeconds(crossfade)}
          class="w-full rounded-lg px-3 py-3 text-sm bg-[var(--color-surface-3)] text-[var(--text-primary)] border border-[var(--border)]"
          aria-label="Crossfade duration"
        >
          {#each VALID_CROSSFADE_SECONDS as sec (sec)}
            <option value={sec}>{sec === 0 ? 'Off' : `${sec}s`}</option>
          {/each}
        </select>
      </div>
    </div>

    <div class="flex items-start gap-3">
      <div class="w-full">
        <span class="text-sm font-medium text-[var(--text-primary)]">ReplayGain</span>
        {#if capabilities.supportsReplayGain}
          <p class="text-sm mt-1 mb-2 text-[var(--text-tertiary)]">
            Normalize loudness using tags stored on your server.
          </p>
          <select
            bind:value={replayGain}
            onchange={() => {
              setReplayGainMode(replayGain);
              player.refreshReplayGain();
            }}
            class="w-full rounded-lg px-3 py-3 text-sm bg-[var(--color-surface-3)] text-[var(--text-primary)] border border-[var(--border)]"
            aria-label="ReplayGain mode"
          >
            {#each VALID_REPLAYGAIN_MODES as mode (mode)}
              <option value={mode}>{mode.charAt(0).toUpperCase() + mode.slice(1)}</option>
            {/each}
          </select>
        {:else}
          <p class="text-sm mt-1 text-[var(--text-tertiary)]">
            Not available: your server does not store the volume tags this uses.
          </p>
        {/if}
      </div>
    </div>

    <div class="flex items-start gap-3">
      <div class="w-full">
        <span class="text-sm font-medium text-[var(--text-primary)]"> Audio buffer stability </span>
        <p class="text-sm mt-1 mb-2 text-[var(--text-tertiary)]">
          Desktop engine jitter buffer size. Increase for unstable Wi-Fi, VPNs, or external DACs.
        </p>
        <select
          value={player.bufferProfile}
          onchange={(e) => {
            const next = (e.target as HTMLSelectElement).value as BufferProfileMode;
            void player.setBufferProfile(next);
          }}
          class="w-full rounded-lg px-3 py-3 text-sm bg-[var(--color-surface-3)] text-[var(--text-primary)] border border-[var(--border)]"
          aria-label="Audio buffer stability"
        >
          {#each VALID_BUFFER_PROFILES as profile (profile)}
            <option value={profile}>
              {profile === 'high_stability'
                ? 'High Stability · 1500 ms (Mobile / variable Wi-Fi)'
                : 'Standard · 750 ms (Low latency)'}
            </option>
          {/each}
        </select>
      </div>
    </div>

    <div class="flex items-start gap-3">
      <div class="w-full">
        <span class="text-sm font-medium text-[var(--text-primary)]">
          Acoustic comfort preset
        </span>
        <p class="text-sm mt-1 mb-2 text-[var(--text-tertiary)]">
          Choose a default equalization curve. Fine-tuning bands is always reachable from the dock.
        </p>
        <select
          value={acoustic.presetId}
          onchange={(e) => {
            const id = (e.target as HTMLSelectElement).value;
            if (id !== 'custom') {
              void acoustic.selectPreset(id as Exclude<EqPresetId, 'custom'>);
            }
          }}
          class="w-full rounded-lg px-3 py-3 text-sm bg-[var(--color-surface-3)] text-[var(--text-primary)] border border-[var(--border)]"
          aria-label="Acoustic comfort preset"
        >
          {#each EQ_PRESETS as preset (preset.id)}
            <option value={preset.id}>{preset.label}</option>
          {/each}
          {#if acoustic.presetId === 'custom'}
            <option value="custom" disabled>Custom (band-tuned)</option>
          {/if}
        </select>
      </div>
    </div>

    <div class="space-y-2.5">
      <label class="flex items-start gap-3 cursor-pointer">
        <input
          type="checkbox"
          checked={acoustic.autoDeviceEq}
          onchange={(e) => acoustic.setAutoDeviceEq((e.target as HTMLInputElement).checked)}
          class="mt-0.5 h-4 w-4 rounded accent-[var(--accent)]"
          aria-label="Auto-switch EQ per output device"
        />
        <div>
          <span class="text-sm font-medium text-[var(--text-primary)]">
            Auto-switch EQ per output device
          </span>
          <p class="text-sm mt-1 text-[var(--text-tertiary)]">
            Remember and automatically apply separate EQ curves for headphones, speakers, or DACs.
          </p>
        </div>
      </label>

      {#if acoustic.savedDeviceProfiles.length > 0}
        <ul class="space-y-1.5 pl-7" aria-label="Saved per-device EQ profiles">
          {#each acoustic.savedDeviceProfiles as prof (prof.key)}
            <li
              class="flex items-center justify-between gap-3 rounded-lg px-3 py-2 bg-[var(--color-surface-3)] border border-[var(--border-subtle)]"
            >
              <div class="min-w-0">
                <p class="text-xs font-medium truncate text-[var(--text-primary)]">{prof.label}</p>
                <p class="meta text-[var(--text-tertiary)]">
                  Preset: {prof.presetId} · Preamp: {prof.preampDb} dB
                </p>
              </div>
              <button
                type="button"
                onclick={() => acoustic.deleteSavedDeviceProfile(prof.key)}
                class="min-h-11 sm:min-h-8 px-2.5 rounded-lg text-xs font-medium text-[var(--text-secondary)] hover:text-[var(--error-light)] hover:bg-[var(--track-row-bg-hover)] transition-colors duration-fast cursor-pointer shrink-0"
                aria-label="Remove saved EQ profile for {prof.label}"
              >
                Remove
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </div>

    <div class="flex items-start gap-3">
      <div class="w-full">
        <span class="text-sm font-medium text-[var(--text-primary)]">Default sleep timer</span>
        <p class="text-sm mt-1 mb-2 text-[var(--text-tertiary)]">
          Starting length for sleep wind-down timers.
        </p>
        <select
          bind:value={defaultSleepMinutes}
          onchange={() => setDefaultSleepMinutes(defaultSleepMinutes)}
          class="w-full rounded-lg px-3 py-3 text-sm bg-[var(--color-surface-3)] text-[var(--text-primary)] border border-[var(--border)]"
          aria-label="Default sleep timer"
        >
          {#each VALID_SLEEP_MINUTES as mins (mins)}
            <option value={mins}>{mins} minutes</option>
          {/each}
        </select>
      </div>
    </div>

    <label class="flex items-start gap-3 cursor-pointer">
      <input
        type="checkbox"
        checked={lrclibEnabled}
        onchange={(e) => {
          const val = (e.target as HTMLInputElement).checked;
          lrclibEnabled = val;
          setLrclibEnabled(val);
        }}
        class="mt-0.5 h-4 w-4 rounded accent-[var(--accent)]"
      />
      <div>
        <span class="text-sm font-medium text-[var(--text-primary)]">
          External lyrics fallback (LRCLIB)
        </span>
        <p class="text-sm mt-1 text-[var(--text-tertiary)]">
          Off by default. When your server has no lyrics for a track, look up synced lyrics on
          lrclib.net by sending only the track title, artist, album, and duration.
        </p>
      </div>
    </label>
  </div>
</section>
