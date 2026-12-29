import { read, write } from './storage';

const STORAGE_PREFIX = 'resonance.';

/** One-time migrate aurora.* localStorage keys to resonance.* */
export function migrateLegacyKeys(): void {
  if (typeof localStorage === 'undefined') return;
  const legacy: string[] = [];
  for (let i = 0; i < localStorage.length; i++) {
    const k = localStorage.key(i);
    if (k && k.startsWith('aurora.')) legacy.push(k);
  }
  for (const oldKey of legacy) {
    const newKey = STORAGE_PREFIX + oldKey.slice('aurora.'.length);
    if (localStorage.getItem(newKey) === null) {
      const val = localStorage.getItem(oldKey);
      if (val !== null) localStorage.setItem(newKey, val);
    }
    localStorage.removeItem(oldKey);
  }
}

const PREF_RESTORE_QUEUE = STORAGE_PREFIX + 'restore_queue_on_startup';

export function getRestoreQueueOnStartup(): boolean {
  return read(PREF_RESTORE_QUEUE, (val) => val !== 'false', true);
}

export function setRestoreQueueOnStartup(value: boolean): void {
  write(PREF_RESTORE_QUEUE, String(value));
}

/**
 * Startup update check. Defaults on — the entire check is one request to the
 * pinned GitHub Releases `latest.json`, and the opt-out is persisted here so it
 * survives the relaunch an installed update performs.
 */
const PREF_UPDATE_CHECK = STORAGE_PREFIX + 'update_check_enabled';

export function getUpdateCheckEnabled(): boolean {
  return read(PREF_UPDATE_CHECK, (val) => val !== 'false', true);
}

export function setUpdateCheckEnabled(value: boolean): void {
  write(PREF_UPDATE_CHECK, String(value));
}

const PREF_VOLUME = STORAGE_PREFIX + 'volume';
const DEFAULT_VOLUME = 1;

export function getVolume(): number {
  return read(
    PREF_VOLUME,
    (raw) => {
      const n = Number(raw);
      if (!Number.isFinite(n)) return DEFAULT_VOLUME;
      return Math.max(0, Math.min(1, n));
    },
    DEFAULT_VOLUME,
  );
}

export function setVolumePreference(vol: number): void {
  write(PREF_VOLUME, String(Math.max(0, Math.min(1, vol))));
}

const PREF_PLAYBACK_SPEED = STORAGE_PREFIX + 'playback_speed';
const DEFAULT_SPEED = 1;
export const VALID_SPEEDS = [0.5, 1, 1.5, 2];

export function getPlaybackSpeed(): number {
  return read(
    PREF_PLAYBACK_SPEED,
    (raw) => {
      const n = Number(raw);
      return VALID_SPEEDS.includes(n) ? n : DEFAULT_SPEED;
    },
    DEFAULT_SPEED,
  );
}

export function setPlaybackSpeedPreference(speed: number): void {
  const clamped = VALID_SPEEDS.includes(speed) ? speed : DEFAULT_SPEED;
  write(PREF_PLAYBACK_SPEED, String(clamped));
}

const PREF_WIFI_ONLY_DOWNLOADS = STORAGE_PREFIX + 'wifi_only_downloads';

/**
 * Keep offline downloads off cellular/metered connections. ON by default —
 * only an explicit `'false'` lets downloads run over metered data.
 */
export function getWifiOnlyDownloads(): boolean {
  return read(PREF_WIFI_ONLY_DOWNLOADS, (raw) => raw !== 'false', true);
}

export function setWifiOnlyDownloads(value: boolean): void {
  write(PREF_WIFI_ONLY_DOWNLOADS, String(value));
}

const PREF_SCOBBLE = STORAGE_PREFIX + 'scrobble_enabled';

/**
 * Scrobbling is OFF until the user turns it on (privacy default): plays are
 * never reported to the server — and never leave the machine — without an
 * explicit opt-in. Only a stored `'true'` counts, so a fresh install (and any
 * value we did not write) stays off.
 */
export function getScrobbleEnabled(): boolean {
  return read(PREF_SCOBBLE, (raw) => raw === 'true', false);
}

export function setScrobbleEnabled(value: boolean): void {
  write(PREF_SCOBBLE, String(value));
}

const PREF_VINYL_MODE = STORAGE_PREFIX + 'vinyl_mode';

/**
 * How far the full-player record treatment goes (design contract §11).
 *
 * - `full` — sleeve with the record beside it, turning while you listen.
 * - `simplified` — same composition, but the record never turns: the object
 *   without the motion.
 * - `off` — plain album artwork, no record at all.
 *
 * Three states, three visibly different outcomes: the record turns / the
 * record sits still / there is no record. `simplified` and `off` are not
 * near-duplicates because `.vinyl-sleeve` is only a sized wrapper — sleeve
 * minus disc is pixel-identical to the plain `Artwork` — so the middle
 * option has to differ by motion to differ at all.
 */
export const VALID_VINYL_MODES = ['full', 'simplified', 'off'] as const;
export type VinylMode = (typeof VALID_VINYL_MODES)[number];

/**
 * Vinyl sleeve treatment on the full player (ticket 26; default revised by
 * ticket 42).
 *
 * The record is Resonance's signature object (design contract §11: "the
 * catalog is dry; the record is the only thing that gets to be physical"),
 * so it is the *default* experience. The brief asks for "a user setting to
 * disable or simplify the treatment" — a control that hides a feature
 * nobody has ever seen is not a setting, hence the flip from opt-in to
 * opt-out, and hence three options rather than a checkbox.
 *
 * Values this module used to write (`'true'` / `'false'`) still resolve, so
 * an existing install keeps its choice across the upgrade. Anything else we
 * did not write degrades to `full` — the default — rather than to an
 * unlabelled state.
 */
export const DEFAULT_VINYL_MODE: VinylMode = 'full';

export function getVinylMode(): VinylMode {
  return read(
    PREF_VINYL_MODE,
    (raw) => {
      // Pre-ticket-42 storage held `String(boolean)`.
      if (raw === 'false') return 'off';
      if (raw === 'true') return 'full';
      return raw === 'simplified' || raw === 'off' ? raw : DEFAULT_VINYL_MODE;
    },
    DEFAULT_VINYL_MODE,
  );
}

export function setVinylMode(value: VinylMode): void {
  write(PREF_VINYL_MODE, value);
}

/**
 * Accent preset (DESIGN.md §9.1). Storage only — the palette, the derived
 * foreground and the ratchet live in `accent.ts`; this module just remembers
 * which id was chosen, like every other preference here.
 */
export const VALID_ACCENTS = ['amber', 'coral', 'teal'] as const;
export type AccentId = (typeof VALID_ACCENTS)[number];

/** Amber is the shipped colour; the default is not a placeholder. */
export const DEFAULT_ACCENT_ID: AccentId = 'amber';

export function getAccentId(): AccentId {
  return read(
    STORAGE_PREFIX + 'accent',
    (raw) =>
      (VALID_ACCENTS as readonly string[]).includes(raw) ? (raw as AccentId) : DEFAULT_ACCENT_ID,
    DEFAULT_ACCENT_ID,
  );
}

export function setAccentId(value: AccentId): void {
  const clamped = (VALID_ACCENTS as readonly string[]).includes(value) ? value : DEFAULT_ACCENT_ID;
  write(STORAGE_PREFIX + 'accent', clamped);
}

/**
 * Which named rotation token the full-player record uses (DESIGN.md §9.2).
 *
 * `slow` is the default and is the value that ships today (`6s linear`), so the
 * default experience does not move. The vocabulary exists because the reference
 * treats rotation as a *set of speeds* rather than one loop, and the eccentric
 * `wobble` is the off-centre variant.
 *
 * It is a preference rather than a state derived from playback on purpose: the
 * app has no per-frame signal (buffering, seeking) for which a *different*
 * speed would mean something distinct, and inventing a state machine over
 * signals we do not have would be motion for its own sake — §6's rule that any
 * second animation must justify itself.
 */
export const VALID_VINYL_MOTIONS = ['slow', 'fast', 'wobble'] as const;
export type VinylMotion = (typeof VALID_VINYL_MOTIONS)[number];

export const DEFAULT_VINYL_MOTION: VinylMotion = 'slow';

export function getVinylMotion(): VinylMotion {
  return read(
    STORAGE_PREFIX + 'vinyl_motion',
    (raw) =>
      (VALID_VINYL_MOTIONS as readonly string[]).includes(raw)
        ? (raw as VinylMotion)
        : DEFAULT_VINYL_MOTION,
    DEFAULT_VINYL_MOTION,
  );
}

export function setVinylMotion(value: VinylMotion): void {
  const clamped = (VALID_VINYL_MOTIONS as readonly string[]).includes(value)
    ? value
    : DEFAULT_VINYL_MOTION;
  write(STORAGE_PREFIX + 'vinyl_motion', clamped);
}

/** Subsonic maxBitRate kbps. 0 = original (no param). */
export const VALID_BITRATES = [0, 128, 192, 256, 320] as const;
export type MaxBitRate = (typeof VALID_BITRATES)[number];

/** Preferred server-side transcode codec when streaming capped or fallback audio. */
export const VALID_TRANSCODE_FORMATS = ['mp3', 'opus'] as const;
export type TranscodeFormat = (typeof VALID_TRANSCODE_FORMATS)[number];
export const DEFAULT_TRANSCODE_FORMAT: TranscodeFormat = 'mp3';
const PREF_TRANSCODE_FORMAT = STORAGE_PREFIX + 'transcode_format';
const PREF_MAX_BITRATE = STORAGE_PREFIX + 'max_bitrate';
const PREF_WIFI_MAX_BITRATE = STORAGE_PREFIX + 'wifi_max_bitrate';
const PREF_METERED_MAX_BITRATE = STORAGE_PREFIX + 'metered_max_bitrate';
export const DEFAULT_METERED_MAX_BITRATE: MaxBitRate = 192;

function parseValidBitRate(raw: string, fallback: MaxBitRate): MaxBitRate {
  const n = Number(raw);
  if (!Number.isFinite(n)) return fallback;
  return (VALID_BITRATES as readonly number[]).includes(n) ? (n as MaxBitRate) : fallback;
}

export function getMaxBitRate(): MaxBitRate {
  return read(PREF_MAX_BITRATE, (raw) => parseValidBitRate(raw, 0), 0);
}

export function setMaxBitRate(value: MaxBitRate): void {
  const clamped = (VALID_BITRATES as readonly number[]).includes(value) ? value : 0;
  write(PREF_MAX_BITRATE, String(clamped));
  write(PREF_WIFI_MAX_BITRATE, String(clamped));
}

export function getWifiMaxBitRate(): MaxBitRate {
  return read(PREF_WIFI_MAX_BITRATE, (raw) => parseValidBitRate(raw, 0), getMaxBitRate());
}

export function setWifiMaxBitRate(value: MaxBitRate): void {
  setMaxBitRate(value);
}

export function getMeteredMaxBitRate(): MaxBitRate {
  return read(
    PREF_METERED_MAX_BITRATE,
    (raw) => parseValidBitRate(raw, DEFAULT_METERED_MAX_BITRATE),
    DEFAULT_METERED_MAX_BITRATE,
  );
}

export function setMeteredMaxBitRate(value: MaxBitRate): void {
  const clamped = (VALID_BITRATES as readonly number[]).includes(value)
    ? value
    : DEFAULT_METERED_MAX_BITRATE;
  write(PREF_METERED_MAX_BITRATE, String(clamped));
}

export function getTranscodeFormat(): TranscodeFormat {
  return read(
    PREF_TRANSCODE_FORMAT,
    (raw) =>
      (VALID_TRANSCODE_FORMATS as readonly string[]).includes(raw)
        ? (raw as TranscodeFormat)
        : DEFAULT_TRANSCODE_FORMAT,
    DEFAULT_TRANSCODE_FORMAT,
  );
}

export function setTranscodeFormat(value: TranscodeFormat): void {
  const clamped = (VALID_TRANSCODE_FORMATS as readonly string[]).includes(value)
    ? value
    : DEFAULT_TRANSCODE_FORMAT;
  write(PREF_TRANSCODE_FORMAT, clamped);
}

/** Crossfade duration in seconds. 0 = off. */
export const VALID_CROSSFADE_SECONDS = [0, 2, 5, 10] as const;
export type CrossfadeSeconds = (typeof VALID_CROSSFADE_SECONDS)[number];

/**
 * Fresh installs crossfade at 2s rather than butting tracks together with a
 * hard cut (there is no gapless engine yet, so "off" is a click, not silence).
 * An explicitly stored 0 is still honoured — the default only applies when
 * the preference was never written or holds junk.
 */
export const DEFAULT_CROSSFADE_SECONDS: CrossfadeSeconds = 2;

export function getCrossfadeSeconds(): CrossfadeSeconds {
  return read(
    STORAGE_PREFIX + 'crossfade_seconds',
    (raw) => {
      const n = Number(raw);
      if (!Number.isFinite(n)) return DEFAULT_CROSSFADE_SECONDS;
      return (VALID_CROSSFADE_SECONDS as readonly number[]).includes(n)
        ? (n as CrossfadeSeconds)
        : DEFAULT_CROSSFADE_SECONDS;
    },
    DEFAULT_CROSSFADE_SECONDS,
  );
}

export function setCrossfadeSeconds(value: CrossfadeSeconds): void {
  const clamped = (VALID_CROSSFADE_SECONDS as readonly number[]).includes(value)
    ? value
    : DEFAULT_CROSSFADE_SECONDS;
  write(STORAGE_PREFIX + 'crossfade_seconds', String(clamped));
}

/** ReplayGain source mode. */
export const VALID_REPLAYGAIN_MODES = ['off', 'track', 'album'] as const;
export type ReplayGainMode = (typeof VALID_REPLAYGAIN_MODES)[number];

const PREF_REQUIRE_HTTPS = STORAGE_PREFIX + 'require_https';

/**
 * Require HTTPS for public hosts. Default ON (privacy default): a public
 * server reached over `http://` is refused at login, because the sign-in key
 * and every library request would cross the internet unencrypted.
 *
 * Turning this OFF (Settings → Security) does not disable the rest of the
 * cleartext policy — loopback/LAN hosts are governed by their own persisted
 * per-server acknowledgement, and a public HTTP server still warns before
 * every login. The indicator in the shell keeps showing while the connection
 * is cleartext either way.
 */
export function getRequireHttps(): boolean {
  return read(PREF_REQUIRE_HTTPS, (raw) => raw !== 'false', true);
}

export function setRequireHttps(value: boolean): void {
  write(PREF_REQUIRE_HTTPS, String(value));
}

const PREF_REDUCE_TRANSPARENCY = STORAGE_PREFIX + 'reduce_transparency';

/**
 * ADR-0008 — the glass tier is **on by default**; this is the opt-out.
 *
 * "Reduce transparency" forces every glass overlay to its opaque fallback
 * (`.glass` / `.glass-strong` → `--glass-bg-solid`) and drops the
 * `backdrop-filter`. Only an explicit `'true'` turns it on, so a fresh install
 * — and any value we did not write — keeps the treatment.
 *
 * The OS-level `prefers-reduced-transparency: reduce` is honoured in CSS
 * independent of this setting; the two are additive, not alternatives.
 */
export function getReduceTransparency(): boolean {
  return read(PREF_REDUCE_TRANSPARENCY, (raw) => raw === 'true', false);
}

export function setReduceTransparency(value: boolean): void {
  write(PREF_REDUCE_TRANSPARENCY, String(value));
}

/**
 * Reflect the preference onto `<html data-transparency>` so the CSS opt-out
 * (and nothing else) decides. Called on mount and whenever the setting
 * changes — idempotent by design, so calling it twice is free.
 *
 * Guarded on `document` because the settings page is reachable during SSR.
 */
export function applyTransparencyPreference(): void {
  if (typeof document === 'undefined') return;
  document.documentElement.dataset.transparency = getReduceTransparency() ? 'reduced' : 'full';
}

export function getReplayGainMode(): ReplayGainMode {
  return read(
    STORAGE_PREFIX + 'replaygain_mode',
    (raw) =>
      (VALID_REPLAYGAIN_MODES as readonly string[]).includes(raw)
        ? (raw as ReplayGainMode)
        : 'track',
    'track',
  );
}

export function setReplayGainMode(mode: ReplayGainMode): void {
  const clamped = (VALID_REPLAYGAIN_MODES as readonly string[]).includes(mode) ? mode : 'track';
  write(STORAGE_PREFIX + 'replaygain_mode', clamped);
}

const PREF_ORIENTATION_SEEN = STORAGE_PREFIX + 'orientation_seen';

/**
 * The post-connect orientation card (ticket 33) is a once-per-install thing:
 * written the moment it is first shown, so a reload, revisit, or tab switch
 * never repeats it. Only an explicit `'true'` counts — a fresh install (and
 * SSR, which has no storage) starts unset.
 */
export function getOrientationSeen(): boolean {
  return read(PREF_ORIENTATION_SEEN, (raw) => raw === 'true', false);
}

export function markOrientationSeen(): void {
  write(PREF_ORIENTATION_SEEN, 'true');
}

/**
 * Ticket 35 — rating capability, persisted per server.
 *
 * `set_rating` answers `source: 'unsupported'` on a server that does not
 * implement Subsonic `setRating`. Nothing is written locally then, so the
 * control is hidden rather than shown-but-broken — and the answer is cached
 * here (not re-probed) so the stars never flash before disappearing on the
 * next page. Keyed by server URL: the endpoint is a property of the server,
 * not of the account that happens to be signed in. `'wipe all data'` clears
 * it with the rest of localStorage; a server that later gains the endpoint
 * therefore needs a wipe (or a manual key drop) to re-enable the control —
 * a deliberate ceiling: re-probing on every page load would cost one extra
 * round trip per view to serve a capability that essentially never changes.
 */
const ratingUnsupportedKey = (serverUrl: string | null): string =>
  `${STORAGE_PREFIX}rating_unsupported.${serverUrl ?? ''}`;

/** True once this server has told us it cannot store ratings. */
export function isRatingUnsupported(serverUrl: string | null): boolean {
  return read(ratingUnsupportedKey(serverUrl), (raw) => raw === 'true', false);
}

/** Remember a `source: 'unsupported'` answer for the active server. */
export function markRatingUnsupported(serverUrl: string | null): void {
  write(ratingUnsupportedKey(serverUrl), 'true');
}

const PREF_LRCLIB_ENABLED = STORAGE_PREFIX + 'lrclib_enabled';

/**
 * External lyrics fallback (LRCLIB) is OFF by default: track metadata
 * (title, artist, album, duration) is never sent to lrclib.net without explicit opt-in.
 */
export function getLrclibEnabled(): boolean {
  return read(PREF_LRCLIB_ENABLED, (raw) => raw === 'true', false);
}

export function setLrclibEnabled(value: boolean): void {
  write(PREF_LRCLIB_ENABLED, String(value));
}

export const VALID_SLEEP_MINUTES = [15, 30, 45, 60] as const;
export type SleepMinutes = (typeof VALID_SLEEP_MINUTES)[number];
export const DEFAULT_SLEEP_MINUTES: SleepMinutes = 30;
const PREF_DEFAULT_SLEEP_MINUTES = STORAGE_PREFIX + 'default_sleep_minutes';

export function getDefaultSleepMinutes(): SleepMinutes {
  return read(
    PREF_DEFAULT_SLEEP_MINUTES,
    (raw) => {
      const n = Number(raw);
      return (VALID_SLEEP_MINUTES as readonly number[]).includes(n)
        ? (n as SleepMinutes)
        : DEFAULT_SLEEP_MINUTES;
    },
    DEFAULT_SLEEP_MINUTES,
  );
}

export function setDefaultSleepMinutes(value: SleepMinutes): void {
  const clamped = (VALID_SLEEP_MINUTES as readonly number[]).includes(value)
    ? value
    : DEFAULT_SLEEP_MINUTES;
  write(PREF_DEFAULT_SLEEP_MINUTES, String(clamped));
}

const PREF_AUTO_BITRATE = STORAGE_PREFIX + 'auto_bitrate';

/**
 * Network-aware streaming bitrate. When enabled, adjusts transcode ceiling on
 * slow cellular links (`2g`/`3g` or Save-Data) and uses Original on fast links.
 */
export function getAutoBitrateEnabled(): boolean {
  return read(PREF_AUTO_BITRATE, (raw) => raw === 'true', false);
}

export function setAutoBitrateEnabled(value: boolean): void {
  write(PREF_AUTO_BITRATE, String(value));
}

export interface NetworkConnectionLike {
  type?: string;
  effectiveType?: string;
  saveData?: boolean;
}

function getNetworkConnection(): NetworkConnectionLike | undefined {
  if (typeof navigator === 'undefined') return undefined;
  return (navigator as Navigator & { connection?: NetworkConnectionLike }).connection;
}

export function isMeteredConnection(): boolean {
  const conn = getNetworkConnection();
  if (!conn) return false;
  if (conn.saveData === true) return true;
  if (conn.type === 'cellular') return true;
  return (
    conn.effectiveType === 'slow-2g' || conn.effectiveType === '2g' || conn.effectiveType === '3g'
  );
}

export function resolveEffectiveMaxBitRate(): MaxBitRate {
  const wifi = getWifiMaxBitRate();
  if (!getAutoBitrateEnabled()) return wifi;
  const conn = getNetworkConnection();
  if (!conn) return wifi;
  if (conn.saveData) return 128;
  const metered = getMeteredMaxBitRate();
  switch (conn.effectiveType) {
    case 'slow-2g':
    case '2g':
      return 128;
    case '3g':
      return metered === 0 || metered > 192 ? 192 : metered;
    case '4g':
      return conn.type === 'cellular' ? metered : wifi;
    default:
      return conn.type === 'cellular' ? metered : wifi;
  }
}

const PREF_AUTOPLAY = STORAGE_PREFIX + 'autoplay_similar';

/** Automatically queue similar tracks when reaching the end of the queue. */
export function getAutoplayEnabled(): boolean {
  return read(PREF_AUTOPLAY, (raw) => raw !== 'false', true);
}

export function setAutoplayEnabled(value: boolean): void {
  write(PREF_AUTOPLAY, String(value));
}

export interface SavedPlaybackPosition {
  trackId: string;
  positionSeconds: number;
  updatedAt: number;
}

function resumePosKey(serverKey: string | null | undefined): string {
  return `${STORAGE_PREFIX}resume_pos.${serverKey ?? 'default'}`;
}

export function getSavedPlaybackPosition(
  serverKey: string | null | undefined,
): SavedPlaybackPosition | null {
  return read(
    resumePosKey(serverKey),
    (raw) => {
      const parsed = JSON.parse(raw) as Partial<SavedPlaybackPosition>;
      if (
        typeof parsed.trackId !== 'string' ||
        !parsed.trackId ||
        typeof parsed.positionSeconds !== 'number' ||
        !Number.isFinite(parsed.positionSeconds) ||
        parsed.positionSeconds <= 0
      ) {
        return null;
      }
      return {
        trackId: parsed.trackId,
        positionSeconds: parsed.positionSeconds,
        updatedAt: typeof parsed.updatedAt === 'number' ? parsed.updatedAt : Date.now(),
      };
    },
    null,
  );
}

export function setSavedPlaybackPosition(
  serverKey: string | null | undefined,
  trackId: string,
  positionSeconds: number,
): void {
  if (!trackId) return;
  if (!Number.isFinite(positionSeconds) || positionSeconds <= 0) {
    clearSavedPlaybackPosition(serverKey);
    return;
  }
  write(
    resumePosKey(serverKey),
    JSON.stringify({
      trackId,
      positionSeconds: Math.round(positionSeconds * 10) / 10,
      updatedAt: Date.now(),
    }),
  );
}

export function clearSavedPlaybackPosition(serverKey: string | null | undefined): void {
  write(resumePosKey(serverKey), null);
}

function lyricsOffsetKey(trackId: string): string {
  return `${STORAGE_PREFIX}lyrics_offset.${trackId}`;
}

export function getTrackLyricsOffsetMs(trackId: string | null | undefined): number {
  if (!trackId) return 0;
  return read(
    lyricsOffsetKey(trackId),
    (raw) => {
      const n = Number(raw);
      if (!Number.isFinite(n)) return 0;
      return Math.max(-5000, Math.min(5000, Math.round(n)));
    },
    0,
  );
}

export function setTrackLyricsOffsetMs(trackId: string | null | undefined, offsetMs: number): void {
  if (!trackId) return;
  const clamped = Number.isFinite(offsetMs)
    ? Math.max(-5000, Math.min(5000, Math.round(offsetMs)))
    : 0;
  write(lyricsOffsetKey(trackId), clamped === 0 ? null : String(clamped));
}

export const VALID_BUFFER_PROFILES = ['standard', 'high_stability'] as const;
export type BufferProfileMode = (typeof VALID_BUFFER_PROFILES)[number];
export const DEFAULT_BUFFER_PROFILE: BufferProfileMode = 'standard';

const PREF_BUFFER_PROFILE = STORAGE_PREFIX + 'buffer_profile';

export function getBufferProfilePreference(): BufferProfileMode {
  return read(
    PREF_BUFFER_PROFILE,
    (raw) => (raw === 'high_stability' ? 'high_stability' : DEFAULT_BUFFER_PROFILE),
    DEFAULT_BUFFER_PROFILE,
  );
}

export function setBufferProfilePreference(profile: BufferProfileMode): void {
  write(PREF_BUFFER_PROFILE, profile);
}
