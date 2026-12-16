// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  buildSignalPathReport,
  clearAudioCapabilityCache,
  formatSignalLine,
  liveSourceToFormat,
  parseTrackAudioFormat,
  probeDeviceAudioCapabilities,
  type DeviceAudioCapabilities,
} from '../audioQuality';

describe('audioQuality service', () => {
  beforeEach(() => {
    localStorage.clear();
    clearAudioCapabilityCache();
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('parses FLAC tracks as Lossless and upgrades to Hi-Res Lossless only with real PCM metadata', () => {
    const flac = parseTrackAudioFormat({
      path: '/music/Aurora Vale/Tidal Rooms/01 Breakwater.flac',
      bit_rate: 960,
    });
    expect(flac.codec).toBe('FLAC');
    expect(flac.isLossless).toBe(true);
    expect(flac.tier).toBe('Lossless');
    expect(flac.shortLabel).toBe('FLAC · 960 kbps');
    expect(flac.detailLabel).toContain('Lossless · FLAC · 960 kbps');

    // High bitrate without >48kHz / >16-bit stays Lossless (never inferred from bitrate).
    const highBitrateOnly = parseTrackAudioFormat({
      path: '/music/Aurora Vale/CD.flac',
      bit_rate: 2400,
    });
    expect(highBitrateOnly.tier).toBe('Lossless');

    const hiRes = parseTrackAudioFormat({
      path: '/music/Aurora Vale/Master.flac',
      bit_rate: 2800,
      bit_depth: 24,
      sampling_rate: 96000,
    });
    expect(hiRes.tier).toBe('Hi-Res Lossless');
    expect(hiRes.isLossless).toBe(true);
    expect(hiRes.shortLabel).toBe('FLAC · 24-bit/96 kHz');
  });

  it('does not guess ALAC from bitrate on ambiguous .m4a containers', () => {
    const highRateM4a = parseTrackAudioFormat({
      path: '/music/Neon Harbor/Midnight Ferry/01 Last Crossing.m4a',
      bit_rate: 920,
    });
    expect(highRateM4a.codec).toBe('AAC / M4A');
    expect(highRateM4a.isLossless).toBe(false);
    expect(highRateM4a.tier).toBe('Standard');

    const explicitAlac = parseTrackAudioFormat({
      path: '/music/Neon Harbor/Midnight Ferry/01 Last Crossing.alac',
      bit_rate: 920,
    });
    expect(explicitAlac.codec).toBe('ALAC');
    expect(explicitAlac.isLossless).toBe(true);
    expect(explicitAlac.tier).toBe('Lossless');
  });

  it('marks Opus as natively supported on the desktop engine', () => {
    const opus = parseTrackAudioFormat({
      path: '/music/Artist/Album/01 Track.opus',
      bit_rate: 160,
    });
    expect(opus.codec).toBe('Opus');
    expect(opus.nativeEngineSupported).toBe(true);
    expect(opus.compactMeta).toBe('160k · Opus');
    expect(opus.detailLabel).toContain('Standard · Opus · 160 kbps');
  });

  it('derives format truth from OpenSubsonic suffix and channel_count even without path', () => {
    const surround = parseTrackAudioFormat({
      path: null,
      suffix: 'flac',
      bit_rate: 3200,
      bit_depth: 24,
      sampling_rate: 48000,
      channel_count: 6,
    });
    expect(surround.tier).toBe('Hi-Res Lossless');
    expect(surround.channelCount).toBe(6);
    expect(surround.compactMeta).toBe('5.1 · 24/48 · FLAC');
    expect(surround.shortLabel).toBe('FLAC · 5.1 · 24-bit/48 kHz');
  });

  it('reflects active maxBitRate preference as Transcoded (MP3 default or Opus)', () => {
    localStorage.setItem('resonance.max_bitrate', '192');
    const transcoded = parseTrackAudioFormat({
      path: '/music/Aurora Vale/01 Breakwater.flac',
      bit_rate: 960,
    });
    expect(transcoded.transcoded).toBe(true);
    expect(transcoded.tier).toBe('Transcoded');
    expect(transcoded.isLossless).toBe(false);
    expect(transcoded.shortLabel).toBe('MP3 192 kbps (from FLAC)');

    localStorage.setItem('resonance.transcode_format', 'opus');
    const opusTranscoded = parseTrackAudioFormat({
      path: '/music/Aurora Vale/01 Breakwater.flac',
      bit_rate: 960,
    });
    expect(opusTranscoded.codec).toBe('Opus');
    expect(opusTranscoded.shortLabel).toBe('Opus 192 kbps (from FLAC)');
  });

  it('returns empty shortLabel when path and bit_rate are absent so UI never fakes metadata', () => {
    const empty = parseTrackAudioFormat({ path: null, bit_rate: null });
    expect(empty.tier).toBe('Unknown');
    expect(empty.shortLabel).toBe('');
  });

  it('uses native engine device metadata when controllerKind is engine without opening browser AudioContext', async () => {
    const FakeCtx = vi.fn();
    vi.stubGlobal('AudioContext', FakeCtx);

    const caps = await probeDeviceAudioCapabilities({
      controllerKind: 'engine',
      engineDevice: {
        id: 'wasapi:Speakers (USB DAC)',
        name: 'Speakers (USB DAC)',
        host: 'wasapi',
        isDefault: false,
        sharedMode: true,
        sampleRate: 96000,
        channels: 2,
        minBufferFrames: 448,
        maxBufferFrames: 4096,
      },
    });

    expect(FakeCtx).not.toHaveBeenCalled();
    expect(caps.outputSource).toBe('engine');
    expect(caps.sampleRate).toBe(96000);
    expect(caps.maxChannelCount).toBe(2);
    expect(caps.sharedMode).toBe(true);
    expect(caps.bufferSummary).toBe('448–4096 frames');
    expect(caps.outputSummary).toContain('Speakers (USB DAC)');
    expect(caps.outputSummary).toContain('96 kHz');
    expect(caps.outputSummary).toContain('WASAPI · Shared mode (Windows mixer)');

    const report = buildSignalPathReport({
      track: { path: '/music/01.flac', bit_rate: 2400, bit_depth: 24, sampling_rate: 96000 },
      capabilities: caps,
      controllerKind: 'engine',
    });
    expect(report.stages[2]?.value).toBe('Speakers (USB DAC) (96 kHz · 2ch)');
    expect(report.stages[2]?.note).toContain('WASAPI · Shared mode (Windows mixer)');
    expect(report.stages[2]?.note).toContain('Buffer 448–4096 frames');
  });

  it('probes browser AudioContext only for html controller and never checks E-AC-3', async () => {
    const decodingInfo = vi.fn(async ({ audio }: { audio: { contentType: string } }) => ({
      supported: audio.contentType.includes('flac') || audio.contentType.includes('mp4a'),
      smooth: true,
      powerEfficient: true,
    }));
    Object.defineProperty(navigator, 'mediaCapabilities', {
      configurable: true,
      value: { decodingInfo },
    });

    const FakeCtx = vi.fn().mockImplementation(function (this: {
      sampleRate: number;
      destination: { maxChannelCount: number };
      close: () => Promise<void>;
    }) {
      this.sampleRate = 48000;
      this.destination = { maxChannelCount: 2 };
      this.close = vi.fn().mockResolvedValue(undefined);
    });
    vi.stubGlobal('AudioContext', FakeCtx);

    const caps = await probeDeviceAudioCapabilities({ controllerKind: 'html' });
    expect(caps.outputSource).toBe('html');
    expect(caps.supportsFlac).toBe(true);
    expect(caps.supportsAac).toBe(true);
    expect(caps.maxChannelCount).toBe(2);
    expect(caps.sampleRate).toBe(48000);
    expect(decodingInfo.mock.calls.some(([c]) => c.audio.contentType.includes('ec-3'))).toBe(false);
  });

  it('builds a transparent signal path report with preamp and resampling note', () => {
    const capabilities: DeviceAudioCapabilities = {
      maxChannelCount: 2,
      sampleRate: 48000,
      supportsFlac: true,
      supportsAac: true,
      outputSource: 'html',
      outputSummary: 'Browser Web Audio (48 kHz · 2ch)',
    };

    const report = buildSignalPathReport({
      track: { path: '/music/01.flac', bit_rate: 2400, bit_depth: 24, sampling_rate: 96000 },
      capabilities,
      replayGainMode: 'track',
      acousticPreset: 'Warmth',
      acousticActive: true,
      preampDb: -3,
      clipGuardActive: true,
      crossfadeSeconds: 2,
      controllerKind: 'html',
      isLocalOffline: true,
    });

    expect(report.stages).toHaveLength(3);
    expect(report.stages[0]?.note).toContain('offline');
    expect(report.stages[1]?.value).toContain('ReplayGain (track)');
    expect(report.stages[1]?.value).toContain('EQ (Warmth)');
    expect(report.stages[1]?.value).toContain('Clip guard');
    expect(report.stages[2]?.value).toContain('48 kHz');
    expect(report.note).toContain('Resampled from 96 kHz');
    expect(report.note).toContain('HTML fallback');
  });

  it('names the source from the decoder, not the filename', () => {
    // The file is a .flac, but the server sent mp3. The decoder's answer wins.
    const source = liveSourceToFormat(
      { codec: 'mp3', bitsPerSample: null, sampleRate: 44100, channels: 2 },
      { path: '/music/01.flac', bit_rate: 960 },
      0,
    );
    expect(source.codec).toBe('MP3');
    expect(source.isLossless).toBe(false);
    expect(source.transcoded).toBe(true);
    expect(source.shortLabel).toBe('MP3');
    expect(source.tier).toBe('Standard');
  });

  it('reports hi-res source depth and the output rate in one honest line', () => {
    const source = liveSourceToFormat(
      { codec: 'flac', bitsPerSample: 24, sampleRate: 96000, channels: 2 },
      { path: '/music/01.flac', bit_rate: 2400 },
      0,
    );
    expect(source.tier).toBe('Hi-Res Lossless');
    expect(formatSignalLine(source, { kind: 'engine', outputRate: 48000 })).toBe(
      'FLAC 24/96 → 48 kHz (resampled)',
    );
    expect(formatSignalLine(source, { kind: 'engine', outputRate: 96000 })).toBe(
      'FLAC 24/96 → 96 kHz',
    );
    expect(formatSignalLine(source, { kind: 'html', outputRate: 48000 })).toContain(
      'HTML fallback (not gapless)',
    );
  });

  it('surfaces BS.775 surround downmix transform in signal line and signal path report', () => {
    const source = liveSourceToFormat(
      {
        codec: 'flac',
        bitsPerSample: 24,
        sampleRate: 48000,
        channels: 6,
        channelTransform: '5.1 -> Stereo (BS.775)',
      },
      { path: '/music/01.flac', bit_rate: 3200, channel_count: 6 },
      0,
    );
    expect(source.channelTransform).toBe('5.1 -> Stereo (BS.775)');
    expect(formatSignalLine(source, { kind: 'engine', outputRate: 48000 })).toBe(
      'FLAC 24/48 (5.1 -> Stereo (BS.775)) → 48 kHz',
    );

    const caps: DeviceAudioCapabilities = {
      maxChannelCount: 2,
      sampleRate: 48000,
      supportsFlac: true,
      supportsAac: true,
      outputSource: 'engine',
      outputSummary: 'CoreAudio (48 kHz · 2ch)',
      deviceName: 'Built-in Output',
    };
    const report = buildSignalPathReport({
      source,
      track: { path: '/music/01.flac', bit_rate: 3200, bit_depth: 24, sampling_rate: 48000 },
      capabilities: caps,
      controllerKind: 'engine',
    });
    expect(report.stages[1]?.value).toContain('Downmix (5.1 -> Stereo (BS.775))');
    expect(report.note).toContain('ITU-R BS.775-3');
  });
});
