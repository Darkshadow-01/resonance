<script lang="ts">
  import { page } from '$app/stores';
  import { onMount } from 'svelte';
  import { getSong } from '$lib/services/queries';
  import type { TrackRow } from '$lib/services/types';
  import { player } from '$lib/stores/player.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { acoustic } from '$lib/stores/acoustic.svelte';
  import { toast } from '$lib/stores/toast.svelte';
  import StarButton from '$lib/components/Common/StarButton.svelte';
  import RatingStars from '$lib/components/Common/RatingStars.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import CommandPalette from '$lib/components/CommandPalette/CommandPalette.svelte';
  import {
    ArrowLeft,
    Play,
    Pause,
    ListPlus,
    CornerDownRight,
    Music,
    Disc3,
    Link2,
    Sparkles,
  } from '@lucide/svelte';
  import { handleBackClick } from '$lib/utils/navigation';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import { formatDuration, formatBytes } from '$lib/utils/format';
  import { playMoreLikeThis } from '$lib/services/more_like_this';
  import {
    buildSignalPathReport,
    parseTrackAudioFormat,
    probeDeviceAudioCapabilities,
    type DeviceAudioCapabilities,
  } from '$lib/services/audioQuality';

  let trackId = $page.params.id;
  let track: TrackRow | null = $state(null);
  let isLoading = $state(true);
  let deviceCaps = $state<DeviceAudioCapabilities | null>(null);

  $effect(() => {
    const kind = player.controllerKind ?? 'html';
    const engineDevice = acoustic.deviceInfo;
    let active = true;
    void probeDeviceAudioCapabilities({
      controllerKind: kind,
      engineDevice,
    })
      .then((c) => {
        if (active) deviceCaps = c;
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  });

  onMount(async () => {
    if (!trackId) return;
    try {
      track = await getSong(trackId);
    } catch (e: unknown) {
      // Offline / unknown id / a server that has no `getSong` — all render
      // the same "not found" state; the reason goes to the console only so
      // it never leaks a raw error string into the UI (redact rule).
      console.error('Failed to load track:', sanitizeErrorMessage(e));
      track = null;
    } finally {
      isLoading = false;
    }
  });

  // Copy through a local first (album page): TS narrows the rune's initial
  // `null` at the point of the expression otherwise, making the branch `never`.
  const coverUrl = $derived.by(() => {
    const t = track;
    return t ? getCoverArtUrl(auth, t.cover_art, '600') : null;
  });

  const isThisTrackPlaying = $derived.by(() => {
    const t = track;
    return !!t && player.currentTrack?.id === t.id && player.isPlaying;
  });

  function togglePlay() {
    if (!track) return;
    if (isThisTrackPlaying) {
      player.togglePlay();
    } else {
      void player.playTrack(track, [track]);
    }
  }

  async function addToQueue() {
    if (!track) return;
    if (await player.addToQueue(track)) {
      toast.showToast({
        type: 'success',
        title: 'Added to queue',
        message: track.title,
      });
    }
  }

  async function copyLink() {
    if (!track) return;
    const url = `${window.location.origin}/track/${track.id}`;
    try {
      await navigator.clipboard.writeText(url);
      toast.showToast({ type: 'success', title: 'Link copied', message: url });
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Copy failed',
        message: 'Clipboard is unavailable',
      });
      console.error('Copy failed:', sanitizeErrorMessage(e));
    }
  }

  /** Back returns to the view the user came from; `href` is the stable fallback. */
  function goBack(event: MouseEvent) {
    handleBackClick(event, window.history);
  }

  // Key-value rail entries — mono labels, tabular values (album page, decision 9).
  const metaEntries = $derived.by(() => {
    const entries: { label: string; value: string }[] = [];
    if (track?.album) entries.push({ label: 'Album', value: track.album });
    if (track?.artist) entries.push({ label: 'Artist', value: track.artist });
    if (track?.track) entries.push({ label: 'Track', value: String(track.track) });
    if (track?.year) entries.push({ label: 'Released', value: String(track.year) });
    if (track?.genre) entries.push({ label: 'Genre', value: track.genre });
    if (track) {
      const fmt = parseTrackAudioFormat(track);
      if (fmt.shortLabel) {
        entries.push({ label: 'Format', value: fmt.detailLabel });
      }
      if (track.size) {
        entries.push({ label: 'Size', value: formatBytes(track.size) });
      }
      if (deviceCaps) {
        const report = buildSignalPathReport({
          track,
          capabilities: deviceCaps,
          controllerKind: player.controllerKind ?? 'html',
        });
        entries.push({ label: 'Output', value: report.outputSummary });
      }
      entries.push({ label: 'Duration', value: formatDuration(track.duration, 'long') });
    }
    return entries;
  });
</script>

<div class="min-h-full">
  {#if isLoading}
    <div class="flex items-center justify-center py-32" role="status">
      <div class="spinner w-8 h-8"></div>
      <span class="sr-only">Loading track...</span>
    </div>
  {:else if track}
    <div class="relative">
      <!-- Blurred backdrop, same treatment as the album hero -->
      {#if coverUrl}
        <div class="absolute inset-0 overflow-hidden" style="height: var(--hero-h);">
          <img
            src={coverUrl}
            alt=""
            class="w-full h-full object-cover scale-110 blur-[60px] opacity-30"
          />
          <div
            class="absolute inset-0"
            style="background: linear-gradient(to bottom, transparent 0%, var(--bg) 100%);"
          ></div>
        </div>
      {/if}

      <div class="relative px-8 pt-6 pb-8">
        <a
          href="/"
          onclick={goBack}
          class="inline-flex items-center gap-1.5 text-sm font-medium mb-6 transition-colors no-underline touch-44"
          style="color: var(--text-secondary);"
        >
          <ArrowLeft size={16} />
          Back
        </a>

        <div class="grid gap-6 md:grid-cols-[13.5rem_1fr] md:gap-8">
          <aside
            aria-label="Song details"
            class="order-2 self-start md:order-none md:col-start-1 md:row-span-2 md:row-start-1 md:sticky md:top-4"
          >
            <dl class="flex flex-row flex-wrap gap-x-8 gap-y-4 md:flex-col md:gap-0">
              {#each metaEntries as entry (entry.label)}
                <div
                  class="md:flex md:items-baseline md:justify-between md:gap-3 md:border-b md:py-2.5"
                  style="border-color: var(--border-subtle);"
                >
                  <dt class="eyebrow">{entry.label}</dt>
                  <dd class="meta m-0" style="color: var(--text-primary);">{entry.value}</dd>
                </div>
              {/each}
            </dl>
          </aside>

          <div class="order-1 min-w-0 md:order-none md:col-start-2 md:row-start-1">
            <div class="flex flex-col sm:flex-row items-start gap-6 md:gap-8">
              <div class="w-44 h-44 sm:w-56 sm:h-56 shrink-0 animate-scale-in">
                <Artwork
                  src={coverUrl}
                  alt={track.title}
                  fallbackIcon={Music}
                  className="w-full h-full rounded-[var(--artwork-radius-hero)] shadow-2xl"
                />
              </div>

              <div class="min-w-0 flex-1 animate-fade-in">
                <p class="eyebrow mb-3">Song</p>
                <h1 class="heading heading-1 heading-serif mb-2 break-words">{track.title}</h1>
                <p class="text-base font-medium" style="color: var(--text-secondary);">
                  {#if track.artist && track.artist_id}
                    <a href="/artist/{track.artist_id}" class="hover:underline">{track.artist}</a>
                  {:else if track.artist}
                    {track.artist}
                  {:else}
                    Unknown artist
                  {/if}
                </p>
                {#if track.album && track.album_id}
                  <p class="text-sm mt-1" style="color: var(--text-tertiary);">
                    from
                    <a href="/album/{track.album_id}" class="hover:underline">{track.album}</a>
                  </p>
                {/if}

                <!-- One amber action (decision 7); flex-wrap so the 5×44px
                     star strip (ticket 35) never pushes the row off-hero. -->
                <div class="flex flex-wrap items-center gap-4 mt-6">
                  <button
                    onclick={togglePlay}
                    class="flex items-center justify-center gap-2 rounded-full px-6 py-2.5 text-sm font-semibold hover:scale-[1.02] active:scale-[0.98] btn btn-primary touch-44"
                    aria-label={isThisTrackPlaying ? 'Pause track' : 'Play track'}
                  >
                    {#if isThisTrackPlaying}
                      <Pause size={16} fill="currentColor" />
                    {:else}
                      <Play size={16} fill="currentColor" class="ml-0.5" />
                    {/if}
                    {isThisTrackPlaying ? 'Pause' : 'Play'}
                  </button>

                  <button
                    onclick={() => {
                      if (track) void player.playNextInQueue?.(track);
                    }}
                    class="btn btn-secondary flex items-center justify-center gap-2 rounded-full px-6 py-2.5 text-sm font-semibold hover:scale-[1.02] active:scale-[0.98] touch-44"
                  >
                    <CornerDownRight size={16} />
                    Play next
                  </button>

                  <button
                    onclick={() => void addToQueue()}
                    class="btn btn-secondary flex items-center justify-center gap-2 rounded-full px-6 py-2.5 text-sm font-semibold hover:scale-[1.02] active:scale-[0.98] touch-44"
                  >
                    <ListPlus size={16} />
                    Add to queue
                  </button>

                  <button
                    onclick={() => {
                      if (track) void playMoreLikeThis(track.id);
                    }}
                    class="btn btn-secondary flex items-center justify-center gap-2 rounded-full px-6 py-2.5 text-sm font-semibold hover:scale-[1.02] active:scale-[0.98] touch-44"
                    aria-label="More like this: play tracks similar to this track"
                  >
                    <Sparkles size={16} />
                    More like this
                  </button>

                  <button
                    onclick={() => void copyLink()}
                    class="p-2.5 rounded-full transition touch-44"
                    style="color: var(--text-secondary);"
                    aria-label="Copy link to this track"
                  >
                    <Link2 size={18} />
                  </button>

                  <StarButton id={track.id} type="track" starred={!!track.starred} />

                  <!-- Ticket 35 — track rating; renders nothing once the
                       server has reported it cannot store ratings. -->
                  <RatingStars
                    id={track.id}
                    type="track"
                    rating={track.rating}
                    label={track.title}
                  />
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  {:else}
    <div class="px-8 py-16">
      <EmptyState
        icon={Disc3}
        title="Track not found"
        description="This track may have been removed, or you are offline."
        action={{ label: 'Browse library', href: '/?tab=albums' }}
      />
    </div>
  {/if}
</div>

<CommandPalette />
