import { describe, it, expect } from 'vitest';
import { formatDuration, formatBytes } from '../format';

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
