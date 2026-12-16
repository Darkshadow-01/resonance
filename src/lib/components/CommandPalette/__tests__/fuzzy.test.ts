import { describe, it, expect } from 'vitest';
import { fuzzyScore, scoreCommand, rankCommands, type RankableCommand } from '../fuzzy';

describe('fuzzyScore', () => {
  it('empty term matches everything with score 0', () => {
    expect(fuzzyScore('', 'anything')).toBe(0);
  });

  it('is case-insensitive', () => {
    expect(fuzzyScore('SET', 'settings')).not.toBeNull();
    expect(fuzzyScore('set', 'SETTINGS')).not.toBeNull();
  });

  it('returns null when the term is not a subsequence', () => {
    expect(fuzzyScore('xyz', 'Settings')).toBeNull();
  });

  it('returns null when the term is longer than the target', () => {
    expect(fuzzyScore('settings', 'set')).toBeNull();
  });

  it('matches a scattered subsequence', () => {
    expect(fuzzyScore('stt', 'settings')).not.toBeNull();
  });

  it('scores consecutive runs higher than scattered hits', () => {
    const consecutive = fuzzyScore('abc', 'abc')!;
    const scattered = fuzzyScore('abc', 'a-b-c')!;
    expect(consecutive).toBeGreaterThan(scattered);
  });

  it('scores a start-of-string hit higher than a mid-string hit', () => {
    const start = fuzzyScore('pal', 'Palette')!;
    const mid = fuzzyScore('pal', 'Command Palette')!;
    expect(start).toBeGreaterThan(mid);
  });

  it('scores a start-of-word hit higher than a mid-word hit', () => {
    // "te" at the start of "Settings" vs. inside the word ("t...e" of "Tracks"
    // must be compared word-initial to word-initial, so use "se" vs "et").
    const wordStart = fuzzyScore('se', 'Settings')!;
    const midWord = fuzzyScore('et', 'Settings')!;
    expect(wordStart).toBeGreaterThan(midWord);
  });
});

describe('scoreCommand', () => {
  const cmd: RankableCommand = {
    id: 'c1',
    title: 'Sync library',
    keywords: ['refresh', 'update', 'delta'],
  };

  it('matches on the title', () => {
    expect(scoreCommand('sync', cmd)).not.toBeNull();
    expect(scoreCommand('sync', cmd)).toBeGreaterThan(0);
  });

  it('matches on a keyword', () => {
    expect(scoreCommand('refresh', cmd)).not.toBeNull();
  });

  it('ranks a title hit above a keyword hit for the same term', () => {
    const titleHit: RankableCommand = { id: 'c2', title: 'refresh' };
    const keywordHit: RankableCommand = {
      id: 'c3',
      title: 'Sync library',
      keywords: ['refresh'],
    };
    const viaTitle = scoreCommand('refresh', titleHit)!;
    const viaKeyword = scoreCommand('refresh', keywordHit)!;
    expect(viaTitle).toBeGreaterThan(viaKeyword);
  });

  it('requires every multi-word term to match somewhere', () => {
    expect(scoreCommand('sync zzz', cmd)).toBeNull();
    expect(scoreCommand('sync library', cmd)).not.toBeNull();
    // Mixed title + keyword terms also count.
    expect(scoreCommand('sync refresh', cmd)).not.toBeNull();
  });

  it('empty/whitespace query scores 0', () => {
    expect(scoreCommand('', cmd)).toBe(0);
    expect(scoreCommand('   ', cmd)).toBe(0);
  });
});

describe('rankCommands', () => {
  const commands: RankableCommand[] = [
    { id: 'go-home', title: 'Go Home', keywords: ['library'] },
    { id: 'go-settings', title: 'Settings', keywords: ['preferences'] },
    { id: 'sync-library', title: 'Sync library', keywords: ['refresh'] },
    { id: 'show-queue', title: 'Show queue', keywords: ['next up'] },
    // Matches "go" through a keyword only — must rank below the title hit.
    { id: 'library-browse', title: 'Browse', keywords: ['library', 'go'] },
  ];

  it('empty query returns every command in declaration order with score 0', () => {
    const ranked = rankCommands('', commands);
    expect(ranked.map((r) => r.command.id)).toEqual([
      'go-home',
      'go-settings',
      'sync-library',
      'show-queue',
      'library-browse',
    ]);
    expect(ranked.every((r) => r.score === 0)).toBe(true);
  });

  it('filters out non-matching commands', () => {
    const ranked = rankCommands('settings', commands);
    expect(ranked.map((r) => r.command.id)).toEqual(['go-settings']);
  });

  it('orders matches by descending score with title hits above keyword hits', () => {
    const ranked = rankCommands('go', commands);
    expect(ranked.map((r) => r.command.id)).toEqual(['go-home', 'library-browse']);
    for (let i = 1; i < ranked.length; i++) {
      expect(ranked[i - 1].score).toBeGreaterThanOrEqual(ranked[i].score);
    }
    // The keyword-only match is penalised relative to the title match.
    expect(ranked[0].score).toBeGreaterThan(ranked[1].score);
  });

  it('keeps declaration order on score ties', () => {
    const tied: RankableCommand[] = [
      { id: 'a', title: 'same' },
      { id: 'b', title: 'same' },
      { id: 'c', title: 'same' },
    ];
    expect(rankCommands('same', tied).map((r) => r.command.id)).toEqual(['a', 'b', 'c']);
  });

  it('returns nothing when no command matches', () => {
    expect(rankCommands('podcast', commands)).toEqual([]);
    expect(rankCommands('zzzzzz', commands)).toEqual([]);
  });
});
