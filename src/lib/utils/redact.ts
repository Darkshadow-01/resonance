/**
 * Redaction for text that leaves the app as a string: error messages, toast
 * copy, `console.*` payloads, and backend diagnostics.
 *
 * Two layers, one direction:
 *   - `sanitizeErrorMessage(unknown, fallback?)` — THE choke point. Convert a
 *     caught value (Error, `{ message }`, string, anything) into a safe string
 *     before it is logged or shown. Use this at every error boundary.
 *   - `redactAuthInText(string)` — the text-level primitive it calls. Reach for
 *     it directly only when you already hold a plain string (for example a
 *     `sync-progress` message or a keychain diagnostic).
 *
 * Never apply either to a URL you are about to fetch — redaction is for text
 * that is about to be displayed or logged.
 *
 * What gets redacted (always replaced with the literal `[redacted]`):
 *   - Subsonic auth params `u`/`t`/`s` and `password`/`token`/`salt`/`auth`,
 *     in query (`?t=…`, `&u=…`), comma/semicolon (`,t=…`, `;s=…`), JSON
 *     (`"t":"…"`, `"salt":"…"`) and quoted (`'password':'…'`) forms;
 *   - `Authorization` / `Proxy-Authorization` / `Cookie` / `Set-Cookie` header
 *     values;
 *   - URL userinfo (`https://user:pass@host/…` and `https://user@host/…`).
 *
 * Short keys (`u`/`t`/`s`) only match as `key=value`, never `key: value`, and
 * every match needs a delimiter immediately before the key — so ordinary text
 * ("Track not found: id=1042", "Artist: The Beatles", "U: the album") passes
 * through untouched.
 */

/** Delimiter allowed immediately before a secret key: whitespace, query/JSON/
 *  punctuation delimiters, quotes, underscore (so `access_token=…` matches). */
const PRE = String.raw`[\s{[(&,;?"'_]`;

/** Short Subsonic auth keys — `key=value` only (prose like "U: the album"
 *  uses `:` and is deliberately left alone). */
const SHORT_KEYS = 'u|t|s';

/** Word-length secret keys — matched with `=` or `:`. */
const WORD_KEYS = 'password|token|salt|auth';

const ANY_KEY = `${SHORT_KEYS}|${WORD_KEYS}`;

/**
 * Quoted values: `"token":"…"`, `'salt':'…'`, `password: "…"`.
 *
 * Built once per quote style so the value pattern stops at the *matching*
 * quote — a shared `[^"]` class would greedily run to the last `'` in the
 * string and swallow legitimate text after the secret. Escapes are honoured.
 * The whitespace after the separator is captured so redaction is idempotent.
 */
function quotedValueRe(q: '"' | "'"): RegExp {
  const cls = q === '"' ? String.raw`[^"\\\n]` : String.raw`[^'\\\n]`;
  return new RegExp(
    String.raw`(^|${PRE})(["']?)(${ANY_KEY})\2\s*([:=])(\s*)(${q})((?:${cls}|\\.)*)\6`,
    'gi',
  );
}
const QUOTED_VALUES = [quotedValueRe('"'), quotedValueRe("'")];

/** Bare short keys: `?t=…`, `&u=…`, `,s=…`, `;t=…`, `t=…`.
 *  Values must be non-empty so an empty `t=` (nothing to leak) is untouched. */
const SHORT_ASSIGN = new RegExp(
  String.raw`(^|${PRE})(["']?)(${SHORT_KEYS})\2\s*([=])(\s*)([^\s&;,"'}\)]+)`,
  'gi',
);

/** Bare word keys: `password=…`, `token: …`, `&salt=…`. */
const WORD_ASSIGN = new RegExp(
  String.raw`(^|${PRE})(["']?)(${WORD_KEYS})\2\s*([:=])(\s*)([^\s&;,"'}\)]+)`,
  'gi',
);

/** Header values run to end of line — headers are line-delimited in logs. */
const HEADER = new RegExp(
  String.raw`(^|[\s{[(&,])(proxy-authorization|set-cookie|authorization|cookie)([:=])[^\r\n]*`,
  'gi',
);

/** URL userinfo: `scheme://user:pass@host` and `scheme://user@host`. */
const USERINFO = /(\b[a-z][a-z0-9+.-]*:\/\/)([^\s/@]+)@/gi;

/**
 * Strip credential-shaped material from a string before it reaches the UI,
 * the console, or a toast. Also catches other common secret query keys.
 *
 * Use on error messages, toast text, and console payloads — never on URLs you
 * are about to fetch.
 */
export function redactAuthInText(text: string): string {
  if (!text) return text;
  let out = text.replace(USERINFO, '$1[redacted]@').replace(HEADER, '$1$2$3[redacted]');
  for (const re of QUOTED_VALUES) {
    out = out.replace(
      re,
      (_m, pre: string, kq: string, key: string, sep: string, ws: string, vq: string) =>
        `${pre}${kq}${key}${kq}${sep}${ws}${vq}[redacted]${vq}`,
    );
  }
  return out
    .replace(
      SHORT_ASSIGN,
      (_m, pre: string, kq: string, key: string, sep: string, ws: string) =>
        `${pre}${kq}${key}${kq}${sep}${ws}[redacted]`,
    )
    .replace(
      WORD_ASSIGN,
      (_m, pre: string, kq: string, key: string, sep: string, ws: string) =>
        `${pre}${kq}${key}${kq}${sep}${ws}[redacted]`,
    );
}

/** Values `String()` produces that carry no diagnostic value at all. */
const USELESS = new Set(['', 'undefined', 'null', '[object Object]']);

/**
 * Normalize an unknown thrown value into a safe, user-facing error message.
 * Never returns raw URLs with credentials — the message is always passed
 * through `redactAuthInText` first.
 *
 * `fallback` is returned when the thrown value carries no usable message
 * (non-Error throws such as `undefined`), so callers keep their contextual
 * copy ("Could not create playlist", "Wipe failed.", …).
 */
export function sanitizeErrorMessage(e: unknown, fallback = 'Unknown error'): string {
  let raw: string;
  if (e instanceof Error) {
    raw = e.message;
  } else if (e && typeof e === 'object' && 'message' in e) {
    raw = String((e as { message: unknown }).message);
  } else {
    raw = String(e);
  }
  if (USELESS.has(raw)) return fallback;
  return redactAuthInText(raw);
}
