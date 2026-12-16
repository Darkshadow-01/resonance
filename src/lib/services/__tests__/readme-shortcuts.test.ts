// @vitest-environment jsdom
import { describe, it, expect, vi } from 'vitest';
import { readFileSync } from 'node:fs';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$lib/stores/player.svelte', () => ({
  player: {
    get volume() {
      return 0.5;
    },
    togglePlay: vi.fn(),
    playNext: vi.fn(),
    playPrevious: vi.fn(),
    setVolume: vi.fn(),
  },
}));

import { shortcutBindings } from '../keyboardShortcuts';

/**
 * Ticket 32: "README shortcuts all exist". The README line is scanned as
 * text — every sequence it advertises must resolve to a chord the keydown
 * handler actually implements, and vice versa, so neither side can drift.
 */
describe('README keyboard shortcut claims', () => {
  const readme = readFileSync('README.md', 'utf8');
  const claim = readme.split('\n').find((line) => line.includes('**Keyboard shortcuts**'));
  const bindings = shortcutBindings();
  const chords = bindings.filter((b) => /^G \w$/.test(b.keys));

  it('documents a keyboard shortcuts line', () => {
    expect(claim, 'README lost its **Keyboard shortcuts** feature bullet').toBeDefined();
  });

  it('claims at least one g→x sequence', () => {
    const claimed = [...claim!.matchAll(/g→(\w)/g)].map((m) => m[1]);
    expect(claimed.length).toBeGreaterThan(0);
  });

  it('every g→x sequence in the README is a real chord', () => {
    const claimed = [...claim!.matchAll(/g→(\w)/g)].map((m) => m[1].toLowerCase());
    for (const second of claimed) {
      expect(
        chords.some((c) => c.keys === `G ${second.toUpperCase()}`),
        `README claims g→${second} but no such chord is bound`,
      ).toBe(true);
    }
  });

  it('every implemented chord is documented in the README', () => {
    expect(chords.length).toBeGreaterThan(0);
    for (const chord of chords) {
      const second = chord.keys.split(' ')[1]!.toLowerCase();
      expect(claim, `${chord.keys} is bound but the README never mentions g→${second}`).toContain(
        `g→${second}`,
      );
    }
  });

  it('documents the ? overlay and the palette hotkey', () => {
    expect(claim).toContain('?');
    expect(claim).toMatch(/Ctrl\/⌘K|Ctrl\+K|⌘K/);
  });

  it('the single-key legends it names are bound (Space, arrows, M)', () => {
    const keys = bindings.map((b) => b.keys);
    expect(keys).toContain('Space');
    expect(keys).toContain('M');
    expect(keys).toContain('↑');
    expect(keys).toContain('↓');
    expect(keys).toContain('Shift+→');
    expect(keys).toContain('Shift+←');
  });
});
