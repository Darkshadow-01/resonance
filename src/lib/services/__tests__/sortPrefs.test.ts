// @vitest-environment jsdom
import { describe, it, expect, beforeEach } from 'vitest';
import { getSortChoice, setSortChoice, getFilterValue, setFilterValue } from '../sortPrefs';

const SURFACE = 'home-albums';
const fallback = { key: 'added', dir: 'desc' as const };

beforeEach(() => {
  localStorage.clear();
});

describe('sort choice persistence', () => {
  it('returns the fallback when nothing is stored', () => {
    expect(getSortChoice(SURFACE, fallback)).toEqual({ key: 'added', dir: 'desc' });
    // Defensive copy: mutating the result must not alias the default.
    const first = getSortChoice(SURFACE, fallback);
    first.key = 'title';
    expect(getSortChoice(SURFACE, fallback)).toEqual({ key: 'added', dir: 'desc' });
  });

  it('round-trips a choice through localStorage', () => {
    setSortChoice(SURFACE, { key: 'title', dir: 'asc' });
    expect(localStorage.getItem(`resonance.sort.${SURFACE}`)).toBe('title:asc');
    expect(getSortChoice(SURFACE, fallback)).toEqual({ key: 'title', dir: 'asc' });
  });

  it('keeps surfaces independent', () => {
    setSortChoice('home-artists', { key: 'albums', dir: 'desc' });
    expect(getSortChoice(SURFACE, fallback)).toEqual(fallback);
    expect(getSortChoice('home-artists', fallback)).toEqual({ key: 'albums', dir: 'desc' });
  });

  it('falls back on a corrupt direction', () => {
    localStorage.setItem(`resonance.sort.${SURFACE}`, 'title:sideways');
    expect(getSortChoice(SURFACE, fallback)).toEqual(fallback);
  });

  it('falls back on a value with no separator', () => {
    localStorage.setItem(`resonance.sort.${SURFACE}`, 'garbage');
    expect(getSortChoice(SURFACE, fallback)).toEqual(fallback);
  });

  it('falls back when the stored key is no longer an allowed option', () => {
    setSortChoice(SURFACE, { key: 'play-count', dir: 'desc' });
    expect(getSortChoice(SURFACE, fallback, ['added', 'title'])).toEqual(fallback);
    expect(getSortChoice(SURFACE, fallback, ['play-count', 'added'])).toEqual({
      key: 'play-count',
      dir: 'desc',
    });
  });

  it('ignores direction keys containing extra colons safely', () => {
    // lastIndexOf: a future "key:with:colons" still parses dir after last colon.
    localStorage.setItem(`resonance.sort.${SURFACE}`, 'title:asc:extra');
    expect(getSortChoice(SURFACE, fallback)).toEqual(fallback); // dir 'extra' invalid
  });
});

describe('filter value persistence', () => {
  it('returns the fallback (empty = All) when unset', () => {
    expect(getFilterValue(SURFACE)).toBe('');
    expect(getFilterValue(SURFACE, 'Jazz')).toBe('Jazz');
  });

  it('round-trips arbitrary values verbatim (no parsing)', () => {
    setFilterValue(SURFACE, 'Rock: Alternative');
    expect(getFilterValue(SURFACE)).toBe('Rock: Alternative');
    setFilterValue(SURFACE, 'Hip-Hop');
    expect(getFilterValue(SURFACE)).toBe('Hip-Hop');
  });

  it('clearing to empty removes the key', () => {
    setFilterValue(SURFACE, 'Jazz');
    setFilterValue(SURFACE, '');
    expect(localStorage.getItem(`resonance.filter.${SURFACE}`)).toBeNull();
    expect(getFilterValue(SURFACE)).toBe('');
  });
});
