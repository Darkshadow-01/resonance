import { invoke } from '@tauri-apps/api/core';
import { getLrclibEnabled } from './prefs';

export interface LyricsLine {
  start: number | null;
  value: string;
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
  try {
    const entries = await invoke<StructuredLyrics[]>('get_lyrics', { songId });
    const best = pickBestLyrics(entries);
    if (best && best.line.length > 0) {
      return { ...best, source: best.source ?? 'server' };
    }
  } catch {
    return null;
  }

  if (!getLrclibEnabled() || !meta?.title?.trim()) {
    return null;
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
      return { ...lrclib, source: lrclib.source ?? 'lrclib' };
    }
    return null;
  } catch {
    return null;
  }
}
