import { invoke } from '@tauri-apps/api/core';
import { sanitizeErrorMessage } from '$lib/utils/redact';

/**
 * Playback failure classification.
 *
 * **The rule is the core's** — which cause a failure is, what to do about it,
 * and the fixed wording the listener is told. It used to live here, in the
 * view layer; the webview now asks, exactly as it asks for the library and
 * for the queue.
 *
 * What is left here is the *shape*: the core's causes, and the client that
 * asks about a failure.
 */

/** Why a playback failed. */
export type PlaybackCause =
  /** The server is gone — do not skip, do not lose the queue. */
  | 'unreachable'
  /** The track itself is not servable. */
  | 'missing'
  /** The credentials were rejected — the user must sign in again. */
  | 'reauth'
  /** Authenticated, but not allowed. */
  | 'permission'
  /** The bytes cannot be played. */
  | 'unsupported'
  /** A dropped connection or a timeout. */
  | 'transient'
  /** Nothing more specific could be determined. */
  | 'unknown';

/** What the player does about a failure. */
export type PlaybackAction =
  /** Try the same track again, once. */
  | 'retry'
  /** Try the same track again as a server transcode, once. */
  | 'retry_as_transcode'
  /** Keep the queue where it is: the server is gone. */
  | 'hold'
  /** The track cannot be played: mark it skipped and move on. */
  | 'skip';

/** The decision about one failure. */
export interface PlaybackDecision {
  cause: PlaybackCause;
  action: PlaybackAction;
  /** The fixed copy for the cause — never the failure's own text. */
  copy: string;
}

/**
 * A failure, as the core reads it: the structured shape the core's own errors
 * cross the wire as, or a bare message.
 */
export type PlaybackFailure = { type: string; message: string } | string;

/**
 * The failure as the webview saw it, in the shape the core reads.
 *
 * The message goes through the redaction choke point first: a failure can
 * carry a token in its text, and the text is about to cross the IPC boundary.
 */
export function toPlaybackFailure(raw: unknown): PlaybackFailure {
  if (typeof raw === 'string') return raw;
  if (typeof raw === 'object' && raw !== null) {
    const candidate = raw as { type?: unknown; message?: unknown };
    if (typeof candidate.type === 'string') {
      return {
        type: candidate.type,
        message:
          typeof candidate.message === 'string' ? sanitizeErrorMessage(candidate.message, '') : '',
      };
    }
    if (typeof candidate.message === 'string') {
      return sanitizeErrorMessage(candidate.message, '');
    }
  }
  return sanitizeErrorMessage(raw, '');
}

/**
 * Whether the machine has no network.
 *
 * Only the webview can know: the core is not the browser, and `navigator`
 * is the browser's own report of what it can reach.
 */
export function isOffline(): boolean {
  return typeof navigator !== 'undefined' && navigator.onLine === false;
}

/**
 * Decide what to do about a failure.
 *
 * `offline` is the machine's view of the network — only the webview knows
 * it. `retried` and `transcoded` say what has already been tried for this
 * track, so a retryable cause retries **once**.
 */
export async function classifyPlaybackFailure(
  raw: unknown,
  offline: boolean,
  retried: boolean,
  transcoded: boolean,
): Promise<PlaybackDecision> {
  return await invoke<PlaybackDecision>('classify_playback_failure', {
    failure: toPlaybackFailure(raw),
    offline,
    retried,
    transcoded,
  });
}
