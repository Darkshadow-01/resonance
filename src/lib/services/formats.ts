/**
 * The single source of truth for "what this build can actually play".
 *
 * The native engine's codec support (ADR-0005: `symphonia` 0.5.5 with
 * `all-codecs`/`all-formats`) is a fact about the binary. Marketing copy, the
 * capability badge list, and the playback fallback all need that fact, and the
 * failure mode of letting them drift is exactly the bug this module exists to
 * prevent: the landing page advertised **Opus**, and the engine has no Opus
 * decoder — so a track in an Opus library died with "This format isn't
 * supported" after the copy had promised otherwise.
 *
 * The fix is structural, not editorial:
 *   * `ENGINE_DECODED_FORMATS` states what the engine decodes.
 *   * Advertised formats are typed as `EngineFormat`, so TypeScript rejects any
 *     label for a codec the engine does not claim — advertising Opus is now a
 *     type error, not a review miss.
 *   * `formats.test.ts` pins both the membership and the Opus exclusion, and
 *     cross-checks this list against the engine's **own declaration**: it reads
 *     `DECODED_FORMATS` out of `src-tauri/src/audio/decode.rs` — where the codec
 *     fact is owned, next to the decoder — and fails if the two lists differ.
 *     Without that read the "cross-check" would compare the list to itself.
 *
 * `ENGINE_DECODED_FORMATS` is a *mirror*, and the only reason it is not the
 * single definition is that the marketing copy renders before any engine call
 * exists. Edit it in lockstep with the Rust constant, or the guard fails.
 *
 * Opus is deliberately absent: symphonia has no Opus decoder in the pinned
 * version, and a Navidrome `format=opus` transcode is therefore unplayable by
 * this engine. A track stored as Opus is still playable — through the server
 * transcode fallback (`stream://…?transcode=1` → `format=mp3`), which is why
 * the app can read such a library without advertising Opus as a native format.
 */
export const ENGINE_DECODED_FORMATS = [
  'flac',
  'alac',
  'mp3',
  'aac',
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
  vorbis: 'Ogg Vorbis',
  wav: 'WAV',
  aiff: 'AIFF',
  pcm: 'PCM',
  adpcm: 'ADPCM',
};

/**
 * Formats the product advertises, in display order.
 *
 * Typed as `EngineFormat[]` on purpose: a label for a codec the engine does not
 * decode cannot be added without the compiler refusing it. This is the guard
 * that would have caught the Opus claim.
 */
const ADVERTISED: readonly EngineFormat[] = ['flac', 'alac', 'aac', 'mp3', 'wav', 'aiff', 'vorbis'];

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
