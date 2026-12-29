<script lang="ts">
  import type { TrackRow } from '$lib/services/types';
  import { player } from '$lib/stores/player.svelte';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { connectivity } from '$lib/stores/connectivity.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { auth } from '$lib/stores/auth.svelte';
  import { formatDuration } from '$lib/utils/format';
  import { getPlaylists } from '$lib/services/queries';
  import { addTrackToPlaylist } from '$lib/services/playlists';
  import { playMoreLikeThis } from '$lib/services/more_like_this';
  import { toast } from '$lib/stores/toast.svelte';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import { parseTrackAudioFormat } from '$lib/services/audioQuality';
  import {
    CloudCheck,
    CloudDownload,
    CornerDownRight,
    ListPlus,
    ListMusic,
    MoreHorizontal,
    Music,
    Play,
  } from '@lucide/svelte';
  import StarButton from '$lib/components/Common/StarButton.svelte';
  import RatingStars from '$lib/components/Common/RatingStars.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import { goto } from '$app/navigation';
  import type { Snippet } from 'svelte';

  let {
    track,
    index,
    queue = [],
    showYear = false,
    menuActions,
  }: {
    track: TrackRow;
    index?: number;
    queue?: TrackRow[];
    /** Append ` · year` to the subtitle (search results). Off by default so
     *  album/playlist rows — where the year is already in the header — stay
     *  as they are. */
    showYear?: boolean;
    /** Extra items appended to the ⋯ overflow menu (playlist route folds
     *  Move up / Move down / Remove in here below `md`, where the side
     *  cluster is hidden — see the mobile row grid note in app.css). The
     *  callback argument closes the menu; injected items call it before
     *  running their action so the popup never outlives its own command. */
    menuActions?: Snippet<[() => void]>;
  } = $props();

  const isCurrent = $derived(player.currentTrack?.id === track.id);
  const coverUrl = $derived(getCoverArtUrl(auth, track.cover_art, '100'));
  const isDownloaded = $derived(downloads.isDownloaded(track.id));
  const isUnavailableOffline = $derived(!connectivity.online && !isDownloaded);
  const credits = $derived([track.artist, track.album].filter(Boolean).join(', '));
  const audioFormat = $derived(parseTrackAudioFormat(track, 0));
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
     (album detail) stay aligned with data rows — and below 768px BOTH
     switch to the shared 3-column mobile template in app.css (index /
     art+title / actions; duration moves to the subtitle, album header's
     Time + spacer hide), so they keep agreeing at every width. The playlist
     route additionally hides its side cluster below `md` and folds Move up
     / Move down / Remove into this row's ⋯ menu (`menuActions`) — that is
     what gives the title real width at 390px (the math is in app.css). -->
<div
  class="group track-row-grid relative px-4 py-2.5 rounded-lg transition-colors duration-fast text-left w-full hover:bg-[var(--track-row-bg-hover)]{isCurrent
    ? ' track-current'
    : ''}"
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
    title={isUnavailableOffline
      ? 'Unavailable offline — download while online to play'
      : fullLabel}
    aria-disabled={isUnavailableOffline ? 'true' : undefined}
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
    style={isCurrent ? 'color: var(--accent); font-weight: 500;' : 'color: var(--text-muted);'}
  >
    {#if isCurrent && player.isPlaying}
      <div class="now-playing-indicator mx-auto">
        <span></span>
        <span></span>
        <span></span>
        <span></span>
      </div>
    {:else}
      <span class="group-hover:hidden">{index !== undefined ? index + 1 : track.track || '—'}</span>
      <span
        class="hidden group-hover:inline"
        style="color: var(--text-primary);"
        aria-hidden="true"
      >
        {#if isUnavailableOffline}
          <CloudDownload size={14} class="inline" />
        {:else}
          <Play size={14} fill="currentColor" class="inline" />
        {/if}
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
    <div class="min-w-0 flex-1">
      <p
        class="text-sm truncate leading-snug transition-colors duration-fast"
        style={isCurrent
          ? 'color: var(--accent); font-weight: 500;'
          : 'color: var(--text-primary);'}
      >
        {track.title}
      </p>
      <p class="text-xs truncate leading-snug mt-0.5" style="color: var(--text-tertiary);">
        {track.artist || ''}{showYear && track.year ? ` · ${track.year}` : ''}
        <!-- The duration column drops below 768px, so the duration moves
             here (in the DOM always; `.track-row-sub-duration` shows it
             below 768px only, where the column is hidden). -->
        <span class="track-row-sub-duration"> · {formatDuration(track.duration)}</span>
      </p>
    </div>
    {#if audioFormat.compactMeta}
      <span
        class="hidden md:inline-block shrink-0 meta tabular-nums text-[var(--text-muted)]"
        title={audioFormat.detailLabel}
      >
        {audioFormat.compactMeta}
      </span>
    {/if}
    {#if isUnavailableOffline}
      <span
        class="inline-flex shrink-0 items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-medium"
        style="background: var(--color-surface-2); color: var(--text-secondary); border: 1px solid var(--border);"
        title="Download while online to play offline"
      >
        <CloudDownload size={12} aria-hidden="true" />
        Unavailable offline
      </span>
    {:else if isDownloaded}
      <CloudCheck
        size={14}
        class="shrink-0"
        style="color: var(--color-teal-400);"
        aria-label="Downloaded"
      />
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
        onclick={() => player.playNextInQueue?.(track)}
        disabled={isUnavailableOffline}
        class="p-1 rounded opacity-0 group-hover:opacity-100 focus-visible:opacity-100 transition-opacity disabled:cursor-not-allowed"
        style="color: var(--text-tertiary);"
        aria-label="Queue {track.title} next"
        title={isUnavailableOffline ? 'Unavailable offline' : 'Play next'}
      >
        <CornerDownRight size={14} />
      </button>
      <button
        type="button"
        onclick={() => player.addToQueue(track)}
        disabled={isUnavailableOffline}
        class="p-1 rounded opacity-0 group-hover:opacity-100 focus-visible:opacity-100 transition-opacity disabled:cursor-not-allowed"
        style="color: var(--text-tertiary);"
        aria-label="Add {track.title} to queue"
        title={isUnavailableOffline ? 'Unavailable offline' : 'Add to queue'}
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
          class="track-row-menu-item disabled:opacity-40"
          disabled={isUnavailableOffline}
          onclick={() => {
            showOverflowMenu = false;
            player.playNextInQueue?.(track);
          }}
        >
          Play next{isUnavailableOffline ? ' (unavailable offline)' : ''}
        </button>
        <button
          type="button"
          role="menuitem"
          class="track-row-menu-item disabled:opacity-40"
          disabled={isUnavailableOffline}
          onclick={() => {
            showOverflowMenu = false;
            player.addToQueue(track);
          }}
        >
          Add to queue{isUnavailableOffline ? ' (unavailable offline)' : ''}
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
        {#if track.album_id}
          <button
            type="button"
            role="menuitem"
            class="track-row-menu-item"
            onclick={() => {
              showOverflowMenu = false;
              void goto(`/album/${track.album_id}`);
            }}
          >
            View album
          </button>
        {/if}
        {#if track.artist_id}
          <button
            type="button"
            role="menuitem"
            class="track-row-menu-item"
            onclick={() => {
              showOverflowMenu = false;
              void goto(`/artist/${track.artist_id}`);
            }}
          >
            View artist
          </button>
        {/if}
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
        <!-- Caller-injected items (playlist reorder/remove). The close
             callback runs first so the menu dismisses even when the item's
             own handler is async or throws. -->
        {#if menuActions}
          {@render menuActions(() => (showOverflowMenu = false))}
        {/if}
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

  /* Shared popup chrome (`.track-row-menu-item`) lives in app.css's
     components layer — TrackRow's menu and the playlist route's injected
     items must share one source, and a scoped class hash can't cross
     components. Only what's local to THIS component stays here. */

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

  /* ——— Mobile row support (app.css owns the grid template + column hides)
     ——— What stays here is only what must be unlayered (to beat Tailwind
     utilities without `!important`) or lives in this component's markup.

     ORDER MATTERS: the base `.track-row-sub-duration` rule comes BEFORE
     the media block deliberately. At ≤767.98px both rules match, so a
     later base `display: none` would beat the media `display: inline` by
     source order — which is exactly how rows ended up showing no duration
     anywhere (the grid column is hidden in app.css's mobile block, and
     the subtitle replacement never won the order tie). Base first, media
     second: the media rule wins where it matches, the base rule is alone
     above 768px. */
  .track-row-sub-duration {
    display: none;
  }

  @media (max-width: 767.98px) {
    /* Below md every row is a touch row, whatever the pointer: the ⋯ is the
       ONE persistent control (it carries queue / playlist / more-like-this /
       details / rating, and the playlist route injects move/remove into it),
       so hover-revealed quick actions leave the layout entirely — otherwise
       a narrow desktop window would show both clusters in a 4.75rem column
       and overflow back over the title. This also lifts the old fine-pointer
       dead end: below md, nothing hides the ⋯ any more, so reorder stays
       reachable when the playlist's side cluster is hidden. */
    .track-row-grid .overflow-toggle {
      display: inline-flex;
    }

    .track-row-grid .row-actions {
      display: none;
    }

    .track-row-sub-duration {
      display: inline;
    }
  }
</style>
