import { invoke } from '@tauri-apps/api/core';
import { getLrclibEnabled } from './prefs';

export interface LyricsWord {
  start: number;
  text: string;
}

export interface LyricsLine {
  start: number | null;
  value: string;
  words?: LyricsWord[];
}

export interface StructuredLyrics {
  displayArtist: string | null;
  displayTitle: string | null;
  lang: string | null;
  offset: number | null;
  synced: boolean | null;
  line: LyricsLine[];
  source?: 'server' | 'lrclib' | 'cache';
}

export interface LyricsMetadata {
  title?: string;
  artist?: string;
  album?: string;
  duration?: number;
}

const ENHANCED_WORD_TAG_RE = /<(\d{1,3}):(\d{2})(?:[.:](\d{1,3}))?>/g;

function parseTimestampMs(minStr: string, secStr: string, fracStr?: string): number {
  const mins = Number(minStr);
  const secs = Number(secStr);
  let fracMs = 0;
  if (fracStr) {
    fracMs =
      fracStr.length === 1
        ? Number(fracStr) * 100
        : fracStr.length === 2
          ? Number(fracStr) * 10
          : Number(fracStr.slice(0, 3));
  }
  return mins * 60_000 + secs * 1000 + fracMs;
}

/**
 * Parse Enhanced LRC word tags (`<mm:ss.xx>word`) from a lyric line, returning
 * clean display text and word-level timestamps when present.
 */
export function parseEnhancedLrcLine(raw: string): { value: string; words?: LyricsWord[] } {
  if (!raw || !raw.includes('<')) {
    return { value: raw };
  }
  const matches = [...raw.matchAll(ENHANCED_WORD_TAG_RE)];
  if (matches.length === 0) {
    return { value: raw };
  }

  const words: LyricsWord[] = [];
  for (let i = 0; i < matches.length; i++) {
    const match = matches[i]!;
    const tagEnd = (match.index ?? 0) + match[0].length;
    const nextStart = matches[i + 1]?.index ?? raw.length;
    const chunk = raw.slice(tagEnd, nextStart).replace(/\s+/g, ' ').trim();
    if (!chunk) continue;
    const start = parseTimestampMs(match[1]!, match[2]!, match[3]);
    words.push({ start, text: chunk });
  }

  const clean = raw.replace(ENHANCED_WORD_TAG_RE, ' ').replace(/\s+/g, ' ').trim();
  if (words.length === 0) {
    return { value: clean || raw };
  }
  return {
    value: clean || words.map((w) => w.text).join(' '),
    words,
  };
}

export function normalizeLyrics(entry: StructuredLyrics): StructuredLyrics {
  return {
    ...entry,
    line: entry.line.map((item) => {
      if (item.words && item.words.length > 0) return item;
      const parsed = parseEnhancedLrcLine(item.value);
      return parsed.words ? { ...item, value: parsed.value, words: parsed.words } : item;
    }),
  };
}

/** Prefer synced, then non-xxx lang, then first. */
export function pickBestLyrics(entries: StructuredLyrics[]): StructuredLyrics | null {
  if (!entries.length) return null;
  return (
    entries.find((l) => l.synced) ?? entries.find((l) => l.lang !== 'xxx') ?? entries[0] ?? null
  );
}

export async function fetchLyrics(
  songId: string,
  meta?: LyricsMetadata,
): Promise<StructuredLyrics | null> {
  let serverBest: StructuredLyrics | null = null;
  try {
    const entries = await invoke<StructuredLyrics[]>('get_lyrics', { songId });
    const best = pickBestLyrics(entries);
    if (best && best.line.length > 0) {
      serverBest = normalizeLyrics({ ...best, source: best.source ?? 'server' });
      if (serverBest.synced) {
        return serverBest;
      }
    }
  } catch {
    return null;
  }

  if (!getLrclibEnabled() || !meta?.title?.trim()) {
    return serverBest;
  }

  try {
    const lrclib = await invoke<StructuredLyrics | null>('fetch_lrclib_lyrics', {
      songId,
      title: meta.title.trim(),
      artist: meta.artist?.trim() || null,
      album: meta.album?.trim() || null,
      durationSecs:
        meta.duration != null && Number.isFinite(meta.duration) && meta.duration > 0
          ? Math.round(meta.duration)
          : null,
    });
    if (lrclib && lrclib.line.length > 0) {
      const normalized = normalizeLyrics({ ...lrclib, source: lrclib.source ?? 'lrclib' });
      if (normalized.synced || !serverBest) {
        return normalized;
      }
    }
    return serverBest;
  } catch {
    return serverBest;
  }
}
