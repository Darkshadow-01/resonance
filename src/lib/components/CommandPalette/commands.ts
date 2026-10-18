import { goto } from '$app/navigation';
import { resolve } from '$app/paths';
import { get } from 'svelte/store';
import { page } from '$app/stores';
import { tick } from 'svelte';
import { player } from '$lib/stores/player.svelte';
import { runSync, runFullSync } from '$lib/services/sync';
import { syncProgress } from '$lib/stores/sync-progress.svelte';
import type { LucideIcon } from '@lucide/svelte';
import {
  Home,
  Search,
  Tag,
  ListMusic,
  CloudDownload,
  Settings,
  Play,
  SkipBack,
  SkipForward,
  Shuffle,
  Repeat,
  Volume2,
  ListVideo,
  Trash2,
  RefreshCw,
  RotateCcw,
  Activity,
  FolderTree,
} from '@lucide/svelte';

export type CommandCategory = 'Navigation' | 'Playback' | 'Queue' | 'Sync';

export interface Command {
  id: string;
  title: string;
  category: CommandCategory;
  /** Extra fuzzy-match terms beyond the title. */
  keywords: string[];
  /** Display-only shortcut hint (rendered in a mono `kbd` chip). */
  shortcut?: string;
  icon: LucideIcon;
  run: () => void | Promise<void>;
}

/**
 * Navigate to Search (unless already there) and put the caret in the field.
 *
 * The search input is the page's only `input[type="search"]` — matched by its
 * stable aria-label so the command does not depend on markup position.
 */
async function focusSearch(): Promise<void> {
  const onSearch = get(page).url.pathname === '/search';
  if (!onSearch) await goto(resolve('/search'));
  await tick();
  const find = () => document.querySelector<HTMLInputElement>('input[aria-label="Search library"]');
  const input = find();
  if (input) {
    input.focus();
    input.select();
    return;
  }
  // Navigation just settled but the page may not have painted yet — one retry.
  await new Promise((resolve) => setTimeout(resolve, 50));
  find()?.focus();
}

/** Incremental sync — guarded so the palette cannot stack a second run. */
function syncLibrary(): void {
  if (syncProgress.isSyncing) return;
  void runSync();
}

/** Full resync (`start_sync`) — same guard as {@link syncLibrary}. */
function fullResync(): void {
  if (syncProgress.isSyncing) return;
  void runFullSync();
}

/**
 * Every command the palette exposes — each one verified against the real
 * implementation before it was added (see the palette spec notes in the
 * delivery report). Deliberately absent: podcasts, radio, gapless, lyrics
 * editing and "Show queue"-via-FullPlayer — none of those surfaces exist.
 */
export const COMMANDS: Command[] = [
  // --- Navigation (routes verified against src/routes/) ---------------------
  {
    id: 'go-home',
    title: 'Go Home',
    category: 'Navigation',
    keywords: ['library', 'main', 'start'],
    shortcut: 'G L',
    icon: Home,
    run: () => goto(resolve('/')),
  },
  {
    id: 'focus-search',
    title: 'Search',
    category: 'Navigation',
    keywords: ['find', 'tracks', 'artists', 'albums', 'focus'],
    icon: Search,
    run: focusSearch,
  },
  {
    id: 'go-browse',
    title: 'Browse genres & years',
    category: 'Navigation',
    keywords: ['genre', 'year', 'tags', 'browse'],
    icon: Tag,
    run: () => goto(resolve('/genres')),
  },
  {
    id: 'go-folders',
    title: 'Browse folders',
    category: 'Navigation',
    keywords: ['folder', 'directory', 'files', 'tree', 'server', 'path'],
    icon: FolderTree,
    run: () => goto(resolve('/folders')),
  },
  {
    id: 'go-playlists',
    title: 'Playlists',
    category: 'Navigation',
    keywords: ['playlist', 'mixes', 'saved'],
    icon: ListMusic,
    run: () => goto(resolve('/playlists')),
  },
  {
    id: 'go-downloads',
    title: 'Downloads',
    category: 'Navigation',
    keywords: ['offline', 'synced', 'local'],
    icon: CloudDownload,
    run: () => goto(resolve('/downloads')),
  },
  {
    id: 'go-settings',
    title: 'Settings',
    category: 'Navigation',
    keywords: ['preferences', 'options', 'config', 'server'],
    icon: Settings,
    run: () => goto(resolve('/settings')),
  },
  {
    // Ticket 40 — the panel is deliberately unlinked: this command is its
    // only entry point (no nav item, no settings row).
    id: 'go-diagnostics',
    title: 'Diagnostics',
    category: 'Navigation',
    keywords: ['metrics', 'performance', 'debug', 'health', 'report', 'logs'],
    icon: Activity,
    run: () => goto(resolve('/diagnostics')),
  },

  // --- Playback (player.svelte.ts public methods) ---------------------------
  {
    id: 'toggle-play',
    title: 'Play / Pause',
    category: 'Playback',
    keywords: ['start', 'stop', 'toggle'],
    shortcut: 'Space',
    icon: Play,
    run: () => player.togglePlay(),
  },
  {
    id: 'next-track',
    title: 'Next track',
    category: 'Playback',
    keywords: ['skip', 'forward'],
    shortcut: 'Shift+→',
    icon: SkipForward,
    run: () => player.playNext(),
  },
  {
    id: 'previous-track',
    title: 'Previous track',
    category: 'Playback',
    keywords: ['skip', 'back'],
    shortcut: 'Shift+←',
    icon: SkipBack,
    run: () => player.playPrevious(),
  },
  {
    id: 'toggle-shuffle',
    title: 'Toggle shuffle',
    category: 'Playback',
    keywords: ['random', 'order'],
    icon: Shuffle,
    run: () => player.toggleShuffle(),
  },
  {
    id: 'toggle-repeat',
    title: 'Toggle repeat',
    category: 'Playback',
    keywords: ['loop', 'repeat', 'one', 'all'],
    icon: Repeat,
    run: () => player.toggleRepeat(),
  },
  {
    id: 'toggle-mute',
    title: 'Mute / Unmute',
    category: 'Playback',
    keywords: ['volume', 'sound', 'audio'],
    shortcut: 'M',
    // No dedicated mute method exists — mirrors the global KeyM handler.
    icon: Volume2,
    run: () => player.setVolume(player.volume > 0 ? 0 : 1),
  },

  // --- Queue (queue state lives in player.svelte.ts / QueueManager) ---------
  {
    id: 'show-queue',
    title: 'Show queue',
    category: 'Queue',
    keywords: ['upcoming', 'playing', 'list', 'next up'],
    icon: ListVideo,
    // Route, not dialog (ticket 25): the queue is linkable and Back-closes.
    run: () => goto(resolve('/queue')),
  },
  {
    id: 'clear-queue',
    title: 'Clear queue',
    category: 'Queue',
    keywords: ['empty', 'remove', 'stop'],
    icon: Trash2,
    run: () => player.clearQueue(),
  },

  // --- Sync (sync.ts exports runSync / runFullSync) --------------------------
  {
    id: 'sync-library',
    title: 'Sync library',
    category: 'Sync',
    keywords: ['refresh', 'update', 'delta'],
    icon: RefreshCw,
    run: syncLibrary,
  },
  {
    id: 'full-resync',
    title: 'Full resync',
    category: 'Sync',
    keywords: ['full', 'rebuild', 'everything', 're-download'],
    icon: RotateCcw,
    run: fullResync,
  },
];
