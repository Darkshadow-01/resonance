import { describe, it, expect } from 'vitest';
import { formatDuration, formatBytes, formatAlbumDate, formatPlayedWhen } from '../format';

describe('formatDuration', () => {
  describe('short style', () => {
    it('formats zero seconds', () => {
      expect(formatDuration(0)).toBe('0:00');
    });

    it('formats seconds only', () => {
      expect(formatDuration(45)).toBe('0:45');
    });

    it('formats minutes and seconds', () => {
      expect(formatDuration(125)).toBe('2:05');
    });

    it('pads single-digit seconds', () => {
      expect(formatDuration(61)).toBe('1:01');
    });

    it('formats exact minutes', () => {
      expect(formatDuration(120)).toBe('2:00');
    });

    it('formats large durations', () => {
      expect(formatDuration(3661)).toBe('61:01');
    });
  });

  describe('long style', () => {
    it('formats minutes only', () => {
      expect(formatDuration(125, 'long')).toBe('2m');
    });

    it('formats hours and minutes', () => {
      expect(formatDuration(3661, 'long')).toBe('1h 1m');
    });

    it('formats exact hours', () => {
      expect(formatDuration(7200, 'long')).toBe('2h 0m');
    });

    it('formats zero in long style', () => {
      expect(formatDuration(0, 'long')).toBe('0m');
    });
  });
});

describe('formatBytes', () => {
  it('formats zero bytes', () => {
    expect(formatBytes(0)).toBe('0 B');
  });

  it('formats bytes', () => {
    expect(formatBytes(500)).toBe('500 B');
  });

  it('formats kilobytes', () => {
    expect(formatBytes(1024)).toBe('1 KB');
  });

  it('formats megabytes', () => {
    expect(formatBytes(1048576)).toBe('1 MB');
  });

  it('formats gigabytes', () => {
    expect(formatBytes(1073741824)).toBe('1 GB');
  });

  it('formats fractional values', () => {
    expect(formatBytes(1536)).toBe('1.5 KB');
  });

  it('rounds to one decimal', () => {
    expect(formatBytes(1234)).toBe('1.2 KB');
  });
});

describe('formatAlbumDate', () => {
  it('formats ISO timestamp as month year', () => {
    expect(formatAlbumDate('2024-03-15T12:00:00Z')).toMatch(/Mar 2024|3\/2024|03\/2024/);
  });

  it('returns empty for null/undefined/invalid', () => {
    expect(formatAlbumDate(null)).toBe('');
    expect(formatAlbumDate(undefined)).toBe('');
    expect(formatAlbumDate('not-a-date')).toBe('');
  });
});

describe('formatPlayedWhen (ticket 17)', () => {
  /** SQLite `datetime('now')` shape: `YYYY-MM-DD HH:MM:SS`, UTC. */
  const sqliteUtc = (offsetSec: number) =>
    new Date(Date.now() - offsetSec * 1000).toISOString().slice(0, 19).replace('T', ' ');

  it('reads the SQLite UTC shape as a real moment, not a local one', () => {
    expect(formatPlayedWhen(sqliteUtc(5))).toBe('just now');
    expect(formatPlayedWhen(sqliteUtc(65))).toBe('1m ago');
    expect(formatPlayedWhen(sqliteUtc(5 * 60))).toBe('5m ago');
    expect(formatPlayedWhen(sqliteUtc(2 * 3600))).toBe('2h ago');
  });

  it('accepts ISO timestamps too', () => {
    expect(formatPlayedWhen(new Date(Date.now() - 10_000).toISOString())).toBe('just now');
  });

  it('falls back to a date once a play is older than a day', () => {
    const old = formatPlayedWhen(sqliteUtc(3 * 86_400));
    expect(old).not.toBe('');
    expect(old).not.toMatch(/ago$/);
    // en-GB/en-US: "1 Oct" / "Oct 1"; numeric locales: "1/10" — all fine.
    expect(old).toMatch(/^(\d{1,2} [A-Za-z]{3}|[A-Za-z]{3} \d{1,2}|\d{1,2}\/\d{1,2})$/);
  });

  it('keeps the year for plays from a previous year', () => {
    const twoYearsAgo = new Date();
    twoYearsAgo.setFullYear(twoYearsAgo.getFullYear() - 2);
    const label = formatPlayedWhen(twoYearsAgo.toISOString());
    expect(label).toContain(String(twoYearsAgo.getFullYear()));
  });

  it('returns empty for null/undefined/invalid', () => {
    expect(formatPlayedWhen(null)).toBe('');
    expect(formatPlayedWhen(undefined)).toBe('');
    expect(formatPlayedWhen('whenever')).toBe('');
  });
});
