import { describe, it, expect, vi, beforeEach } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}));

import { invoke } from '@tauri-apps/api/core';
import {
  classifyPlaybackFailure,
  isOffline,
  toPlaybackFailure,
  type PlaybackDecision,
} from '../playback_errors';

/**
 * The **rule** — which cause a failure is, what to do about it, and the fixed
 * wording the listener is told — is the core's now
 * (`resonance-core`'s `playback_error.rs`), and it is proved there. What is
 * left here is the client: the webview asks the core, and applies the answer.
 */
describe('toPlaybackFailure', () => {
  it('carries a bare message through', () => {
    expect(toPlaybackFailure('Media error 3')).toBe('Media error 3');
  });

  it('keeps the structured shape the core reads', () => {
    expect(toPlaybackFailure({ type: 'Authentication', message: 'no' })).toEqual({
      type: 'Authentication',
      message: 'no',
    });
  });

  it('reads an Error by its message', () => {
    expect(toPlaybackFailure(new Error('kaboom'))).toBe('kaboom');
  });

  it('never carries a secret out of a message', () => {
    const carried = JSON.stringify(toPlaybackFailure(new Error('HTTP 401 for t=abc123&u=alice')));
    expect(carried).not.toContain('abc123');
  });
});

describe('classifyPlaybackFailure', () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
  });

  it('asks the core, with the failure and what has been tried', async () => {
    const decision: PlaybackDecision = {
      cause: 'unreachable',
      action: 'hold',
      copy: 'Server unreachable — will retry when online',
    };
    vi.mocked(invoke).mockResolvedValue(decision);

    const answer = await classifyPlaybackFailure('Connection failed', false, true, false);

    expect(invoke).toHaveBeenCalledWith('classify_playback_failure', {
      failure: 'Connection failed',
      offline: false,
      retried: true,
      transcoded: false,
    });
    expect(answer).toEqual(decision);
  });

  it('tells the core the machine is offline', async () => {
    vi.mocked(invoke).mockResolvedValue({
      cause: 'unreachable',
      action: 'hold',
      copy: 'Server unreachable — will retry when online',
    });

    await classifyPlaybackFailure('whatever', true, false, false);

    expect(invoke).toHaveBeenCalledWith(
      'classify_playback_failure',
      expect.objectContaining({ offline: true }),
    );
  });
});

describe('isOffline', () => {
  it('is false when the browser says it is online', () => {
    expect(isOffline()).toBe(false);
  });
});
