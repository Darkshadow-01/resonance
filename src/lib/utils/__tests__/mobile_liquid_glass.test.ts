import { describe, it, expect } from 'vitest';
import {
  BROWSE_TILE_THEMES,
  MOBILE_FLOATING_DOCK_SPEC,
  classifyLyricLineFocus,
  evaluateMobileDockBudget,
  pickBrowseTileTheme,
} from '../mobile_liquid_glass';

describe('mobile liquid glass helpers', () => {
  it('pickBrowseTileTheme maps curated genres deterministically without hex literals', () => {
    expect(pickBrowseTileTheme('Hip-Hop').key).toBe('cobalt');
    expect(pickBrowseTileTheme('Contemporary R&B').key).toBe('violet');
    expect(pickBrowseTileTheme('Synth Pop').key).toBe('rose');
    expect(pickBrowseTileTheme('Indie Rock').key).toBe('crimson');
    expect(pickBrowseTileTheme('Acoustic Folk').key).toBe('amber');
    expect(pickBrowseTileTheme('Ambient Electronic').key).toBe('teal');

    const first = pickBrowseTileTheme('Shoegaze');
    const second = pickBrowseTileTheme('Shoegaze');
    expect(first).toEqual(second);
    expect(BROWSE_TILE_THEMES.some((t) => t.key === first.key)).toBe(true);
    expect(pickBrowseTileTheme('', 3).key).toBe(BROWSE_TILE_THEMES[3]!.key);
  });

  it('classifyLyricLineFocus creates Sing focal depth tiers around active line', () => {
    expect(classifyLyricLineFocus(0, -1)).toBe('untracked');
    expect(classifyLyricLineFocus(4, 4)).toBe('active');
    expect(classifyLyricLineFocus(3, 4)).toBe('near');
    expect(classifyLyricLineFocus(6, 4)).toBe('near');
    expect(classifyLyricLineFocus(1, 4)).toBe('far');
    expect(classifyLyricLineFocus(8, 4)).toBe('far');
  });

  it('floating Liquid Glass dock + mini-player capsule stays within 15% mobile viewport budget', () => {
    const iphone = evaluateMobileDockBudget({
      viewportHeightPx: 844,
      ...MOBILE_FLOATING_DOCK_SPEC,
    });
    expect(iphone.kind).toBe('within-budget');
    expect(iphone.totalHeightPx).toBe(114);
    expect(iphone.viewportShare).toBeLessThanOrEqual(0.15);

    const oversized = evaluateMobileDockBudget({
      viewportHeightPx: 667,
      tabPillHeightPx: 56,
      miniPlayerHeightPx: 64,
      bottomMarginPx: 12,
      gapPx: 10,
    });
    expect(oversized.kind).toBe('over-budget');
  });
});
