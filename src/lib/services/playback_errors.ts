import { sanitizeErrorMessage } from '$lib/utils/redact';

/**
 * Ticket 19 — playback error classification.
 *
 * Every playback failure (media element errors, native setSrc failures, IPC
 * rejections) funnels through {@link classifyPlaybackError} so the user sees
 * a *cause* with fixed copy instead of whatever string the failure carried.
 * Raw backend/plugin text never reaches a toast: the output is always a key
 * from {@link PLAYBACK_COPY}, and the original is only ever logged through
 * the redaction choke point.
 */
export type PlaybackCause =
  /** Server gone (offline or connection refused) — don't skip, don't lose the queue. */
  | 'unreachable'
  /** The track itself isn't servable (404 / not found) — skip it. */
  | 'missing'
  /** Credentials rejected — the user must sign in again; never retry. */
  | 'reauth'
  /** Authenticated but not allowed (403 / permission / trial over) — never retry. */
  | 'permission'
  /** The bytes can't be played (decode / unsupported container) — never retry. */
  | 'unsupported'
  /** Dropped connection or timeout — ONE automatic retry, then skip. */
  | 'transient'
  /** Nothing more specific could be determined — one retry, generic copy. */
  | 'unknown';

/**
 * Fixed, per-cause copy. Chosen by cause, never derived from the error's own
 * text — a server string (attacker-controllable over plain HTTP/MITM) must
 * not reach a user-facing surface. Guarded by raw-error-audit.test.ts.
 */
export const PLAYBACK_COPY: Record<PlaybackCause, string> = {
  unreachable: 'Server unreachable — will retry when online',
  missing: 'Track unavailable on server',
  reauth: 'Sign-in expired — sign in again',
  permission: 'Not allowed on this server',
  unsupported: "This format isn't supported",
  transient: 'Network hiccup — skipped for now',
  unknown: 'Could not play this track',
};

/**
 * Whether a second attempt can plausibly succeed. Retrying something
 * deterministic (missing file, bad codec, rejected credentials) just delays
 * the skip and doubles the noise, so only causes whose next attempt can
 * differ retry — once (the player's `_errorRetried` flag).
 */
export const RETRYABLE: Record<PlaybackCause, boolean> = {
  unreachable: true,
  transient: true,
  unknown: true,
  missing: false,
  reauth: false,
  permission: false,
  unsupported: false,
};

/** Structured `AppError` as it crosses the IPC boundary: `{ type, message }`. */
function errorType(raw: unknown): string | null {
  if (typeof raw === 'object' && raw !== null && 'type' in raw) {
    const type = (raw as { type: unknown }).type;
    if (typeof type === 'string') return type;
  }
  return null;
}

function isOffline(): boolean {
  return typeof navigator !== 'undefined' && navigator.onLine === false;
}

/**
 * Map one failure to its cause.
 *
 * Recognition order:
 *   1. Structured `AppError.type === 'Authentication'` (best signal, no text).
 *   2. Media element codes — decode (3) is deterministic; source-not-
 *      supported (4) was already refined at the source: HtmlAudioController
 *      probes the stream URL first and only lets a code 4 through when an
 *      HTTP answer actually arrived (probeStreamReachability). A network
 *      media error is offline-aware (code 2 while offline ⇒ unreachable).
 *   3. Offline — any other failure while the machine has no network is
 *      unreachable, whatever text it carried.
 *   4. Fixed client-authored strings only: `check_status` rewrites every
 *      Subsonic failure into `"<action> failed: <fixed msg>"`, `AppError`
 *      Display is `"<Type> error: <msg>"`, and reqwest mapping produces
 *      "Connection failed" / "Request timed out" / "HTTP <status>".
 *   5. `unknown` — an unrecognised error must never make a confident claim.
 */
export function classifyPlaybackError(raw: unknown): PlaybackCause {
  if (errorType(raw) === 'Authentication') return 'reauth';
  // The native engine (19f-d) names the stage structurally instead of relying on
  // its text. A `Playback` failure is a format this build cannot decode or two it
  // cannot join — deterministic, so retrying only delays the skip. `Network` is
  // deliberately *not* matched here: it says where it failed, not whether another
  // attempt could differ, which is the same reason a bare "Network error: …" is
  // left to the rules below.
  if (errorType(raw) === 'Playback') return 'unsupported';

  const text = sanitizeErrorMessage(raw, '');

  // Digit optional: a bare "Media error" (no code surfaced) still came from
  // the media element — transient, handled by the switch's default arm.
  const media = /Media error(?: (\d))?/.exec(text);
  if (media) {
    switch (media[1]) {
      case '3': // MEDIA_ERR_DECODE
      case '4': // MEDIA_ERR_SRC_NOT_SUPPORTED
        return 'unsupported';
      case '2': // MEDIA_ERR_NETWORK
        return isOffline() ? 'unreachable' : 'transient';
      default: // MEDIA_ERR_ABORTED / bare "Media error"
        return 'transient';
    }
  }

  if (isOffline()) return 'unreachable';

  if (
    /Authentication error/i.test(text) ||
    /wrong username or password/i.test(text) ||
    /token authentication/i.test(text) ||
    /HTTP 401\b/.test(text)
  ) {
    return 'reauth';
  }
  if (/not authorized/i.test(text) || /HTTP 403\b/.test(text) || /trial period/i.test(text)) {
    return 'permission';
  }
  if (/was not found/i.test(text) || /\bnot found\b/i.test(text) || /HTTP 404\b/.test(text)) {
    return 'missing';
  }
  if (/timed? ?out\b|\btimeout\b/i.test(text)) return 'transient';
  // Bare "Network error: …" is deliberately NOT matched — without a more
  // specific inner cause it says nothing about recoverability.
  // Fixed client-authored string from HtmlAudioController.onError: the stream
  // URL answered nothing at all (probeStreamReachability) — an outage, not a
  // format. Retryable, and the queue holds like any other outage.
  if (/stream unreachable/i.test(text)) return 'unreachable';
  if (/connection failed|could not connect|econnrefused/i.test(text)) return 'unreachable';
  if (/unsupported (?:codec|format)|codec/i.test(text)) return 'unsupported';

  return 'unknown';
}
