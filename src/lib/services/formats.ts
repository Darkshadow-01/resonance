/**
 * The single source of truth for "what this build can actually play".
 *
 * `ENGINE_DECODED_FORMATS` mirrors `DECODED_FORMATS` in
 * `src-tauri/core/src/audio/decode.rs` (Symphonia codecs + pure-Rust
 * `resonance-opus-decoder` per ADR-0013). `formats.test.ts` parses
 * `decode.rs` directly and fails if the two lists ever drift.
 *
 * Unsupported containers/codecs (such as E-AC-3 Atmos, DSD, or multichannel >2ch
 * Opus) still play smoothly through the server transcode fallback.
 */
export const ENGINE_DECODED_FORMATS = [
  'flac',
  'alac',
  'mp3',
  'aac',
  'opus',
  'vorbis',
  'wav',
  'aiff',
  'pcm',
  'adpcm',
] as const;

export type EngineFormat = (typeof ENGINE_DECODED_FORMATS)[number];

/** Display label per codec. Only formats we advertise need an entry. */
const FORMAT_LABELS: Record<EngineFormat, string> = {
  flac: 'FLAC',
  alac: 'ALAC',
  mp3: 'MP3',
  aac: 'AAC',
  opus: 'Opus',
  vorbis: 'Ogg Vorbis',
  wav: 'WAV',
  aiff: 'AIFF',
  pcm: 'PCM',
  adpcm: 'ADPCM',
};

/**
 * Formats the product advertises, in display order.
 */
const ADVERTISED: readonly EngineFormat[] = [
  'flac',
  'alac',
  'aac',
  'opus',
  'mp3',
  'wav',
  'aiff',
  'vorbis',
];

/** The advertised codecs as codec ids (typed subset of the engine's set). */
export const ADVERTISED_CODECS: readonly EngineFormat[] = ADVERTISED;

/** Advertised format labels, e.g. `['FLAC', 'ALAC', 'AAC', …]`. */
export const ADVERTISED_FORMATS: readonly string[] = ADVERTISED.map((f) => FORMAT_LABELS[f]);

/** `FLAC · ALAC · AAC · MP3` — the badge/bullet form. */
export function formatBadges(): string {
  return ADVERTISED_FORMATS.join(' · ');
}

/** `FLAC, ALAC, AAC, MP3, WAV, AIFF or Ogg Vorbis` — the prose form. */
export function formatProse(): string {
  const labels = ADVERTISED_FORMATS;
  const last = labels[labels.length - 1];
  if (last === undefined) return '';
  if (labels.length === 1) return last;
  return `${labels.slice(0, -1).join(', ')} or ${last}`;
}

/** True when the engine claims native decode support for a codec. */
export function isEngineDecodedFormat(format: string): format is EngineFormat {
  return (ENGINE_DECODED_FORMATS as readonly string[]).includes(format);
}
