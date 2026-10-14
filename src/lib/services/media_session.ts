/**
 * Media Session API integration.
 * Surfaces play/pause/next/prev/seek to OS lock screen and media keys
 * where supported (Chrome, WebView2, WebKit on macOS/iOS).
 * Linux desktop MPRIS is a separate bridge (`mpris.ts`), where Rust owns the
 * D-Bus object and the webview only pushes snapshots / receives commands.
 */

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
