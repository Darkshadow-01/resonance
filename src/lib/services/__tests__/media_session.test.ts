import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

type ActionHandler = MediaSessionActionHandler | null | undefined;

function makeMediaSessionMock() {
  const handlers = new Map<string, ActionHandler>();
  const mediaSession = {
    metadata: null as MediaMetadata | null,
    playbackState: 'none' as MediaSessionPlaybackState,
    setActionHandler: vi.fn((action: MediaSessionAction, handler: ActionHandler) => {
      handlers.set(action, handler);
    }),
    _handlers: handlers,
  };
  return mediaSession;
}

describe('media_session', () => {
  let mediaSessionMock: ReturnType<typeof makeMediaSessionMock>;

  beforeEach(() => {
    mediaSessionMock = makeMediaSessionMock();
    vi.stubGlobal('navigator', {
      mediaSession: mediaSessionMock,
    });
    vi.stubGlobal(
      'MediaMetadata',
      class MediaMetadata {
        title: string;
        artist: string;
        album: string;
        artwork: unknown;
        constructor(init: MediaMetadataInit) {
          this.title = init.title;
          this.artist = init.artist;
          this.album = init.album;
          this.artwork = init.artwork;
        }
      },
    );
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('isMediaSessionSupported returns true when navigator.mediaSession exists', async () => {
    const { isMediaSessionSupported } = await import('../media_session');
    expect(isMediaSessionSupported()).toBe(true);
  });

  it('installMediaSession registers play/pause/next/prev handlers', async () => {
    const { installMediaSession } = await import('../media_session');
    const play = vi.fn();
    const pause = vi.fn();
    const nextTrack = vi.fn();
    const previousTrack = vi.fn();

    installMediaSession({ play, pause, nextTrack, previousTrack });

    expect(mediaSessionMock.setActionHandler).toHaveBeenCalledWith('play', expect.any(Function));
    expect(mediaSessionMock.setActionHandler).toHaveBeenCalledWith('pause', expect.any(Function));
    expect(mediaSessionMock.setActionHandler).toHaveBeenCalledWith(
      'nexttrack',
      expect.any(Function),
    );
    expect(mediaSessionMock.setActionHandler).toHaveBeenCalledWith(
      'previoustrack',
      expect.any(Function),
    );
  });

  it('cleanup clears handlers and metadata', async () => {
    const { installMediaSession, setMediaSessionMetadata } = await import('../media_session');
    setMediaSessionMetadata({ title: 'Song', artist: 'Artist', artworkUrl: 'https://x/a.jpg' });
    expect(mediaSessionMock.metadata).not.toBeNull();

    const cleanup = installMediaSession({
      play: vi.fn(),
      pause: vi.fn(),
      nextTrack: vi.fn(),
      previousTrack: vi.fn(),
    });
    cleanup();

    expect(mediaSessionMock.metadata).toBeNull();
    expect(mediaSessionMock.playbackState).toBe('none');
  });

  it('setMediaSessionPlaybackState updates state', async () => {
    const { setMediaSessionPlaybackState } = await import('../media_session');
    setMediaSessionPlaybackState('playing');
    expect(mediaSessionMock.playbackState).toBe('playing');
    setMediaSessionPlaybackState('paused');
    expect(mediaSessionMock.playbackState).toBe('paused');
  });

  it('no-ops when Media Session is unavailable', async () => {
    vi.stubGlobal('navigator', {});
    const { installMediaSession, setMediaSessionMetadata, setMediaSessionPlaybackState } =
      await import('../media_session');
    expect(() => {
      const cleanup = installMediaSession({
        play: vi.fn(),
        pause: vi.fn(),
        nextTrack: vi.fn(),
        previousTrack: vi.fn(),
      });
      cleanup();
      setMediaSessionMetadata(null);
      setMediaSessionPlaybackState('none');
    }).not.toThrow();
  });
});
