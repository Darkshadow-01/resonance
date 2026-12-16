import { invoke } from '@tauri-apps/api/core';
import type { ReplayGainMode } from './prefs';

/**
 * The ReplayGain decision, as the core answers it.
 *
 * **The rule is the core's** — which tag the mode picks, and what a missing
 * tag means. It used to live here, in the view layer, and the webview asked
 * the core for it the same way it asks for the library: one question, one
 * answer, one implementation.
 */
export interface ReplayGainDecision {
  /** The gain to apply, in dB. */
  gain_db: number;
  /** The listener's preamp, on top of the tag, in dB. */
  preamp_db: number;
  /** The peak that constrains a boost, when the tags carry one. */
  peak: number | null;
  /** Whether the gain is scaled back so `peak * gain <= 1`. */
  prevent_clip: boolean;
  /** The multiplier the gain resolves to, peak-clamped. */
  linear_gain: number;
}

/**
 * The engine's ReplayGain decision — the shape the audio controller takes.
 *
 * dB and the peak, not a collapsed factor, because the engine's arithmetic is
 * not the same as the webview's: it applies the gain in the pipeline, where a
 * boost is allowed as long as `peak × gain ≤ 1`, and it *reports* the gain it
 * actually applied.
 */
export interface EngineReplayGain {
  gainDb: number;
  preampDb: number;
  peak: number | null;
  preventClip: boolean;
}

/** Nothing applied: the identity the engine multiplies by. */
export const NO_REPLAY_GAIN: EngineReplayGain = {
  gainDb: 0,
  preampDb: 0,
  peak: null,
  preventClip: false,
};

/**
 * The decision the core makes for a track, in the given mode.
 *
 * The **id** travels with the question, not the tags: the core reads the
 * track's own row, so the answer is the core's own — the webview cannot ask
 * about a track with tags that are not the server's.
 */
export async function replayGainDecision(
  mode: ReplayGainMode,
  trackId: string,
): Promise<ReplayGainDecision> {
  return await invoke<ReplayGainDecision>('replay_gain_decision', {
    trackId,
    mode,
  });
}

/** The decision in the shape the audio controller takes. */
export function toEngineReplayGain(decision: ReplayGainDecision): EngineReplayGain {
  return {
    gainDb: decision.gain_db,
    preampDb: decision.preamp_db,
    peak: decision.peak,
    preventClip: decision.prevent_clip,
  };
}
