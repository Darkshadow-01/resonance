import type { TrackRow } from './types';
import {
  getMaxBitRate,
  getTranscodeFormat,
  resolveEffectiveMaxBitRate,
  type BufferProfileMode,
  type TranscodeFormat,
} from './prefs';
import { assertNever } from '../types/exhaustive';

export type AudioQualityTier =
  'Hi-Res Lossless' | 'Lossless' | 'Standard' | 'Transcoded' | 'Unknown';

export interface ParsedTrackAudio {
  codec: string;
  extension: string;
  bitrateKbps: number | null;
  bitDepth: number | null;
  samplingRate: number | null;
  channelCount: number | null;
  channelTransform: string | null;
  tier: AudioQualityTier;
  isLossless: boolean;
  transcoded: boolean;
  nativeEngineSupported: boolean;
  /** Compact one-line readout (e.g. "FLAC · 960 kbps", "AAC · 256 kbps"). */
  shortLabel: string;
  /** Subtle unboxed inline row metadata (e.g. "24/96 · FLAC", "5.1 · 24/48 · FLAC"). */
  compactMeta: string;
  /** Richer descriptor for metadata rails and signal-path inspection. */
  detailLabel: string;
}

export interface DeviceAudioCapabilities {
  maxChannelCount: number;
  sampleRate: number | null;
  supportsFlac: boolean;
  supportsAac: boolean;
  outputSource: 'engine' | 'native' | 'html';
  outputSummary: string;
  deviceId?: string | null;
  deviceName?: string | null;
  host?: string | null;
  sharedMode?: boolean;
  minBufferFrames?: number | null;
  maxBufferFrames?: number | null;
  bufferSummary?: string | null;
}

export interface SignalPathStage {
  label: 'Source' | 'Processing' | 'Output';
  value: string;
  note?: string;
}

export interface BufferTelemetryInput {
  bufferProfile?: BufferProfileMode;
  bufferTargetMs?: number;
  ringCapacityFrames?: number;
  ringAvailableFrames?: number;
  ringOccupancyPct?: number;
  underruns?: number;
  streamErrors?: number;
}

export type BufferHealthStatus =
  | {
      kind: 'nominal';
      profile: BufferProfileMode;
      occupancyPct: number;
      targetMs: number;
      underruns: number;
      streamErrors: number;
      label: string;
    }
  | {
      kind: 'low';
      profile: BufferProfileMode;
      occupancyPct: number;
      targetMs: number;
      underruns: number;
      streamErrors: number;
      label: string;
    }
  | {
      kind: 'critical';
      profile: BufferProfileMode;
      occupancyPct: number;
      targetMs: number;
      underruns: number;
      streamErrors: number;
      label: string;
    }
  | {
      kind: 'unavailable';
      profile: BufferProfileMode;
      occupancyPct: number;
      targetMs: number;
      underruns: number;
      streamErrors: number;
      label: string;
    };

export function classifyBufferHealth(
  telemetry: BufferTelemetryInput | null | undefined,
  fallbackProfile: BufferProfileMode = 'standard',
): BufferHealthStatus {
  const profile = telemetry?.bufferProfile ?? fallbackProfile;
  const targetMs =
    typeof telemetry?.bufferTargetMs === 'number' && telemetry.bufferTargetMs > 0
      ? Math.round(telemetry.bufferTargetMs)
      : profile === 'high_stability'
        ? 1500
        : 750;
  const underruns = Math.max(0, Math.round(telemetry?.underruns ?? 0));
  const streamErrors = Math.max(0, Math.round(telemetry?.streamErrors ?? 0));
  if (!telemetry || typeof telemetry.ringOccupancyPct !== 'number') {
    return {
      kind: 'unavailable',
      profile,
      occupancyPct: 0,
      targetMs,
      underruns,
      streamErrors,
      label: `${profile === 'high_stability' ? 'High Stability' : 'Standard'} (${targetMs} ms) · Idle`,
    };
  }
  const occupancyPct = Math.max(0, Math.min(100, Math.round(telemetry.ringOccupancyPct)));
  if (streamErrors > 0 || underruns >= 5) {
    return {
      kind: 'critical',
      profile,
      occupancyPct,
      targetMs,
      underruns,
      streamErrors,
      label: `Degraded (${occupancyPct}% · ${underruns} underruns)`,
    };
  }
  if (underruns > 0 || occupancyPct < 20) {
    return {
      kind: 'low',
      profile,
      occupancyPct,
      targetMs,
      underruns,
      streamErrors,
      label: `Low headroom (${occupancyPct}% · ${targetMs} ms)`,
    };
  }
  return {
    kind: 'nominal',
    profile,
    occupancyPct,
    targetMs,
    underruns,
    streamErrors,
    label: `Stable (${occupancyPct}% · ${targetMs} ms)`,
  };
}

export interface SignalPathReport {
  tier: AudioQualityTier;
  stages: SignalPathStage[];
  outputSummary: string;
  note?: string;
}

interface CodecRule {
  codec: string;
  isLossless: boolean;
  nativeEngineSupported: boolean;
}

const CODEC_RULES: Record<string, CodecRule> = {
  flac: { codec: 'FLAC', isLossless: true, nativeEngineSupported: true },
  wav: { codec: 'WAV PCM', isLossless: true, nativeEngineSupported: true },
  aiff: { codec: 'AIFF PCM', isLossless: true, nativeEngineSupported: true },
  aif: { codec: 'AIFF PCM', isLossless: true, nativeEngineSupported: true },
  alac: { codec: 'ALAC', isLossless: true, nativeEngineSupported: true },
  m4a: { codec: 'AAC / M4A', isLossless: false, nativeEngineSupported: true },
  aac: { codec: 'AAC', isLossless: false, nativeEngineSupported: true },
  mp3: { codec: 'MP3', isLossless: false, nativeEngineSupported: true },
  ogg: { codec: 'Ogg Vorbis', isLossless: false, nativeEngineSupported: true },
  oga: { codec: 'Ogg Vorbis', isLossless: false, nativeEngineSupported: true },
  opus: { codec: 'Opus', isLossless: false, nativeEngineSupported: true },
  wma: { codec: 'WMA', isLossless: false, nativeEngineSupported: false },
  dsf: { codec: 'DSD', isLossless: true, nativeEngineSupported: false },
  dff: { codec: 'DSD', isLossless: true, nativeEngineSupported: false },
};

function extractExtension(
  path: string | null | undefined,
  suffix?: string | null | undefined,
): string {
  const normalizedSuffix = (suffix ?? '').trim().toLowerCase().replace(/^\./, '');
  if (normalizedSuffix) return normalizedSuffix;
  if (!path) return '';
  const clean = path.split('?')[0] ?? path;
  const lastDot = clean.lastIndexOf('.');
  if (lastDot < 0 || lastDot === clean.length - 1) return '';
  return clean.slice(lastDot + 1).toLowerCase();
}

export function formatSampleRateKhz(sampleRate: number | null | undefined): string | null {
  if (!sampleRate || !Number.isFinite(sampleRate) || sampleRate <= 0) return null;
  const khz = sampleRate / 1000;
  return Number.isInteger(khz) ? `${khz} kHz` : `${khz.toFixed(1)} kHz`;
}

export function formatChannelLayout(channels: number | null | undefined): string | null {
  if (!channels || !Number.isFinite(channels) || channels <= 2) return null;
  if (channels === 6) return '5.1';
  if (channels === 8) return '7.1';
  return `${Math.round(channels)}ch`;
}

export type TrackAudioInput = Partial<
  Pick<TrackRow, 'path' | 'bit_rate' | 'bit_depth' | 'sampling_rate' | 'channel_count' | 'suffix'>
>;

/**
 * Derive honest audio format metadata from known container extension or
 * OpenSubsonic suffix, explicit sample rate / bit depth / channel count
 * (never guessed from bitrate), and the active streaming bitrate limit.
 */
export function parseTrackAudioFormat(
  track: TrackAudioInput | null | undefined,
  maxBitRateOverride?: number,
  transcodeFormatOverride?: TranscodeFormat,
): ParsedTrackAudio {
  const effectiveDefault =
    typeof resolveEffectiveMaxBitRate === 'function'
      ? resolveEffectiveMaxBitRate()
      : getMaxBitRate();
  const maxBitRate = maxBitRateOverride ?? effectiveDefault;
  const transcodeFormat: TranscodeFormat =
    transcodeFormatOverride ??
    (typeof getTranscodeFormat === 'function' ? getTranscodeFormat() : 'mp3');
  const ext = extractExtension(track?.path, track?.suffix);
  const bitrateKbps =
    track?.bit_rate && Number.isFinite(track.bit_rate) && track.bit_rate > 0
      ? Math.round(track.bit_rate)
      : null;
  const bitDepth =
    track?.bit_depth && Number.isFinite(track.bit_depth) && track.bit_depth > 0
      ? Math.round(track.bit_depth)
      : null;
  const samplingRate =
    track?.sampling_rate && Number.isFinite(track.sampling_rate) && track.sampling_rate > 0
      ? Math.round(track.sampling_rate)
      : null;
  const channelCount =
    track?.channel_count && Number.isFinite(track.channel_count) && track.channel_count > 0
      ? Math.round(track.channel_count)
      : null;

  const rule = ext ? CODEC_RULES[ext] : undefined;
  const codec = rule?.codec ?? (ext ? ext.toUpperCase() : 'Audio');
  const isSourceLossless =
    rule?.isLossless === true || (bitDepth !== null && bitDepth > 16 && ext !== 'mp3');
  const nativeEngineSupported = rule?.nativeEngineSupported ?? true;
  const layoutTag = formatChannelLayout(channelCount);

  if (maxBitRate > 0) {
    const targetCodec = transcodeFormat === 'opus' ? 'Opus' : 'MP3';
    const sourceHint = rule ? ` (from ${codec})` : '';
    return {
      codec: targetCodec,
      extension: ext,
      bitrateKbps: maxBitRate,
      bitDepth,
      samplingRate,
      channelCount,
      channelTransform: null,
      tier: 'Transcoded',
      isLossless: false,
      transcoded: true,
      nativeEngineSupported: true,
      shortLabel: `${targetCodec} ${maxBitRate} kbps${sourceHint}`,
      compactMeta: `${targetCodec} ${maxBitRate}`,
      detailLabel: `Server transcode · ${targetCodec} ${maxBitRate} kbps${sourceHint}`,
    };
  }

  if (!ext && !bitrateKbps && !bitDepth && !samplingRate && !channelCount) {
    return {
      codec: 'Audio',
      extension: '',
      bitrateKbps: null,
      bitDepth: null,
      samplingRate: null,
      channelCount: null,
      channelTransform: null,
      tier: 'Unknown',
      isLossless: false,
      transcoded: false,
      nativeEngineSupported: true,
      shortLabel: '',
      compactMeta: '',
      detailLabel: 'Metadata unavailable',
    };
  }

  const isHiRes =
    isSourceLossless &&
    ((samplingRate !== null && samplingRate > 48000) || (bitDepth !== null && bitDepth > 16));

  const tier: AudioQualityTier = isSourceLossless
    ? isHiRes
      ? 'Hi-Res Lossless'
      : 'Lossless'
    : 'Standard';

  const rateKhz = formatSampleRateKhz(samplingRate);
  const pcmPart =
    bitDepth && rateKhz
      ? `${bitDepth}-bit/${rateKhz}`
      : rateKhz
        ? rateKhz
        : bitrateKbps
          ? `${bitrateKbps} kbps`
          : null;

  const parts = [codec];
  if (layoutTag) parts.push(layoutTag);
  if (pcmPart) parts.push(pcmPart);
  if (pcmPart !== `${bitrateKbps} kbps` && bitrateKbps && !bitDepth && !rateKhz) {
    // covered by pcmPart above
  } else if ((bitDepth || rateKhz) && bitrateKbps) {
    parts.push(`${bitrateKbps} kbps`);
  }
  const compactParts = [codec];
  if (layoutTag) compactParts.push(layoutTag);
  if (bitDepth && rateKhz) {
    compactParts.push(`${bitDepth}-bit/${rateKhz}`);
  } else if (rateKhz) {
    compactParts.push(rateKhz);
  } else if (bitrateKbps) {
    compactParts.push(`${bitrateKbps} kbps`);
  }
  const shortLabel = compactParts.join(' · ');

  const compactRowParts: string[] = [];
  if (layoutTag) compactRowParts.push(layoutTag);
  if (bitDepth && samplingRate) {
    compactRowParts.push(`${bitDepth}/${khzNumber(samplingRate)}`);
  } else if (samplingRate) {
    compactRowParts.push(`${khzNumber(samplingRate)} kHz`);
  } else if (bitrateKbps && !isSourceLossless) {
    compactRowParts.push(`${bitrateKbps}k`);
  }
  if (ext || rule) {
    compactRowParts.push(rule?.codec ?? ext.toUpperCase());
  }
  const compactMeta = compactRowParts.join(' · ');

  let detailLabel = `${tier} · ${parts.join(' · ')}`;
  if (!nativeEngineSupported) {
    detailLabel += ' · server transcode fallback on desktop';
  }

  return {
    codec,
    extension: ext,
    bitrateKbps,
    bitDepth,
    samplingRate,
    channelCount,
    channelTransform: null,
    tier,
    isLossless: isSourceLossless,
    transcoded: false,
    nativeEngineSupported,
    shortLabel,
    compactMeta,
    detailLabel,
  };
}

let cachedHtmlCapabilities: DeviceAudioCapabilities | null = null;

async function checkContentType(contentType: string): Promise<boolean> {
  if (typeof navigator === 'undefined') return false;
  const mc = (
    navigator as Navigator & {
      mediaCapabilities?: {
        decodingInfo?: (cfg: {
          type: 'file';
          audio: { contentType: string };
        }) => Promise<{ supported?: boolean }>;
      };
    }
  ).mediaCapabilities;
  if (mc?.decodingInfo) {
    try {
      const info = await mc.decodingInfo({ type: 'file', audio: { contentType } });
      return Boolean(info?.supported);
    } catch {
      // fall through to HTMLAudioElement probe
    }
  }
  if (typeof document !== 'undefined') {
    const audio = document.createElement('audio');
    return audio.canPlayType(contentType) !== '';
  }
  return false;
}

export interface ProbeAudioCapabilitiesOptions {
  controllerKind?: 'html' | 'native' | 'engine';
  engineDevice?: {
    id?: string | null;
    name?: string | null;
    host?: string | null;
    isDefault?: boolean;
    sharedMode?: boolean;
    sampleRate: number;
    channels: number;
    minBufferFrames?: number | null;
    maxBufferFrames?: number | null;
  } | null;
}

export function formatHostLabel(
  host: string | null | undefined,
  sharedMode?: boolean,
): string | null {
  const slug = host?.trim().toLowerCase() ?? '';
  if (slug === 'wasapi') {
    return sharedMode === false ? 'WASAPI' : 'WASAPI · Shared mode (Windows mixer)';
  }
  const base =
    slug === 'coreaudio'
      ? 'CoreAudio'
      : slug === 'alsa'
        ? 'ALSA'
        : slug === 'jack'
          ? 'JACK'
          : slug === 'asio'
            ? 'ASIO'
            : slug === 'aaudio'
              ? 'AAudio'
              : slug === 'oboe'
                ? 'Oboe'
                : host?.trim()
                  ? host.trim().toUpperCase()
                  : null;
  if (sharedMode) {
    return base ? `${base} · Shared mode (OS mixer)` : 'Shared mode (OS mixer)';
  }
  return base;
}

export function formatBufferBounds(
  minFrames: number | null | undefined,
  maxFrames: number | null | undefined,
): string | null {
  if (minFrames != null && maxFrames != null) {
    return minFrames === maxFrames ? `${minFrames} frames` : `${minFrames}–${maxFrames} frames`;
  }
  if (minFrames != null) return `>= ${minFrames} frames`;
  if (maxFrames != null) return `<= ${maxFrames} frames`;
  return null;
}

/**
 * Report capabilities from the active audio backend as the single source of truth:
 * - `'engine'`: reads the native host cpal output device metadata without spinning up a browser AudioContext.
 * - `'native'`: reports OS mobile audio output without probing desktop/browser hardware.
 * - `'html'`: probes browser Web Audio output & container decoding support cleanly.
 */
export async function probeDeviceAudioCapabilities(
  options: ProbeAudioCapabilitiesOptions = {},
): Promise<DeviceAudioCapabilities> {
  const kind = options.controllerKind ?? 'html';

  if (kind === 'engine') {
    const dev = options.engineDevice;
    const rate = dev?.sampleRate ?? null;
    const channels = Math.max(1, dev?.channels ?? 2);
    const rateStr = formatSampleRateKhz(rate);
    const host = dev?.host ?? null;
    const sharedMode = dev?.sharedMode === true || host?.toLowerCase() === 'wasapi';
    const hostLabel = formatHostLabel(host, sharedMode);
    const bufferSummary = formatBufferBounds(dev?.minBufferFrames, dev?.maxBufferFrames);
    const deviceLabel = dev?.name?.trim() || 'Desktop audio device';
    const shapeStr = rateStr ? `${rateStr} · ${channels}ch` : `${channels}ch`;
    const summaryParts = [`${deviceLabel} (${shapeStr})`];
    if (hostLabel) summaryParts.push(hostLabel);
    return {
      maxChannelCount: channels,
      sampleRate: rate,
      supportsFlac: true,
      supportsAac: true,
      outputSource: 'engine',
      outputSummary: summaryParts.join(' · '),
      deviceId: dev?.id ?? null,
      deviceName: dev?.name ?? null,
      host,
      sharedMode,
      minBufferFrames: dev?.minBufferFrames ?? null,
      maxBufferFrames: dev?.maxBufferFrames ?? null,
      bufferSummary,
    };
  }

  if (kind === 'native') {
    return {
      maxChannelCount: 2,
      sampleRate: null,
      supportsFlac: true,
      supportsAac: true,
      outputSource: 'native',
      outputSummary: 'Mobile OS audio session (2ch)',
    };
  }

  if (cachedHtmlCapabilities) return cachedHtmlCapabilities;

  let maxChannelCount = 2;
  let sampleRate: number | null = null;

  if (typeof window !== 'undefined') {
    const AudioCtx =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (AudioCtx) {
      try {
        const ctx = new AudioCtx();
        maxChannelCount = Math.max(2, ctx.destination?.maxChannelCount || 2);
        sampleRate = Number.isFinite(ctx.sampleRate) ? ctx.sampleRate : null;
        void ctx.close?.().catch(() => {});
      } catch {
        // Headless environment without Web Audio device
      }
    }
  }

  const [supportsFlac, supportsAac] = await Promise.all([
    checkContentType('audio/flac'),
    checkContentType('audio/mp4; codecs="mp4a.40.2"'),
  ]);

  const rateStr = formatSampleRateKhz(sampleRate);
  const outputSummary = rateStr
    ? `Browser Web Audio (${rateStr} · ${maxChannelCount}ch)`
    : `Browser Web Audio (${maxChannelCount}ch)`;

  cachedHtmlCapabilities = {
    maxChannelCount,
    sampleRate,
    supportsFlac,
    supportsAac,
    outputSource: 'html',
    outputSummary,
  };
  return cachedHtmlCapabilities;
}

export function clearAudioCapabilityCache(): void {
  cachedHtmlCapabilities = null;
}

/** What the native engine actually decoded (Rust `AudioTrackPayload`). */
export interface LiveSourceInfo {
  codec: string;
  bitsPerSample: number | null;
  sampleRate: number;
  channels: number;
  channelTransform?: string | null;
}

const LOSSLESS_CODECS = new Set(['flac', 'alac', 'wav', 'aiff']);
const CODEC_LABELS: Record<string, string> = {
  flac: 'FLAC',
  alac: 'ALAC',
  aac: 'AAC',
  mp3: 'MP3',
  mp2: 'MP2',
  mp1: 'MP1',
  vorbis: 'Vorbis',
  opus: 'Opus',
  adpcm: 'ADPCM',
};

function prettyCodec(codec: string): string {
  const lower = codec.toLowerCase();
  if (lower.startsWith('pcm')) return 'PCM';
  return CODEC_LABELS[lower] ?? lower.toUpperCase();
}

function isLosslessCodec(codec: string): boolean {
  return LOSSLESS_CODECS.has(codec) || codec.startsWith('pcm');
}

function khzNumber(sampleRate: number): string {
  const khz = sampleRate / 1000;
  return Number.isInteger(khz) ? String(khz) : khz.toFixed(1);
}

/**
 * Build the source half of the signal path from what the decoder reported.
 * `track` is only used to notice that a lossless file arrived as a lossy stream
 * (a server transcode the client did not ask for), so the UI can say so.
 */
export function liveSourceToFormat(
  live: LiveSourceInfo,
  track?: TrackAudioInput | null,
  maxBitRateOverride?: number,
): ParsedTrackAudio {
  const codec = prettyCodec(live.codec);
  const isLossless = isLosslessCodec(live.codec.toLowerCase());
  const bitDepth =
    live.bitsPerSample && live.bitsPerSample > 0 ? Math.round(live.bitsPerSample) : null;
  const samplingRate = live.sampleRate > 0 ? Math.round(live.sampleRate) : null;
  const channelCount = live.channels > 0 ? Math.round(live.channels) : null;
  const channelTransform = live.channelTransform?.trim() || null;
  const maxBitRate = maxBitRateOverride ?? resolveEffectiveMaxBitRate();
  const ext = extractExtension(track?.path, track?.suffix);
  const sourceIsLossless = CODEC_RULES[ext]?.isLossless === true;
  const transcoded = maxBitRate > 0 || (sourceIsLossless && !isLossless);
  const sourceBitrate =
    track?.bit_rate && Number.isFinite(track.bit_rate) && track.bit_rate > 0
      ? Math.round(track.bit_rate)
      : null;
  // A forced transcode at an unknown rate must not inherit the source file's
  // bitrate — that would label the mp3 with the FLAC's number.
  const bitrateKbps = transcoded ? (maxBitRate > 0 ? maxBitRate : null) : sourceBitrate;

  const isHiRes =
    isLossless &&
    ((samplingRate !== null && samplingRate > 48000) || (bitDepth !== null && bitDepth > 16));
  const tier: AudioQualityTier = isLossless
    ? isHiRes
      ? 'Hi-Res Lossless'
      : 'Lossless'
    : 'Standard';

  const layoutTag = formatChannelLayout(channelCount);
  const shape = isLossless
    ? bitDepth && samplingRate
      ? `${bitDepth}-bit/${formatSampleRateKhz(samplingRate)}`
      : samplingRate
        ? formatSampleRateKhz(samplingRate)
        : null
    : bitrateKbps
      ? `${bitrateKbps} kbps`
      : null;
  const shortParts = [codec];
  if (layoutTag) shortParts.push(layoutTag);
  if (shape) shortParts.push(shape);
  const shortLabel = shortParts.join(' · ');

  const compactRowParts: string[] = [];
  if (layoutTag) compactRowParts.push(layoutTag);
  if (bitDepth && samplingRate) {
    compactRowParts.push(`${bitDepth}/${khzNumber(samplingRate)}`);
  } else if (samplingRate) {
    compactRowParts.push(`${khzNumber(samplingRate)} kHz`);
  } else if (bitrateKbps && !isLossless) {
    compactRowParts.push(`${bitrateKbps}k`);
  }
  compactRowParts.push(codec);

  return {
    codec,
    extension: ext,
    bitrateKbps,
    bitDepth,
    samplingRate,
    channelCount,
    channelTransform,
    tier,
    isLossless,
    transcoded,
    nativeEngineSupported: true,
    shortLabel,
    compactMeta: compactRowParts.join(' · '),
    detailLabel: `${tier} · ${shortLabel}`,
  };
}

/** The compact form the now-playing line uses: `FLAC 24/96`, `MP3 320 kbps`. */
export function formatSourceCompact(source: ParsedTrackAudio): string {
  if (source.isLossless && source.samplingRate) {
    const rate = khzNumber(source.samplingRate);
    return source.bitDepth
      ? `${source.codec} ${source.bitDepth}/${rate}`
      : `${source.codec} ${rate} kHz`;
  }
  if (source.bitrateKbps) return `${source.codec} ${source.bitrateKbps} kbps`;
  return source.codec;
}

export interface SignalLineOptions {
  kind: 'engine' | 'native' | 'html';
  outputRate?: number | null;
}

/**
 * The one-line honesty readout: what was decoded, what the output runs at, and
 * whether the two differ. It never says "bit-perfect" — equal rates alone do not
 * prove that, and this client does not guarantee it.
 */
export function formatSignalLine(
  source: ParsedTrackAudio,
  { kind, outputRate }: SignalLineOptions,
): string {
  const src = formatSourceCompact(source) || 'Audio';
  const transformSuffix = source.channelTransform ? ` (${source.channelTransform})` : '';
  if (kind === 'html') {
    return `${src}${transformSuffix} → browser output · HTML fallback (not gapless)`;
  }
  if (kind === 'native') {
    return `${src}${transformSuffix} → mobile output`;
  }

  const rate = formatSampleRateKhz(outputRate ?? null);
  if (!rate) return `${src}${transformSuffix} → output rate unknown`;
  const resampled =
    source.samplingRate !== null && outputRate != null && source.samplingRate !== outputRate;
  return `${src}${transformSuffix} → ${rate}${resampled ? ' (resampled)' : ''}`;
}

export interface SignalPathInput {
  /** A source already resolved from live decoder data; otherwise derived from `track`. */
  source?: ParsedTrackAudio;
  track: TrackAudioInput | null | undefined;
  capabilities: DeviceAudioCapabilities;
  replayGainMode?: 'off' | 'track' | 'album';
  acousticPreset?: string;
  acousticActive?: boolean;
  preampDb?: number;
  clipGuardActive?: boolean;
  crossfadeSeconds?: number;
  controllerKind?: 'html' | 'native' | 'engine';
  isLocalOffline?: boolean;
  maxBitRateOverride?: number;
  bufferTelemetry?: BufferTelemetryInput | null;
}

type SignalPathStageBlueprint =
  | {
      kind: 'source';
      source: ParsedTrackAudio;
      isLocalOffline: boolean;
    }
  | {
      kind: 'processing';
      dspParts: string[];
      engineLabel: string;
    }
  | {
      kind: 'output';
      controllerKind: 'html' | 'native' | 'engine';
      capabilities: DeviceAudioCapabilities;
      outputHardware: string;
      bufferTelemetry: BufferTelemetryInput | null | undefined;
    };

function renderSignalPathStage(stage: SignalPathStageBlueprint): SignalPathStage {
  switch (stage.kind) {
    case 'source':
      return {
        label: 'Source',
        value: stage.source.shortLabel || 'Unknown source',
        note: stage.source.transcoded
          ? 'Server transcoding applied'
          : stage.isLocalOffline
            ? 'Playing from offline cache'
            : 'Direct server stream',
      };
    case 'processing':
      return {
        label: 'Processing',
        value: stage.dspParts.length > 0 ? stage.dspParts.join(' · ') : 'Lossless decode',
        note: stage.engineLabel,
      };
    case 'output': {
      const outputValue =
        stage.controllerKind === 'engine'
          ? stage.capabilities.deviceName
            ? `${stage.capabilities.deviceName} (${stage.outputHardware})`
            : `${stage.outputHardware} (${stage.capabilities.sharedMode ? 'Shared mode' : 'Native output'})`
          : `${stage.outputHardware} OS mixer`;
      const outputNotes = [stage.capabilities.outputSummary];
      if (stage.capabilities.bufferSummary) {
        outputNotes.push(`Buffer ${stage.capabilities.bufferSummary}`);
      }
      if (stage.controllerKind === 'engine' && stage.bufferTelemetry) {
        const health = classifyBufferHealth(stage.bufferTelemetry);
        if (health.kind !== 'unavailable') {
          outputNotes.push(health.label);
        }
      }
      return {
        label: 'Output',
        value: outputValue,
        note: outputNotes.join(' · '),
      };
    }
    default:
      return assertNever(stage);
  }
}

export function buildSignalPathReport(input: SignalPathInput): SignalPathReport {
  const source = input.source ?? parseTrackAudioFormat(input.track, input.maxBitRateOverride);
  const controllerKind = input.controllerKind ?? 'html';
  const engineLabel =
    controllerKind === 'engine'
      ? 'Native Rust Engine'
      : controllerKind === 'native'
        ? 'Mobile Native Audio'
        : 'Browser Web Audio';

  const dspParts: string[] = [];
  if (source.channelTransform) {
    dspParts.push(`Downmix (${source.channelTransform})`);
  }
  if (input.replayGainMode && input.replayGainMode !== 'off') {
    dspParts.push(`ReplayGain (${input.replayGainMode})`);
  }
  if (input.acousticActive && input.acousticPreset && input.acousticPreset !== 'flat') {
    dspParts.push(`EQ (${input.acousticPreset})`);
  }
  if (typeof input.preampDb === 'number' && input.preampDb !== 0) {
    dspParts.push(`Preamp ${input.preampDb > 0 ? '+' : ''}${input.preampDb.toFixed(1)} dB`);
  }
  if (input.clipGuardActive) {
    dspParts.push('Clip guard');
  }
  if (input.crossfadeSeconds && input.crossfadeSeconds > 0) {
    dspParts.push(`Crossfade ${input.crossfadeSeconds}s`);
  }

  const rateKhz = formatSampleRateKhz(input.capabilities.sampleRate);
  const channelText = `${input.capabilities.maxChannelCount}ch`;
  const outputHardware = rateKhz ? `${rateKhz} · ${channelText}` : channelText;

  const notes: string[] = [];
  if (controllerKind === 'html') {
    notes.push('HTML fallback: not gapless, and the decoder format is not verified.');
  }
  if (source.channelTransform) {
    notes.push(`Downmixed locally using ITU-R BS.775-3 coefficients (${source.channelTransform}).`);
  }
  if (
    source.samplingRate &&
    input.capabilities.sampleRate &&
    source.samplingRate !== input.capabilities.sampleRate
  ) {
    const srcKhz = formatSampleRateKhz(source.samplingRate);
    notes.push(`Resampled from ${srcKhz} to active ${rateKhz} output rate.`);
  }
  const note = notes.length > 0 ? notes.join(' ') : undefined;

  const blueprints: SignalPathStageBlueprint[] = [
    { kind: 'source', source, isLocalOffline: input.isLocalOffline ?? false },
    { kind: 'processing', dspParts, engineLabel },
    {
      kind: 'output',
      controllerKind,
      capabilities: input.capabilities,
      outputHardware,
      bufferTelemetry: input.bufferTelemetry,
    },
  ];

  return {
    tier: source.tier,
    stages: blueprints.map(renderSignalPathStage),
    outputSummary: input.capabilities.outputSummary,
    note,
  };
}
