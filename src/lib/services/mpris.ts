/**
 * Desktop Media Controls bridge — the frontend half of native OS media
 * integration (`src-tauri/src/mpris.rs` owns Linux D-Bus MPRIS, Windows SMTC,
 * and macOS `MPNowPlayingInfoCenter` / `MPRemoteCommandCenter`; the webview
 * never touches OS APIs). Mirrors `media_session.ts`: two narrow primitives,
 * both silent no-ops outside the desktop webview.
 *
 * * `reportPlayback` → invoke `report_playback_state` (JS → Rust): a playback
 *   snapshot on every transition and ~1×/s while playing — that tick is what
 *   keeps OS progress / `Position` fresh.
 * * `onMediaCommand` → listen `media-command` (Rust → JS): hardware media keys,
 *   KDE/GNOME applets, Windows SMTC, and macOS Now Playing arrive as one typed
 *   command the player store applies. No paths, no shell, no free-form API.
 *
 * Failures are swallowed on purpose: when OS controls are unavailable
 * (headless box, missing window handle) the invoke degrades gracefully.
 */
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { isTauri } from './coverart';
import { sanitizeErrorMessage } from '../utils/redact';

/** Event the Rust side emits per desktop command (mirrors `mpris.rs`). */
export const MEDIA_COMMAND_EVENT = 'media-command';

/** MPRIS playback status in the lowercase vocabulary Rust deserializes. */
export type MprisStatus = 'playing' | 'paused' | 'stopped';

/** Frontend repeat vocabulary, shared with the core's `RepeatMode`. */
export type MprisRepeat = 'off' | 'all' | 'one';

/** One playback snapshot pushed over IPC. Keys are camelCase invoke args. */
export interface PlaybackSnapshot {
  status: MprisStatus;
  title?: string;
  artist?: string;
  album?: string;
  durationMs?: number;
  positionMs?: number;
  /** Raw cover URL as the webview knows it (`cover://…`, `https://…`); Rust
   *  maps a cached cover to a `file://` URL external clients can fetch.
   *  `null` (auth not ready yet) simply means "no artwork yet". */
  coverUrl?: string | null;
  volume?: number;
  shuffle?: boolean;
  repeat?: MprisRepeat;
  trackId?: string;
  hasNext?: boolean;
  hasPrevious?: boolean;
  /** True when the frontend just seeked; Rust emits MPRIS `Seeked`. */
  seeked?: boolean;
}

/** A desktop-initiated command, tagged by `action` (mirrors `MediaCommand`). */
export interface MediaCommand {
  action:
    | 'play'
    | 'pause'
    | 'playPause'
    | 'stop'
    | 'next'
    | 'previous'
    | 'seek'
    | 'setPosition'
    | 'setVolume'
    | 'setShuffle'
    | 'setRepeat'
    | 'openUri';
  offsetMs?: number;
  positionMs?: number;
  volume?: number;
  shuffle?: boolean;
  repeat?: MprisRepeat;
  uri?: string;
}

/**
 * Push the current playback snapshot. No-op outside Tauri, and a rejected
 * invoke (no session bus) is swallowed — MPRIS is an enhancement, never a
 * precondition for playback.
 */
export function reportPlayback(snapshot: PlaybackSnapshot): void {
  if (!isTauri()) return;
  void invoke('report_playback_state', { ...snapshot }).catch(() => {
    // Headless / no D-Bus: Rust already logged it; nothing to do here.
  });
}

/**
 * Subscribe to desktop media commands. Returns a cleanup function; outside
 * Tauri the subscription is skipped and the cleanup is a no-op.
 */
export function onMediaCommand(handler: (command: MediaCommand) => void): () => void {
  if (!isTauri()) return () => {};

  let unlisten: (() => void) | null = null;
  let disposed = false;

  void listen<MediaCommand>(MEDIA_COMMAND_EVENT, (event) => {
    try {
      handler(event.payload);
    } catch (err) {
      // A bad command must not take the listener down with it.
      console.error('MPRIS command failed:', sanitizeErrorMessage(err));
    }
  })
    .then((u) => {
      if (disposed) u();
      else unlisten = u;
    })
    .catch(() => {
      // No event system available (tests, non-Tauri webview): stay silent.
    });

  return () => {
    disposed = true;
    unlisten?.();
    unlisten = null;
  };
}
