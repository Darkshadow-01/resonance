import { toast } from '$lib/stores/toast.svelte';
import { sanitizeErrorMessage } from '$lib/utils/redact';

/**
 * Ticket 23 (frontend half) — global error handlers + a local ring buffer of
 * sanitized failure messages.
 *
 * `installGlobalErrorHandlers()` wires `unhandledrejection` and `error` onto
 * `window` exactly once. Every caught value passes through
 * `sanitizeErrorMessage` (the redaction choke point from `redact.ts`) BEFORE
 * it reaches either sink: the toast the user sees and the ring buffer that
 * ticket 40's diagnostics read. Nothing leaves the process — no network
 * egress, no telemetry.
 *
 * The Rust panic hook (same ticket, `src-tauri`) is the backend half; this
 * module covers only the webview side.
 */

/** Which DOM event carried the failure — mirrors the listener it came from. */
export type ErrorLogKind = 'unhandledrejection' | 'error';

export interface ErrorLogEntry {
  /** Epoch ms when the handler ran. */
  time: number;
  kind: ErrorLogKind;
  /** Sanitized (redacted) message — raw error text never lands here. */
  message: string;
}

/** Ring capacity: a session's worth of crash context, bounded forever. */
const MAX_ENTRIES = 50;

const entries: ErrorLogEntry[] = [];

/**
 * The last {@link MAX_ENTRIES} entries, oldest first. Returns a copy so
 * consumers (ticket 40 diagnostics) can read but not corrupt the ring.
 */
export function getErrorLog(): ErrorLogEntry[] {
  return entries.map((e) => ({ ...e }));
}

function record(kind: ErrorLogKind, message: string) {
  entries.push({ time: Date.now(), kind, message });
  if (entries.length > MAX_ENTRIES) entries.splice(0, entries.length - MAX_ENTRIES);
}

/** Sanitize once, then fan out to the toast and the ring buffer. */
function report(kind: ErrorLogKind, raw: unknown, fallback: string) {
  const message = sanitizeErrorMessage(raw, fallback);
  record(kind, message);
  toast.showToast({ type: 'error', title: 'Something went wrong', message });
}

function onUnhandledRejection(e: PromiseRejectionEvent) {
  report('unhandledrejection', e.reason, 'Unhandled promise rejection');
}

function onError(e: ErrorEvent) {
  // `error` is the thrown value when the runtime provides one; `message`
  // covers parse/script-load errors where the DOM hands us no Error object.
  report('error', e.error ?? e.message, 'Unexpected error');
}

let installed = false;

/**
 * Install both global handlers. Idempotent (module-level flag; no `window`
 * during SSR): repeat calls and layout remounts register nothing.
 *
 * The handlers are deliberately NEVER removed — they guard the whole session,
 * and the root layout only unmounts under HMR, which re-runs this module
 * import anyway. Never-teardown is the tested contract.
 *
 * @returns true only when THIS call performed the installation.
 */
export function installGlobalErrorHandlers(): boolean {
  if (installed || typeof window === 'undefined') return false;
  installed = true;
  window.addEventListener('unhandledrejection', onUnhandledRejection);
  window.addEventListener('error', onError);
  return true;
}
