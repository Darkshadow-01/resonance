import type { AlbumRow, ArtistRow, PlaylistRow, TrackRow } from '../../../src/lib/services/types';
import type { DownloadedTrack } from '../../../src/lib/services/download';

/**
 * The single seeded library the Tauri shim serves to every test.
 *
 * Every shape here is the *wire* shape the Rust handlers return: snake_case row
 * objects (`AlbumRow`, `TrackRow`, …). The TypeScript services cast
 * `invoke()`'s result straight to these interfaces, so if a fixture drifts from
 * the real handler the app breaks exactly the way it would in production.
 *
 * The data is deliberately small (3 artists / 6 albums / 2 playlists) but
 * covers every branch the screens render: multiple genres, multiple years,
 * starred album + starred track, downloads, and a populated storage gauge.
 */

/** The demo Navidrome the login form is seeded against (secure-storage seed). */
export const DEMO_SERVER = {
  id: 'demo',
  serverUrl: 'http://127.0.0.1:4533',
  username: 'demo',
  token: 'tok',
  salt: 'salt',
  allowInsecure: true,
} as const;

const artists: ArtistRow[] = [
  {
    id: 'ar-aurora',
    name: 'Aurora Vale',
    album_count: 2,
    cover_art: 'cov-artist-aurora',
    starred: null,
  },
  {
    id: 'ar-neon',
    name: 'Neon Harbor',
    album_count: 2,
    cover_art: 'cov-artist-neon',
    starred: '2024-05-01T12:00:00Z',
  },
  {
    id: 'ar-paper',
    name: 'The Paper Lanterns',
    album_count: 2,
    cover_art: 'cov-artist-paper',
    starred: null,
  },
];

const albums: AlbumRow[] = [
  {
    id: 'al-tidal',
    name: 'Tidal Rooms',
    artist: 'Aurora Vale',
    artist_id: 'ar-aurora',
    song_count: 5,
    duration: 1482,
    created: '2024-11-02T10:00:00Z',
    cover_art: 'cov-tidal',
    year: 2021,
    genre: 'Electronic',
    starred: '2024-12-01T09:30:00Z',
  },
  {
    id: 'al-glass',
    name: 'Glass Hours',
    artist: 'Aurora Vale',
    artist_id: 'ar-aurora',
    song_count: 4,
    duration: 1167,
    created: '2024-08-14T10:00:00Z',
    cover_art: 'cov-glass',
    year: 2019,
    genre: 'Ambient',
    starred: null,
  },
  {
    id: 'al-harbor',
    name: 'Harbor Lights',
    artist: 'Neon Harbor',
    artist_id: 'ar-neon',
    song_count: 6,
    duration: 2043,
    created: '2023-03-21T10:00:00Z',
    cover_art: 'cov-harbor',
    year: 2011,
    genre: 'Jazz',
    starred: null,
  },
  {
    id: 'al-midnight',
    name: 'Midnight Ferry',
    artist: 'Neon Harbor',
    artist_id: 'ar-neon',
    song_count: 5,
    duration: 1755,
    created: '2025-01-09T10:00:00Z',
    cover_art: 'cov-midnight',
    year: 2024,
    genre: 'Jazz',
    starred: null,
  },
  {
    id: 'al-lantern',
    name: 'Lantern Street',
    artist: 'The Paper Lanterns',
    artist_id: 'ar-paper',
    song_count: 4,
    duration: 1004,
    created: '2022-06-30T10:00:00Z',
    cover_art: 'cov-lantern',
    year: 1998,
    genre: 'Folk',
    starred: null,
  },
  {
    id: 'al-static',
    name: 'Static Bloom',
    artist: 'The Paper Lanterns',
    artist_id: 'ar-paper',
    song_count: 5,
    duration: 1389,
    created: '2025-02-17T10:00:00Z',
    cover_art: 'cov-static',
    year: 2024,
    genre: 'Electronic',
    starred: null,
  },
];

type TrackSeed = {
  id: string;
  title: string;
  duration: number;
  track: number;
  starred?: string | null;
};

const trackSeeds: Record<string, TrackSeed[]> = {
  'al-tidal': [
    {
      id: 'tr-tidal-1',
      title: 'Breakwater',
      duration: 312,
      track: 1,
      starred: '2024-12-01T09:31:00Z',
    },
    { id: 'tr-tidal-2', title: 'Slow Tide', duration: 274, track: 2 },
    { id: 'tr-tidal-3', title: 'Harbour Glass', duration: 341, track: 3 },
    { id: 'tr-tidal-4', title: 'Neap', duration: 229, track: 4 },
    { id: 'tr-tidal-5', title: 'Tidal Rooms', duration: 326, track: 5 },
  ],
  'al-glass': [
    { id: 'tr-glass-1', title: 'Pane', duration: 288, track: 1 },
    { id: 'tr-glass-2', title: 'Afterimage', duration: 301, track: 2 },
    { id: 'tr-glass-3', title: 'Frost Line', duration: 264, track: 3 },
    { id: 'tr-glass-4', title: 'Glass Hours', duration: 314, track: 4 },
  ],
  'al-harbor': [
    { id: 'tr-harbor-1', title: 'Pier 9', duration: 352, track: 1 },
    { id: 'tr-harbor-2', title: 'Sodium Light', duration: 318, track: 2 },
    { id: 'tr-harbor-3', title: 'Foghorn', duration: 289, track: 3 },
    { id: 'tr-harbor-4', title: 'Blue Pilot', duration: 377, track: 4 },
    { id: 'tr-harbor-5', title: 'Undertow', duration: 336, track: 5 },
    { id: 'tr-harbor-6', title: 'Harbor Lights', duration: 371, track: 6 },
  ],
  'al-midnight': [
    { id: 'tr-midnight-1', title: 'Last Crossing', duration: 344, track: 1 },
    { id: 'tr-midnight-2', title: 'Cabin Fever', duration: 301, track: 2 },
    { id: 'tr-midnight-3', title: 'Starboard', duration: 366, track: 3 },
    { id: 'tr-midnight-4', title: 'Night Watch', duration: 372, track: 4 },
    { id: 'tr-midnight-5', title: 'Midnight Ferry', duration: 372, track: 5 },
  ],
  'al-lantern': [
    { id: 'tr-lantern-1', title: 'Paper Kite', duration: 241, track: 1 },
    { id: 'tr-lantern-2', title: 'Lantern Street', duration: 266, track: 2 },
    { id: 'tr-lantern-3', title: 'Tin Roof', duration: 232, track: 3 },
    { id: 'tr-lantern-4', title: 'Old Postcard', duration: 265, track: 4 },
  ],
  'al-static': [
    { id: 'tr-static-1', title: 'Bloom', duration: 277, track: 1 },
    { id: 'tr-static-2', title: 'Signal Drift', duration: 302, track: 2 },
    { id: 'tr-static-3', title: 'Static Bloom', duration: 289, track: 3 },
    { id: 'tr-static-4', title: 'Warm Current', duration: 254, track: 4 },
    { id: 'tr-static-5', title: 'Fade to Hiss', duration: 267, track: 5 },
  ],
};

function buildTracks(): TrackRow[] {
  const rows: TrackRow[] = [];
  for (const album of albums) {
    const seeds = trackSeeds[album.id] ?? [];
    for (const seed of seeds) {
      rows.push({
        id: seed.id,
        title: seed.title,
        album: album.name,
        artist: album.artist,
        track: seed.track,
        year: album.year,
        genre: album.genre,
        cover_art: album.cover_art,
        size: seed.duration * 32 * 1024,
        duration: seed.duration,
        bit_rate: 320,
        path: `/music/${album.artist}/${album.name}/${String(seed.track).padStart(2, '0')} ${seed.title}.ogg`,
        album_id: album.id,
        artist_id: album.artist_id,
        starred: seed.starred ?? null,
      });
    }
  }
  return rows;
}

const tracks: TrackRow[] = buildTracks();

const playlists: PlaylistRow[] = [
  {
    id: 'pl-roadtrip',
    name: 'Road Trip Mix',
    comment: 'Windows down.',
    owner: DEMO_SERVER.username,
    song_count: 3,
    duration: 905,
    created: '2025-01-20T18:00:00Z',
    cover_art: 'cov-tidal',
  },
  {
    id: 'pl-focus',
    name: 'Late Night Focus',
    comment: null,
    owner: DEMO_SERVER.username,
    song_count: 2,
    duration: 603,
    created: '2025-03-02T22:15:00Z',
    cover_art: 'cov-glass',
  },
];

const playlistTracks: Record<string, string[]> = {
  'pl-roadtrip': ['tr-tidal-1', 'tr-harbor-2', 'tr-static-1'],
  'pl-focus': ['tr-glass-2', 'tr-midnight-3'],
};

/** Downloaded tracks shown on /downloads (and the storage gauge on /settings). */
const downloads: DownloadedTrack[] = [
  {
    track_id: 'tr-tidal-1',
    title: 'Breakwater',
    artist: 'Aurora Vale',
    album: 'Tidal Rooms',
    file_path: '/music/Aurora Vale/Tidal Rooms/01 Breakwater.ogg',
    file_size: 5 * 1024 * 1024,
    downloaded_at: '2025-03-11T08:12:00Z',
  },
  {
    track_id: 'tr-harbor-2',
    title: 'Sodium Light',
    artist: 'Neon Harbor',
    album: 'Harbor Lights',
    file_path: '/music/Neon Harbor/Harbor Lights/02 Sodium Light.ogg',
    file_size: 7 * 1024 * 1024,
    downloaded_at: '2025-03-12T19:44:00Z',
  },
];

const artistInfo: Record<string, { bio: string; image_url: string | null }> = {
  'ar-aurora': {
    bio: 'Aurora Vale records slow-burning electronic music between two coastal towns.',
    image_url: null,
  },
  'ar-neon': {
    bio: 'Neon Harbor is a quartet playing late-set jazz for empty piers.',
    image_url: null,
  },
  'ar-paper': {
    bio: 'The Paper Lanterns have released folk records under the same name since 1998.',
    image_url: null,
  },
};

/**
 * Counts derived from the seeded rows, exactly like the Rust handlers do —
 * never hand-maintained, so an album added above can't desync the chip list.
 */
function countBy(values: Array<string | number | null>): { key: string; count: number }[] {
  const tally = new Map<string, number>();
  for (const value of values) {
    if (value === null) continue;
    const key = String(value);
    tally.set(key, (tally.get(key) ?? 0) + 1);
  }
  return [...tally.entries()]
    .map(([key, count]) => ({ key, count }))
    .sort((a, b) => b.count - a.count || a.key.localeCompare(b.key));
}

export const library = {
  artists,
  albums,
  tracks,
  playlists,
  playlistTracks,
  downloads,
  /** OpenSubsonic extensions the demo server advertises. */
  extensions: ['songLyrics', 'replayGain', 'explicitGenres', 'sortAlbums'],
  genres: countBy(albums.map((a) => a.genre)).map((g) => ({
    genre: g.key,
    album_count: g.count,
  })),
  years: countBy(albums.map((a) => a.year)).map((y) => ({
    year: Number(y.key),
    album_count: y.count,
  })),
  artistInfo,
};

export type Library = typeof library;
