import {
  getCrossfadeSeconds,
  getMaxBitRate,
  getReplayGainMode,
  type ReplayGainMode,
} from './prefs';
import { isEngineDecodedFormat } from './formats';

export type AudioQualityTier =
  'Hi-Res Lossless' | 'Lossless' | 'Standard' | 'Transcoded' | 'Unknown';

export interface TrackAudioFormat {
  codec: string;
  extension: string | null;
  tier: AudioQualityTier;
  isLossless: boolean;
  bitrateKbps: number | null;
  transcoded: boolean;
  maxBitRateCap: number;
  nativeEngineSupported: boolean;
  shortLabel: string;
  detailLabel: string;
}

export interface DeviceAudioCapabilities {
  maxChannelCount: number;
  sampleRate: number | null;
  supportsFlac: boolean;
  supportsAac: boolean;
  supportsDolbyAtmosEac3: boolean;
  atmosSupported: boolean;
  atmosReason: string;
  spatialSummary: string;
}

export interface SignalPathStage {
  label: string;
  value: string;
  note?: string;
}

export interface SignalPathReport {
  format: TrackAudioFormat;
  capabilities: DeviceAudioCapabilities;
  stages: SignalPathStage[];
  atmosSupported: boolean;
  atmosLabel: string;
  fallbackNote: string | null;
}

const EXTENSION_MAP: Record<
  string,
  { codec: string; engineId: string; lossless: boolean; hiResKbpsThreshold?: number }
> = {
  flac: { codec: 'FLAC', engineId: 'flac', lossless: true, hiResKbpsThreshold: 1200 },
  alac: { codec: 'ALAC', engineId: 'alac', lossless: true, hiResKbpsThreshold: 1200 },
  wav: { codec: 'WAV', engineId: 'wav', lossless: true, hiResKbpsThreshold: 1600 },
  aiff: { codec: 'AIFF', engineId: 'aiff', lossless: true, hiResKbpsThreshold: 1600 },
  aif: { codec: 'AIFF', engineId: 'aiff', lossless: true, hiResKbpsThreshold: 1600 },
  m4a: { codec: 'AAC', engineId: 'aac', lossless: false },
  aac: { codec: 'AAC', engineId: 'aac', lossless: false },
  mp3: { codec: 'MP3', engineId: 'mp3', lossless: false },
  ogg: { codec: 'Ogg Vorbis', engineId: 'vorbis', lossless: false },
  oga: { codec: 'Ogg Vorbis', engineId: 'vorbis', lossless: false },
  opus: { codec: 'Opus', engineId: 'opus', lossless: false },
  wv: { codec: 'WavPack', engineId: 'pcm', lossless: true },
};

function extractExtension(path: string | null | undefined): string | null {
  if (!path) return null;
  const clean = path.split('?')[0]?.split('#')[0] ?? '';
  const dot = clean.lastIndexOf('.');
  if (dot < 0 || dot === clean.length - 1) return null;
  const ext = clean
    .slice(dot + 1)
    .trim()
    .toLowerCase();
  return ext || null;
}

/**
 * Parse honest source codec, bitrate, and active transcode cap from a track's
 * path + bitrate metadata. Returns empty `shortLabel` when both `path` and
 * `bit_rate` are missing so UI never invents fake quality labels.
 */
export function parseTrackAudioFormat(
  track: { path?: string | null; bit_rate?: number | null } | null | undefined,
  maxBitRateOverride?: number,
): TrackAudioFormat {
  const maxBitRateCap =
    typeof maxBitRateOverride === 'number' ? maxBitRateOverride : getMaxBitRate();
  const ext = extractExtension(track?.path);
  const rawBitrate =
    typeof track?.bit_rate === 'number' && Number.isFinite(track.bit_rate) && track.bit_rate > 0
      ? Math.round(track.bit_rate)
      : null;

  if (!ext && rawBitrate === null) {
    return {
      codec: 'Unknown',
      extension: null,
      tier: 'Unknown',
      isLossless: false,
      bitrateKbps: null,
      transcoded: maxBitRateCap > 0,
      maxBitRateCap,
      nativeEngineSupported: true,
      shortLabel: '',
      detailLabel:
        maxBitRateCap > 0
          ? `Server transcode enabled (MP3 <= ${maxBitRateCap} kbps)`
          : 'Original stream quality',
    };
  }

  const mapped = ext ? EXTENSION_MAP[ext] : undefined;
  let codec = mapped?.codec ?? (ext ? ext.toUpperCase() : 'Audio');
  let isLossless = mapped?.lossless ?? false;
  let engineId = mapped?.engineId ?? ext ?? 'mp3';

  // `.m4a` containers frequently carry lossless ALAC in self-hosted libraries (>= 450 kbps).
  if (ext === 'm4a' && rawBitrate !== null && rawBitrate >= 450) {
    codec = 'ALAC';
    isLossless = true;
    engineId = 'alac';
  }

  const transcoded = maxBitRateCap > 0;
  const nativeEngineSupported = isEngineDecodedFormat(engineId);

  let tier: AudioQualityTier = 'Standard';
  if (transcoded) {
    tier = 'Transcoded';
  } else if (isLossless) {
    const hiResThreshold = mapped?.hiResKbpsThreshold ?? 1200;
    tier = rawBitrate !== null && rawBitrate >= hiResThreshold ? 'Hi-Res Lossless' : 'Lossless';
  }

  const parts: string[] = [codec];
  if (rawBitrate !== null) {
    parts.push(`${rawBitrate} kbps`);
  }
  const sourceLabel = parts.join(' · ');

  if (transcoded) {
    return {
      codec,
      extension: ext,
      tier,
      isLossless: false,
      bitrateKbps: maxBitRateCap,
      transcoded: true,
      maxBitRateCap,
      nativeEngineSupported: true,
      shortLabel: `MP3 ${maxBitRateCap} kbps (from ${codec})`,
      detailLabel: `Transcoded to MP3 <= ${maxBitRateCap} kbps (source: ${sourceLabel})`,
    };
  }

  const tierPrefix = isLossless ? `${tier} · ` : '';
  return {
    codec,
    extension: ext,
    tier,
    isLossless,
    bitrateKbps: rawBitrate,
    transcoded: false,
    maxBitRateCap: 0,
    nativeEngineSupported,
    shortLabel: sourceLabel,
    detailLabel: `${tierPrefix}${sourceLabel}${!nativeEngineSupported ? ' (server transcode fallback on native engine)' : ''}`,
  };
}

let cachedCapabilities: DeviceAudioCapabilities | null = null;
let pendingProbe: Promise<DeviceAudioCapabilities> | null = null;

async function canDecodeContentType(contentType: string): Promise<boolean> {
  if (typeof navigator === 'undefined') return false;
  const mc = navigator.mediaCapabilities;
  if (mc && typeof mc.decodingInfo === 'function') {
    try {
      const info = await mc.decodingInfo({
        type: 'file',
        audio: { contentType },
      });
      if (info.supported) return true;
    } catch {
      // Fall through to <audio>.canPlayType
    }
  }
  if (typeof document !== 'undefined') {
    try {
      const el = document.createElement('audio');
      const res = el.canPlayType(contentType);
      return res === 'probably' || res === 'maybe';
    } catch {
      return false;
    }
  }
  return false;
}

export function clearAudioCapabilityCache(): void {
  cachedCapabilities = null;
  pendingProbe = null;
}

/**
 * Probe live browser/device audio output and decoder capabilities.
 * Never claims Dolby Atmos unless E-AC-3 JOC decoding and multichannel/spatial output are present.
 */
export async function probeDeviceAudioCapabilities(): Promise<DeviceAudioCapabilities> {
  if (cachedCapabilities) return cachedCapabilities;
  if (pendingProbe) return pendingProbe;

  pendingProbe = (async () => {
    let maxChannelCount = 2;
    let sampleRate: number | null = null;

    if (typeof window !== 'undefined') {
      const Ctx =
        window.AudioContext ||
        (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
      if (typeof Ctx === 'function') {
        let ctx: AudioContext | null = null;
        try {
          ctx = new Ctx();
          sampleRate = typeof ctx.sampleRate === 'number' ? ctx.sampleRate : null;
          maxChannelCount = Math.max(2, ctx.destination?.maxChannelCount ?? 2);
        } catch {
          // AudioContext unavailable or blocked
        } finally {
          if (ctx && typeof ctx.close === 'function') {
            await ctx.close().catch(() => {});
          }
        }
      }
    }

    const [supportsFlac, supportsAac, supportsDolbyAtmosEac3] = await Promise.all([
      canDecodeContentType('audio/flac'),
      canDecodeContentType('audio/mp4; codecs="mp4a.40.2"'),
      canDecodeContentType('audio/mp4; codecs="ec-3"'),
    ]);

    const atmosSupported = supportsDolbyAtmosEac3 && maxChannelCount > 2;
    let atmosReason: string;
    let spatialSummary: string;
    if (atmosSupported) {
      atmosReason = `E-AC-3 spatial decoding active across ${maxChannelCount} channels.`;
      spatialSummary = `Dolby Atmos (E-AC-3) · ${maxChannelCount}ch`;
    } else if (supportsDolbyAtmosEac3) {
      atmosReason =
        'E-AC-3 codec supported, but active output is 2-channel stereo — spatial fallback to stereo.';
      spatialSummary = 'Stereo output (E-AC-3 stereo fold-down)';
    } else {
      atmosReason =
        'Dolby Atmos (E-AC-3) is unavailable on this browser/output path and Navidrome serves stereo tracks cleanly.';
      spatialSummary = 'Stereo PCM output';
    }

    const result: DeviceAudioCapabilities = {
      maxChannelCount,
      sampleRate,
      supportsFlac,
      supportsAac,
      supportsDolbyAtmosEac3,
      atmosSupported,
      atmosReason,
      spatialSummary,
    };
    cachedCapabilities = result;
    return result;
  })();

  try {
    return await pendingProbe;
  } finally {
    pendingProbe = null;
  }
}

export interface SignalPathInput {
  track: { path?: string | null; bit_rate?: number | null } | null;
  capabilities: DeviceAudioCapabilities;
  replayGainMode?: ReplayGainMode;
  acousticPreset?: string;
  acousticActive?: boolean;
  crossfadeSeconds?: number;
  controllerKind?: 'engine' | 'native' | 'html';
  isLocalOffline?: boolean;
}

export function buildSignalPathReport(input: SignalPathInput): SignalPathReport {
  const format = parseTrackAudioFormat(input.track);
  const replayGainMode = input.replayGainMode ?? getReplayGainMode();
  const crossfadeSeconds = input.crossfadeSeconds ?? getCrossfadeSeconds();

  const sourceNote = input.isLocalOffline
    ? 'Playing verified offline copy'
    : format.transcoded
      ? `Streaming transcoded MP3 capped at ${format.maxBitRateCap} kbps`
      : 'Streaming original file (format=raw)';

  const dspParts: string[] = [];
  if (replayGainMode !== 'off') {
    dspParts.push(`ReplayGain (${replayGainMode})`);
  }
  if (input.acousticActive && input.acousticPreset && input.acousticPreset !== 'flat') {
    dspParts.push(`EQ (${input.acousticPreset})`);
  } else {
    dspParts.push('EQ bypass (flat)');
  }
  if (crossfadeSeconds > 0) {
    dspParts.push(`${crossfadeSeconds}s equal-power crossfade`);
  }

  const engineName =
    input.controllerKind === 'engine'
      ? 'Native Rust Audio Engine'
      : input.controllerKind === 'native'
        ? 'Mobile Native Audio'
        : 'Browser Web Audio';

  const rateText = input.capabilities.sampleRate
    ? `${(input.capabilities.sampleRate / 1000).toFixed(1)} kHz`
    : 'Device default';

  const stages: SignalPathStage[] = [
    {
      label: 'Source',
      value: format.shortLabel
        ? `${format.tier === 'Unknown' ? '' : `${format.tier} · `}${format.shortLabel}`
        : 'Original stream',
      note: sourceNote,
    },
    {
      label: 'Processing',
      value: dspParts.join(' · '),
    },
    {
      label: 'Output',
      value: `${engineName} · ${rateText} · ${input.capabilities.maxChannelCount}ch`,
      note: input.capabilities.spatialSummary,
    },
  ];

  let fallbackNote: string | null = null;
  if (!input.capabilities.atmosSupported) {
    fallbackNote = input.capabilities.atmosReason;
  } else if (!format.nativeEngineSupported && input.controllerKind === 'engine') {
    fallbackNote = `${format.codec} uses automatic MP3 server transcode fallback on the native engine.`;
  }

  return {
    format,
    capabilities: input.capabilities,
    stages,
    atmosSupported: input.capabilities.atmosSupported,
    atmosLabel: input.capabilities.atmosSupported ? 'Dolby Atmos ready' : 'Stereo fallback',
    fallbackNote,
  };
}
