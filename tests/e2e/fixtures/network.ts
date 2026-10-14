import type { Page, Route } from '@playwright/test';

/**
 * Network policy for the e2e suite — one catch-all `page.route` on every URL
 * installed before the first navigation, dispatching by URL:
 *
 *   cover://localhost/…  → generated SVG artwork (distinct hue per cover id)
 *   localhost:1420       → the Vite dev server (the app under test)
 *   fonts.googleapis.com,
 *   fonts.gstatic.com    → the two font hosts `src/app.css` @-imports
 *   127.0.0.1:4533       → the demo Navidrome *stream* endpoint, stubbed with
 *                          generated silent WAV bytes (the request never
 *                          leaves the browser — there is no server on 4533)
 *   anything else        → `ERR_BLOCKED_BY_CLIENT`, recorded in `blockedRequests`
 *
 * No test can reach the real internet: the only outbound hosts that are
 * allowed are the two Google Fonts CDN hosts, and they are allowlisted
 * deliberately so screenshots render the app's real typography.
 */

/** Dev server: the origin the app itself is served from. */
const DEV_SERVER_HOSTS = new Set(['localhost:1420', '127.0.0.1:1420']);
/** Font hosts referenced by the `@import` at the top of `src/app.css`. */
const FONT_HOSTS = new Set(['fonts.googleapis.com', 'fonts.gstatic.com']);
/** Demo Navidrome from the secure-storage seed — stubbed, never dialled. */
const STREAM_HOST = '127.0.0.1:4533';

export function isAllowedHost(host: string): boolean {
  return DEV_SERVER_HOSTS.has(host) || FONT_HOSTS.has(host);
}

// ------------------------------------------------------------------ artwork
function hashHue(value: string): number {
  let hash = 0;
  for (let i = 0; i < value.length; i++) {
    hash = (hash * 31 + value.charCodeAt(i)) % 360;
  }
  return hash;
}

/** Deterministic placeholder art: same cover id → same picture, always. */
export function coverSvg(coverId: string, size: number): string {
  const hue = hashHue(coverId);
  const ring = (hue + 40) % 360;
  const initial = (coverId.replace(/^cov-/, '')[0] ?? '?').toUpperCase();
  return [
    `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 100 100">`,
    `<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">`,
    `<stop offset="0%" stop-color="hsl(${hue} 62% 46%)"/>`,
    `<stop offset="100%" stop-color="hsl(${ring} 58% 26%)"/>`,
    `</linearGradient></defs>`,
    `<rect width="100" height="100" fill="url(#g)"/>`,
    `<circle cx="50" cy="50" r="30" fill="none" stroke="rgba(255,255,255,0.35)" stroke-width="1.5"/>`,
    `<circle cx="50" cy="50" r="7" fill="rgba(0,0,0,0.35)"/>`,
    `<text x="50" y="88" font-family="monospace" font-size="10" fill="rgba(255,255,255,0.75)"`,
    ` text-anchor="middle">${initial}</text>`,
    `</svg>`,
  ].join('');
}

// --------------------------------------------------------------------- audio
/**
 * ~8s of near-silence as a 4096 Hz / 8-bit / mono WAV.
 *
 * The bytes are handed to `route.fulfill({ body })` as a *string*, which
 * Playwright encodes as UTF-8 — so every byte must be <= 0x7F or it would be
 * re-encoded into two bytes and the header would be corrupt. The assertion
 * below makes that constraint impossible to break silently: the chunk sizes
 * (0x7F00 / 0x7F24), the sample rate fields (4096) and the fill sample (0x7F)
 * were all chosen to stay inside that range.
 */
const WAV_DATA_BYTES = 0x7f00; // 32512 samples @ 4096Hz ≈ 7.9s — longer than any screenshot takes
const WAV_SAMPLE_RATE = 4096; // 0x1000 — fits in two UTF-8-safe bytes
const WAV_FILL = 0x7f; // 8-bit unsigned, 127 ≈ centre (silence is 128)

function asciiWav(): string {
  const bytes: number[] = [];
  const pushAscii = (text: string) => bytes.push(...[...text].map((c) => c.charCodeAt(0)));
  const pushLe32 = (value: number) =>
    bytes.push(value & 0xff, (value >> 8) & 0xff, (value >> 16) & 0xff, (value >> 24) & 0xff);
  const pushLe16 = (value: number) => bytes.push(value & 0xff, (value >> 8) & 0xff);

  pushAscii('RIFF');
  pushLe32(36 + WAV_DATA_BYTES); // RIFF chunk size
  pushAscii('WAVE');
  pushAscii('fmt ');
  pushLe32(16); // fmt chunk size
  pushLe16(1); // PCM
  pushLe16(1); // mono
  pushLe32(WAV_SAMPLE_RATE); // sample rate
  pushLe32(WAV_SAMPLE_RATE); // byte rate
  pushLe16(1); // block align
  pushLe16(8); // bits per sample
  pushAscii('data');
  pushLe32(WAV_DATA_BYTES);
  for (let i = 0; i < WAV_DATA_BYTES; i++) bytes.push(WAV_FILL);

  const outOfRange = bytes.filter((b) => b > 0x7f);
  if (outOfRange.length > 0) {
    throw new Error(`stub WAV has ${outOfRange.length} bytes that UTF-8 would corrupt`);
  }
  return String.fromCharCode(...bytes);
}

let wavCache: string | null = null;

// ------------------------------------------------------------------ handlers
async function fulfilCover(route: Route, url: string): Promise<void> {
  // cover://localhost/<encoded cover id>?size=<n>
  const withoutScheme = url.slice('cover://localhost/'.length);
  const [rawId = '', query = ''] = withoutScheme.split('?');
  const coverId = decodeURIComponent(rawId);
  const size = Number(new URLSearchParams(query).get('size') ?? '300') || 300;
  await route.fulfill({
    status: 200,
    contentType: 'image/svg+xml',
    headers: { 'cache-control': 'no-store' },
    body: coverSvg(coverId, size),
  });
}

export async function installNetworkPolicy(page: Page, blockedRequests: string[]): Promise<void> {
  await page.route('**/*', async (route) => {
    const url = route.request().url();

    if (url.startsWith('cover://')) {
      await fulfilCover(route, url);
      return;
    }

    // The credential-free `stream://` protocol (Rust: stream_protocol.rs) has
    // no handler in a plain browser — the media element would fail with
    // MEDIA_ERR_SRC_NOT_SUPPORTED. Stub it with the same silent WAV the
    // 4533 endpoint serves, so playback genuinely reaches readyState 4.
    if (url.startsWith('stream://')) {
      wavCache ??= asciiWav();
      await route.fulfill({
        status: 200,
        contentType: 'audio/wav',
        headers: { 'cache-control': 'no-store', 'accept-ranges': 'bytes' },
        body: wavCache,
      });
      return;
    }

    let parsed: URL;
    try {
      parsed = new URL(url);
    } catch {
      blockedRequests.push(url);
      await route.abort('blockedbyclient');
      return;
    }

    if (parsed.host === STREAM_HOST) {
      wavCache ??= asciiWav();
      await route.fulfill({
        status: 200,
        contentType: 'audio/wav',
        headers: { 'cache-control': 'no-store', 'accept-ranges': 'bytes' },
        body: wavCache,
      });
      return;
    }

    if (isAllowedHost(parsed.host)) {
      await route.continue();
      return;
    }

    blockedRequests.push(url);
    await route.abort('blockedbyclient');
  });
}
