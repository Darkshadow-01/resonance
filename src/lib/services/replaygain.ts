import type { ReplayGainMode } from './prefs';

export interface ReplayGainFields {
  track_gain?: number | null;
  album_gain?: number | null;
  track_peak?: number | null;
  album_peak?: number | null;
}

/**
 * The tag pair the mode selects, before either consumer turns it into something.
 *
 * Extracted (slice 19f-d-2) because there are now **two** consumers: the webview
 * controller folds a linear factor into `volume`, and the native engine takes dB
 * plus the peak and applies it in the pipeline. Those two must not disagree about
 * *which* tag was used — a mode that read `track_gain` on one path and
 * `album_gain` on the other would be a level difference nobody could explain —
 * so the selection lives here once and each consumer only differs in arithmetic.
 */
interface SelectedGain {
  gainDb: number;
  /** The peak that constrains a boost, or `null` when the tags carry none. */
  peak: number | null;
}

function selectGain(
  mode: ReplayGainMode,
  rg: ReplayGainFields | null | undefined,
): SelectedGain | null {
  if (mode === 'off' || !rg) return null;

  const useAlbum = mode === 'album';
  const gainDb = useAlbum ? (rg.album_gain ?? rg.track_gain) : rg.track_gain;
  if (gainDb == null || !Number.isFinite(gainDb)) return null;

  const peak = useAlbum ? (rg.album_peak ?? rg.track_peak) : rg.track_peak;
  return { gainDb, peak: isUsablePeak(peak) ? peak : null };
}

/**
 * A peak a caller can act on: finite and positive.
 *
 * `> 0` alone let `Infinity` through, and `factor × Infinity > 1` clamped the
 * factor to `1 / Infinity = 0` — a server sending a nonsense peak would have
 * produced silence on the webview path.
 */
function isUsablePeak(peak: number | null | undefined): peak is number {
  return peak != null && Number.isFinite(peak) && peak > 0;
}

/**
 * Linear gain factor from ReplayGain dB (10^(dB/20)), peak-clamped.
 * Returns 1 (unity) when mode is off or gain data is missing.
 */
export function computeGainFactor(
  mode: ReplayGainMode,
  rg: ReplayGainFields | null | undefined,
): number {
  const selected = selectGain(mode, rg);
  if (!selected) return 1;

  let factor = Math.pow(10, selected.gainDb / 20);
  if (selected.peak != null && factor * selected.peak > 1) {
    factor = 1 / selected.peak;
  }

  // HTML5 audio volume is 0..1 — clamp boost side.
  return Math.max(0, Math.min(1, factor));
}

/**
 * The engine's ReplayGain decision (slice 19f-d-2), as the Rust
 * `ReplayGainSettings` payload.
 *
 * **dB and the peak, not a collapsed factor**, because the engine's arithmetic is
 * not the same as the webview's: it applies the gain in the pipeline, where a
 * boost is allowed as long as `peak × gain ≤ 1` (`preventClip`), and it *reports*
 * the gain it actually applied. `Math.min(1, factor)` above is a limit of the
 * HTML volume setter, not a rule about loudness — so for a quiet track the engine
 * can normalise **up** where the element could only have stayed put. That
 * difference is real, is deliberate, and is measured in the engine's own tests;
 * what it is not is a second set of tag-reading rules, and that is what
 * {@link selectGain} being shared buys.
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
 * The ReplayGain settings the engine should apply for a track.
 *
 * `preampDb` is 0 until the settings surface (ticket 54) offers one, and
 * `preventClip` is **on** — the webview path always peak-clamped, so turning it
 * off on the engine path would be a behaviour regression dressed as a default.
 */
export function engineReplayGain(
  mode: ReplayGainMode,
  rg: ReplayGainFields | null | undefined,
): EngineReplayGain {
  const selected = selectGain(mode, rg);
  if (!selected) return { ...NO_REPLAY_GAIN };
  return { gainDb: selected.gainDb, preampDb: 0, peak: selected.peak, preventClip: true };
}
