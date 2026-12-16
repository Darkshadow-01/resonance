import { invoke } from '@tauri-apps/api/core';
import type { QueuedTrack } from './queue';
import { parseTrackId, type TrackId } from '../types/brand';
import { assertNever } from '../types/exhaustive';
import { sanitizeErrorMessage } from '../utils/redact';

export interface JukeboxTrack {
  readonly id: TrackId;
  readonly title: string;
  readonly artist: string;
  readonly album: string;
  readonly duration: number;
  readonly cover_art: string | null;
  readonly bit_rate: number | null;
  readonly suffix: string | null;
  readonly sampling_rate: number | null;
  readonly bit_depth: number | null;
  readonly channel_count: number | null;
}

export interface JukeboxStatus {
  readonly currentIndex: number | null;
  readonly playing: boolean;
  readonly gain: number;
  readonly positionSecs: number | null;
  readonly hasEntries: boolean;
  readonly entries: readonly JukeboxTrack[];
}

export type JukeboxCommand =
  | { readonly action: 'get' }
  | { readonly action: 'status' }
  | { readonly action: 'start' }
  | { readonly action: 'stop' }
  | { readonly action: 'clear' }
  | { readonly action: 'shuffle' }
  | { readonly action: 'setGain'; readonly gain: number }
  | { readonly action: 'skip'; readonly index: number; readonly offset?: number }
  | { readonly action: 'remove'; readonly index: number }
  | { readonly action: 'add'; readonly songIds: readonly string[] }
  | { readonly action: 'set'; readonly songIds: readonly string[] };

export type OutputTarget =
  | {
      readonly kind: 'local';
      readonly controllerKind: 'engine' | 'native' | 'html';
      readonly deviceName: string | null;
    }
  | {
      readonly kind: 'jukebox';
      readonly serverName: string;
      readonly status: JukeboxStatus | null;
      readonly lastError: string | null;
      readonly syncing: boolean;
    };

export type JukeboxErrorKind = 'unauthorized' | 'unsupported' | 'unavailable';

export interface RawJukeboxTrackDto {
  id: string;
  title: string;
  artist?: string | null;
  album?: string | null;
  duration?: number | null;
  cover_art?: string | null;
  bit_rate?: number | null;
  suffix?: string | null;
  sampling_rate?: number | null;
  bit_depth?: number | null;
  channel_count?: number | null;
}

export interface RawJukeboxStatusDto {
  current_index: number | null;
  playing: boolean;
  gain: number;
  position_secs: number | null;
  has_entries: boolean;
  entries?: RawJukeboxTrackDto[];
}

export interface JukeboxInvokeArgs {
  action: JukeboxCommand['action'];
  index?: number;
  offset?: number;
  gain?: number;
  songIds?: string[];
  [key: string]: unknown;
}

export function clampGain(value: number): number {
  if (!Number.isFinite(value)) return 1;
  return Math.max(0, Math.min(1, value));
}

/** Build validated IPC arguments for Rust `jukebox_control` with exhaustive handling. */
export function buildJukeboxInvokeArgs(command: JukeboxCommand): JukeboxInvokeArgs {
  switch (command.action) {
    case 'get':
    case 'status':
    case 'start':
    case 'stop':
    case 'clear':
    case 'shuffle':
      return { action: command.action };
    case 'setGain':
      return {
        action: 'setGain',
        gain: clampGain(command.gain),
      };
    case 'skip': {
      const args: JukeboxInvokeArgs = {
        action: 'skip',
        index: Math.max(0, Math.floor(command.index)),
      };
      if (typeof command.offset === 'number' && Number.isFinite(command.offset)) {
        args.offset = Math.max(0, Math.round(command.offset));
      }
      return args;
    }
    case 'remove':
      return {
        action: 'remove',
        index: Math.max(0, Math.floor(command.index)),
      };
    case 'add':
    case 'set':
      return {
        action: command.action,
        songIds: command.songIds.filter((id) => id.trim().length > 0),
      };
    default:
      return assertNever(command);
  }
}

/** Map raw IPC status DTO into a strongly-typed frontend `JukeboxStatus`. */
export function mapJukeboxStatusDto(dto: RawJukeboxStatusDto): JukeboxStatus {
  const entries: JukeboxTrack[] = [];
  for (const raw of dto.entries ?? []) {
    const id = parseTrackId(raw.id);
    if (!id) continue;
    entries.push({
      id,
      title: raw.title || 'Untitled track',
      artist: raw.artist ?? '',
      album: raw.album ?? '',
      duration:
        typeof raw.duration === 'number' && Number.isFinite(raw.duration) ? raw.duration : 0,
      cover_art: raw.cover_art ?? null,
      bit_rate: raw.bit_rate ?? null,
      suffix: raw.suffix ?? null,
      sampling_rate: raw.sampling_rate ?? null,
      bit_depth: raw.bit_depth ?? null,
      channel_count: raw.channel_count ?? null,
    });
  }

  return {
    currentIndex:
      typeof dto.current_index === 'number' && Number.isFinite(dto.current_index)
        ? dto.current_index
        : null,
    playing: Boolean(dto.playing),
    gain: clampGain(dto.gain),
    positionSecs:
      typeof dto.position_secs === 'number' && Number.isFinite(dto.position_secs)
        ? Math.max(0, dto.position_secs)
        : null,
    hasEntries: Boolean(dto.has_entries),
    entries,
  };
}

/** Merge a lightweight `status` poll response with previously fetched `get` entries. */
export function mergeJukeboxStatus(
  previous: JukeboxStatus | null,
  next: JukeboxStatus,
): JukeboxStatus {
  if (next.hasEntries || !previous) {
    return next;
  }
  return {
    ...next,
    entries: previous.entries,
  };
}

/** Project Jukebox playlist entries into `QueuedTrack[]` for UI playback surfaces. */
export function jukeboxEntriesToQueuedTracks(entries: readonly JukeboxTrack[]): QueuedTrack[] {
  return entries.map((entry) => ({
    id: entry.id,
    title: entry.title,
    artist: entry.artist,
    duration: entry.duration,
    cover_art: entry.cover_art,
    starred: null,
  }));
}

/** Classify and redact a Jukebox error for user-facing banners and toasts. */
export function classifyJukeboxError(err: unknown): {
  readonly kind: JukeboxErrorKind;
  readonly message: string;
} {
  const clean = sanitizeErrorMessage(err, 'Server Jukebox did not respond.');
  const lower = clean.toLowerCase();

  if (
    lower.includes('not authorized') ||
    lower.includes('unauthorized') ||
    lower.includes('jukeboxrole') ||
    lower.includes('forbidden') ||
    lower.includes('permission') ||
    /\bcode\s*50\b/.test(lower)
  ) {
    return {
      kind: 'unauthorized',
      message: 'This account is not authorized for Server Jukebox control.',
    };
  }

  if (
    lower.includes('404') ||
    lower.includes('501') ||
    lower.includes('not implemented') ||
    lower.includes('unsupported') ||
    lower.includes('not found')
  ) {
    return {
      kind: 'unsupported',
      message: 'This server does not support the Subsonic Jukebox endpoint.',
    };
  }

  return {
    kind: 'unavailable',
    message: clean,
  };
}

/** Format a human-friendly server hostname label from a server base URL. */
export function formatOutputServerLabel(serverUrl: string | null | undefined): string {
  if (!serverUrl) return 'Subsonic Server';
  try {
    return new URL(serverUrl).host || 'Subsonic Server';
  } catch {
    return 'Subsonic Server';
  }
}

/** Dispatch a validated `jukebox_control` IPC command and normalize the response. */
export async function jukeboxControl(command: JukeboxCommand): Promise<JukeboxStatus> {
  const args = buildJukeboxInvokeArgs(command);
  const dto = await invoke<RawJukeboxStatusDto>('jukebox_control', args);
  return mapJukeboxStatusDto(dto);
}
