// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  buildSignalPathReport,
  clearAudioCapabilityCache,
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

  it('parses FLAC tracks as Lossless and upgrades high bitrate to Hi-Res Lossless', () => {
    const flac = parseTrackAudioFormat({
      path: '/music/Aurora Vale/Tidal Rooms/01 Breakwater.flac',
      bit_rate: 960,
    });
    expect(flac.codec).toBe('FLAC');
    expect(flac.isLossless).toBe(true);
    expect(flac.tier).toBe('Lossless');
    expect(flac.shortLabel).toBe('FLAC · 960 kbps');
    expect(flac.detailLabel).toContain('Lossless · FLAC · 960 kbps');

    const hiRes = parseTrackAudioFormat({
      path: '/music/Aurora Vale/Master.flac',
      bit_rate: 2400,
    });
    expect(hiRes.tier).toBe('Hi-Res Lossless');
    expect(hiRes.isLossless).toBe(true);
  });

  it('distinguishes ALAC vs AAC inside .m4a containers by bitrate', () => {
    const alac = parseTrackAudioFormat({
      path: '/music/Neon Harbor/Midnight Ferry/01 Last Crossing.m4a',
      bit_rate: 920,
    });
    expect(alac.codec).toBe('ALAC');
    expect(alac.isLossless).toBe(true);
    expect(alac.tier).toBe('Lossless');

    const aac = parseTrackAudioFormat({
      path: '/music/Neon Harbor/Harbor Lights/01 Pier 9.m4a',
      bit_rate: 256,
    });
    expect(aac.codec).toBe('AAC');
    expect(aac.isLossless).toBe(false);
    expect(aac.tier).toBe('Standard');
  });

  it('flags Opus as unsupported natively with honest fallback detail', () => {
    const opus = parseTrackAudioFormat({
      path: '/music/Artist/Album/01 Track.opus',
      bit_rate: 160,
    });
    expect(opus.codec).toBe('Opus');
    expect(opus.nativeEngineSupported).toBe(false);
    expect(opus.detailLabel).toContain('server transcode fallback');
  });

  it('reflects active maxBitRate preference as Transcoded', () => {
    localStorage.setItem('resonance.max_bitrate', '192');
    const transcoded = parseTrackAudioFormat({
      path: '/music/Aurora Vale/01 Breakwater.flac',
      bit_rate: 960,
    });
    expect(transcoded.transcoded).toBe(true);
    expect(transcoded.tier).toBe('Transcoded');
    expect(transcoded.isLossless).toBe(false);
    expect(transcoded.shortLabel).toBe('MP3 192 kbps (from FLAC)');
  });

  it('returns empty shortLabel when path and bit_rate are absent so UI never fakes metadata', () => {
    const empty = parseTrackAudioFormat({ path: null, bit_rate: null });
    expect(empty.tier).toBe('Unknown');
    expect(empty.shortLabel).toBe('');
  });

  it('reports stereo fallback honestly when Dolby Atmos E-AC-3 or multichannel output is absent', async () => {
    const caps = await probeDeviceAudioCapabilities();
    expect(caps.atmosSupported).toBe(false);
    expect(caps.maxChannelCount).toBeGreaterThanOrEqual(2);
    expect(caps.atmosReason.toLowerCase()).toContain('unavailable');
  });

  it('detects Dolby Atmos support only when E-AC-3 decodes AND >2 output channels exist', async () => {
    const decodingInfo = vi.fn(async ({ audio }: { audio: { contentType: string } }) => ({
      supported: audio.contentType.includes('ec-3') || audio.contentType.includes('flac'),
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
      this.destination = { maxChannelCount: 6 };
      this.close = vi.fn().mockResolvedValue(undefined);
    });
    vi.stubGlobal('AudioContext', FakeCtx);

    const caps = await probeDeviceAudioCapabilities();
    expect(caps.supportsDolbyAtmosEac3).toBe(true);
    expect(caps.supportsFlac).toBe(true);
    expect(caps.maxChannelCount).toBe(6);
    expect(caps.sampleRate).toBe(48000);
    expect(caps.atmosSupported).toBe(true);
    expect(caps.spatialSummary).toContain('Dolby Atmos');
  });

  it('builds a transparent signal path report', () => {
    const capabilities: DeviceAudioCapabilities = {
      maxChannelCount: 2,
      sampleRate: 48000,
      supportsFlac: true,
      supportsAac: true,
      supportsDolbyAtmosEac3: false,
      atmosSupported: false,
      atmosReason: 'Dolby Atmos (E-AC-3) is unavailable on this output path.',
      spatialSummary: 'Stereo PCM output',
    };

    const report = buildSignalPathReport({
      track: { path: '/music/01.flac', bit_rate: 960 },
      capabilities,
      replayGainMode: 'track',
      acousticPreset: 'Warmth',
      acousticActive: true,
      crossfadeSeconds: 2,
      controllerKind: 'html',
      isLocalOffline: true,
    });

    expect(report.stages).toHaveLength(3);
    expect(report.stages[0]?.note).toContain('offline');
    expect(report.stages[1]?.value).toContain('ReplayGain (track)');
    expect(report.stages[1]?.value).toContain('EQ (Warmth)');
    expect(report.stages[2]?.value).toContain('48.0 kHz');
    expect(report.atmosLabel).toBe('Stereo fallback');
    expect(report.fallbackNote).toContain('unavailable');
  });
});
