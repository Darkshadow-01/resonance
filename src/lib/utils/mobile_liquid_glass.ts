/**
 * Pure UI helpers and geometric contracts for the iOS / Android Liquid Glass mobile tier.
 * Kept framework-agnostic so both Svelte views and node:test suites can import it directly.
 */

export type BrowseTileKey =
  'emerald' | 'violet' | 'cobalt' | 'crimson' | 'amber' | 'rose' | 'teal' | 'ochre';

export interface BrowseTileTheme {
  readonly key: BrowseTileKey;
  readonly className: `genre-tile-${BrowseTileKey}`;
  readonly fromVar: `--tile-${BrowseTileKey}-a`;
  readonly toVar: `--tile-${BrowseTileKey}-b`;
}

export const BROWSE_TILE_THEMES: readonly BrowseTileTheme[] = [
  {
    key: 'emerald',
    className: 'genre-tile-emerald',
    fromVar: '--tile-emerald-a',
    toVar: '--tile-emerald-b',
  },
  {
    key: 'violet',
    className: 'genre-tile-violet',
    fromVar: '--tile-violet-a',
    toVar: '--tile-violet-b',
  },
  {
    key: 'cobalt',
    className: 'genre-tile-cobalt',
    fromVar: '--tile-cobalt-a',
    toVar: '--tile-cobalt-b',
  },
  {
    key: 'crimson',
    className: 'genre-tile-crimson',
    fromVar: '--tile-crimson-a',
    toVar: '--tile-crimson-b',
  },
  {
    key: 'amber',
    className: 'genre-tile-amber',
    fromVar: '--tile-amber-a',
    toVar: '--tile-amber-b',
  },
  { key: 'rose', className: 'genre-tile-rose', fromVar: '--tile-rose-a', toVar: '--tile-rose-b' },
  { key: 'teal', className: 'genre-tile-teal', fromVar: '--tile-teal-a', toVar: '--tile-teal-b' },
  {
    key: 'ochre',
    className: 'genre-tile-ochre',
    fromVar: '--tile-ochre-a',
    toVar: '--tile-ochre-b',
  },
] as const;

const CURATED_GENRE_HINTS: ReadonlyArray<[RegExp, BrowseTileKey]> = [
  [/hip[\s-]?hop|rap|trap|drill/i, 'cobalt'],
  [/r&b|soul|neo[\s-]?soul|funk/i, 'violet'],
  [/pop|dance|synth|disco|k[\s-]?pop/i, 'rose'],
  [/rock|metal|punk|alt|indie|grunge/i, 'crimson'],
  [/jazz|blues|acoustic|country|americana/i, 'amber'],
  [/folk|latin|reggae|afro|world|bossa/i, 'ochre'],
  [/electronic|house|techno|dub/i, 'teal'],
  [/ambient|chill|lo[\s-]?fi|classical|soundtrack|score|instrumental|piano/i, 'emerald'],
];

/**
 * Deterministic category-to-palette mapper for 2-column vibrant browse cards.
 * Recognizes common genre names first, then hashes consistently into the palette ring.
 */
export function pickBrowseTileTheme(label: string, fallbackIndex = 0): BrowseTileTheme {
  const normalized = label.trim();
  if (normalized) {
    for (const [pattern, key] of CURATED_GENRE_HINTS) {
      if (pattern.test(normalized)) {
        const matched = BROWSE_TILE_THEMES.find((t) => t.key === key);
        if (matched) return matched;
      }
    }
    let hash = 2166136261;
    for (let i = 0; i < normalized.length; i++) {
      hash ^= normalized.charCodeAt(i);
      hash = Math.imul(hash, 16777619);
    }
    const idx = Math.abs(hash) % BROWSE_TILE_THEMES.length;
    return BROWSE_TILE_THEMES[idx]!;
  }
  return BROWSE_TILE_THEMES[Math.abs(fallbackIndex) % BROWSE_TILE_THEMES.length]!;
}

export type LyricLineFocusState = 'active' | 'near' | 'far' | 'untracked';

/**
 * Focal-depth tier for Apple Music Sing-style synced lyrics.
 * Keeps adjacent lines readable while gently softening distant lines.
 */
export function classifyLyricLineFocus(index: number, activeIndex: number): LyricLineFocusState {
  if (activeIndex < 0) return 'untracked';
  const distance = Math.abs(index - activeIndex);
  if (distance === 0) return 'active';
  if (distance <= 2) return 'near';
  return 'far';
}

export interface MobileDockGeometryInput {
  readonly viewportHeightPx: number;
  readonly tabPillHeightPx: number;
  readonly miniPlayerHeightPx: number;
  readonly bottomMarginPx: number;
  readonly gapPx: number;
}

export type MobileDockBudgetResult =
  | {
      readonly kind: 'within-budget';
      readonly totalHeightPx: number;
      readonly viewportShare: number;
    }
  | {
      readonly kind: 'over-budget';
      readonly totalHeightPx: number;
      readonly viewportShare: number;
    };

export const MOBILE_FLOATING_DOCK_SPEC: Omit<MobileDockGeometryInput, 'viewportHeightPx'> = {
  tabPillHeightPx: 48,
  miniPlayerHeightPx: 52,
  bottomMarginPx: 8,
  gapPx: 6,
} as const;

export function evaluateMobileDockBudget(
  input: MobileDockGeometryInput,
  maxShare = 0.15,
): MobileDockBudgetResult {
  const totalHeightPx =
    input.bottomMarginPx + input.tabPillHeightPx + input.gapPx + input.miniPlayerHeightPx;
  const viewportShare = input.viewportHeightPx > 0 ? totalHeightPx / input.viewportHeightPx : 1;
  if (viewportShare <= maxShare) {
    return { kind: 'within-budget', totalHeightPx, viewportShare };
  }
  return { kind: 'over-budget', totalHeightPx, viewportShare };
}
