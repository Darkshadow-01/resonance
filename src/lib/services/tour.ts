export type TourStatus = 'idle' | 'active' | 'paused' | 'skipped' | 'completed';

export interface TourState {
  status: TourStatus;
  stepIndex: number;
}

export interface TourTarget {
  selector: string;
  prompt: string;
}

export interface TourStep {
  id: 'library' | 'navigation' | 'player' | 'queue' | 'settings';
  area: string;
  title: string;
  body: string;
  prompt: string;
  targets: readonly TourTarget[];
}

export const TOUR_STORAGE_KEY = 'resonance.tour';

export const DEFAULT_TOUR_STATE: TourState = { status: 'idle', stepIndex: 0 };

export const TOUR_STEPS: readonly TourStep[] = [
  {
    id: 'library',
    area: 'Library',
    title: 'Your library, indexed locally',
    body: 'Albums, artists, playlists and folders live in your Synced catalog, so browsing stays instant — even when the network drops.',
    prompt: 'Click Library in the sidebar to open your collection.',
    targets: [
      {
        selector: '[data-tour="nav-library"]',
        prompt: 'Click Library in the sidebar to open your collection.',
      },
    ],
  },
  {
    id: 'navigation',
    area: 'Navigation',
    title: 'Move around quickly',
    body: 'The navigation rail takes you between Home, Shelf, Library and more. Search and the command palette jump anywhere.',
    prompt: 'Click Home in the sidebar to return to your dashboard.',
    targets: [
      {
        selector: '[data-tour="nav-home"]',
        prompt: 'Click Home in the sidebar to return to your dashboard.',
      },
    ],
  },
  {
    id: 'player',
    area: 'Player',
    title: 'The player stays with you',
    body: 'The player dock appears while a track plays — play or pause, skip, seek, change volume and pick your output without leaving the page.',
    prompt: 'Start a track to bring up the player dock.',
    targets: [
      {
        selector: '[data-tour="player-dock"]',
        prompt: 'Click play or pause in the player dock to try it out.',
      },
      {
        selector: '[data-tour="play-album"]',
        prompt: 'Click Play album to start a track and bring up the player dock.',
      },
      {
        selector: '[data-tour="dock-toggle"]',
        prompt: 'Play a track to bring up the dock, or click here to move the dock top or bottom.',
      },
    ],
  },
  {
    id: 'queue',
    area: 'Queue',
    title: "Know what's playing next",
    body: 'The queue shows upcoming tracks and lets you reorder or remove them. Open it from the sidebar or straight from the player dock.',
    prompt: "Click Queue in the sidebar to see what's up next.",
    targets: [
      {
        selector: '[data-tour="nav-queue"]',
        prompt: "Click Queue in the sidebar to see what's up next.",
      },
    ],
  },
  {
    id: 'settings',
    area: 'Settings',
    title: 'Make Resonance yours',
    body: 'Audio quality, downloads, cache, appearance and your offline-first defaults live in Settings. You can replay this tour there any time.',
    prompt: 'Click Settings in the sidebar to tune the app — and replay this tour later.',
    targets: [
      {
        selector: '[data-tour="nav-settings"]',
        prompt: 'Click Settings in the sidebar to tune the app — and replay this tour later.',
      },
    ],
  },
];

const STATUSES: readonly TourStatus[] = ['idle', 'active', 'paused', 'skipped', 'completed'];

export function decodeTourState(raw: string): TourState {
  try {
    const parsed = JSON.parse(raw) as Partial<TourState>;
    if (!parsed || typeof parsed !== 'object') return { ...DEFAULT_TOUR_STATE };
    const status = STATUSES.includes(parsed.status as TourStatus)
      ? (parsed.status as TourStatus)
      : 'idle';
    const index = Number(parsed.stepIndex);
    const stepIndex =
      Number.isInteger(index) && index >= 0 && index < TOUR_STEPS.length ? index : 0;
    return { status, stepIndex };
  } catch {
    return { ...DEFAULT_TOUR_STATE };
  }
}
