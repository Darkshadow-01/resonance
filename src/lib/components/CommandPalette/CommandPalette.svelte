<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { commandPalette } from '$lib/stores/commandPalette.svelte';
  import { COMMANDS } from './commands';
  import { rankCommands } from './fuzzy';
  import { cycleFocus } from './focusTrap';
  import ShortcutHelp from './ShortcutHelp.svelte';
  import { paletteShortcutLabel } from './platform';
  import { Search, Music, Disc3, UserRound, ListMusic, Sparkles, X } from '@lucide/svelte';
  import { toast } from '$lib/stores/toast.svelte';
  import { player } from '$lib/stores/player.svelte';
  import { auth } from '$lib/stores/auth.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { formatSourceCompact, parseTrackAudioFormat } from '$lib/services/audioQuality';
  import { formatDuration } from '$lib/utils/format';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import { assertNever } from '$lib/types/exhaustive';
  import {
    SPOTLIGHT_SCOPES,
    clearRecentSpotlightQueries,
    getRecentSpotlightQueries,
    getSpotlightGroupLabel,
    getSpotlightItemId,
    saveRecentSpotlightQuery,
    searchSpotlight,
    type SpotlightItem,
    type SpotlightScope,
  } from '$lib/services/spotlightSearch';
  import type { TrackRow } from '$lib/services/types';

  /**
   * Global unified Spotlight & Command Palette (Ctrl+K / ⌘K).
   * Searches 100% self-hosted local + Navidrome server entities (tracks,
   * albums, artists, playlists) alongside playback & navigation commands.
   */
  const myId = commandPalette.allocateHostId();

  onMount(() => {
    const unregister = commandPalette.registerHost(myId);
    document.addEventListener('keydown', onDocumentKeydown, true);
    return () => {
      document.removeEventListener('keydown', onDocumentKeydown, true);
      unregister();
    };
  });

  const isPrimary = $derived(commandPalette.primaryHostId === myId);
  const open = $derived(commandPalette.isOpen && isPrimary);

  let query = $state('');
  let scope = $state<SpotlightScope>('all');
  let activeIndex = $state(0);
  let inputRef: HTMLInputElement | undefined = $state();
  let panelRef: HTMLElement | undefined = $state();

  let musicItems = $state<SpotlightItem[]>([]);
  let searchSource = $state<'local' | 'server' | 'commands-only'>('commands-only');
  let isSearching = $state(false);
  let recentQueries = $state<string[]>([]);
  let searchSeq = 0;

  const rankedCommandItems = $derived<SpotlightItem[]>(
    scope === 'all' || scope === 'commands'
      ? rankCommands(query, COMMANDS).map((entry) => ({
          kind: 'command' as const,
          command: entry.command,
        }))
      : [],
  );

  const items = $derived<SpotlightItem[]>(
    scope === 'commands'
      ? rankedCommandItems
      : scope === 'all' && query.trim().length === 0
        ? rankedCommandItems
        : [...musicItems, ...rankedCommandItems],
  );

  /** Consecutive same-category/group runs, so the listbox can expose valid ARIA groups. */
  const groups = $derived.by(() => {
    const out: Array<{
      label: string;
      items: Array<{ item: SpotlightItem; id: string; index: number }>;
    }> = [];
    items.forEach((item, index) => {
      const label = getSpotlightGroupLabel(item);
      const id = getSpotlightItemId(item);
      const last = out[out.length - 1];
      if (last && last.label === label) {
        last.items.push({ item, id, index });
      } else {
        out.push({ label, items: [{ item, id, index }] });
      }
    });
    return out;
  });

  const activeItem = $derived(items[activeIndex] ?? null);
  const activeId = $derived(activeItem ? getSpotlightItemId(activeItem) : null);
  const activeIsTrack = $derived(
    activeItem?.kind === 'track' ||
      (activeItem?.kind === 'top-match' && activeItem.target.entity === 'track'),
  );

  // Reset query/scope when opened and move focus to the combobox input.
  $effect(() => {
    if (!open) return;
    query = '';
    scope = 'all';
    activeIndex = 0;
    musicItems = [];
    searchSource = 'commands-only';
    recentQueries = getRecentSpotlightQueries();
    void tick().then(() => inputRef?.focus());
  });

  // Debounced self-hosted music Spotlight search guarded against out-of-order replies.
  $effect(() => {
    if (!open) return;
    const currentQuery = query;
    const currentScope = scope;
    const trimmed = currentQuery.trim();

    if (currentScope === 'commands' || (currentScope === 'all' && trimmed.length === 0)) {
      searchSeq++;
      musicItems = [];
      searchSource = 'commands-only';
      isSearching = false;
      return;
    }

    if (trimmed.length === 0 && currentScope !== 'lossless' && currentScope !== 'downloaded') {
      searchSeq++;
      musicItems = [];
      searchSource = 'local';
      isSearching = false;
      return;
    }

    const seq = ++searchSeq;
    const delayMs = trimmed.length === 0 ? 0 : 90;
    isSearching = true;
    const timer = setTimeout(() => {
      void searchSpotlight(currentQuery, currentScope, COMMANDS)
        .then((res) => {
          if (seq !== searchSeq) return;
          musicItems = res.items.filter((entry) => entry.kind !== 'command');
          searchSource = res.source;
        })
        .catch(() => {
          if (seq !== searchSeq) return;
          musicItems = [];
        })
        .finally(() => {
          if (seq === searchSeq) isSearching = false;
        });
    }, delayMs);

    return () => clearTimeout(timer);
  });

  // Keep activeIndex inside bounds whenever the result list changes.
  $effect(() => {
    if (activeIndex >= items.length) {
      activeIndex = items.length > 0 ? items.length - 1 : 0;
    }
  });

  // Keep the active option scrolled into view.
  $effect(() => {
    if (!open || !activeId) return;
    const el = document.getElementById(activeId);
    if (typeof el?.scrollIntoView === 'function') el.scrollIntoView({ block: 'nearest' });
  });

  function move(delta: number): void {
    const count = items.length;
    if (count === 0) return;
    activeIndex = (activeIndex + delta + count) % count;
  }

  function recordQueryIfNonEmpty(): void {
    const trimmed = query.trim();
    if (trimmed) {
      recentQueries = saveRecentSpotlightQuery(trimmed);
    }
  }

  function itemTrack(item: SpotlightItem): TrackRow | null {
    if (item.kind === 'track') return item.track;
    if (item.kind === 'top-match' && item.target.entity === 'track') return item.target.track;
    return null;
  }

  function itemTitle(item: SpotlightItem): string {
    switch (item.kind) {
      case 'command':
        return item.command.title;
      case 'track':
        return item.track.title;
      case 'album':
        return item.album.name;
      case 'artist':
        return item.artist.name;
      case 'playlist':
        return item.playlist.name;
      case 'top-match': {
        switch (item.target.entity) {
          case 'track':
            return item.target.track.title;
          case 'album':
            return item.target.album.name;
          case 'artist':
            return item.target.artist.name;
          case 'playlist':
            return item.target.playlist.name;
          default:
            return assertNever(item.target);
        }
      }
      default:
        return assertNever(item);
    }
  }

  function itemSubtitle(item: SpotlightItem): string | null {
    switch (item.kind) {
      case 'command':
        return null;
      case 'track': {
        const parts = [item.track.artist, item.track.album].filter(Boolean);
        return parts.join(' — ') || 'Track';
      }
      case 'album': {
        const year = item.album.year ? ` · ${item.album.year}` : '';
        return `${item.album.artist || 'Album'}${year}`;
      }
      case 'artist':
        return item.artist.album_count != null
          ? `${item.artist.album_count} ${item.artist.album_count === 1 ? 'album' : 'albums'}`
          : 'Artist';
      case 'playlist':
        return item.playlist.song_count != null
          ? `${item.playlist.song_count} ${item.playlist.song_count === 1 ? 'track' : 'tracks'}`
          : 'Playlist';
      case 'top-match': {
        switch (item.target.entity) {
          case 'track': {
            const parts = [item.target.track.artist, item.target.track.album].filter(Boolean);
            return parts.join(' — ') || 'Track';
          }
          case 'album':
            return item.target.album.artist || 'Album';
          case 'artist':
            return 'Artist';
          case 'playlist':
            return 'Playlist';
          default:
            return assertNever(item.target);
        }
      }
      default:
        return assertNever(item);
    }
  }

  function itemMeta(item: SpotlightItem): string | null {
    const track = itemTrack(item);
    if (track) {
      const fmt = formatSourceCompact(parseTrackAudioFormat(track));
      const dur = formatDuration(track.duration);
      return fmt ? `${fmt} · ${dur}` : dur;
    }
    if (item.kind === 'command') return null;
    if (item.kind === 'top-match') {
      switch (item.target.entity) {
        case 'track':
          return null;
        case 'album':
          return 'Album';
        case 'artist':
          return 'Artist';
        case 'playlist':
          return 'Playlist';
        default:
          return assertNever(item.target);
      }
    }
    return null;
  }

  function itemCoverId(item: SpotlightItem): string | null {
    switch (item.kind) {
      case 'command':
        return null;
      case 'track':
        return item.track.cover_art;
      case 'album':
        return item.album.cover_art;
      case 'artist':
        return item.artist.cover_art;
      case 'playlist':
        return item.playlist.cover_art;
      case 'top-match': {
        switch (item.target.entity) {
          case 'track':
            return item.target.track.cover_art;
          case 'album':
            return item.target.album.cover_art;
          case 'artist':
            return item.target.artist.cover_art;
          case 'playlist':
            return item.target.playlist.cover_art;
          default:
            return assertNever(item.target);
        }
      }
      default:
        return assertNever(item);
    }
  }

  async function executeItem(
    item: SpotlightItem,
    mode: 'primary' | 'queue-next' = 'primary',
  ): Promise<void> {
    if (mode === 'queue-next') {
      const track = itemTrack(item);
      if (track) {
        recordQueryIfNonEmpty();
        try {
          await player.playNextInQueue(track);
          toast.showToast({
            type: 'success',
            title: 'Queued next',
            message: `${track.title}${track.artist ? ` — ${track.artist}` : ''}`,
          });
        } catch (e: unknown) {
          toast.showToast({
            type: 'error',
            title: 'Queue failed',
            message: sanitizeErrorMessage(e, 'Could not add track to queue.'),
          });
        }
        return;
      }
    }

    if (item.kind !== 'command') {
      recordQueryIfNonEmpty();
    }

    // Close first: focus returns cleanly before navigation or playback settles.
    commandPalette.close();

    try {
      switch (item.kind) {
        case 'command':
          await item.command.run();
          break;
        case 'track':
          await player.playTrack(item.track, [item.track]);
          break;
        case 'album':
          await goto(resolve('/album/[id]', { id: item.album.id }));
          break;
        case 'artist':
          await goto(resolve('/artist/[id]', { id: item.artist.id }));
          break;
        case 'playlist':
          await goto(resolve('/playlist/[id]', { id: item.playlist.id }));
          break;
        case 'top-match': {
          switch (item.target.entity) {
            case 'track':
              await player.playTrack(item.target.track, [item.target.track]);
              break;
            case 'album':
              await goto(resolve('/album/[id]', { id: item.target.album.id }));
              break;
            case 'artist':
              await goto(resolve('/artist/[id]', { id: item.target.artist.id }));
              break;
            case 'playlist':
              await goto(resolve('/playlist/[id]', { id: item.target.playlist.id }));
              break;
            default:
              return assertNever(item.target);
          }
          break;
        }
        default:
          return assertNever(item);
      }
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: item.kind === 'command' ? 'Command failed' : 'Action failed',
        message: sanitizeErrorMessage(e, 'That action could not run.'),
      });
    }
  }

  function runAt(index: number): void {
    const item = items[index];
    if (item) void executeItem(item, 'primary');
  }

  function runActive(mode: 'primary' | 'queue-next'): void {
    if (activeItem) void executeItem(activeItem, mode);
  }

  function onDocumentKeydown(event: KeyboardEvent): void {
    if (!open) return;

    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      commandPalette.close();
      return;
    }
    if (event.key === 'Tab') {
      event.preventDefault();
      if (panelRef) cycleFocus(panelRef, event.shiftKey);
      return;
    }
    if (event.isComposing) return;

    if (event.key === 'ArrowDown') {
      event.preventDefault();
      move(1);
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      move(-1);
    } else if (event.key === 'Home' && items.length > 0) {
      event.preventDefault();
      activeIndex = 0;
    } else if (event.key === 'End' && items.length > 0) {
      event.preventDefault();
      activeIndex = items.length - 1;
    } else if (event.key === 'Enter') {
      event.preventDefault();
      runActive(event.shiftKey ? 'queue-next' : 'primary');
    }
  }
</script>

{#if open}
  <div class="cp-overlay">
    <button
      type="button"
      class="cp-backdrop"
      tabindex="-1"
      aria-label="Close command palette"
      onclick={() => commandPalette.close()}
    ></button>

    <div
      class="cp-panel"
      role="dialog"
      aria-modal="true"
      aria-label="Command palette"
      bind:this={panelRef}
    >
      <!-- Scope strip & recent chips precede the combobox in DOM order so pressing
           Tab from the input advances directly to the first option (`cp-opt-go-home`). -->
      <div class="cp-scopes" role="toolbar" aria-label="Search scope">
        {#each SPOTLIGHT_SCOPES as tab (tab.id)}
          <button
            type="button"
            class="cp-scope-btn"
            class:cp-scope-btn-active={scope === tab.id}
            aria-pressed={scope === tab.id}
            onclick={() => {
              scope = tab.id;
              activeIndex = 0;
              inputRef?.focus();
            }}
          >
            {tab.label}
          </button>
        {/each}
      </div>

      {#if query.trim().length === 0 && recentQueries.length > 0}
        <div class="cp-recents" aria-label="Recent searches">
          <span class="meta cp-recents-label">Recent</span>
          {#each recentQueries as recent (recent)}
            <button
              type="button"
              class="cp-recent-btn"
              onclick={() => {
                query = recent;
                activeIndex = 0;
                inputRef?.focus();
              }}
            >
              {recent}
            </button>
          {/each}
          <button
            type="button"
            class="cp-recent-clear"
            aria-label="Clear recent searches"
            onclick={() => {
              clearRecentSpotlightQueries();
              recentQueries = [];
              inputRef?.focus();
            }}
          >
            <X size={12} aria-hidden="true" />
          </button>
        </div>
      {/if}

      <div class="cp-input-row">
        <Search size={16} class="cp-search-icon" aria-hidden="true" />
        <input
          bind:this={inputRef}
          bind:value={query}
          class="cp-input"
          type="text"
          role="combobox"
          aria-expanded={items.length > 0}
          aria-controls="cp-listbox"
          aria-activedescendant={activeId ?? undefined}
          aria-autocomplete="list"
          aria-label="Type a command"
          placeholder="Search tracks, albums, artists, playlists, or commands…"
          autocomplete="off"
          spellcheck="false"
        />
        {#if isSearching}
          <span class="meta cp-searching" aria-live="polite">Searching</span>
        {/if}
        <kbd class="meta cp-kbd">Esc</kbd>
      </div>

      {#if items.length === 0}
        {#if scope === 'all' || scope === 'commands'}
          <p class="cp-empty" role="status">No commands match &ldquo;{query}&rdquo;</p>
        {:else if query.trim().length === 0}
          <p class="cp-empty" role="status">Type to search {scope} in your library</p>
        {:else}
          <p class="cp-empty" role="status">No {scope} match &ldquo;{query}&rdquo;</p>
        {/if}
      {:else}
        <div class="cp-list" id="cp-listbox" role="listbox" aria-label="Commands">
          {#each groups as group, groupIdx (`${groupIdx}:${group.label}`)}
            <div role="group" aria-label={group.label}>
              <p class="cp-group-label eyebrow" aria-hidden="true">{group.label}</p>
              {#each group.items as entry (entry.id)}
                {@const isActive = entry.index === activeIndex}
                {@const coverUrl = getCoverArtUrl(auth, itemCoverId(entry.item), '96')}
                {@const subtitle = itemSubtitle(entry.item)}
                {@const meta = itemMeta(entry.item)}
                <button
                  type="button"
                  role="option"
                  id={entry.id}
                  aria-selected={isActive}
                  tabindex="-1"
                  class="cp-option"
                  class:cp-option-active={isActive}
                  onclick={() => runAt(entry.index)}
                  onmouseenter={() => (activeIndex = entry.index)}
                >
                  {#if entry.item.kind === 'command'}
                    <entry.item.command.icon size={16} aria-hidden="true" />
                  {:else if coverUrl}
                    <img src={coverUrl} alt="" class="cp-thumb" loading="lazy" />
                  {:else if entry.item.kind === 'track' || (entry.item.kind === 'top-match' && entry.item.target.entity === 'track')}
                    <Music size={16} aria-hidden="true" />
                  {:else if entry.item.kind === 'album' || (entry.item.kind === 'top-match' && entry.item.target.entity === 'album')}
                    <Disc3 size={16} aria-hidden="true" />
                  {:else if entry.item.kind === 'artist' || (entry.item.kind === 'top-match' && entry.item.target.entity === 'artist')}
                    <UserRound size={16} aria-hidden="true" />
                  {:else if entry.item.kind === 'playlist' || (entry.item.kind === 'top-match' && entry.item.target.entity === 'playlist')}
                    <ListMusic size={16} aria-hidden="true" />
                  {:else}
                    <Sparkles size={16} aria-hidden="true" />
                  {/if}

                  <span class="cp-option-copy">
                    <span class="cp-option-title">{itemTitle(entry.item)}</span>
                    {#if subtitle}
                      <span class="cp-option-sub">{subtitle}</span>
                    {/if}
                  </span>

                  {#if meta}
                    <span class="meta tabular-nums cp-option-meta">{meta}</span>
                  {/if}

                  {#if entry.item.kind === 'command' && entry.item.command.shortcut}
                    <kbd class="meta cp-kbd">{entry.item.command.shortcut}</kbd>
                  {/if}
                </button>
              {/each}
            </div>
          {/each}
        </div>
      {/if}

      <div class="cp-footer" aria-hidden="true">
        <span class="meta">↑↓ Navigate</span>
        {#if activeIsTrack}
          <span class="meta">↵ Play · ⇧↵ Next</span>
        {:else}
          <span class="meta">↵ Run</span>
        {/if}
        {#if searchSource !== 'commands-only' && musicItems.length > 0}
          <span class="meta">
            {searchSource === 'server' ? 'Server library' : 'Local library'}
          </span>
        {/if}
        <span class="meta cp-footer-hotkey">{paletteShortcutLabel()}</span>
      </div>
    </div>
  </div>
{/if}

<!-- Same host owns the `?` overlay (ticket 32) so exactly one renders. -->
<ShortcutHelp primary={isPrimary} />

<style>
  .cp-overlay {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding: 8vh 1rem 1rem;
    padding-top: calc(8vh + env(safe-area-inset-top, 0));
    background: rgba(12, 10, 9, 0.56);
    -webkit-backdrop-filter: blur(8px);
    backdrop-filter: blur(8px);
  }

  .cp-backdrop {
    position: absolute;
    inset: 0;
    padding: 0;
    border: 0;
    background: transparent;
    cursor: default;
  }

  .cp-panel {
    position: relative;
    width: min(42rem, 100%);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: rgba(24, 21, 18, 0.78);
    background-image: linear-gradient(
      145deg,
      rgba(255, 255, 255, 0.12) 0%,
      rgba(255, 255, 255, 0.02) 45%,
      rgba(255, 255, 255, 0.05) 100%
    );
    -webkit-backdrop-filter: blur(28px) saturate(195%);
    backdrop-filter: blur(28px) saturate(195%);
    border: 1px solid rgba(255, 255, 255, 0.18);
    border-radius: 1.25rem;
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.22),
      0 24px 64px -16px rgba(0, 0, 0, 0.72);
    animation: cp-in 220ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .cp-scopes {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    padding: 0.6rem 0.75rem 0;
    overflow-x: auto;
  }

  .cp-scope-btn {
    padding: 0.25rem 0.55rem;
    font-size: var(--text-xs);
    font-weight: 500;
    color: var(--text-tertiary);
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--radius-md);
    cursor: pointer;
    white-space: nowrap;
    transition:
      background-color var(--transition-fast),
      color var(--transition-fast),
      border-color var(--transition-fast);
  }

  .cp-scope-btn:hover {
    color: var(--text-primary);
    background: var(--color-surface-2);
  }

  .cp-scope-btn-active {
    color: var(--text-primary);
    background: var(--accent-tint);
    border-color: var(--accent-tint-border);
  }

  .cp-recents {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.35rem;
    padding: 0.45rem 0.75rem 0;
  }

  .cp-recents-label {
    color: var(--text-muted);
    margin-right: 0.15rem;
  }

  .cp-recent-btn {
    padding: 0.15rem 0.45rem;
    font-size: var(--text-xs);
    color: var(--text-secondary);
    background: var(--color-surface-2);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    cursor: pointer;
  }

  .cp-recent-btn:hover {
    color: var(--text-primary);
    border-color: var(--border);
  }

  .cp-recent-clear {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0.2rem;
    color: var(--text-muted);
    background: transparent;
    border: 0;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }

  .cp-recent-clear:hover {
    color: var(--text-primary);
  }

  .cp-input-row {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    margin: 0.65rem 0.75rem;
    padding: 0 1rem;
    min-height: 2.75rem;
    background: var(--color-surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-full);
    transition:
      border-color var(--transition-fast),
      box-shadow var(--transition-fast);
  }

  .cp-input-row:focus-within {
    border-color: var(--accent);
    box-shadow: 0 0 0 3px var(--focus-halo);
  }

  :global(.cp-search-icon) {
    flex-shrink: 0;
    color: var(--text-muted);
  }

  .cp-input {
    flex: 1;
    min-width: 0;
    padding: 0.6rem 0;
    background: transparent;
    border: 0;
    outline: none;
    color: var(--input-text);
    font-size: var(--text-sm);
  }

  .cp-input::placeholder {
    color: var(--input-placeholder);
  }

  .cp-searching {
    color: var(--text-muted);
    white-space: nowrap;
  }

  .cp-kbd {
    flex-shrink: 0;
    padding: 0.15rem 0.45rem;
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    background: var(--color-surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    white-space: nowrap;
  }

  .cp-input-row .cp-kbd {
    background: var(--color-surface-1);
  }

  .cp-list {
    max-height: min(52vh, 28rem);
    overflow-y: auto;
    padding: 0 0.5rem 0.5rem;
  }

  .cp-group-label {
    margin: 0.75rem 0.5rem 0.35rem;
    color: var(--text-muted);
  }

  .cp-option {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    width: 100%;
    min-height: 2.75rem;
    padding: 0.45rem 0.75rem;
    text-align: left;
    color: var(--text-secondary);
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--radius-lg);
    cursor: pointer;
    transition:
      background-color var(--transition-fast),
      color var(--transition-fast);
  }

  .cp-option:hover {
    background: var(--color-surface-2);
    color: var(--text-primary);
  }

  .cp-option-active {
    background: var(--accent-tint);
    border-color: var(--accent-tint-border);
    color: var(--text-primary);
  }

  .cp-option-active :global(svg) {
    color: var(--accent);
  }

  .cp-thumb {
    width: 2rem;
    height: 2rem;
    flex-shrink: 0;
    border-radius: var(--radius-sm);
    object-fit: cover;
    background: var(--color-surface-2);
  }

  .cp-option-copy {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.05rem;
  }

  .cp-option-title {
    min-width: 0;
    font-size: var(--text-sm);
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .cp-option-sub {
    min-width: 0;
    font-size: var(--text-xs);
    color: var(--text-tertiary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .cp-option-meta {
    flex-shrink: 0;
    color: var(--text-muted);
    white-space: nowrap;
  }

  .cp-empty {
    margin: 0;
    padding: 1.25rem 1rem;
    text-align: center;
    font-size: var(--text-sm);
    color: var(--text-tertiary);
  }

  .cp-footer {
    display: flex;
    align-items: center;
    gap: 1rem;
    padding: 0.6rem 1rem;
    color: var(--text-muted);
    background: var(--color-surface-2);
    border-top: 1px solid var(--border-subtle);
  }

  .cp-footer-hotkey {
    margin-left: auto;
    padding: 0.15rem 0.45rem;
    background: var(--color-surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    color: var(--text-tertiary);
  }

  @keyframes cp-in {
    from {
      opacity: 0;
      transform: translateY(-6px) scale(0.98);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .cp-panel,
    .cp-scope-btn,
    .cp-input-row,
    .cp-option {
      animation: none;
      transition: none;
    }
  }
</style>
