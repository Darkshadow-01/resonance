/**
 * Strip Subsonic auth query params (u/t/s) from any string before it reaches
 * the UI, console, or a log. Also catches other common secret query keys.
 *
 * Use on error messages, toast text, and console.error payloads — never on
 * URLs you are about to fetch.
 */
export function redactAuthInText(text: string): string {
  if (!text) return text;
  // Match auth-ish keys anywhere in the string (query or free text).
  return text.replace(
    /(^|[?&\s])(u|t|s|password|token|salt)=([^&#\s"']*)/gi,
    (_m, pre: string, key: string) => `${pre}${key}=[redacted]`,
  );
}

/**
 * Normalize an unknown thrown value into a safe, user-facing error message.
 * Never returns raw URLs with credentials.
 */
export function sanitizeErrorMessage(e: unknown): string {
  let raw: string;
  if (e instanceof Error) {
    raw = e.message;
  } else if (e && typeof e === 'object' && 'message' in e) {
    raw = String((e as { message: unknown }).message);
  } else {
    raw = String(e);
  }
  return redactAuthInText(raw) || 'Unknown error';
}
