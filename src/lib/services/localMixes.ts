import type { AlbumRow, PlayedTrackRow, TrackRow } from './types';

export interface LocalMix {
  id: 'on_repeat' | 'forgotten_favorites' | 'library_shuffle';
  title: string;
  rule: string;
  tracks: TrackRow[];
}

export interface ListeningStats {
  totalPlays: number;
  totalMinutes: number;
  uniqueTracks: number;
  topArtists: Array<{ artist: string; plays: number }>;
}

function playedRowToTrack(row: PlayedTrackRow): TrackRow {
  return {
    id: row.id,
    title: row.title,
    album: row.album,
    artist: row.artist,
    track: null,
    year: null,
    genre: null,
    cover_art: row.cover_art,
    size: null,
    duration: row.duration,
    bit_rate: null,
    path: null,
    album_id: null,
    artist_id: null,
    starred: null,
  };
}

export function computeListeningStats(playHistory: PlayedTrackRow[]): ListeningStats {
  let totalPlays = 0;
  let totalSeconds = 0;
  const artistPlays = new Map<string, number>();

  for (const row of playHistory) {
    const count = Math.max(0, row.play_count || 0);
    totalPlays += count;
    totalSeconds += Math.max(0, row.duration || 0) * count;
    const artist = row.artist?.trim();
    if (artist && count > 0) {
      artistPlays.set(artist, (artistPlays.get(artist) ?? 0) + count);
    }
  }

  const topArtists = [...artistPlays.entries()]
    .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
    .slice(0, 3)
    .map(([artist, plays]) => ({ artist, plays }));

  return {
    totalPlays,
    totalMinutes: Math.round(totalSeconds / 60),
    uniqueTracks: playHistory.length,
    topArtists,
  };
}

export function computeLocalMixes(input: {
  libraryTracks: TrackRow[];
  playHistory: PlayedTrackRow[];
  starredTracks: TrackRow[];
}): LocalMix[] {
  const trackMap = new Map<string, TrackRow>();
  for (const t of input.libraryTracks) trackMap.set(t.id, t);
  for (const t of input.starredTracks) trackMap.set(t.id, t);

  const mixes: LocalMix[] = [];

  // 1. On Repeat: highest local play counts
  const repeatRows = [...input.playHistory]
    .filter((r) => (r.play_count ?? 0) > 0)
    .sort((a, b) => (b.play_count ?? 0) - (a.play_count ?? 0))
    .slice(0, 20)
    .map((r) => trackMap.get(r.id) ?? playedRowToTrack(r));

  if (repeatRows.length > 0) {
    mixes.push({
      id: 'on_repeat',
      title: 'On Repeat',
      rule: 'Ranked from your highest local play counts',
      tracks: repeatRows,
    });
  }

  // 2. Forgotten Favorites: favorites or unplayed tracks from synced albums
  const recentIds = new Set(input.playHistory.slice(0, 10).map((r) => r.id));
  const playedIds = new Set(input.playHistory.map((r) => r.id));
  const forgottenFavs = input.starredTracks.filter((t) => !recentIds.has(t.id));
  const unplayedPool = input.libraryTracks.filter((t) => !playedIds.has(t.id));
  const forgottenTracks =
    forgottenFavs.length >= 3
      ? forgottenFavs.slice(0, 20)
      : [
          ...forgottenFavs,
          ...unplayedPool.filter((t) => !forgottenFavs.some((f) => f.id === t.id)),
        ].slice(0, 20);

  if (forgottenTracks.length > 0) {
    mixes.push({
      id: 'forgotten_favorites',
      title: 'Deep Cuts & Rediscover',
      rule:
        forgottenFavs.length >= 3
          ? 'Favorites you have not played recently'
          : 'Unplayed tracks resting in your synced library',
      tracks: forgottenTracks,
    });
  }

  // 3. Library Shuffle: full synced track pool spread across albums
  if (input.libraryTracks.length > 0) {
    const spread: TrackRow[] = [];
    const seen = new Set<string>();
    const stride = Math.max(1, Math.floor(input.libraryTracks.length / 15));
    for (let offset = 0; offset < stride && spread.length < 25; offset++) {
      for (let i = offset; i < input.libraryTracks.length && spread.length < 25; i += stride) {
        const tr = input.libraryTracks[i]!;
        if (!seen.has(tr.id)) {
          seen.add(tr.id);
          spread.push(tr);
        }
      }
    }
    mixes.push({
      id: 'library_shuffle',
      title: 'Library Shuffle',
      rule: `Sampled across ${new Set(input.libraryTracks.map((t) => t.album_id)).size || 1} synced albums`,
      tracks: spread,
    });
  }

  return mixes;
}

export function selectAlbumsForLocalMixes(albums: AlbumRow[], limit = 10): AlbumRow[] {
  return albums.slice(0, limit);
}
