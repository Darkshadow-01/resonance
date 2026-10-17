// @vitest-environment jsdom
import { describe, it, expect, beforeEach, afterEach } from 'vitest';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { ratio } from '$lib/utils/contrast';
import {
  ACCENT_ALPHAS,
  ACCENT_MIN_CONTRAST,
  ACCENT_PRESETS,
  CANVAS_INK,
  DEFAULT_ACCENT,
  accentAlpha,
  accentForeground,
  accentLight,
  accentTokens,
  applyAccentPreference,
  applyAccentPreset,
  findPreset,
  mixToward,
  setAccentPreference,
} from '$lib/services/accent';
import { getAccentId } from '$lib/services/prefs';

/**
 * The §9.1 ratchet: a token assertion over **every palette the picker can
 * produce**. The palette is a closed set (`ACCENT_PRESETS`), which is exactly
 * what makes the AA guarantee checkable — adding a fourth preset is one array
 * entry, and this file is what fails if the new colour is unreadable.
 */

const tokens = readFileSync(join(process.cwd(), 'src/design-tokens.css'), 'utf8');

/** Read a `--token: #rrggbb;` value out of the shipped token sheet. */
function tokenHex(name: string): string {
  const m = new RegExp(`--${name}:\\s*(#[0-9a-fA-F]{6})\\s*;`).exec(tokens);
  if (!m?.[1]) throw new Error(`token --${name} is not a hex literal in design-tokens.css`);
  return m[1];
}

describe('accent presets are the canon palette (not a new one)', () => {
  it('holds the three colours §2 names, uniquely', () => {
    expect(ACCENT_PRESETS.map((p) => p.id)).toEqual(['amber', 'coral', 'teal']);
    expect(new Set(ACCENT_PRESETS.map((p) => p.base)).size).toBe(ACCENT_PRESETS.length);
    expect(ACCENT_PRESETS.some((p) => p.id === DEFAULT_ACCENT)).toBe(true);
  });

  it('amber is byte-identical to the shipped --color-amber-400', () => {
    // The default is not a placeholder: enabling the preset system must not
    // move one pixel for a user who never opens Settings.
    expect(findPreset('amber').base).toBe(tokenHex('color-amber-400'));
  });

  it('the canvas ink constant equals --color-surface-0 (no drift)', () => {
    expect(CANVAS_INK).toBe(tokenHex('color-surface-0'));
  });

  it('the default-foreground helper reproduces the documented amber flip', () => {
    // §9.1 records white-on-amber = 2.1:1 and #141210-on-amber = 8.8:1.
    expect(ratio('#e8a43a', '#ffffff')).toBeCloseTo(2.14, 1);
    expect(ratio('#e8a43a', CANVAS_INK)).toBeCloseTo(8.7, 1);
    expect(accentForeground('#e8a43a')).toBe(CANVAS_INK);
  });
});

describe('AA ratchet over every preset', () => {
  // The lightest rung of §2's surface ladder — the worst case for a bright
  // accent used *as small text*, so passing here passes on every darker rung.
  const lightestSurface = tokenHex('color-surface-4');

  it.each(ACCENT_PRESETS.map((p) => [p.id, p.base] as const))(
    '%s clears AA as text on the lightest surface',
    (_id, base) => {
      expect(ratio(base, lightestSurface)).toBeGreaterThanOrEqual(ACCENT_MIN_CONTRAST);
    },
  );

  it.each(ACCENT_PRESETS.map((p) => [p.id, p.base] as const))(
    '%s has an AA-legible label on its own fill',
    (_id, base) => {
      // Whatever the derived ink is, it must clear AA on the accent fill.
      expect(ratio(base, accentForeground(base))).toBeGreaterThanOrEqual(ACCENT_MIN_CONTRAST);
    },
  );

  it('every preset resolves to a sensible foreground (dark ink on bright fills)', () => {
    for (const preset of ACCENT_PRESETS) {
      expect(accentForeground(preset.base)).toBe(CANVAS_INK);
    }
  });
});

describe('derivation', () => {
  it('mixToward hits both endpoints exactly', () => {
    expect(mixToward('#000000', '#ffffff', 0)).toBe('#000000');
    expect(mixToward('#000000', '#ffffff', 1)).toBe('#ffffff');
    expect(mixToward('#000000', '#ffffff', 0.5)).toBe('#808080');
  });

  it('accentLight is a lighter step of the base', () => {
    const light = accentLight('#e8a43a');
    // Purely sRGB-lightness: every channel is >= the base's.
    const ch = (h: string) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
    const baseCh = ch('#e8a43a');
    const lightCh = ch(light);
    expect(lightCh.every((c, i) => c >= (baseCh[i] ?? 0))).toBe(true);
    expect(light).not.toBe('#e8a43a');
  });

  it('accentAlpha emits the rgba() a CSS fill uses', () => {
    expect(accentAlpha('#e8a43a', 0.12)).toBe('rgba(232, 164, 58, 0.12)');
  });

  it('the token map covers the whole family at the documented alphas', () => {
    const map = accentTokens('#3fb8a8');
    expect(Object.keys(map)).toEqual([
      '--accent',
      '--accent-light',
      '--accent-tint',
      '--accent-tint-border',
      '--accent-tint-quiet',
      '--accent-muted',
      '--accent-glow',
      '--accent-halo',
      '--button-primary-text',
    ]);
    expect(map['--accent']).toBe('#3fb8a8');
    expect(map['--accent-tint']).toBe(accentAlpha('#3fb8a8', ACCENT_ALPHAS.tint));
    expect(map['--accent-muted']).toBe(accentAlpha('#3fb8a8', ACCENT_ALPHAS.muted));
    expect(map['--button-primary-text']).toBe(CANVAS_INK);
  });
});

describe('applying a preset', () => {
  beforeEach(() => {
    localStorage.clear();
    document.documentElement.removeAttribute('style');
    delete document.documentElement.dataset.accent;
  });

  afterEach(() => {
    document.documentElement.removeAttribute('style');
    delete document.documentElement.dataset.accent;
    localStorage.clear();
  });

  it('writes every family token onto <html>, plus the data attribute', () => {
    applyAccentPreset('teal');

    const root = document.documentElement;
    expect(root.style.getPropertyValue('--accent')).toBe('#3fb8a8');
    expect(root.style.getPropertyValue('--button-primary-text')).toBe(CANVAS_INK);
    expect(root.dataset.accent).toBe('teal');
  });

  it('setAccentPreference persists and applies in one call', () => {
    setAccentPreference('coral');

    expect(getAccentId()).toBe('coral');
    expect(document.documentElement.style.getPropertyValue('--accent')).toBe('#ef7d68');

    // Survives a reload: the mount path re-reads storage and re-applies.
    document.documentElement.removeAttribute('style');
    applyAccentPreference();
    expect(document.documentElement.style.getPropertyValue('--accent')).toBe('#ef7d68');
  });

  it('an id outside the union still resolves to a real preset (runtime guard)', () => {
    // TS keeps callers honest, but a value read from storage / an older build
    // is only a string; `findPreset` must never hand back undefined.
    const bogus = 'chartreuse' as unknown as Parameters<typeof findPreset>[0];
    expect(findPreset(bogus).id).toBe('amber');
    applyAccentPreset(bogus);
    expect(document.documentElement.style.getPropertyValue('--accent')).toBe('#e8a43a');
  });
});
