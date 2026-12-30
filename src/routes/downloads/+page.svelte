<script lang="ts">
  import { onMount } from 'svelte';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { player } from '$lib/stores/player.svelte';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatBytes } from '$lib/utils/format';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { CloudDownload, Trash2, Play, X, Disc3 } from '@lucide/svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import VirtualList from '$lib/components/Library/VirtualList.svelte';
  import CommandPalette from '$lib/components/CommandPalette/CommandPalette.svelte';
  import SortControl from '$lib/components/Controls/SortControl.svelte';
  import { DOWNLOAD_SORT_OPTIONS, DOWNLOAD_SORT_DEFAULT } from '$lib/services/sort';
  import type { SortDirection } from '$lib/services/sort';
  import type { DownloadedTrack } from '$lib/services/download';
  import type { TrackRow } from '$lib/services/types';
  import { parseTrackAudioFormat } from '$lib/services/audioQuality';

  // --- Sort (ticket 31): SQL-backed through the store (it owns the fetch),
  // persisted per surface; a change refetches instead of re-sorting rows.
  function onDownloadSort(key: string, dir: SortDirection) {
    void downloads.setSort(key, dir);
  }

  // The listener is global (root layout, ticket 15) — the page only loads
  // the lists, and must NOT tear the listener down on unmount.
  onMount(() => {
    void downloads.init();
  });

  function coverFor(coverArt: string | null | undefined, fallbackId?: string): string | null {
    return getCoverArtUrl(auth, coverArt ?? fallbackId ?? null, '100');
  }

  async function playTrack(trackId: string) {
    const track = downloads.downloadedTracks.find((t) => t.track_id === trackId);
    if (track) {
      await player.playLocalFile(track.file_path, track.title, track.artist);
    }
  }

  async function playAllOffline() {
    const list = downloads.downloadedTracks;
    if (list.length === 0) return;
    if (typeof player.playTrack === 'function') {
      const queue: TrackRow[] = list.map((t, index) => ({
        id: t.track_id,
        title: t.title,
        album: t.album,
        artist: t.artist,
        track: index + 1,
        year: null,
        genre: null,
        cover_art: null,
        size: t.file_size ?? null,
        duration: 0,
        bit_rate: null,
        path: t.file_path,
        album_id: null,
        artist_id: null,
        starred: null,
      }));
      await player.playTrack(queue[0]!, queue);
    } else {
      const first = list[0]!;
      await player.playLocalFile(first.file_path, first.title, first.artist);
    }
  }

  function percent(d: { bytesDownloaded: number; totalBytes: number }): number {
    return d.totalBytes > 0 ? Math.round((d.bytesDownloaded / d.totalBytes) * 100) : 0;
  }

  function statusLabel(d: { status?: string }): string {
    if (d.status === 'failed') return 'Failed';
    return percent(d as never) === 100 ? 'Finalising' : 'Downloading';
  }

  // Colour tokens live in the script, not the template: an interpolation
  // mentioning `--error-*` trips the raw-error audit (it greps templates for
  // error-bearing tokens), and these are design tokens, not backend errors.
  function statusColor(status?: string): string {
    return status === 'failed' ? 'var(--error-light)' : 'var(--text-tertiary)';
  }

  function barBackground(status?: string): string {
    return status === 'failed'
      ? 'var(--error)'
      : 'linear-gradient(to right, var(--accent), var(--accent-light))';
  }

  // Play/delete buttons need a typed row; the store list is plain state.
  function asTrack(t: DownloadedTrack): DownloadedTrack {
    return t;
  }
</script>

<div class="px-4 sm:px-8 py-6 max-w-5xl mx-auto">
  <header class="flex flex-wrap items-center justify-between gap-4 mb-8">
    <div>
      <h1 class="heading heading-1 heading-serif">Downloads</h1>
      <p class="text-sm mt-1" style="color: var(--text-tertiary);">Offline music library</p>
    </div>
    {#if downloads.storageUsage && downloads.storageUsage.track_count > 0}
      <div class="flex items-center gap-4 text-sm" style="color: var(--text-secondary);">
        <span class="tabular-nums">{downloads.storageUsage.track_count} tracks</span>
        <span style="color: var(--text-muted);">·</span>
        <span class="tabular-nums">{formatBytes(downloads.storageUsage.cache_size_bytes)}</span>
      </div>
    {/if}
  </header>

  <!-- Active Downloads -->
  {#if downloads.activeDownloads.length > 0}
    <section class="mb-10">
      <h2 class="eyebrow mb-3" style="color: var(--text-secondary);">Active</h2>
      <div class="space-y-2">
        {#each downloads.activeDownloads as download (download.trackId)}
          <div
            class="rounded-xl p-4"
            style="background: var(--bg-surface); border: var(--border-w) solid var(--border);"
          >
            <div class="flex items-center gap-3 mb-3">
              <div class="w-10 h-10 rounded-lg shrink-0 overflow-hidden" aria-hidden="true">
                <Artwork
                  src={coverFor(download.coverArt, download.trackId)}
                  alt=""
                  fallbackIcon={Disc3}
                  className="w-full h-full"
                />
              </div>
              <div class="min-w-0 flex-1">
                <p class="text-sm font-medium truncate" style="color: var(--text-primary);">
                  {download.title ?? 'Untitled track'}
                </p>
                <p class="text-xs truncate" style="color: var(--text-tertiary);">
                  {#if download.artist}
                    {download.artist} ·
                  {/if}
                  <span class="tabular-nums">
                    {formatBytes(download.bytesDownloaded)} / {formatBytes(download.totalBytes)}
                  </span>
                </p>
              </div>
              <span class="text-xs shrink-0" style="color: {statusColor(download.status)}">
                {statusLabel(download)}
              </span>
              {#if download.status === 'failed'}
                <button
                  onclick={() => downloads.dismissActive(download.trackId)}
                  class="p-1.5 transition-colors rounded-lg shrink-0"
                  style="color: var(--text-secondary);"
                  aria-label="Dismiss failed download {download.title ?? 'Untitled track'}"
                >
                  <X size={14} />
                </button>
              {/if}
            </div>
            <div
              class="w-full rounded-full h-1.5 overflow-hidden"
              style="background: var(--bg-elevated);"
              role="progressbar"
              aria-valuenow={percent(download)}
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuetext="{percent(download)}% {statusLabel(download)}"
              aria-label="Download progress for {download.title ?? 'Untitled track'}"
            >
              <div
                class="h-1.5 rounded-full transition-[width] duration-slow ease-out"
                style="background: {barBackground(download.status)}; width: {percent(download)}%;"
              ></div>
            </div>
          </div>
        {/each}
      </div>
    </section>
  {/if}

  <!-- Downloaded Tracks -->
  <section>
    <h2 class="eyebrow mb-3" style="color: var(--text-secondary);">Downloaded</h2>
    {#if downloads.downloadedTracks.length === 0}
      <EmptyState
        icon={CloudDownload}
        title="No downloads yet"
        description="Download albums or playlists to listen offline."
        action={{ label: 'Browse library', href: '/?tab=albums' }}
      />
    {:else}
      <div class="mb-4 flex flex-wrap items-center justify-between gap-3">
        <button
          type="button"
          onclick={() => void playAllOffline()}
          class="btn btn-primary btn-sm rounded-full"
        >
          <Play size={14} fill="currentColor" />
          Play all offline
        </button>
        <SortControl
          options={DOWNLOAD_SORT_OPTIONS}
          value={downloads.sortChoice.key}
          direction={downloads.sortChoice.dir}
          label="Sort downloads"
          defaultValue={DOWNLOAD_SORT_DEFAULT.key}
          defaultDirection={DOWNLOAD_SORT_DEFAULT.dir}
          onchange={onDownloadSort}
        />
      </div>
      {#snippet downloadedTrackRow(track: DownloadedTrack)}
        {@const row = asTrack(track)}
        <!-- The listitem role lives on VirtualList's wrapper — a second one
             here would nest and double every count in the a11y tree. -->
        <div
          class="group grid grid-cols-[auto_1fr_auto_auto] gap-4 px-4 py-3 rounded-xl transition-colors items-center hover:bg-[var(--track-row-bg-hover)]"
          style="background: transparent;"
        >
          <div class="w-10 h-10 rounded-lg shrink-0 overflow-hidden" aria-hidden="true">
            <Artwork
              src={coverFor(null, row.track_id)}
              alt=""
              fallbackIcon={Disc3}
              className="w-full h-full"
            />
          </div>
          <div class="min-w-0">
            <p class="text-sm truncate font-medium" style="color: var(--text-primary);">
              {row.title}
            </p>
            <p class="text-xs truncate" style="color: var(--text-tertiary);">
              {row.artist} · {row.album}
            </p>
            {#if row.file_path || row.file_size}
              {@const fmt = parseTrackAudioFormat({ path: row.file_path }, 0)}
              {#if fmt.shortLabel || row.file_size}
                <p class="meta mt-0.5 truncate text-[var(--text-muted)]">
                  {#if fmt.shortLabel}{fmt.codec}{/if}{#if fmt.shortLabel && row.file_size}
                    ·
                  {/if}{#if row.file_size}{formatBytes(row.file_size)}{/if}
                </p>
              {/if}
            {/if}
          </div>
          <!-- Ticket 44 — these are the only two functional controls on this
               surface, so they must never be hover-only: `focus-within` for
               keyboard, `[@media(hover:none)]` for touch (the same guard
               AlbumCard and QueuePanel already carry). Names include the
               title so two rows are distinguishable to a screen reader. -->
          <button
            onclick={() => playTrack(row.track_id)}
            class="p-1.5 transition-colors opacity-0 group-hover:opacity-100 focus-within:opacity-100 [@media(hover:none)]:opacity-100 rounded-lg"
            style="color: var(--text-secondary);"
            aria-label="Play {row.title}"
          >
            <Play size={16} />
          </button>
          <button
            onclick={() => downloads.deleteDownload(row.track_id)}
            class="p-1.5 transition-colors opacity-0 group-hover:opacity-100 focus-within:opacity-100 [@media(hover:none)]:opacity-100 rounded-lg"
            style="color: var(--text-secondary);"
            aria-label="Delete download of {row.title}"
          >
            <Trash2 size={16} />
          </button>
        </div>
      {/snippet}
      <VirtualList
        items={downloads.downloadedTracks}
        ariaLabel="Downloaded tracks"
        gap={2}
        row={downloadedTrackRow}
      />
    {/if}
  </section>
</div>

<CommandPalette />
