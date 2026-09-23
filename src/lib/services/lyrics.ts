import { invoke } from '@tauri-apps/api/core';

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
}

/** Prefer synced, then non-xxx lang, then first. */
export function pickBestLyrics(entries: StructuredLyrics[]): StructuredLyrics | null {
  if (!entries.length) return null;
  return (
    entries.find((l) => l.synced) ??
    entries.find((l) => l.lang !== 'xxx') ??
    entries[0] ??
    null
  );
}

export async function fetchLyrics(songId: string): Promise<StructuredLyrics | null> {
  try {
    const entries = await invoke<StructuredLyrics[]>('get_lyrics', { songId });
    return pickBestLyrics(entries);
  } catch {
    return null;
  }
}
