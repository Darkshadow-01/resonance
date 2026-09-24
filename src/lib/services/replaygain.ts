import type { ReplayGainMode } from './prefs';

export interface ReplayGainFields {
  track_gain?: number | null;
  album_gain?: number | null;
  track_peak?: number | null;
  album_peak?: number | null;
}

/**
 * Linear gain factor from ReplayGain dB (10^(dB/20)), peak-clamped.
 * Returns 1 (unity) when mode is off or gain data is missing.
 */
export function computeGainFactor(
  mode: ReplayGainMode,
  rg: ReplayGainFields | null | undefined,
): number {
  if (mode === 'off' || !rg) return 1;

  const useAlbum = mode === 'album';
  const gainDb = useAlbum ? (rg.album_gain ?? rg.track_gain) : rg.track_gain;
  if (gainDb == null || !Number.isFinite(gainDb)) return 1;

  let factor = Math.pow(10, gainDb / 20);

  const peak = useAlbum ? (rg.album_peak ?? rg.track_peak) : rg.track_peak;
  if (peak != null && peak > 0 && factor * peak > 1) {
    factor = 1 / peak;
  }

  // HTML5 audio volume is 0..1 — clamp boost side.
  return Math.max(0, Math.min(1, factor));
}
