/**
 * Media Session API integration + Android Media3 MediaSessionService bridge.
 *
 * - Browser / Desktop WebViews: Web Media Session API (`navigator.mediaSession`).
 * - Linux / Windows / macOS native: desktop MPRIS / SMTC / MPNowPlaying (`mpris.ts`).
 * - Android native (`isAndroidRuntime() && isTauri()`): forwards typed snapshots
 *   to `tauri-plugin-media-session` (`MediaSessionService` + home widget) and
 *   consumes `'media-session-command'` events returned from lock screen / Bluetooth
 *   / widget PendingIntents.
 */
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { isTauri } from './coverart';
import { isAndroidRuntime } from '../navigation/platform';
import { sanitizeErrorMessage } from '../utils/redact';
import type { MediaCommand, MprisRepeat, MprisStatus } from './mpris';

export const ANDROID_MEDIA_COMMAND_EVENT = 'media-session-command';

export interface MediaSessionHandlers {
  play(): void;
  pause(): void;
  nextTrack(): void;
  previousTrack(): void;
  seekTo?(seconds: number): void;
}

export interface MediaSessionMeta {
  title: string;
  artist: string;
  album?: string;
  artworkUrl?: string | null;
}

export interface AndroidMediaSnapshot {
  status: MprisStatus;
  trackId: string;
  title: string;
  artist: string;
  album: string;
  coverUri: string | null;
  durationMs: number;
  positionMs: number;
  hasNext: boolean;
  hasPrevious: boolean;
  shuffle: boolean;
  repeat: MprisRepeat;
}

function hasMediaSession(): boolean {
  return typeof navigator !== 'undefined' && 'mediaSession' in navigator;
}

/** Returns true when Media Session is available. */
export function isMediaSessionSupported(): boolean {
  return hasMediaSession();
}

/**
 * Install action handlers. Safe no-op when unsupported.
 * Returns a cleanup function that clears handlers.
 */
export function installMediaSession(handlers: MediaSessionHandlers): () => void {
  if (!hasMediaSession()) return () => {};

  const ms = navigator.mediaSession;
  const set = (action: MediaSessionAction, fn: MediaSessionActionHandler | null) => {
    try {
      ms.setActionHandler(action, fn);
    } catch {
      // Action not supported on this platform.
    }
  };

  set('play', (() => handlers.play()) as MediaSessionActionHandler);
  set('pause', (() => handlers.pause()) as MediaSessionActionHandler);
  set('nexttrack', (() => handlers.nextTrack()) as MediaSessionActionHandler);
  set('previoustrack', (() => handlers.previousTrack()) as MediaSessionActionHandler);
  if (handlers.seekTo) {
    const seekTo = handlers.seekTo;
    set('seekto', (details: MediaSessionActionDetails) => {
      if (typeof details.seekTime === 'number') seekTo(details.seekTime);
    });
  }

  return () => {
    set('play', null);
    set('pause', null);
    set('nexttrack', null);
    set('previoustrack', null);
    set('seekto', null);
    try {
      ms.metadata = null;
      ms.playbackState = 'none';
    } catch {
      // ignore
    }
  };
}

/** Push now-playing metadata. */
export function setMediaSessionMetadata(meta: MediaSessionMeta | null): void {
  if (!hasMediaSession()) return;
  try {
    if (!meta) {
      navigator.mediaSession.metadata = null;
      return;
    }
    const artwork =
      meta.artworkUrl != null && meta.artworkUrl !== ''
        ? [{ src: meta.artworkUrl, sizes: '300x300', type: 'image/jpeg' }]
        : [];
    navigator.mediaSession.metadata = new MediaMetadata({
      title: meta.title,
      artist: meta.artist,
      album: meta.album ?? '',
      artwork,
    });
  } catch {
    // Metadata optional.
  }
}

/** Update playback state string for the OS. */
export function setMediaSessionPlaybackState(state: 'none' | 'paused' | 'playing'): void {
  if (!hasMediaSession()) return;
  try {
    navigator.mediaSession.playbackState = state;
  } catch {
    // ignore
  }
}

/**
 * Sync playback state and metadata to the Android Media3 MediaSessionService + widget.
 * Safe no-op outside Android Tauri runtime.
 */
export function syncAndroidMediaSession(snapshot: AndroidMediaSnapshot): void {
  if (!isTauri() || !isAndroidRuntime()) return;
  void invoke('plugin:media-session|sync_session', { snapshot }).catch(() => {
    // Service binding is best-effort enhancement.
  });
}

/**
 * Clear active Android Media3 foreground session and reset widget to idle.
 * Safe no-op outside Android Tauri runtime.
 */
export function clearAndroidMediaSession(): void {
  if (!isTauri() || !isAndroidRuntime()) return;
  void invoke('plugin:media-session|clear_session').catch(() => {
    // Ignore when service is not active.
  });
}

/**
 * Refresh the Android home widget without promoting foreground service state.
 */
export function updateAndroidWidget(snapshot: AndroidMediaSnapshot): void {
  if (!isTauri() || !isAndroidRuntime()) return;
  void invoke('plugin:media-session|update_widget', { snapshot }).catch(() => {
    // Widget is optional.
  });
}

/**
 * Subscribe to transport commands emitted by Android Media3 / Notification / Widget.
 */
export function onAndroidMediaCommand(handler: (command: MediaCommand) => void): () => void {
  if (!isTauri() || !isAndroidRuntime()) return () => {};

  let unlisten: (() => void) | null = null;
  let disposed = false;

  void listen<MediaCommand>(ANDROID_MEDIA_COMMAND_EVENT, (event) => {
    try {
      handler(event.payload);
    } catch (err) {
      console.error('Android Media3 command failed:', sanitizeErrorMessage(err));
    }
  })
    .then((u) => {
      if (disposed) u();
      else unlisten = u;
    })
    .catch(() => {
      // Event system unavailable outside Tauri.
    });

  return () => {
    disposed = true;
    unlisten?.();
    unlisten = null;
  };
}
