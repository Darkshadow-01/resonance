<script lang="ts">
  /**
   * Folder browsing: one server directory, rendered as rows.
   *
   * This is the only browse surface that talks to the server rather than the
   * local mirror, and it says so in the copy: the rows are "the library as it is
   * stored, not as it is tagged". Two consequences fall out of that, and both
   * are deliberate:
   *
   *   * A failure is an error, never an empty list. Subsonic has no way to ask
   *     "does this folder exist" other than listing it, so "nothing here" and
   *     "the server did not answer" would otherwise be indistinguishable.
   *   * Rows keep the server's order. A directory is often in disc/track order,
   *     which sorting by title would destroy — the opposite of what the genre
   *     and year grids, sorted client-side, are for.
   *
   * The heading comes from the listing rather than the route, because the name
   * of a folder is not derivable from its id; at the root the Rust side names it.
   */
  import { getMusicDirectory, type DirectoryListing } from '$lib/services/folders';
  import type { TrackRow } from '$lib/services/types';
  import { player } from '$lib/stores/player.svelte';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import TrackRowView from '$lib/components/Library/TrackRow.svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import Skeleton from '$lib/components/Common/Skeleton.svelte';
  import InlineError from '$lib/components/Common/InlineError.svelte';
  import Heading from '$lib/components/Common/Heading.svelte';
  import { ChevronRight, FolderOpen, Play } from '@lucide/svelte';

  let { directoryId }: { directoryId: string | null } = $props();

  let listing = $state<DirectoryListing | null>(null);
  let error = $state('');
  let isLoading = $state(true);

  /** Stale-response guard. Plain (non-reactive) on purpose: it is sequencing,
   *  not state anything renders, and making it reactive would re-run the effect
   *  that increments it. */
  let request = 0;

  const entries = $derived(listing?.entries ?? []);
  const songs = $derived<TrackRow[]>(entries.filter((e) => !e.is_dir).map((e) => e.track));
  const folderCount = $derived(entries.filter((e) => e.is_dir).length);

  const subtitle = $derived(
    directoryId === null
      ? "Straight from the server's file tree — the library as it is stored, not as it is tagged."
      : [
          folderCount > 0 ? `${folderCount} folder${folderCount === 1 ? '' : 's'}` : null,
          songs.length > 0 ? `${songs.length} song${songs.length === 1 ? '' : 's'}` : null,
        ]
          .filter((part): part is string => part !== null)
          .join(' · ') || 'Empty folder',
  );

  $effect(() => {
    // Passing the id in is what subscribes the effect to it: navigating folder
    // → folder reuses this component (same route, different param), so an
    // `onMount` load would leave the previous folder's rows on screen.
    void load(directoryId);
  });

  async function load(id: string | null) {
    const gen = ++request;
    isLoading = true;
    error = '';
    try {
      const next = await getMusicDirectory(id);
      if (gen !== request) return;
      listing = next;
    } catch (e: unknown) {
      if (gen !== request) return;
      listing = null;
      error = sanitizeErrorMessage(e, 'Could not read that folder.');
    } finally {
      if (gen === request) isLoading = false;
    }
  }

  function playAll() {
    const first = songs[0];
    if (first) void player.playTrack(first, songs);
  }
</script>

{#if isLoading}
  <div class="flex flex-col gap-2" role="status" aria-busy="true" aria-label="Loading folder">
    <Skeleton width="12rem" height="1.85rem" class="mb-1" />
    {#each Array.from({ length: 6 }) as _, i (i)}
      <Skeleton height="3.25rem" radius="var(--radius-lg)" />
    {/each}
    <span class="sr-only">Loading folder…</span>
  </div>
{:else if error}
  <InlineError message={error} class="mb-4" />
  <button
    type="button"
    class="btn btn-secondary px-5 py-2.5 rounded-full text-sm font-medium btn-tactile touch-44"
    onclick={() => void load(directoryId)}
  >
    Try again
  </button>
{:else if listing}
  <div class="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 mb-2">
    <Heading level={1} class="min-w-0">{listing.name}</Heading>
    {#if songs.length > 1}
      <button
        type="button"
        class="inline-flex items-center gap-1.5 text-sm font-medium btn-tactile touch-44 shrink-0"
        style="color: var(--accent);"
        onclick={playAll}
      >
        <Play size={14} fill="currentColor" />
        Play {songs.length}
      </button>
    {/if}
  </div>
  <p class="text-sm mb-8" style="color: var(--text-tertiary);">{subtitle}</p>

  {#if entries.length === 0}
    <EmptyState
      icon={FolderOpen}
      size="section"
      title="Nothing in this folder"
      description="The server listed no files here."
    />
  {:else}
    <div class="flex flex-col gap-0.5">
      {#each entries as entry (entry.track.id)}
        {#if entry.is_dir}
          <a
            href="/folders/{encodeURIComponent(entry.track.id)}"
            class="group flex items-center gap-3 px-4 py-3 rounded-lg no-underline transition-colors duration-fast hover:bg-[var(--track-row-bg-hover)] btn-tactile touch-44"
          >
            <FolderOpen size={18} style="color: var(--text-muted);" class="shrink-0" />
            <span class="flex-1 min-w-0 truncate text-sm" style="color: var(--text-primary);">
              {entry.track.title}
            </span>
            <ChevronRight size={16} style="color: var(--text-muted);" class="shrink-0" />
          </a>
        {:else}
          <TrackRowView track={entry.track} index={songs.indexOf(entry.track)} queue={songs} />
        {/if}
      {/each}
    </div>
  {/if}
{/if}
