import { describe, it, expect, vi, beforeEach } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}));

import { invoke } from '@tauri-apps/api/core';
import {
  replayGainDecision,
  toEngineReplayGain,
  NO_REPLAY_GAIN,
  type ReplayGainDecision,
} from '../replaygain';

/**
 * The **rule** — which tag the mode picks, and what a missing tag means —
 * is the core's now (`resonance-core`'s `audio::dsp::select_gain`), and it
 * is proved there. What is left here is the client: the webview asks the
 * core, and hands the answer to the audio controller.
 */
describe('replayGainDecision', () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
  });

  it('asks the core about the track by id, in the given mode', async () => {
    vi.mocked(invoke).mockResolvedValue({
      gain_db: -6.0206,
      preamp_db: 0,
      peak: 0.5,
      prevent_clip: true,
      linear_gain: 0.5,
    });

    const decision = await replayGainDecision('track', 't1');

    expect(invoke).toHaveBeenCalledWith('replay_gain_decision', {
      trackId: 't1',
      mode: 'track',
    });
    expect(decision.gain_db).toBe(-6.0206);
  });

  it('carries the album mode through', async () => {
    vi.mocked(invoke).mockResolvedValue({
      gain_db: -2.5,
      preamp_db: 0,
      peak: 1,
      prevent_clip: true,
      linear_gain: 0.75,
    });

    await replayGainDecision('album', 't2');

    expect(invoke).toHaveBeenCalledWith('replay_gain_decision', {
      trackId: 't2',
      mode: 'album',
    });
  });
});

describe('toEngineReplayGain', () => {
  it("maps the core's answer onto the shape the audio controller takes", () => {
    const decision: ReplayGainDecision = {
      gain_db: -6.0206,
      preamp_db: 0,
      peak: 0.5,
      prevent_clip: true,
      linear_gain: 0.5,
    };

    expect(toEngineReplayGain(decision)).toEqual({
      gainDb: -6.0206,
      preampDb: 0,
      peak: 0.5,
      preventClip: true,
    });
  });

  it('never mutates the shared identity', () => {
    toEngineReplayGain({
      gain_db: 9,
      preamp_db: 0,
      peak: null,
      prevent_clip: true,
      linear_gain: 2.8,
    });
    expect(NO_REPLAY_GAIN).toEqual({ gainDb: 0, preampDb: 0, peak: null, preventClip: false });
  });
});
