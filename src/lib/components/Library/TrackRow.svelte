<script lang="ts">
  import type { TrackRow } from '$lib/services/types';
  import { player } from '$lib/stores/player.svelte';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatDuration } from '$lib/utils/format';
  import { getPlaylists } from '$lib/services/queries';
  import { addTrackToPlaylist } from '$lib/services/playlists';
  import { playMoreLikeThis } from '$lib/services/more_like_this';
  import { toast } from '$lib/stores/toast.svelte';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import { CloudCheck, ListPlus, ListMusic, MoreHorizontal, Music, Play } from '@lucide/svelte';
  import StarButton from '$lib/components/Common/StarButton.svelte';
  import RatingStars from '$lib/components/Common/RatingStars.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import { goto } from '$app/navigation';

  let {
    track,
    index,
    queue = [],
    compact = false,
    showYear = false,
  }: {
    track: TrackRow;
    index?: number;
    queue?: TrackRow[];
    compact?: boolean;
    /** Append ` · year` to the subtitle (search results). Off by default so
     *  album/playlist rows — where the year is already in the header — stay
     *  as they are. */
    showYear?: boolean;
  } = $props();

  const isCurrent = $derived(player.currentTrack?.id === track.id);
  const coverUrl = $derived(getCoverArtUrl(auth, track.cover_art, '100'));
  const isDownloaded = $derived(downloads.downloadedTracks.some((t) => t.track_id === track.id));
  const credits = $derived([track.artist, track.album].filter(Boolean).join(', '));
  /**
   * The full identification of this row — every field the row shows, in the
   * order it appears. Used two ways: as the play button's `title` it is the
   * hover reveal for the truncated title line (the button sits above the text,
   * so it owns the tooltip — see the markup comment), and prefixed with "Play"
   * it becomes the button's accessible name.
   */
  const fullLabel = $derived(
    `${track.title}${credits ? `, ${credits}` : ''}, ${formatDuration(track.duration)}`,
  );
  /**
   * Accessible name of the row's primary (play) control. A screen reader gets
   * one control per row, so the name has to carry the whole identification —
   * title alone ("Play X") is ambiguous across albums and artists. Built from
   * the same fields the visible text shows, so name and display never disagree.
   */
  const playLabel = $derived(`Play ${fullLabel}`);

  function playRow() {
    player.playTrack(track, queue.length > 0 ? queue : [track]);
  }

  let showPlaylistMenu = $state(false);
  let showOverflowMenu = $state(false);
  let playlists = $state<{ id: string; name: string }[]>([]);
  /** Total loaded (before the smart filter) — drives the honest empty copy. */
  let playlistCount = $state(0);
  let playlistsFetched = $state(false);
  let isLoadingPlaylists = $state(false);
  let isAdding = $state(false);

  let actionsRef: HTMLDivElement | undefined = $state(undefined);
  let overflowBtn: HTMLButtonElement | undefined = $state(undefined);
  /** The control that opened the playlist menu — Escape returns focus here. */
  let playlistTrigger: HTMLElement | undefined = $state(undefined);

  async function openPlaylistMenu() {
    if (showPlaylistMenu) {
      showPlaylistMenu = false;
      return;
    }
    showPlaylistMenu = true;
    if (!playlistsFetched && !isLoadingPlaylists) {
      isLoadingPlaylists = true;
      try {
        const all = await getPlaylists();
        playlistCount = all.length;
        // Ticket 36: a smart playlist is server-owned — the backend does not
        // guard writes to it and the server would dead-letter the mutation,
        // so it is never offered as a destination (it still opens read-only
        // from the Playlists route).
        playlists = all.filter((p) => !p.smart).map((p) => ({ id: p.id, name: p.name }));
        playlistsFetched = true;
      } catch {
        // Transient failure: leave `playlistsFetched` false so the next open
        // retries, exactly as before.
        playlists = [];
        playlistCount = 0;
      } finally {
        isLoadingPlaylists = false;
      }
    }
  }

  async function addToPlaylist(playlistId: string, name: string) {
    if (isAdding) return;
    isAdding = true;
    try {
      const applied = await addTrackToPlaylist(playlistId, track.id);
      if (applied) {
        toast.showToast({ type: 'success', title: 'Added to playlist', message: name });
      }
      showPlaylistMenu = false;
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Add failed',
        message: sanitizeErrorMessage(e, 'Could not add to playlist'),
      });
    } finally {
      isAdding = false;
    }
  }

  function closeMenus() {
    showOverflowMenu = false;
    showPlaylistMenu = false;
  }

  // Tap-outside closes both popups (P0-8 touch model: without hover there is
  // no "move away" gesture to dismiss a menu). `click` rather than
  // `pointerdown` so a click on a menu item still reaches its handler first;
  // clicks inside the action cluster (including the toggles themselves) are
  // excluded via `contains`.
  $effect(() => {
    if (!showOverflowMenu && !showPlaylistMenu) return;
    const onDocClick = (e: MouseEvent) => {
      if (!actionsRef?.contains(e.target as Node)) closeMenus();
    };
    document.addEventListener('click', onDocClick);
    return () => document.removeEventListener('click', onDocClick);
  });

  // Escape closes the open popup and returns focus to its trigger. Stops the
  // key from reaching global handlers while a menu owns it.
  function menuKeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    e.stopPropagation();
    const returnTo = showOverflowMenu
      ? overflowBtn
      : showPlaylistMenu
        ? (playlistTrigger ?? overflowBtn)
        : undefined;
    closeMenus();
    returnTo?.focus();
  }
</script>

<!-- Grid columns are FIXED (2rem / 1fr / 3.5rem / 4.5rem) so header rows
     (album detail) stay aligned with data rows. `compact` (playlist route)
     swaps in `.track-row-grid--compact` — a sub-768px variant defined in
     app.css next to the base literal; it only drops the Duration column
     below 768px, and no caller other than the playlist route passes it, so
     the album header row's template is untouched at every width. -->
<div
  class="group track-row-grid relative px-4 py-2.5 rounded-lg transition-colors duration-fast text-left w-full hover:bg-[var(--track-row-bg-hover)]{isCurrent
    ? ' track-current'
    : ''}{compact ? ' track-row-grid--compact' : ''}"
>
  <!-- Primary control.

       This used to be `role="button"` on the row div itself, which has two
       problems: assistive tech announces the *generic* name it synthesises
       from the row's contents (a wall of text) instead of a name we control,
       and it made the star and overflow menu nested interactive elements. One
       real <button> replaces it: it stretches over the content area of the
       padding box, so mouse geometry is unchanged (everything plays except the
       action cluster, exactly as before) while the control now has a name,
       a focus ring and native activation.

       It is positioned, so it paints above the static text it covers (the
       action cluster comes later in the DOM and is also positioned, so it
       paints above the button — no z-index needed) and, because it sits on
       top, it also owns the hover tooltip for the truncated title (`title`). -->
  <button
    type="button"
    class="row-play rounded-lg focus-visible:bg-[var(--track-row-bg-hover)]"
    aria-label={playLabel}
    title={fullLabel}
    onclick={playRow}
    onkeydown={(e) => {
      if (e.key !== 'Enter' && e.key !== ' ') return;
      // The row owns its activation keys: preventDefault stops the native
      // click the browser would dispatch alongside this handler (a second
      // playTrack), and stopPropagation keeps the global Space binding from
      // toggling playback on top of it.
      e.preventDefault();
      e.stopPropagation();
      playRow();
    }}
  ></button>

  <!-- Track number / playing indicator -->
  <div
    class="w-8 text-center meta transition-colors duration-fast"
    style={isCurrent
      ? 'color: var(--color-amber-400); font-weight: 500;'
      : 'color: var(--text-muted);'}
  >
    {#if isCurrent && player.isPlaying}
      <div class="now-playing-indicator mx-auto" style="--accent: var(--color-amber-400);">
        <span style="background: var(--color-amber-400);"></span>
        <span style="background: var(--color-amber-400);"></span>
        <span style="background: var(--color-amber-400);"></span>
        <span style="background: var(--color-amber-400);"></span>
      </div>
    {:else}
      <span class="group-hover:hidden">{index !== undefined ? index + 1 : track.track || '—'}</span>
      <span
        class="hidden group-hover:inline"
        style="color: var(--text-primary);"
        aria-hidden="true"
      >
        <Play size={14} fill="currentColor" class="inline" />
      </span>
    {/if}
  </div>

  <!-- Cover art + title/artist -->
  <div class="min-w-0 flex items-center gap-3">
    <Artwork
      src={coverUrl}
      alt={track.title}
      fallbackIcon={Music}
      fadeIn={false}
      className="w-9 h-9 rounded-lg shrink-0"
    />
    <div class="min-w-0">
      <p
        class="text-sm truncate leading-snug transition-colors duration-fast"
        style={isCurrent
          ? 'color: var(--color-amber-400); font-weight: 500;'
          : 'color: var(--text-primary);'}
      >
        {track.title}
      </p>
      <p class="text-xs truncate leading-snug mt-0.5" style="color: var(--text-tertiary);">
        {track.artist || ''}{showYear && track.year ? ` · ${track.year}` : ''}
        {#if compact}
          <!-- Compact rows drop the Duration grid column below 768px, so the
               duration moves here (hidden again at ≥768px where the column
               is present — see .track-row-sub-duration). -->
          <span class="track-row-sub-duration"> · {formatDuration(track.duration)}</span>
        {/if}
      </p>
    </div>
    {#if isDownloaded}
      <CloudCheck size={14} class="shrink-0" style="color: var(--color-teal-400);" />
    {/if}
  </div>

  <!-- Duration -->
  <span class="track-row-duration meta text-right" style="color: var(--text-muted);">
    {formatDuration(track.duration)}
  </span>

  <!-- Actions.
       Touch/coarse-pointer model (P0-8): a persistent ⋯ overflow button (real
       44px box — a touch halo would collide with StarButton's, DESIGN.md §5)
       owns the queue/playlist actions. Fine-pointer devices keep the two
       hover-revealed quick actions as progressive enhancement, revealed on
       hover AND on keyboard focus (`focus-visible:opacity-100` — an
       opacity-0 button used to be tabbable but never became visible).
       The two clusters are media-gated so exactly one is in the a11y/focus
       tree at a time.
       gap-3 (was gap-1): StarButton carries a 44px touch halo that reaches
       13px past its 18px box, so 4px of gap would have sat it on top of the
       playlist button (8px only halves that). The extra 8px comes out of the
       16px grid gap between the duration and action columns (the cluster is
       `justify-end` and overflows to the left), not out of the text. -->
  <div bind:this={actionsRef} class="relative flex items-center gap-3 w-full justify-end">
    <!-- Fine-pointer quick actions (hover/focus reveal) -->
    <div class="row-actions">
      <button
        type="button"
        onclick={() => player.addToQueue(track)}
        class="p-1 rounded opacity-0 group-hover:opacity-100 focus-visible:opacity-100 transition-opacity"
        style="color: var(--text-tertiary);"
        aria-label="Add {track.title} to queue"
      >
        <ListPlus size={14} />
      </button>
      <button
        type="button"
        onclick={(e) => {
          playlistTrigger = e.currentTarget;
          void openPlaylistMenu();
        }}
        class="p-1 rounded opacity-0 group-hover:opacity-100 focus-visible:opacity-100 transition-opacity"
        style="color: var(--text-tertiary);"
        aria-label="Add {track.title} to playlist"
        aria-expanded={showPlaylistMenu}
        aria-haspopup="menu"
      >
        <ListMusic size={14} />
      </button>
    </div>

    <!-- Coarse-pointer persistent overflow (visible at rest) -->
    <button
      type="button"
      bind:this={overflowBtn}
      class="overflow-toggle"
      aria-label="More actions for {track.title}"
      aria-expanded={showOverflowMenu}
      aria-haspopup="menu"
      onclick={() => {
        showPlaylistMenu = false;
        showOverflowMenu = !showOverflowMenu;
      }}
      onkeydown={menuKeydown}
    >
      <MoreHorizontal size={18} />
    </button>

    {#if showOverflowMenu}
      <div
        class="absolute right-0 top-full z-20 mt-1 min-w-44 rounded-lg border p-1 shadow-xl track-row-menu"
        style="background: var(--color-surface-2); border-color: var(--border);"
        role="menu"
        tabindex="-1"
        aria-label="More actions for {track.title}"
        onkeydown={menuKeydown}
      >
        <button
          type="button"
          role="menuitem"
          class="track-row-menu-item"
          onclick={() => {
            showOverflowMenu = false;
            player.addToQueue(track);
          }}
        >
          Add to queue
        </button>
        <button
          type="button"
          role="menuitem"
          class="track-row-menu-item"
          onclick={() => {
            showOverflowMenu = false;
            playlistTrigger = overflowBtn;
            void openPlaylistMenu();
          }}
        >
          Add to playlist
        </button>
        <button
          type="button"
          role="menuitem"
          class="track-row-menu-item"
          onclick={() => {
            showOverflowMenu = false;
            void playMoreLikeThis(track.id);
          }}
        >
          More like this
        </button>
        <button
          type="button"
          role="menuitem"
          class="track-row-menu-item"
          onclick={() => {
            showOverflowMenu = false;
            void goto(`/track/${track.id}`);
          }}
        >
          View track details
        </button>
        <!-- Ticket 35: the row's five-star control lives here — the grid's
             action column has no room for five 44px targets, and this is the
             menu touch (P0-8) already owns. Renders nothing when the server
             has reported it cannot store ratings. -->
        <div class="track-row-menu-rating">
          <RatingStars id={track.id} type="track" rating={track.rating} label={track.title} />
        </div>
      </div>
    {/if}

    {#if showPlaylistMenu}
      <div
        class="absolute right-0 top-full z-20 mt-1 min-w-44 max-h-56 overflow-y-auto rounded-lg border p-1 shadow-xl track-row-menu"
        style="background: var(--color-surface-2); border-color: var(--border);"
        role="menu"
        tabindex="-1"
        aria-label="Choose playlist"
        onkeydown={menuKeydown}
      >
        {#if isLoadingPlaylists}
          <p class="px-3 py-2 text-sm" style="color: var(--text-tertiary);">Loading…</p>
        {:else if playlists.length === 0}
          <p class="px-3 py-2 text-sm" style="color: var(--text-tertiary);">
            <!-- Every playlist on this server is smart (server-owned), so the
                 list is empty without the library being empty. -->
            {playlistCount > 0 ? 'No editable playlists' : 'No playlists yet'}
          </p>
        {:else}
          {#each playlists as pl (pl.id)}
            <!-- aria-disabled, not disabled: a native `disabled` would drop
                 keyboard focus out of the open menu mid-add. `addToPlaylist`
                 re-entry is already guarded, so the button stays focusable
                 while the request is in flight. -->
            <button
              type="button"
              role="menuitem"
              aria-disabled={isAdding || undefined}
              onclick={() => void addToPlaylist(pl.id, pl.name)}
              class="track-row-menu-item truncate aria-disabled:opacity-50"
              style="color: var(--text-primary);"
            >
              {pl.name}
            </button>
          {/each}
        {/if}
      </div>
    {/if}

    <StarButton id={track.id} type="track" starred={!!track.starred} label={track.title} />
  </div>
</div>

<style>
  /* ——— Row play control ———
     Stretched over the content area of the row's padding box, so the mouse
     target is identical to the old row-wide handler. Transparent so the row's
     hover and "currently playing" tints show through; the action cluster is a
     positioned sibling and therefore still paints (and clicks) above it. */
  .row-play {
    position: absolute;
    inset: 0;
    background: transparent;
    cursor: pointer;
  }

  /* ——— Pointer-capability gating (P0-8) ———
     Base rules = the fine-pointer default (also what jsdom sees: media
     queries never apply there, so behaviour tests exercise the desktop
     path while source assertions pin the coarse rules).

     `display:none` (not opacity) on the hidden cluster: an opacity-0
     control is still focusable and still tappable — exactly the invisible-
     button bug this replaces. Exactly one cluster is ever in the a11y tree. */
  .overflow-toggle {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    /* Real 44px box (DESIGN.md §5): a ::after halo would reach past
       StarButton's own halo and steal one of the pair's taps. */
    min-height: 2.75rem;
    min-width: 2.75rem;
    border-radius: var(--radius-md);
    color: var(--text-tertiary);
    transition:
      color var(--transition-fast),
      background-color var(--transition-fast);
  }

  .overflow-toggle:hover {
    color: var(--text-primary);
    background: rgba(255, 255, 255, 0.06);
  }

  @media (hover: hover) and (pointer: fine) {
    .overflow-toggle {
      display: none;
    }
  }

  @media (pointer: coarse), (hover: none) {
    .row-actions {
      display: none;
    }
  }

  /* Shared popup styling — one source for the overflow and playlist menus
     (they used to be two hand-copied Tailwind strings that could drift). */
  .track-row-menu-item {
    display: flex;
    align-items: center;
    width: 100%;
    text-align: left;
    padding: 0.75rem;
    font-size: var(--text-sm);
    line-height: 1.25rem;
    color: var(--text-primary);
    border-radius: var(--radius-md);
    transition: background-color var(--transition-fast);
  }

  .track-row-menu-item:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.1);
  }

  .track-row-menu-item:disabled {
    opacity: 0.5;
  }

  /* Ticket 35 — five-star block at the foot of the overflow menu, separated
     from the action items above it. The menu grows to fit the 5×44px strip;
     `min-width: 44` on the menu is a floor, not a cap. */
  .track-row-menu-rating {
    display: flex;
    justify-content: center;
    margin-top: 0.25rem;
    padding-top: 0.25rem;
    border-top: 1px solid var(--border-subtle);
  }

  /* ——— Compact grid variant support (P0-7, see app.css) ———
     The column math lives in app.css next to `.track-row-grid`; only the
     pieces that would collide with Tailwind utilities (`px-4`) or with the
     component's own markup live here. Unlayered, so they win over the
     utilities layer without `!important`. */
  @media (max-width: 767.98px) {
    .track-row-grid--compact {
      padding-inline: 0.75rem;
    }

    .track-row-grid--compact .track-row-duration {
      display: none;
    }

    .track-row-sub-duration {
      display: inline;
    }
  }

  .track-row-sub-duration {
    display: none;
  }
</style>
