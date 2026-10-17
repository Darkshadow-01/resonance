/**
 * The accent system (DESIGN.md §9.1) — **the accent is one colour, and every
 * other token in the family is derived from it.**
 *
 * The point is not "themes". It is that `--accent` was aliased to
 * `--color-amber-400` while a dozen components wrote `var(--color-amber-400)`
 * *directly*, so the accent role and one literal colour had drifted into the
 * same thing. A preset that only moved `--accent` would have moved half the UI;
 * the swap to `var(--accent)` in those components and this module are the same
 * change and landed together.
 *
 * Two rules from §9.1 are structural here rather than documented-and-hoped:
 *
 * 1. **The foreground is derived, never chosen.** `accentForeground` picks
 *    between the canvas ink and white by measured contrast, so a preset added
 *    later cannot ship a label nobody can read — there is no place to type the
 *    wrong answer.
 * 2. **An inaccessible accent is not shipped.** The ratchet in
 *    `__tests__/accent.test.ts` walks `ACCENT_PRESETS` and asserts every base
 *    clears AA as small text on the *lightest* surface of §2's ladder, and that
 *    the derived foreground clears AA on the accent fill. A fourth preset is
 *    added by editing one array and nothing else; the test fails if it is
 *    unreadable.
 *
 * The **custom picker** §9.1 also asks for is deliberately not here. A preset
 * list is a closed set this ratchet can hold to AA; an arbitrary hex is not, so
 * the picker needs a clamp-or-warn step (and a UI for the warning) that is its
 * own slice. Shipping presets-only is honest about that boundary; claiming a
 * picker that could emit `#ff00ff` while the doc says "an inaccessible accent
 * is not shipped" would not be.
 */
import { hexChannels, ratio } from '$lib/utils/contrast';
import { getAccentId, setAccentId, type AccentId } from './prefs';

/** The canvas ink. Must equal `--color-surface-0`; the ratchet asserts it. */
export const CANVAS_INK = '#141210';

/** White — the other candidate foreground, and the light-mix target. */
export const WHITE = '#ffffff';

export interface AccentPreset {
  id: AccentId;
  label: string;
  /** The *one* colour a preset chooses. Everything else is computed from it. */
  base: string;
  /** One line, in the UI, about what this preset is for. */
  blurb: string;
}

/**
 * The three presets are the three the canon already names — §2's "amber, coral
 * and studio teal on warm charcoal" — not a new palette invented to look like a
 * picker. Amber is byte-identical to the shipped token, so enabling the system
 * changes nothing for the default user.
 *
 * `satisfies` (not `as`) keeps the tuple's literal types, so `ACCENT_PRESETS[0]`
 * is non-optional under `noUncheckedIndexedAccess` and type errors surface at
 * the array rather than in a consumer.
 */
export const ACCENT_PRESETS = [
  {
    id: 'amber',
    label: 'Amber',
    base: '#e8a43a',
    blurb: 'The default. Warm, the room lit by a filament.',
  },
  {
    id: 'coral',
    label: 'Coral',
    base: '#ef7d68',
    blurb: 'Softer and pinker, nearer the album-art end of the wall.',
  },
  {
    id: 'teal',
    label: 'Teal',
    base: '#3fb8a8',
    blurb: 'Cool and studio-lit, the amp’s meter rather than a lamp.',
  },
] as const satisfies readonly AccentPreset[];

export const DEFAULT_ACCENT: AccentId = 'amber';

/**
 * The alpha ramp §4 fixes (one token per alpha, so "amber tint = selection,
 * surface step = subset" stays enforceable). Every entry is a constant *alpha*
 * applied to whatever the base is — a preset can never introduce a fourth
 * opacity for the same job.
 */
export const ACCENT_ALPHAS = {
  tint: 0.12,
  tintBorder: 0.25,
  tintQuiet: 0.08,
  muted: 0.15,
  glow: 0.4,
  halo: 0.2,
} as const;

/** AA for normal-size text — the floor the accent must clear where it is text. */
export const ACCENT_MIN_CONTRAST = 4.5;

/** The light-mix ratio behind `--accent-light` (hover/emphasis step). */
export const ACCENT_LIGHT_MIX = 0.18;

/** Resolve an id to its preset; an unknown id degrades to the default. */
export function findPreset(id: AccentId): AccentPreset {
  return ACCENT_PRESETS.find((p) => p.id === id) ?? ACCENT_PRESETS[0];
}

/**
 * Mix `base` toward `target` by `t` in sRGB — the same space CSS blends in, so
 * the computed hex and the painted colour agree.
 */
export function mixToward(base: string, target: string, t: number): string {
  const from = hexChannels(base);
  const to = hexChannels(target);
  const step = (a: number, b: number): string =>
    Math.round(a + (b - a) * t)
      .toString(16)
      .padStart(2, '0');
  return `#${step(from[0], to[0])}${step(from[1], to[1])}${step(from[2], to[2])}`;
}

/** The lighter step (`--accent-light`) — the base mixed {@link ACCENT_LIGHT_MIX} toward white. */
export function accentLight(base: string): string {
  return mixToward(base, WHITE, ACCENT_LIGHT_MIX);
}

/** A translucent step of the accent, for the tint ramp. */
export function accentAlpha(base: string, alpha: number): string {
  const [r, g, b] = hexChannels(base);
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

/**
 * The ink that sits on the accent fill — **derived, never chosen** (§9.1).
 *
 * White on amber measures 2.1:1 and fails AA; {@link CANVAS_INK} on it measures
 * 8.7:1. Rather than hardcode "dark ink on amber" per preset, take whichever
 * candidate the accent gives more contrast. A future light accent (where dark
 * ink fails and white wins) therefore flips by measurement, not by someone
 * remembering to.
 */
export function accentForeground(base: string): string {
  return ratio(base, CANVAS_INK) >= ratio(base, WHITE) ? CANVAS_INK : WHITE;
}

/**
 * The full CSS custom-property map for a base colour: what `applyAccentPreset`
 * writes. Pure and DOM-free so the ratchet can assert the *values* the app will
 * paint without a browser.
 */
export function accentTokens(base: string): Record<string, string> {
  return {
    '--accent': base,
    '--accent-light': accentLight(base),
    '--accent-tint': accentAlpha(base, ACCENT_ALPHAS.tint),
    '--accent-tint-border': accentAlpha(base, ACCENT_ALPHAS.tintBorder),
    '--accent-tint-quiet': accentAlpha(base, ACCENT_ALPHAS.tintQuiet),
    '--accent-muted': accentAlpha(base, ACCENT_ALPHAS.muted),
    '--accent-glow': accentAlpha(base, ACCENT_ALPHAS.glow),
    '--accent-halo': accentAlpha(base, ACCENT_ALPHAS.halo),
    '--button-primary-text': accentForeground(base),
  };
}

/**
 * Write the preset onto `<html>` as custom properties, so CSS — never a
 * component — decides what the accent is. Idempotent, and guarded on `document`
 * because Settings is reachable during SSR.
 *
 * Inline custom properties beat the `:root` declarations they shadow, so the
 * shipped amber values in `design-tokens.css` remain the no-JS / SSR fallback
 * and the single source of truth for the ramp's shape.
 */
export function applyAccentPreset(id: AccentId): void {
  if (typeof document === 'undefined') return;
  const preset = findPreset(id);
  const root = document.documentElement;
  for (const [name, value] of Object.entries(accentTokens(preset.base))) {
    root.style.setProperty(name, value);
  }
  root.dataset.accent = preset.id;
}

/** Persist the choice and apply it — the one call the Settings control makes. */
export function setAccentPreference(id: AccentId): void {
  setAccentId(id);
  applyAccentPreset(id);
}

/** Apply the stored choice (mount path, mirroring `applyTransparencyPreference`). */
export function applyAccentPreference(): void {
  applyAccentPreset(getAccentId());
}
