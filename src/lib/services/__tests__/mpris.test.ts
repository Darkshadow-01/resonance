import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

const mockInvoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

const mockListen = vi.fn();
vi.mock('@tauri-apps/api/event', () => ({
  listen: (...args: unknown[]) => mockListen(...args),
}));

import { onMediaCommand, reportPlayback, MEDIA_COMMAND_EVENT, type MediaCommand } from '../mpris';

const g = globalThis as unknown as { window?: unknown };
const originalWindow = g.window;

function enterTauri() {
  g.window = { __TAURI_INTERNALS__: {} };
}

describe('mpris bridge', () => {
  beforeEach(() => {
    mockInvoke.mockReset().mockResolvedValue(null);
    mockListen.mockReset();
    delete g.window;
  });

  afterEach(() => {
    if (originalWindow === undefined) delete g.window;
    else g.window = originalWindow;
  });

  describe('reportPlayback', () => {
    it('is silent outside Tauri (plain browser / test runner)', () => {
      reportPlayback({ status: 'playing', title: 'Slow Tide' });

      expect(mockInvoke).not.toHaveBeenCalled();
    });

    it('invokes report_playback_state with camelCase snapshot keys', () => {
      enterTauri();

      reportPlayback({
        status: 'playing',
        title: 'Slow Tide',
        artist: 'The Tides',
        durationMs: 180_000,
        positionMs: 1_500,
        coverUrl: 'cover://abc',
        volume: 0.5,
        shuffle: true,
        repeat: 'one',
        trackId: 't1',
        hasNext: false,
        hasPrevious: true,
        seeked: true,
      });

      expect(mockInvoke).toHaveBeenCalledWith('report_playback_state', {
        status: 'playing',
        title: 'Slow Tide',
        artist: 'The Tides',
        durationMs: 180_000,
        positionMs: 1_500,
        coverUrl: 'cover://abc',
        volume: 0.5,
        shuffle: true,
        repeat: 'one',
        trackId: 't1',
        hasNext: false,
        hasPrevious: true,
        seeked: true,
      });
    });

    it('swallows a rejected invoke (no session bus) instead of throwing', async () => {
      enterTauri();
      mockInvoke.mockRejectedValue(new Error('dbus: no session bus'));

      expect(() => reportPlayback({ status: 'stopped' })).not.toThrow();
      await Promise.resolve();
      await Promise.resolve();
      // Nothing reached an unhandled rejection handler: we are still here.
      expect(mockInvoke).toHaveBeenCalledTimes(1);
    });
  });

  describe('onMediaCommand', () => {
    it('subscribes to the media-command event and routes its payload', async () => {
      enterTauri();
      const unlisten = vi.fn();
      mockListen.mockResolvedValue(unlisten);
      const handler = vi.fn();
      const stop = onMediaCommand(handler);
      await Promise.resolve();

      expect(mockListen).toHaveBeenCalledWith(MEDIA_COMMAND_EVENT, expect.any(Function));
      expect(MEDIA_COMMAND_EVENT).toBe('media-command');

      const emit = mockListen.mock.calls[0]![1] as (e: { payload: MediaCommand }) => void;
      emit({ payload: { action: 'playPause' } });
      expect(handler).toHaveBeenCalledWith({ action: 'playPause' });

      stop();
      expect(unlisten).toHaveBeenCalledTimes(1);
    });

    it('is a no-op outside Tauri, cleanup included', () => {
      const stop = onMediaCommand(vi.fn());

      expect(mockListen).not.toHaveBeenCalled();
      expect(() => stop()).not.toThrow();
    });

    it('keeps the subscription alive when a command handler throws', () => {
      enterTauri();
      mockListen.mockResolvedValue(() => {});
      const spy = vi.spyOn(console, 'error').mockImplementation(() => {});
      onMediaCommand(() => {
        throw new Error('bad command');
      });

      const emit = mockListen.mock.calls[0]![1] as (e: { payload: MediaCommand }) => void;
      expect(() => emit({ payload: { action: 'stop' } })).not.toThrow();
      expect(spy).toHaveBeenCalled();
      spy.mockRestore();
    });

    it('unsubscribes even when cleanup runs before listen resolves', async () => {
      enterTauri();
      const unlisten = vi.fn();
      let resolveListen: ((fn: () => void) => void) | undefined;
      mockListen.mockReturnValue(
        new Promise<() => void>((resolve) => {
          resolveListen = resolve;
        }),
      );
      const stop = onMediaCommand(vi.fn());

      stop();
      resolveListen!(unlisten);
      await Promise.resolve();
      await Promise.resolve();

      expect(unlisten).toHaveBeenCalledTimes(1);
    });
  });
});
