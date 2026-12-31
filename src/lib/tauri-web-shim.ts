import type {
  AlbumRow,
  ArtistRow,
  BrowseFacetsParams,
  PersistedQueue,
  PlayedTrackRow,
  PlaylistRow,
  ServerQueue,
  SmartFilterQuery,
  TrackRow,
} from './services/types';
import type { DownloadedTrack } from './services/download';
import { parseTrackAudioFormat } from './services/audioQuality';
import { computeLocalMixes } from './services/localMixes';
import { browseFacets } from './services/libraryFacets';
import { adoptQueueState } from './services/queueAdoption';
import { createDemoQueue, type QueueTrack, type RepeatMode } from './services/demoQueue';
import {
  DEMO_PASSWORD,
  DEMO_SERVER_URL,
  DEMO_USERNAME,
  isDemoMode,
} from './services/demoMode';
import coverTidal from '../assets/images/album_tidal_rooms_1798263710871.jpg';
import coverGlass from '../assets/images/album_glass_hours_1798263711161.jpg';
import coverHarbor from '../assets/images/album_harbor_lights_1798263711603.jpg';
import coverMidnight from '../assets/images/album_midnight_ferry_1798263711796.jpg';
import coverLantern from '../assets/images/album_lantern_street_1798263711844.jpg';
import coverStatic from '../assets/images/album_static_bloom_1798263712227.jpg';

const GENERATED_COVERS: Record<string, string> = {
  'cov-tidal': coverTidal,
  'cov-artist-aurora': coverTidal,
  'cov-glass': coverGlass,
  'cov-harbor': coverHarbor,
  'cov-artist-neon': coverHarbor,
  'cov-midnight': coverMidnight,
  'cov-lantern': coverLantern,
  'cov-artist-paper': coverLantern,
  'cov-static': coverStatic,
};

type Args = Record<string, unknown> | undefined;
type Handler = (args: Args) => unknown | Promise<unknown>;

const DEMO_HOST_URL = DEMO_SERVER_URL;

function isDemoHost(url: string): boolean {
  if (!url) return false;
  try {
    const parsed = new URL(url);
    return (
      parsed.hostname === 'demo.resonance.local' ||
      parsed.hostname === '127.0.0.1' ||
      parsed.hostname === 'localhost'
    );
  } catch {
    return false;
  }
}

// ---------------------------------------------------------------------------
// Minimal RFC 1321 MD5 for Subsonic authentication in browser-only mode
// ---------------------------------------------------------------------------
function md5Hex(input: string): string {
  const utf8 = new TextEncoder().encode(input);
  const len = utf8.length;
  const paddedLen = (((len + 8) >> 6) + 1) << 6;
  const padded = new Uint8Array(paddedLen);
  padded.set(utf8);
  padded[len] = 0x80;
  const bitLen = len * 8;
  const view = new DataView(padded.buffer);
  view.setUint32(paddedLen - 8, bitLen >>> 0, true);
  view.setUint32(paddedLen - 4, Math.floor(bitLen / 0x100000000) >>> 0, true);

  const s = [
    7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9,
    14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21,
    6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
  ];
  const k = new Uint32Array(64);
  for (let i = 0; i < 64; i++) {
    k[i] = Math.floor(Math.abs(Math.sin(i + 1)) * 0x100000000) >>> 0;
  }

  let a0 = 0x67452301;
  let b0 = 0xefcdab89;
  let c0 = 0x98badcfe;
  let d0 = 0x10325476;

  for (let offset = 0; offset < paddedLen; offset += 64) {
    const m = new Uint32Array(16);
    for (let j = 0; j < 16; j++) {
      m[j] = view.getUint32(offset + j * 4, true);
    }
    let a = a0;
    let b = b0;
    let c = c0;
    let d = d0;
    for (let i = 0; i < 64; i++) {
      let f: number;
      let g: number;
      if (i < 16) {
        f = (b & c) | (~b & d);
        g = i;
      } else if (i < 32) {
        f = (d & b) | (~d & c);
        g = (5 * i + 1) % 16;
      } else if (i < 48) {
        f = b ^ c ^ d;
        g = (3 * i + 5) % 16;
      } else {
        f = c ^ (b | ~d);
        g = (7 * i) % 16;
      }
      const temp = d;
      d = c;
      c = b;
      const sum = (a + f + (k[i] ?? 0) + (m[g] ?? 0)) >>> 0;
      const shift = s[i] ?? 0;
      b = (b + ((sum << shift) | (sum >>> (32 - shift)))) >>> 0;
      a = temp;
    }
    a0 = (a0 + a) >>> 0;
    b0 = (b0 + b) >>> 0;
    c0 = (c0 + c) >>> 0;
    d0 = (d0 + d) >>> 0;
  }

  const out = new Uint8Array(16);
  const outView = new DataView(out.buffer);
  outView.setUint32(0, a0, true);
  outView.setUint32(4, b0, true);
  outView.setUint32(8, c0, true);
  outView.setUint32(12, d0, true);
  return Array.from(out, (b) => b.toString(16).padStart(2, '0')).join('');
}

// ---------------------------------------------------------------------------
// High-res artwork & synthesized WAV audio for demo mode (SVG fallback)
// ---------------------------------------------------------------------------
const coverCache = new Map<string, string>();
const COVER_PALETTES: Array<[string, string, string, string]> = [
  ['#1d1915', '#e8a43a', '#e07a5f', 'Tidal'],
  ['#161b1c', '#5b9a8b', '#e8a43a', 'Glass'],
  ['#1a1718', '#d97757', '#f0b86a', 'Harbor'],
  ['#151820', '#6d8cb0', '#e8a43a', 'Ferry'],
  ['#1c1814', '#c9934b', '#8d9b87', 'Lantern'],
  ['#1a1516', '#e07a5f', '#f0b86a', 'Static'],
];

function demoCoverDataUrl(coverId: string): string {
  const realAsset = GENERATED_COVERS[coverId];
  if (realAsset) return realAsset;
  const cached = coverCache.get(coverId);
  if (cached) return cached;
  let hash = 0;
  for (let i = 0; i < coverId.length; i++) {
    hash = (hash * 31 + coverId.charCodeAt(i)) | 0;
  }
  const palette = COVER_PALETTES[Math.abs(hash) % COVER_PALETTES.length] ?? COVER_PALETTES[0]!;
  const [bg, c1, c2] = palette;
  const cx = 110 + (Math.abs(hash) % 80);
  const cy = 110 + (Math.abs(hash >> 4) % 80);
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 300"><rect width="300" height="300" fill="${bg}"/><circle cx="${cx}" cy="${cy}" r="115" fill="none" stroke="${c1}" stroke-width="1.5" opacity="0.55"/><circle cx="${cx}" cy="${cy}" r="82" fill="none" stroke="${c2}" stroke-width="1.5" opacity="0.45"/><circle cx="${cx}" cy="${cy}" r="48" fill="${c1}" opacity="0.22"/><circle cx="${cx}" cy="${cy}" r="18" fill="${c2}" opacity="0.85"/><rect x="24" y="256" width="84" height="3" rx="1.5" fill="${c1}" opacity="0.6"/><rect x="24" y="266" width="48" height="3" rx="1.5" fill="${c2}" opacity="0.4"/></svg>`;
  const url = `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
  coverCache.set(coverId, url);
  return url;
}

const audioBlobCache = new Map<string, string>();
function demoAudioBlobUrl(trackId: string): string {
  const existing = audioBlobCache.get(trackId);
  if (existing) return existing;

  let hash = 0;
  for (let i = 0; i < trackId.length; i++) {
    hash = (hash * 33 + trackId.charCodeAt(i)) | 0;
  }
  const roots = [220, 246.94, 261.63, 293.66, 329.63, 349.23];
  const base = roots[Math.abs(hash) % roots.length] ?? 220;
  const sampleRate = 22050;
  const durationSec = 16;
  const numSamples = sampleRate * durationSec;
  const dataSize = numSamples * 2;
  const buffer = new ArrayBuffer(44 + dataSize);
  const view = new DataView(buffer);

  const writeStr = (offset: number, text: string) => {
    for (let i = 0; i < text.length; i++) view.setUint8(offset + i, text.charCodeAt(i));
  };
  writeStr(0, 'RIFF');
  view.setUint32(4, 36 + dataSize, true);
  writeStr(8, 'WAVE');
  writeStr(12, 'fmt ');
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  writeStr(36, 'data');
  view.setUint32(40, dataSize, true);

  const chord = [base, base * 1.25, base * 1.5, base * 1.875];
  for (let i = 0; i < numSamples; i++) {
    const t = i / sampleRate;
    const env =
      Math.min(1, t / 0.6) *
      Math.min(1, (durationSec - t) / 0.8) *
      (0.75 + 0.25 * Math.sin(2 * Math.PI * 0.25 * t));
    let sample = 0;
    for (let j = 0; j < chord.length; j++) {
      const freq = chord[j] ?? base;
      sample += Math.sin(2 * Math.PI * freq * t) / (j + 1);
    }
    const pcm = Math.max(-1, Math.min(1, sample * 0.14 * env));
    view.setInt16(44 + i * 2, Math.round(pcm * 32767), true);
  }

  const blob = new Blob([buffer], { type: 'audio/wav' });
  const url = URL.createObjectURL(blob);
  audioBlobCache.set(trackId, url);
  return url;
}

// ---------------------------------------------------------------------------
// Seeded demo library
// ---------------------------------------------------------------------------
function createDemoData(): {
  artists: ArtistRow[];
  albums: AlbumRow[];
  tracks: TrackRow[];
  playlists: PlaylistRow[];
  playlistTracks: Record<string, string[]>;
  downloads: DownloadedTrack[];
  artistInfo: Record<string, { bio: string; image_url: string | null }>;
} {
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

  const seeds: Record<
    string,
    Array<{ id: string; title: string; duration: number; track: number; starred?: string | null }>
  > = {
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

  const albumEncoding: Record<
    string,
    {
      ext: string;
      bitRate: number;
      bytesPerSec: number;
      bitDepth: number | null;
      samplingRate: number | null;
      channelCount: number;
    }
  > = {
    'al-tidal': {
      ext: 'flac',
      bitRate: 2800,
      bytesPerSec: 350 * 1024,
      bitDepth: 24,
      samplingRate: 96000,
      channelCount: 2,
    },
    'al-glass': {
      ext: 'flac',
      bitRate: 3200,
      bytesPerSec: 400 * 1024,
      bitDepth: 24,
      samplingRate: 48000,
      channelCount: 6,
    },
    'al-harbor': {
      ext: 'm4a',
      bitRate: 256,
      bytesPerSec: 32 * 1024,
      bitDepth: null,
      samplingRate: 44100,
      channelCount: 2,
    },
    'al-midnight': {
      ext: 'alac',
      bitRate: 920,
      bytesPerSec: 115 * 1024,
      bitDepth: 16,
      samplingRate: 44100,
      channelCount: 2,
    },
    'al-lantern': {
      ext: 'flac',
      bitRate: 840,
      bytesPerSec: 105 * 1024,
      bitDepth: 16,
      samplingRate: 44100,
      channelCount: 2,
    },
    'al-static': {
      ext: 'opus',
      bitRate: 192,
      bytesPerSec: 24 * 1024,
      bitDepth: null,
      samplingRate: 48000,
      channelCount: 2,
    },
  };

  const tracks: TrackRow[] = [];
  for (const album of albums) {
    const enc = albumEncoding[album.id] ?? {
      ext: 'ogg',
      bitRate: 320,
      bytesPerSec: 40 * 1024,
      bitDepth: null,
      samplingRate: 44100,
      channelCount: 2,
    };
    for (const s of seeds[album.id] ?? []) {
      tracks.push({
        id: s.id,
        title: s.title,
        album: album.name,
        artist: album.artist,
        track: s.track,
        year: album.year,
        genre: album.genre,
        cover_art: album.cover_art,
        size: s.duration * enc.bytesPerSec,
        duration: s.duration,
        bit_rate: enc.bitRate,
        path: `/music/${album.artist}/${album.name}/${String(s.track).padStart(2, '0')} ${s.title}.${enc.ext}`,
        album_id: album.id,
        artist_id: album.artist_id,
        starred: s.starred ?? null,
        bit_depth: enc.bitDepth,
        sampling_rate: enc.samplingRate,
        channel_count: enc.channelCount,
        suffix: enc.ext,
      });
    }
  }

  const playlists: PlaylistRow[] = [
    {
      id: 'pl-roadtrip',
      name: 'Road Trip Mix',
      comment: 'Windows down.',
      owner: 'demo',
      song_count: 3,
      duration: 905,
      created: '2025-01-20T18:00:00Z',
      cover_art: 'cov-tidal',
    },
    {
      id: 'pl-focus',
      name: 'Late Night Focus',
      comment: null,
      owner: 'demo',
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

  const downloads: DownloadedTrack[] = [
    {
      track_id: 'tr-tidal-1',
      title: 'Breakwater',
      artist: 'Aurora Vale',
      album: 'Tidal Rooms',
      file_path: '/music/Aurora Vale/Tidal Rooms/01 Breakwater.flac',
      file_size: 312 * 120 * 1024,
      downloaded_at: '2025-03-11T08:12:00Z',
    },
    {
      track_id: 'tr-harbor-2',
      title: 'Sodium Light',
      artist: 'Neon Harbor',
      album: 'Harbor Lights',
      file_path: '/music/Neon Harbor/Harbor Lights/02 Sodium Light.m4a',
      file_size: 318 * 32 * 1024,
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

  return { artists, albums, tracks, playlists, playlistTracks, downloads, artistInfo };
}

// ---------------------------------------------------------------------------
// Subsonic HTTP helper for live servers
// ---------------------------------------------------------------------------
async function fetchSubsonic(
  authCfg: { serverUrl: string; username: string; token: string; salt: string },
  endpoint: string,
  extra: Record<string, string | number> = {},
): Promise<Record<string, unknown>> {
  const base = authCfg.serverUrl.replace(/\/$/, '');
  const path = endpoint.startsWith('/rest/') ? endpoint : `/rest/${endpoint}`;
  const url = new URL(`${base}${path}`);
  url.searchParams.set('u', authCfg.username);
  url.searchParams.set('t', authCfg.token);
  url.searchParams.set('s', authCfg.salt);
  url.searchParams.set('v', '1.16.1');
  url.searchParams.set('c', 'resonance');
  url.searchParams.set('f', 'json');
  for (const [k, v] of Object.entries(extra)) {
    url.searchParams.set(k, String(v));
  }
  const res = await fetch(url.toString());
  if (!res.ok) throw { type: 'Network', message: `HTTP ${res.status}` };
  const json = (await res.json()) as { 'subsonic-response'?: Record<string, unknown> };
  const sr = json['subsonic-response'];
  if (!sr) throw { type: 'Network', message: 'Invalid server response' };
  if (sr.status !== 'ok') {
    const err = sr.error as { code?: number; message?: string } | undefined;
    if (err?.code === 40 || err?.code === 41) {
      throw { type: 'Authentication', message: err.message ?? 'Invalid credentials' };
    }
    throw { type: 'Network', message: err?.message ?? 'Server error' };
  }
  return sr;
}

// ---------------------------------------------------------------------------
// Installer
// ---------------------------------------------------------------------------
export function installWebTauriShim(options?: { force?: boolean }): void {
  if (typeof window === 'undefined') return;
  if ('__RESONANCE_WEB_SHIM__' in window) return;
  // In the shipped Tauri shell the shim only takes over for demo mode.
  // E2E builds may inject a sentinel __TAURI_INTERNALS__ to mimic that shell;
  // the test wrapper still needs the shim to install.
  const e2eSentinel =
    __RESONANCE_E2E__ && '__RESONANCE_TEST_WRAPPER__' in window;
  if ('__TAURI_INTERNALS__' in window && !isDemoMode() && !e2eSentinel) return;
  if (!options?.force && import.meta.env?.VITEST) return;

  const win = window as unknown as Record<string, unknown>;
  const lib = createDemoData();

  // Persistent secure-storage backed by localStorage (in-memory fallback).
  // Demo credentials are public fixtures and stay virtual/in-memory so they
  // never land in localStorage next to the shipped shell's real keychain.
  const memStore = new Map<string, string>();
  const SEC_PREFIX = 'resonance_sec_';
  const DEMO_SERVER_ID = `${DEMO_HOST_URL}::${DEMO_USERNAME}`;
  const DEMO_SALT = 'demoresonance000';
  const DEMO_TOKEN = md5Hex(DEMO_PASSWORD + DEMO_SALT);
  const DEMO_SERVER_ENTRY = JSON.stringify([
    {
      id: DEMO_SERVER_ID,
      serverUrl: DEMO_HOST_URL,
      username: DEMO_USERNAME,
      token: DEMO_TOKEN,
      salt: DEMO_SALT,
      allowInsecure: false,
    },
  ]);
  const AUTH_STORAGE_PREFIX = 'tauri-storage_';
  const AUTH_KEYS = new Set([
    'servers',
    'active_server_id',
    'allowInsecure',
    'serverUrl',
    'username',
    'token',
    'salt',
  ]);
  const authKey = (k: string): string =>
    k.startsWith(AUTH_STORAGE_PREFIX) ? k.slice(AUTH_STORAGE_PREFIX.length) : k;
  const readSec = (k: string): string | null => {
    const auth = authKey(k);
    if (isDemoMode() && AUTH_KEYS.has(auth)) {
      if (auth === 'servers') return DEMO_SERVER_ENTRY;
      if (auth === 'active_server_id') return DEMO_SERVER_ID;
      if (auth === 'allowInsecure') return '0';
      return null;
    }
    try {
      return window.localStorage.getItem(SEC_PREFIX + k);
    } catch {
      return memStore.get(k) ?? null;
    }
  };
  const writeSec = (k: string, v: string): void => {
    if (isDemoMode() && AUTH_KEYS.has(authKey(k))) return;
    memStore.set(k, v);
    try {
      window.localStorage.setItem(SEC_PREFIX + k, v);
    } catch {
      // ignore quota/private mode errors
    }
  };
  const removeSec = (k: string): void => {
    if (isDemoMode() && AUTH_KEYS.has(authKey(k))) return;
    memStore.delete(k);
    try {
      window.localStorage.removeItem(SEC_PREFIX + k);
    } catch {
      // ignore
    }
  };
  const listSecKeys = (prefix: string): string[] => {
    const keys: string[] = [];
    try {
      for (let i = 0; i < window.localStorage.length; i++) {
        const full = window.localStorage.key(i);
        if (full && full.startsWith(SEC_PREFIX)) {
          const inner = full.slice(SEC_PREFIX.length);
          if (inner.startsWith(prefix)) keys.push(inner);
        }
      }
      return keys;
    } catch {
      return [...memStore.keys()].filter((k) => k.startsWith(prefix));
    }
  };

  let activeAuth = { serverUrl: '', username: '', token: '', salt: '' };
  let isLiveServer = false;
  let maxCacheSize = 10 * 1024 * 1024 * 1024;
  let downloadTtl = 30;
  const defaultDownloadsDir = '/cache/resonance/downloads';
  let downloadsDir = defaultDownloadsDir;
  let selectedFolderId: number | null = 1;
  const playHistory = new Map<string, PlayedTrackRow>();
  let savedQueueJson: string | null = null;
  let savedQueueMeta: { queue_index: number; shuffle: boolean; repeat_mode: string } | null = null;
  let serverPlayQueue: { tracks: QueueTrack[]; index: number; position_ms: number } | null = null;
  let jukeboxState: {
    playing: boolean;
    gain: number;
    currentIndex: number | null;
    positionSecs: number;
    trackIds: string[];
  } = {
    playing: false,
    gain: 0.8,
    currentIndex: null,
    positionSecs: 0,
    trackIds: [],
  };
  type DemoPinned = {
    kind: 'album' | 'playlist' | 'artist';
    entity_id: string;
    title: string;
    subtitle: string | null;
    cover_art: string | null;
    sort_order: number;
    created_at: string;
  };
  let pinnedComforts: DemoPinned[] = [
    {
      kind: 'playlist',
      entity_id: 'pl-focus',
      title: 'Late Night Focus',
      subtitle: 'Playlist',
      cover_art: 'cov-glass',
      sort_order: 0,
      created_at: '2025-03-02T22:15:00Z',
    },
    {
      kind: 'album',
      entity_id: 'al-glass',
      title: 'Glass Hours',
      subtitle: 'Aurora Vale',
      cover_art: 'cov-glass',
      sort_order: 1,
      created_at: '2025-03-03T10:00:00Z',
    },
    {
      kind: 'artist',
      entity_id: 'ar-aurora',
      title: 'Aurora Vale',
      subtitle: '2 albums',
      cover_art: 'cov-artist-aurora',
      sort_order: 2,
      created_at: '2025-03-04T10:00:00Z',
    },
  ];
  let eqProfile: { presetId: string; bands: number[] } = {
    presetId: 'flat',
    bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  };

  // The queue's rules live in the shared demo module; this shim only holds
  // the value and answers the IPC commands with its snapshots.
  const demoQueue = createDemoQueue({ tracks: [], index: null, shuffle: false, repeat: 'off' });

  // Callbacks & events
  const callbacks = new Map<number, (data: unknown) => void>();
  const listeners = new Map<string, number[]>();
  let nextCallbackId = 1;
  let nextEventId = 1;

  function transformCallback(callback: (data: unknown) => void, once = false): number {
    const id = nextCallbackId++;
    callbacks.set(id, (data) => {
      if (once) callbacks.delete(id);
      callback(data);
    });
    return id;
  }
  function runCallback(id: number, data: unknown): void {
    const cb = callbacks.get(id);
    if (cb) cb(data);
  }
  function unregisterCallback(id: number): void {
    callbacks.delete(id);
  }
  function unregisterListener(_event: string, id: number): void {
    unregisterCallback(id);
  }
  function emitEvent(event: string, payload: unknown): void {
    for (const id of listeners.get(event) ?? []) {
      runCallback(id, { event, payload });
    }
  }

  // Native audio browser shim (for <= 767px mobile layout)
  let mobileAudioEl: HTMLAudioElement | null = null;
  let nativeChannelId: number | null = null;
  let nativeFrame = 0;
  function ensureMobileAudio(): HTMLAudioElement {
    if (mobileAudioEl) return mobileAudioEl;
    const el = document.createElement('audio');
    const push = (extra: Record<string, unknown> = {}) => {
      if (nativeChannelId === null) return;
      const cid = nativeChannelId;
      const idx = nativeFrame++;
      runCallback(cid, {
        index: idx,
        message: {
          isPlaying: !el.paused,
          progress: Number.isFinite(el.currentTime) ? el.currentTime : 0,
          duration: Number.isFinite(el.duration) ? el.duration : 0,
          ...extra,
        },
      });
    };
    el.addEventListener('timeupdate', () => push());
    el.addEventListener('loadedmetadata', () => push());
    el.addEventListener('play', () => push());
    el.addEventListener('pause', () => push());
    el.addEventListener('ended', () => push({ ended: true }));
    mobileAudioEl = el;
    return el;
  }

  const str = (v: unknown, fb = ''): string => (typeof v === 'string' ? v : fb);
  const num = (v: unknown, fb = 0): number => (typeof v === 'number' ? v : fb);

  function sortRows<T extends object>(
    rows: T[],
    key: unknown,
    dir: unknown,
    fallbackKey: string,
  ): T[] {
    const k = typeof key === 'string' && key ? key : fallbackKey;
    const d = dir === 'desc' ? -1 : 1;
    return [...rows].sort((a, b) => {
      const av = (a as Record<string, unknown>)[k];
      const bv = (b as Record<string, unknown>)[k];
      if (av == null && bv == null) return 0;
      if (av == null) return 1;
      if (bv == null) return -1;
      if (typeof av === 'number' && typeof bv === 'number') return (av - bv) * d;
      return String(av).localeCompare(String(bv)) * d;
    });
  }

  function countBy(values: Array<string | number | null>): Array<{ key: string; count: number }> {
    const tally = new Map<string, number>();
    for (const v of values) {
      if (v === null) continue;
      const k = String(v);
      tally.set(k, (tally.get(k) ?? 0) + 1);
    }
    return [...tally.entries()]
      .map(([key, count]) => ({ key, count }))
      .sort((a, b) => b.count - a.count || a.key.localeCompare(b.key));
  }

  async function syncFromLiveServer(): Promise<void> {
    emitEvent('sync-progress', {
      phase: 'artists',
      completed: 0,
      total: 1,
      message: 'Fetching artists',
    });
    const artistsRes = await fetchSubsonic(activeAuth, 'getArtists');
    const artistsBlock = artistsRes.artists as
      { index?: Array<{ artist?: Array<Record<string, unknown>> }> } | undefined;
    const rawArtists = (artistsBlock?.index ?? []).flatMap((idx) => idx.artist ?? []);

    const mappedArtists: ArtistRow[] = rawArtists.map((a) => ({
      id: String(a.id ?? ''),
      name: String(a.name ?? 'Unknown Artist'),
      album_count: typeof a.albumCount === 'number' ? a.albumCount : null,
      cover_art: typeof a.coverArt === 'string' ? a.coverArt : null,
      starred: typeof a.starred === 'string' ? a.starred : null,
    }));
    emitEvent('sync-progress', {
      phase: 'artists',
      completed: mappedArtists.length,
      total: mappedArtists.length,
    });

    emitEvent('sync-progress', {
      phase: 'albums',
      completed: 0,
      total: 1,
      message: 'Fetching albums',
    });
    const albumsRes = await fetchSubsonic(activeAuth, 'getAlbumList2', {
      type: 'alphabeticalByName',
      size: 200,
    });
    const albumList =
      (albumsRes.albumList2 as { album?: Array<Record<string, unknown>> } | undefined)?.album ?? [];
    const mappedAlbums: AlbumRow[] = albumList.map((al) => ({
      id: String(al.id ?? ''),
      name: String(al.name ?? 'Unknown Album'),
      artist: typeof al.artist === 'string' ? al.artist : 'Unknown Artist',
      artist_id: typeof al.artistId === 'string' ? al.artistId : '',
      song_count: typeof al.songCount === 'number' ? al.songCount : 0,
      duration: typeof al.duration === 'number' ? al.duration : 0,
      created: typeof al.created === 'string' ? al.created : new Date().toISOString(),
      cover_art: typeof al.coverArt === 'string' ? al.coverArt : null,
      year: typeof al.year === 'number' ? al.year : null,
      genre: typeof al.genre === 'string' ? al.genre : null,
      starred: typeof al.starred === 'string' ? al.starred : null,
    }));
    emitEvent('sync-progress', {
      phase: 'albums',
      completed: mappedAlbums.length,
      total: mappedAlbums.length,
    });

    const mappedTracks: TrackRow[] = [];
    for (let i = 0; i < Math.min(mappedAlbums.length, 40); i++) {
      const al = mappedAlbums[i]!;
      try {
        const alRes = await fetchSubsonic(activeAuth, 'getAlbum', { id: al.id });
        const songs =
          (alRes.album as { song?: Array<Record<string, unknown>> } | undefined)?.song ?? [];
        for (const s of songs) {
          mappedTracks.push({
            id: String(s.id ?? ''),
            title: String(s.title ?? ''),
            album: typeof s.album === 'string' ? s.album : al.name,
            artist: typeof s.artist === 'string' ? s.artist : al.artist,
            track: typeof s.track === 'number' ? s.track : null,
            year: typeof s.year === 'number' ? s.year : al.year,
            genre: typeof s.genre === 'string' ? s.genre : al.genre,
            cover_art: typeof s.coverArt === 'string' ? s.coverArt : al.cover_art,
            size: typeof s.size === 'number' ? s.size : null,
            duration: typeof s.duration === 'number' ? s.duration : 0,
            bit_rate: typeof s.bitRate === 'number' ? s.bitRate : null,
            path: typeof s.path === 'string' ? s.path : null,
            album_id: al.id,
            artist_id: typeof s.artistId === 'string' ? s.artistId : al.artist_id,
            starred: typeof s.starred === 'string' ? s.starred : null,
            bit_depth: typeof s.bitDepth === 'number' ? s.bitDepth : null,
            sampling_rate: typeof s.samplingRate === 'number' ? s.samplingRate : null,
            channel_count: typeof s.channelCount === 'number' ? s.channelCount : null,
            suffix: typeof s.suffix === 'string' ? s.suffix : null,
          });
        }
      } catch {
        // skip individual album fetch error
      }
      emitEvent('sync-progress', {
        phase: 'tracks',
        completed: i + 1,
        total: Math.min(mappedAlbums.length, 40),
      });
    }

    lib.artists = mappedArtists;
    lib.albums = mappedAlbums;
    lib.tracks = mappedTracks;
    emitEvent('sync-progress', { phase: 'finalizing', completed: 1, total: 1 });
    emitEvent('sync-progress', { phase: 'complete', completed: 1, total: 1 });
  }

  const albumById = (id: string) => lib.albums.find((a) => a.id === id) ?? null;
  const artistById = (id: string) => lib.artists.find((a) => a.id === id) ?? null;
  const tracksOfAlbum = (albumId: string) => lib.tracks.filter((t) => t.album_id === albumId);

  const pageOf = (rows: AlbumRow[], args: Args) => {
    const offset = Math.max(0, num(args?.offset, 0));
    const limit = args?.limit == null ? rows.length : Math.max(0, num(args?.limit, 0));
    const albums = rows.slice(offset, offset + limit);
    return { albums, has_more: offset + albums.length < rows.length };
  };

  const SEARCH_PAGE = 30;
  function searchResults(query: string, section = 'all', limit = SEARCH_PAGE, offset = 0) {
    const q = query.trim().toLowerCase();
    const hit = (h: string | null | undefined) => !!h && h.toLowerCase().includes(q);
    if (!q) {
      return {
        artists: [],
        albums: [],
        tracks: [],
        has_more: { artists: false, albums: false, tracks: false },
      };
    }
    const slice = <T>(rows: T[]) => ({
      rows: rows.slice(offset, offset + limit),
      has_more: offset + limit < rows.length,
    });
    const ar =
      section === 'all' || section === 'artists'
        ? slice(lib.artists.filter((a) => hit(a.name)))
        : { rows: [], has_more: false };
    const al =
      section === 'all' || section === 'albums'
        ? slice(lib.albums.filter((a) => hit(a.name) || hit(a.artist)))
        : { rows: [], has_more: false };
    const tr =
      section === 'all' || section === 'tracks'
        ? slice(lib.tracks.filter((t) => hit(t.title) || hit(t.artist) || hit(t.album)))
        : { rows: [], has_more: false };
    return {
      artists: ar.rows,
      albums: al.rows,
      tracks: tr.rows,
      has_more: { artists: ar.has_more, albums: al.has_more, tracks: tr.has_more },
    };
  }

  const handlers: Record<string, Handler> = {
    derive_subsonic_token: (args) => {
      const password = str(args?.password);
      const salt = str(args?.salt);
      return { token: md5Hex(password + salt), salt };
    },
    ping_server: async (args) => {
      const serverUrl = str(args?.serverUrl);
      const username = str(args?.username);
      const token = str(args?.token);
      const salt = str(args?.salt);
      if (isDemoHost(serverUrl)) {
        isLiveServer = false;
        return null;
      }
      await fetchSubsonic({ serverUrl, username, token, salt }, 'ping');
      isLiveServer = true;
      return null;
    },
    update_auth: (args) => {
      activeAuth = {
        serverUrl: str(args?.serverUrl),
        username: str(args?.username),
        token: str(args?.token),
        salt: str(args?.salt),
      };
      isLiveServer = !!activeAuth.serverUrl && !isDemoHost(activeAuth.serverUrl);
      return null;
    },
    start_sync: async (args) => {
      if (args?.cancel) return null;
      if (isLiveServer) {
        await syncFromLiveServer();
        return null;
      }
      emitEvent('sync-progress', {
        phase: 'artists',
        completed: lib.artists.length,
        total: lib.artists.length,
      });
      emitEvent('sync-progress', {
        phase: 'albums',
        completed: lib.albums.length,
        total: lib.albums.length,
      });
      emitEvent('sync-progress', {
        phase: 'tracks',
        completed: lib.tracks.length,
        total: lib.tracks.length,
      });
      emitEvent('sync-progress', { phase: 'finalizing', completed: 1, total: 1 });
      emitEvent('sync-progress', { phase: 'complete', completed: 1, total: 1 });
      return null;
    },
    run_delta_sync: async () => handlers.start_sync!({}),
    get_open_subsonic_extensions: () => [
      'songLyrics',
      'replayGain',
      'explicitGenres',
      'sortAlbums',
    ],

    get_all_albums: (args) => {
      const sorted = sortRows(lib.albums, args?.sortBy, args?.sortDir, 'created');
      const offset = args?.offset == null ? 0 : num(args.offset);
      const limit = args?.limit == null ? sorted.length : num(args.limit);
      return sorted.slice(offset, offset + limit);
    },
    get_all_artists: (args) => {
      const sorted = sortRows(lib.artists, args?.sortBy, args?.sortDir, 'name');
      const offset = args?.offset == null ? 0 : num(args.offset);
      const limit = args?.limit == null ? sorted.length : num(args.limit);
      return sorted.slice(offset, offset + limit);
    },
    get_artist: (args) => artistById(str(args?.artistId)),
    get_artist_info: (args) =>
      lib.artistInfo[str(args?.artistId)] ?? { bio: null, image_url: null },
    get_album_by_id: (args) => albumById(str(args?.albumId)),
    get_album_fallback: (args) => {
      const album = albumById(str(args?.albumId));
      if (!album) throw { message: 'album not found' };
      return { album, tracks: tracksOfAlbum(album.id) };
    },
    get_albums_by_artist: (args) =>
      sortRows(
        lib.albums.filter((a) => a.artist_id === str(args?.artistId)),
        args?.sortBy,
        args?.sortDir,
        'year',
      ),
    get_genres: () =>
      countBy(lib.albums.map((a) => a.genre)).map((g) => ({ genre: g.key, album_count: g.count })),
    get_albums_by_genre: (args) =>
      pageOf(
        lib.albums.filter((a) => a.genre === str(args?.genre)),
        args,
      ),
    get_years: () =>
      countBy(lib.albums.map((a) => a.year))
        .map((y) => ({ year: Number(y.key), album_count: y.count }))
        .sort((a, b) => b.year - a.year),
    get_albums_by_year: (args) =>
      pageOf(
        lib.albums.filter((a) => a.year === num(args?.year)),
        args,
      ),
    get_tracks_by_album: (args) => tracksOfAlbum(str(args?.albumId)),
    get_song: (args) => {
      const song = lib.tracks.find((t) => t.id === str(args?.songId));
      if (!song) throw { message: 'song not found' };
      return song;
    },
    get_discover_picks: () => lib.albums.slice(0, 4),
    get_album_list_remote: (args) => {
      const size = num(args?.size, 6);
      const listType = str(args?.listType);
      if (listType === 'recent') {
        return [...lib.albums]
          .sort((a, b) => String(b.created).localeCompare(String(a.created)))
          .slice(0, size);
      }
      return lib.albums.slice(0, size);
    },
    get_starred: (args) => ({
      artists: sortRows(
        lib.artists.filter((a) => a.starred),
        args?.artistSortBy,
        args?.artistSortDir,
        'name',
      ),
      albums: sortRows(
        lib.albums.filter((a) => a.starred),
        args?.albumSortBy,
        args?.albumSortDir,
        'name',
      ),
      tracks: sortRows(
        lib.tracks.filter((t) => t.starred),
        args?.trackSortBy,
        args?.trackSortDir,
        'title',
      ),
    }),
    search_local: (args) =>
      searchResults(
        str(args?.query),
        str(args?.section, 'all'),
        num(args?.limit, SEARCH_PAGE),
        num(args?.offset, 0),
      ),
    search_playlists_local: (args) => {
      const q = str(args?.query).trim().toLowerCase();
      if (!q) return [];
      const limit = Math.max(1, Math.min(50, num(args?.limit, 12)));
      return lib.playlists
        .filter((p) => p.name.toLowerCase().includes(q))
        .sort((a, b) => {
          const ap = a.name.toLowerCase().startsWith(q) ? 0 : 1;
          const bp = b.name.toLowerCase().startsWith(q) ? 0 : 1;
          return ap - bp || a.name.localeCompare(b.name);
        })
        .slice(0, limit);
    },
    browse_library_facets: (args) => {
      const params = (args?.params ?? args ?? {}) as BrowseFacetsParams;
      return browseFacets(
        {
          artists: lib.artists,
          albums: lib.albums,
          tracks: lib.tracks,
          downloadedTrackIds: lib.downloads.map((download) => download.track_id),
        },
        params,
      );
    },
    get_library_decades: () => {
      const decs = new Set<number>();
      for (const a of lib.albums) {
        if (typeof a.year === 'number' && a.year >= 1900) decs.add(Math.floor(a.year / 10) * 10);
      }
      for (const t of lib.tracks) {
        const y = t.year ?? (t.album_id ? albumById(t.album_id)?.year : null);
        if (typeof y === 'number' && y >= 1900) decs.add(Math.floor(y / 10) * 10);
      }
      return [...decs].sort((a, b) => b - a);
    },
    get_local_discovery: () => {
      const historyRows = [...playHistory.values()];
      const mixes = computeLocalMixes({
        libraryTracks: lib.tracks,
        playHistory: historyRows,
        starredTracks: lib.tracks.filter((t) => !!t.starred),
      });
      const albumLastPlayed = new Map<string, string>();
      for (const h of historyRows) {
        const t = lib.tracks.find((tr) => tr.id === h.id);
        if (t?.album_id && h.last_played_at) {
          const prev = albumLastPlayed.get(t.album_id);
          if (!prev || h.last_played_at > prev) albumLastPlayed.set(t.album_id, h.last_played_at);
        }
      }
      const forgotten_albums = [...lib.albums]
        .sort((a, b) => {
          const al = albumLastPlayed.get(a.id) ?? '';
          const bl = albumLastPlayed.get(b.id) ?? '';
          if (!al && bl) return -1;
          if (al && !bl) return 1;
          return al.localeCompare(bl) || (a.created ?? '').localeCompare(b.created ?? '');
        })
        .slice(0, 12);

      const decadeMap = new Map<number, { count: number; cover: string | null }>();
      for (const al of lib.albums) {
        if (typeof al.year === 'number' && al.year >= 1900) {
          const d = Math.floor(al.year / 10) * 10;
          const prev = decadeMap.get(d);
          decadeMap.set(d, {
            count: (prev?.count ?? 0) + 1,
            cover: prev?.cover ?? al.cover_art,
          });
        }
      }
      const decades = [...decadeMap.entries()]
        .map(([decade, info]) => ({ decade, album_count: info.count, cover_art: info.cover }))
        .sort((a, b) => b.decade - a.decade);

      const genreMap = new Map<string, { count: number; cover: string | null }>();
      for (const al of lib.albums) {
        const g = al.genre?.trim();
        if (g) {
          const prev = genreMap.get(g);
          genreMap.set(g, {
            count: (prev?.count ?? 0) + 1,
            cover: prev?.cover ?? al.cover_art,
          });
        }
      }
      const top_genres = [...genreMap.entries()]
        .map(([genre, info]) => ({ genre, album_count: info.count, cover_art: info.cover }))
        .sort((a, b) => b.album_count - a.album_count || a.genre.localeCompare(b.genre))
        .slice(0, 12);

      return { mixes, forgotten_albums, decades, top_genres };
    },
    query_smart_filter_tracks: (args) => {
      const f = (args?.filter ?? args ?? {}) as Partial<SmartFilterQuery>;
      const genreNeedle = (f.genre ?? '').trim().toLowerCase();
      const minYear = typeof f.minYear === 'number' ? f.minYear : null;
      const maxYear = typeof f.maxYear === 'number' ? f.maxYear : null;
      const favoritesOnly = Boolean(f.favoritesOnly);
      const downloadedOnly = Boolean(f.downloadedOnly);
      const losslessOnly = Boolean(f.losslessOnly);
      const limit = Math.max(1, Math.min(200, typeof f.limit === 'number' ? f.limit : 50));
      const downloadedIds = new Set(lib.downloads.map((d) => d.track_id));
      const albumMap = new Map(lib.albums.map((a) => [a.id, a]));
      return lib.tracks
        .filter((t) => {
          const al = t.album_id ? albumMap.get(t.album_id) : undefined;
          const effGenre = (t.genre ?? al?.genre ?? '').toLowerCase();
          const effYear = t.year ?? al?.year ?? null;
          if (genreNeedle && !effGenre.includes(genreNeedle)) return false;
          if (minYear !== null && (typeof effYear !== 'number' || effYear < minYear)) return false;
          if (maxYear !== null && (typeof effYear !== 'number' || effYear > maxYear)) return false;
          if (favoritesOnly && !t.starred) return false;
          if (downloadedOnly && !downloadedIds.has(t.id)) return false;
          if (losslessOnly && !parseTrackAudioFormat(t).isLossless) return false;
          return true;
        })
        .slice(0, limit);
    },
    search_remote: (args) => searchResults(str(args?.query)),
    get_lyrics: (args) => {
      const track = lib.tracks.find((t) => t.id === str(args?.songId));
      if (!track) return [];
      if (track.id === 'tr-tidal-1') {
        return [
          {
            lang: 'eng',
            synced: true,
            displayTitle: track.title,
            displayArtist: track.artist,
            line: [
              {
                start: 0,
                value: `<00:00.00>${track.title} <00:01.00>— <00:01.60>${track.artist ?? 'Resonance'}`,
              },
              {
                start: 3500,
                value:
                  '<00:03.50>Warm <00:04.20>filament <00:05.10>over <00:05.90>quiet <00:06.70>grooves',
              },
              {
                start: 7500,
                value:
                  '<00:07.50>Listening <00:08.50>in <00:09.10>the <00:09.70>amber <00:10.50>glow',
              },
              {
                start: 11500,
                value:
                  '<00:11.50>Every <00:12.20>record <00:13.00>stays <00:13.80>on <00:14.30>your <00:14.90>shelf',
              },
            ],
          },
        ];
      }
      return [
        {
          lang: 'eng',
          synced: true,
          displayTitle: track.title,
          displayArtist: track.artist,
          line: [
            { start: 0, value: `${track.title} — ${track.artist ?? 'Resonance'}` },
            { start: 3500, value: 'Warm filament over quiet grooves' },
            { start: 7500, value: 'Listening in the amber glow' },
            { start: 11500, value: 'Every record stays on your shelf' },
          ],
        },
      ];
    },
    fetch_lrclib_lyrics: (args) => {
      const title = str(args?.title);
      if (!title) return null;
      return {
        lang: 'eng',
        synced: true,
        displayTitle: title,
        displayArtist: typeof args?.artist === 'string' ? args.artist : null,
        line: [
          { start: 0, value: title },
          { start: 4000, value: 'Quiet air between the notes' },
          { start: 8500, value: 'Synced via LRCLIB' },
        ],
      };
    },
    get_pinned_comforts: () => [...pinnedComforts].sort((a, b) => a.sort_order - b.sort_order),
    toggle_pinned_comfort: (args) => {
      const kind = str(args?.kind) as 'album' | 'playlist' | 'artist';
      const entityId = str(args?.entityId);
      const title = str(args?.title);
      const idx = pinnedComforts.findIndex((p) => p.kind === kind && p.entity_id === entityId);
      if (idx >= 0) {
        pinnedComforts.splice(idx, 1);
        return false;
      }
      if (pinnedComforts.length >= 5) {
        throw new Error('Up to 5 pinned comforts supported');
      }
      pinnedComforts.push({
        kind,
        entity_id: entityId,
        title,
        subtitle: typeof args?.subtitle === 'string' ? args.subtitle : null,
        cover_art: typeof args?.coverArt === 'string' ? args.coverArt : null,
        sort_order: pinnedComforts.length,
        created_at: new Date().toISOString(),
      });
      return true;
    },
    reorder_pinned_comforts: (args) => {
      const items = Array.isArray(args?.items) ? (args.items as Array<[string, string]>) : [];
      items.forEach(([kind, entityId], i) => {
        const hit = pinnedComforts.find((p) => p.kind === kind && p.entity_id === entityId);
        if (hit) hit.sort_order = i;
      });
      return null;
    },
    get_quiet_ritual_tracks: (args) => {
      const kind = str(args?.ritualKind, 'unwind');
      const limit = Math.max(1, Math.min(50, num(args?.limit, 25)));
      const calmGenres = new Set(['ambient', 'acoustic', 'jazz', 'classical', 'folk', 'chill']);
      const sorted = [...lib.tracks].sort((a, b) => {
        if (kind === 'unwind') {
          const ac = calmGenres.has((a.genre ?? '').toLowerCase()) ? 0 : 1;
          const bc = calmGenres.has((b.genre ?? '').toLowerCase()) ? 0 : 1;
          return ac - bc || b.duration - a.duration;
        }
        if (kind === 'focus') {
          return b.duration - a.duration;
        }
        const as = a.starred ? 0 : 1;
        const bs = b.starred ? 0 : 1;
        return as - bs || a.title.localeCompare(b.title);
      });
      return sorted.slice(0, limit);
    },
    get_eq_profile: () => eqProfile,
    save_eq_profile: (args) => {
      const bands = Array.isArray(args?.bands)
        ? (args.bands as unknown[]).slice(0, 10).map((n) => {
            const v = typeof n === 'number' && Number.isFinite(n) ? n : 0;
            return Math.max(-12, Math.min(12, v));
          })
        : [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
      while (bands.length < 10) bands.push(0);
      eqProfile = {
        presetId: str(args?.presetId, 'custom'),
        bands,
      };
      return null;
    },
    get_audio_output_device: () => null,
    list_audio_output_devices: () => [],
    set_audio_output_device: () => null,
    set_audio_buffer_profile: () => null,
    audio_engine_set_eq_bands: () => null,
    get_recently_played: (args) => {
      const limit = args?.limit == null ? 20 : num(args.limit, 20);
      return [...playHistory.values()]
        .sort((a, b) => (b.last_played_at ?? '').localeCompare(a.last_played_at ?? ''))
        .slice(0, limit);
    },
    record_playback: (args) => {
      const trackId = str(args?.trackId);
      const t = lib.tracks.find((row) => row.id === trackId);
      if (!t) return false;
      const prev = playHistory.get(trackId);
      playHistory.set(trackId, {
        id: t.id,
        title: t.title,
        artist: t.artist,
        album: t.album,
        cover_art: t.cover_art,
        duration: t.duration,
        play_count: (prev?.play_count ?? 0) + 1,
        last_played_at: new Date().toISOString(),
      });
      return true;
    },
    apply_server_play_stats: () => 0,
    get_similar_songs_remote: (args) => {
      const trackId = str(args?.trackId);
      const count = num(args?.count, 10);
      return {
        source: 'server',
        tracks: lib.tracks.filter((t) => t.id !== trackId).slice(0, count),
      };
    },
    get_top_songs_remote: (args) => {
      const artistName = str(args?.artistName);
      const count = num(args?.count, 10);
      const matches = lib.tracks.filter((t) => t.artist === artistName).slice(0, count);
      return { source: 'server', tracks: matches };
    },
    get_now_playing_remote: () => ({ source: 'server', entries: [] }),
    get_random_songs_remote: (args) => {
      const size = num(args?.size, 10);
      return { source: 'server', tracks: [...lib.tracks].slice(0, size) };
    },

    // Playlists
    get_playlists: (args) => sortRows(lib.playlists, args?.sortBy, args?.sortDir, 'name'),
    get_playlist_tracks: (args) => {
      const ids = lib.playlistTracks[str(args?.playlistId)] ?? [];
      return ids.map((id) => lib.tracks.find((t) => t.id === id)).filter((t): t is TrackRow => !!t);
    },
    create_playlist: (args) => {
      const id = `pl-${Date.now()}`;
      lib.playlists.push({
        id,
        name: str(args?.name, 'Untitled Playlist'),
        comment: null,
        owner: activeAuth.username || 'demo',
        song_count: 0,
        duration: 0,
        created: new Date().toISOString(),
        cover_art: null,
      });
      lib.playlistTracks[id] = [];
      return true;
    },
    rename_playlist: (args) => {
      const pl = lib.playlists.find((p) => p.id === str(args?.playlistId));
      if (pl) pl.name = str(args?.name, pl.name);
      return true;
    },
    delete_playlist: (args) => {
      const id = str(args?.playlistId);
      lib.playlists = lib.playlists.filter((p) => p.id !== id);
      delete lib.playlistTracks[id];
      return true;
    },
    add_track_to_playlist: (args) => {
      const pid = str(args?.playlistId);
      const tid = str(args?.trackId);
      const list = (lib.playlistTracks[pid] ??= []);
      if (tid && !list.includes(tid)) list.push(tid);
      const pl = lib.playlists.find((p) => p.id === pid);
      if (pl) {
        const tracks = list
          .map((id) => lib.tracks.find((t) => t.id === id))
          .filter((t): t is TrackRow => !!t);
        pl.song_count = tracks.length;
        pl.duration = tracks.reduce((sum, t) => sum + t.duration, 0);
      }
      return true;
    },
    remove_track_from_playlist: (args) => {
      const pid = str(args?.playlistId);
      const idx = num(args?.index, -1);
      const list = lib.playlistTracks[pid];
      if (list && idx >= 0 && idx < list.length) {
        list.splice(idx, 1);
      }
      const pl = lib.playlists.find((p) => p.id === pid);
      if (pl && list) {
        const tracks = list
          .map((id) => lib.tracks.find((t) => t.id === id))
          .filter((t): t is TrackRow => !!t);
        pl.song_count = tracks.length;
        pl.duration = tracks.reduce((sum, t) => sum + t.duration, 0);
      }
      return true;
    },
    reorder_playlist: (args) => {
      const pid = str(args?.playlistId);
      const trackIds = Array.isArray(args?.trackIds) ? args.trackIds.map(String) : [];
      lib.playlistTracks[pid] = trackIds;
      return true;
    },

    // Stars & Ratings
    star_entity_cmd: (args) => {
      const id = str(args?.id);
      const entityType = str(args?.entityType);
      const starVal = args?.star ? new Date().toISOString() : null;
      if (entityType === 'artist') {
        const item = lib.artists.find((a) => a.id === id);
        if (item) item.starred = starVal;
      } else if (entityType === 'album') {
        const item = lib.albums.find((a) => a.id === id);
        if (item) item.starred = starVal;
      } else {
        const item = lib.tracks.find((t) => t.id === id);
        if (item) item.starred = starVal;
      }
      return null;
    },
    refresh_starred: () => null,
    set_rating: (args) => ({ source: 'server', rating: num(args?.rating, 0) }),
    enqueue_mutation: () => null,
    clear_mutations_for_server: () => null,
    get_playlist_snapshot: () => null,
    save_playlist_snapshot: () => null,
    flush_pending_mutations: () => ({
      flushed: 0,
      failed: 0,
      dropped: 0,
      droppedPlaylists: 0,
      skipped: 0,
      conflicts: [],
      touchedPlaylists: [],
    }),

    // Downloads & storage
    get_downloaded_tracks: () => [...lib.downloads],
    get_storage_usage: () => ({
      cache_size_bytes: lib.downloads.reduce((sum, d) => sum + d.file_size, 0),
      track_count: lib.downloads.length,
    }),
    get_max_cache_size: () => maxCacheSize,
    set_max_cache_size: (args) => {
      maxCacheSize = num(args?.maxSizeBytes, maxCacheSize);
      return null;
    },
    get_download_ttl: () => downloadTtl,
    set_download_ttl: (args) => {
      downloadTtl = num(args?.ttlDays, downloadTtl);
      return null;
    },
    cleanup_downloads: () => 0,
    get_downloads_dir: () => ({
      path: downloadsDir,
      default_path: defaultDownloadsDir,
      is_default: downloadsDir === defaultDownloadsDir,
    }),
    set_downloads_dir: (args) => {
      downloadsDir = str(args?.path, defaultDownloadsDir);
      return {
        path: downloadsDir,
        default_path: defaultDownloadsDir,
        is_default: downloadsDir === defaultDownloadsDir,
      };
    },
    reset_downloads_dir: () => {
      downloadsDir = defaultDownloadsDir;
      return { path: downloadsDir, default_path: defaultDownloadsDir, is_default: true };
    },
    download_track: (args) => {
      const trackId = str(args?.trackId);
      const track = lib.tracks.find((t) => t.id === trackId);
      if (track && !lib.downloads.some((d) => d.track_id === trackId)) {
        const size = track.size ?? 4 * 1024 * 1024;
        emitEvent('download-progress', {
          track_id: trackId,
          bytes_downloaded: size,
          total_bytes: size,
        });
        lib.downloads.push({
          track_id: track.id,
          title: track.title,
          artist: track.artist ?? '',
          album: track.album ?? '',
          file_path: track.path ?? `/music/${track.id}.ogg`,
          file_size: size,
          downloaded_at: new Date().toISOString(),
        });
      }
      return null;
    },
    download_album_tracks: (args) => {
      const albumId = str(args?.albumId);
      const ids = tracksOfAlbum(albumId)
        .map((t) => t.id)
        .filter((id) => !lib.downloads.some((d) => d.track_id === id));
      for (const id of ids) {
        void handlers.download_track!({ trackId: id });
      }
      return ids;
    },
    delete_download: (args) => {
      const trackId = str(args?.trackId);
      lib.downloads = lib.downloads.filter((d) => d.track_id !== trackId);
      return null;
    },
    clear_cache: () => {
      lib.downloads = [];
      return null;
    },
    wipe_all_data: () => {
      lib.downloads = [];
      playHistory.clear();
      pinnedComforts = [];
      savedQueueJson = null;
      savedQueueMeta = null;
      serverPlayQueue = null;
      jukeboxState = {
        playing: false,
        gain: 0.8,
        currentIndex: null,
        positionSecs: 0,
        trackIds: [],
      };
      eqProfile = { presetId: 'flat', bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] };
      return null;
    },

    // Folders
    get_music_folders: () => ({
      folders: [{ id: 1, name: 'Music' }],
      selectedId: selectedFolderId,
    }),
    set_music_folder: (args) => {
      selectedFolderId = typeof args?.id === 'number' ? args.id : null;
      return null;
    },
    get_music_directory: (args) => {
      const id = args?.id == null ? '' : str(args.id);
      const dirEntry = (fid: string, title: string) => ({
        is_dir: true,
        track: {
          id: fid,
          title,
          album: null,
          artist: null,
          track: null,
          year: null,
          genre: null,
          cover_art: null,
          size: null,
          duration: 0,
          bit_rate: null,
          path: null,
          album_id: null,
          artist_id: null,
          starred: null,
        },
      });
      if (!id) {
        return {
          id: '',
          name: 'Folders',
          entries: lib.artists
            .map((a) => dirEntry(a.id, a.name))
            .sort((x, y) => x.track.title.localeCompare(y.track.title)),
        };
      }
      const artist = artistById(id);
      if (artist) {
        return {
          id,
          name: artist.name,
          entries: lib.albums
            .filter((a) => a.artist_id === artist.id)
            .map((a) => dirEntry(a.id, a.name)),
        };
      }
      const album = albumById(id);
      if (album) {
        return {
          id,
          name: album.name,
          entries: tracksOfAlbum(album.id).map((t) => ({ is_dir: false, track: t })),
        };
      }
      return { id, name: id, entries: [] };
    },

    // Queue — every rule lives in the shared demo queue module.
    queue_state: () => demoQueue.snapshot(),
    queue_play_track: (args) => {
      const track = args?.track as QueueTrack | undefined;
      const tracks = (args?.tracks as QueueTrack[] | undefined) ?? [];
      return demoQueue.playTrack(track, tracks);
    },
    queue_next: () => demoQueue.next(),
    queue_previous: () => demoQueue.previous(),
    queue_toggle_shuffle: () => demoQueue.toggleShuffle(),
    queue_toggle_repeat: () => demoQueue.toggleRepeat(),
    queue_remove: (args) => demoQueue.remove(num(args?.index, -1)),
    queue_add: (args) => {
      const track = args?.track as QueueTrack | undefined;
      if (!track) return { snapshot: demoQueue.snapshot(), moved_to: null };
      return demoQueue.add(track);
    },
    queue_jump_to: (args) => demoQueue.jumpTo(num(args?.index, -1)),
    queue_move: (args) => demoQueue.move(num(args?.from, -1), num(args?.to, -1)),
    queue_clear: () => demoQueue.clear(),
    queue_restore: (args) => {
      const tracks = (args?.tracks as QueueTrack[] | undefined) ?? [];
      return demoQueue.restore(
        tracks,
        num(args?.index, 0),
        args?.shuffle === true,
        str(args?.repeat, 'off') as RepeatMode,
      );
    },
    queue_adopt: (args) =>
      adoptQueueState(
        (args?.local as PersistedQueue | null | undefined) ?? null,
        (args?.server as ServerQueue | null | undefined) ?? null,
      ),

    load_queue_state: () => {
      if (!savedQueueMeta) return null;
      let tracks: QueueTrack[] = [];
      if (savedQueueJson) {
        try {
          const parsed = JSON.parse(savedQueueJson);
          if (Array.isArray(parsed)) tracks = parsed as QueueTrack[];
        } catch {
          tracks = [];
        }
      }
      return {
        tracks,
        index: savedQueueMeta.queue_index,
        shuffle: savedQueueMeta.shuffle,
        repeat_mode: savedQueueMeta.repeat_mode,
      };
    },
    load_queue_track_json: () => savedQueueJson,
    save_queue_state: (args) => {
      savedQueueJson = str(args?.trackJson, '[]');
      savedQueueMeta = {
        queue_index: num(args?.queueIndex, 0),
        shuffle: args?.shuffle === true,
        repeat_mode: str(args?.repeatMode, 'off'),
      };
      return null;
    },
    prune_stale_queue_state: (args) => str(args?.trackJson, '[]'),
    get_server_play_queue: () => serverPlayQueue,
    save_server_play_queue: (args) => {
      const songIds = Array.isArray(args?.songIds) ? args.songIds.map(String) : [];
      if (songIds.length === 0) return null;
      const tracks: QueueTrack[] = songIds
        .map((id) => lib.tracks.find((t) => t.id === id))
        .filter((t): t is TrackRow => !!t)
        .map((t) => ({
          id: t.id,
          title: t.title,
          artist: t.artist ?? '',
          duration: t.duration,
          cover_art: t.cover_art,
          starred: t.starred,
        }));
      if (tracks.length === 0) return null;
      const currentId = str(args?.current);
      const foundIdx = tracks.findIndex((t) => t.id === currentId);
      serverPlayQueue = {
        tracks,
        index: foundIdx >= 0 ? foundIdx : 0,
        position_ms: Math.max(0, num(args?.positionMs, 0)),
      };
      return null;
    },
    jukebox_control: async (args) => {
      const action = str(args?.action, 'status');
      const allowed = new Set([
        'get',
        'status',
        'start',
        'stop',
        'clear',
        'shuffle',
        'setGain',
        'skip',
        'remove',
        'add',
        'set',
      ]);
      if (!allowed.has(action)) {
        throw { type: 'Network', message: 'jukeboxControl failed: unsupported jukebox action.' };
      }

      if (isLiveServer && activeAuth.serverUrl) {
        const base = activeAuth.serverUrl.replace(/\/$/, '');
        const url = new URL(`${base}/rest/jukeboxControl`);
        url.searchParams.set('u', activeAuth.username);
        url.searchParams.set('t', activeAuth.token);
        url.searchParams.set('s', activeAuth.salt);
        url.searchParams.set('v', '1.16.1');
        url.searchParams.set('c', 'resonance');
        url.searchParams.set('f', 'json');
        url.searchParams.set('action', action);
        if (typeof args?.index === 'number') url.searchParams.set('index', String(args.index));
        if (typeof args?.offset === 'number') url.searchParams.set('offset', String(args.offset));
        if (typeof args?.gain === 'number') {
          const g = Math.max(0, Math.min(1, args.gain));
          url.searchParams.set('gain', g.toFixed(3));
        }
        if (Array.isArray(args?.songIds)) {
          for (const sid of args.songIds) url.searchParams.append('id', String(sid));
        }
        const res = await fetch(url.toString());
        if (!res.ok) throw { type: 'Network', message: `HTTP ${res.status}` };
        const json = (await res.json()) as {
          'subsonic-response'?: {
            status?: string;
            error?: { code?: number };
            jukeboxStatus?: Record<string, unknown>;
            jukeboxPlaylist?: Record<string, unknown>;
          };
        };
        const sr = json['subsonic-response'];
        if (!sr) throw { type: 'Network', message: 'Invalid server response' };
        if (sr.status !== 'ok') {
          if (sr.error?.code === 50) {
            throw {
              type: 'Network',
              message: 'jukeboxControl failed: User is not authorized for this operation.',
            };
          }
          throw { type: 'Network', message: 'jukeboxControl failed: Server rejected the request.' };
        }
        const playlist = sr.jukeboxPlaylist;
        const payload = (playlist ?? sr.jukeboxStatus ?? {}) as {
          currentIndex?: number;
          playing?: boolean;
          gain?: number;
          position?: number;
          entry?: Array<Record<string, unknown>>;
        };
        const rawEntries = Array.isArray(payload.entry) ? payload.entry : [];
        return {
          current_index: typeof payload.currentIndex === 'number' ? payload.currentIndex : null,
          playing: Boolean(payload.playing),
          gain: typeof payload.gain === 'number' ? Math.max(0, Math.min(1, payload.gain)) : 1,
          position_secs: typeof payload.position === 'number' ? payload.position : null,
          has_entries: Boolean(playlist),
          entries: rawEntries.map((e) => ({
            id: str(e.id),
            title: str(e.title),
            artist: str(e.artist),
            album: str(e.album),
            duration: num(e.duration, 0),
            cover_art: typeof e.coverArt === 'string' ? e.coverArt : null,
            bit_rate: typeof e.bitRate === 'number' ? e.bitRate : null,
            suffix: typeof e.suffix === 'string' ? e.suffix : null,
            sampling_rate: typeof e.samplingRate === 'number' ? e.samplingRate : null,
            bit_depth: typeof e.bitDepth === 'number' ? e.bitDepth : null,
            channel_count: typeof e.channelCount === 'number' ? e.channelCount : null,
          })),
        };
      }

      switch (action) {
        case 'start':
          if (jukeboxState.trackIds.length > 0 && jukeboxState.currentIndex === null) {
            jukeboxState.currentIndex = 0;
          }
          jukeboxState.playing = jukeboxState.trackIds.length > 0;
          break;
        case 'stop':
          jukeboxState.playing = false;
          break;
        case 'clear':
          jukeboxState.trackIds = [];
          jukeboxState.currentIndex = null;
          jukeboxState.positionSecs = 0;
          jukeboxState.playing = false;
          break;
        case 'shuffle': {
          const copy = [...jukeboxState.trackIds];
          for (let i = copy.length - 1; i > 0; i--) {
            const j = Math.floor(Math.random() * (i + 1));
            [copy[i], copy[j]] = [copy[j]!, copy[i]!];
          }
          jukeboxState.trackIds = copy;
          break;
        }
        case 'setGain': {
          const g = typeof args?.gain === 'number' && Number.isFinite(args.gain) ? args.gain : 1;
          jukeboxState.gain = Math.max(0, Math.min(1, g));
          break;
        }
        case 'skip': {
          const idx = num(args?.index, -1);
          if (idx >= 0 && idx < jukeboxState.trackIds.length) {
            jukeboxState.currentIndex = idx;
            jukeboxState.positionSecs = Math.max(0, num(args?.offset, 0));
          }
          break;
        }
        case 'remove': {
          const idx = num(args?.index, -1);
          if (idx >= 0 && idx < jukeboxState.trackIds.length) {
            jukeboxState.trackIds.splice(idx, 1);
            if (jukeboxState.trackIds.length === 0) {
              jukeboxState.currentIndex = null;
              jukeboxState.playing = false;
              jukeboxState.positionSecs = 0;
            } else if (
              jukeboxState.currentIndex !== null &&
              jukeboxState.currentIndex >= jukeboxState.trackIds.length
            ) {
              jukeboxState.currentIndex = jukeboxState.trackIds.length - 1;
            }
          }
          break;
        }
        case 'add': {
          const ids = Array.isArray(args?.songIds) ? args.songIds.map(String) : [];
          jukeboxState.trackIds.push(...ids);
          if (jukeboxState.currentIndex === null && jukeboxState.trackIds.length > 0) {
            jukeboxState.currentIndex = 0;
          }
          break;
        }
        case 'set': {
          const ids = Array.isArray(args?.songIds) ? args.songIds.map(String) : [];
          jukeboxState.trackIds = ids;
          jukeboxState.currentIndex = ids.length > 0 ? 0 : null;
          jukeboxState.positionSecs = 0;
          if (ids.length === 0) jukeboxState.playing = false;
          break;
        }
        default:
          break;
      }

      const entries =
        action === 'get'
          ? jukeboxState.trackIds
              .map((id) => lib.tracks.find((t) => t.id === id))
              .filter((t): t is TrackRow => !!t)
              .map((t) => ({
                id: t.id,
                title: t.title,
                artist: t.artist ?? '',
                album: t.album ?? '',
                duration: t.duration,
                cover_art: t.cover_art,
                bit_rate: t.bit_rate ?? null,
                suffix: t.suffix ?? null,
                sampling_rate: t.sampling_rate ?? null,
                bit_depth: t.bit_depth ?? null,
                channel_count: t.channel_count ?? null,
              }))
          : [];

      return {
        current_index: jukeboxState.currentIndex,
        playing: jukeboxState.playing,
        gain: jukeboxState.gain,
        position_secs: jukeboxState.positionSecs,
        has_entries: action === 'get',
        entries,
      };
    },

    classify_playback_failure: () => ({
      cause: 'unknown',
      action: 'skip',
      copy: 'Could not play this track',
    }),
    replay_gain_decision: () => ({
      gain_db: 0,
      preamp_db: 0,
      peak: null,
      prevent_clip: false,
      linear_gain: 1,
    }),
    mint_stream_url: (args) => {
      const raw = str(args?.streamUrl);
      if (raw.startsWith('http://') || raw.startsWith('https://') || raw.startsWith('blob:'))
        return raw;
      try {
        const id = decodeURIComponent(new URL(raw).pathname.replace(/^\//, ''));
        return demoAudioBlobUrl(id);
      } catch {
        return raw;
      }
    },

    scrobble_threshold: (args) => {
      const duration = num(args?.duration, 0);
      if (!Number.isFinite(duration) || duration <= 30) return null;
      return Math.min(duration * 0.5, 240);
    },
    now_playing: () => null,
    submit_scrobble: () => null,
    queue_scrobble: () => null,
    flush_scrobbles: () => null,
    report_playback_state: () => null,
    get_panic_count: () => 0,
    get_process_rss_mb: () => null,
    get_eq_cpu_pct: () => null,
  };

  function secureStorageCommand(command: string, args: Args): unknown {
    const payload = (args?.payload ?? {}) as Record<string, unknown>;
    switch (command) {
      case 'get_item':
        return { data: readSec(str(payload.prefixedKey)) };
      case 'set_item':
        writeSec(str(payload.prefixedKey), str(payload.data));
        return null;
      case 'remove_item':
        removeSec(str(payload.prefixedKey));
        return null;
      case 'clear':
        for (const k of listSecKeys('')) removeSec(k);
        return null;
      case 'clear_item_with_prefix': {
        const prefix = str(payload.prefix);
        for (const k of listSecKeys(prefix)) removeSec(k);
        return null;
      }
      case 'get_prefixed_keys':
        return { keys: listSecKeys(str(payload.prefix)) };
      default:
        return null;
    }
  }

  function androidVaultCommand(command: string, args: Args): unknown {
    const key = str(args?.key);
    switch (command) {
      case 'is_available':
        return { available: false };
      case 'get_item':
        return { value: key ? readSec(`av_${key}`) : null };
      case 'set_item':
        if (key) writeSec(`av_${key}`, str(args?.value));
        return null;
      case 'remove_item':
        if (key) removeSec(`av_${key}`);
        return null;
      default:
        return null;
    }
  }

  function mediaSessionCommand(command: string): unknown {
    switch (command) {
      case 'sync_session':
      case 'clear_session':
      case 'update_widget':
        return null;
      default:
        return null;
    }
  }

  function eventCommand(command: string, args: Args): unknown {
    if (command === 'listen') {
      const event = str(args?.event);
      const handlerId = num(args?.handler);
      const ids = listeners.get(event) ?? [];
      ids.push(handlerId);
      listeners.set(event, ids);
      return nextEventId++;
    }
    if (command === 'unlisten') {
      const event = str(args?.event);
      const eventId = num(args?.eventId);
      listeners.set(
        event,
        (listeners.get(event) ?? []).filter((id) => id !== eventId),
      );
      return null;
    }
    if (command === 'emit') {
      emitEvent(str(args?.event), args?.payload);
      return null;
    }
    return null;
  }

  function nativeAudioCommand(command: string, args: Args): unknown {
    const el = ensureMobileAudio();
    switch (command) {
      case 'register_listener': {
        const handler = args?.handler as { id?: number } | undefined;
        if (typeof handler?.id === 'number') {
          nativeChannelId = handler.id;
          nativeFrame = 0;
        }
        return null;
      }
      case 'set_source': {
        el.src = str(args?.src);
        return null;
      }
      case 'play':
        void el.play().catch(() => {});
        return null;
      case 'pause':
        el.pause();
        return null;
      case 'seek_to':
        el.currentTime = num(args?.position, 0);
        return null;
      case 'set_rate':
        el.playbackRate = Math.min(4, Math.max(0.25, num(args?.rate, 1)));
        return null;
      default:
        return null;
    }
  }

  async function invoke(cmd: string, args?: Args): Promise<unknown> {
    // Optional E2E wrapper observes/overrides while delegating to the default
    // handler, so demo data, audio and covers keep working.
    if (__RESONANCE_E2E__) {
      const testWrapper = win.__RESONANCE_TEST_WRAPPER__ as
        | ((cmd: string, args: Args | undefined, next: () => Promise<unknown>) => unknown)
        | undefined;
      if (typeof testWrapper === 'function') {
        return await testWrapper(cmd, args, () => invokeDefault(cmd, args));
      }
    }
    return await invokeDefault(cmd, args);
  }

  async function invokeDefault(cmd: string, args?: Args): Promise<unknown> {
    // E2E hook: tests can register per-command mocks via addInitScript before
    // app modules install the shim; absent by default in normal preview.
    if (__RESONANCE_E2E__) {
      const testHandlers = win.__RESONANCE_TEST_HANDLERS__ as
        | Record<string, Handler>
        | undefined;
      if (testHandlers && Object.prototype.hasOwnProperty.call(testHandlers, cmd)) {
        return await testHandlers[cmd]!(args);
      }
    }
    if (cmd.startsWith('plugin:')) {
      const [plugin, command] = cmd.slice('plugin:'.length).split('|');
      if (plugin === 'secure-storage') return secureStorageCommand(command ?? '', args);
      if (plugin === 'android-vault') return androidVaultCommand(command ?? '', args);
      if (plugin === 'media-session') return mediaSessionCommand(command ?? '');
      if (plugin === 'event') return eventCommand(command ?? '', args);
      if (plugin === 'native-audio') return nativeAudioCommand(command ?? '', args);
      if (plugin === 'os') return null;
      return [];
    }
    if (cmd === 'audio_engine_start') {
      // Desktop audio engine is native-only; rejecting triggers HtmlAudioController fallback cleanly.
      throw new Error('Browser audio fallback active');
    }
    if (cmd.startsWith('audio_engine_')) {
      return null;
    }
    const handler = handlers[cmd];
    if (!handler) {
      return [];
    }
    return await handler(args);
  }

  win.__RESONANCE_WEB_SHIM__ = true;
  win.__RESONANCE_DEMO_HOST__ = DEMO_HOST_URL;
  win.__RESONANCE_DEMO_COVER_URL__ = (coverArt: string) => demoCoverDataUrl(coverArt);
  win.__RESONANCE_DEMO_STREAM_URL__ = (trackId: string) => demoAudioBlobUrl(trackId);
  win.__TAURI_INTERNALS__ = {
    invoke,
    transformCallback,
    unregisterCallback,
    runCallback,
    callbacks,
    convertFileSrc: (filePath: string) => filePath,
    metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
  };
  win.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener };
  win.__TAURI_OS_PLUGIN_INTERNALS__ = {
    platform: 'linux',
    family: 'unix',
    arch: 'x86_64',
    version: '6.0.0',
    eol: '\n',
  };
}
