import { describe, expect, it } from 'vitest';
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';

/**
 * CSP + self-hosted-fonts regression guard.
 *
 * The CSP in `src-tauri/tauri.conf.json` is the app's only runtime boundary
 * between the webview and the network. Two regressions have bitten this repo
 * before and must stay impossible to re-introduce silently:
 *
 *  1. A remote font host (Google Fonts `@import`) that `style-src 'self'`
 *     blocks — the whole type system then falls back to system fonts;
 *  2. A blanket `connect-src 'self' http: https:` that lets webview XSS
 *     `fetch()` any host (exfiltration). All server traffic goes through
 *     Rust `invoke`; the webview needs no server-origin fetch at all;
 *  3. Unscoped `media-src http: https:` / `img-src … http: https:` that let
 *     the webview load (and leak through) arbitrary hosts — media and images
 *     must come from the app's own protocols (cover://, stream://) only.
 */

/** src/lib/services/__tests__ → repo root is four levels up. */
const ROOT = resolve(__dirname, '../../../..');

interface TauriConfig {
  app: { security: { csp: string } };
}

const conf = JSON.parse(
  readFileSync(resolve(ROOT, 'src-tauri/tauri.conf.json'), 'utf8'),
) as TauriConfig;
const csp: string = conf.app.security.csp;
const appCss = readFileSync(resolve(ROOT, 'src/app.css'), 'utf8');
const fontsCss = readFileSync(resolve(ROOT, 'src/fonts.css'), 'utf8');

/** Sources of one CSP directive, split on whitespace. Fails if absent. */
function directiveSources(name: string): string[] {
  const rule = csp
    .split(';')
    .map((part) => part.trim())
    .find((part) => part === name || part.startsWith(`${name} `));
  expect(rule, `CSP must declare \`${name}\``).toBeDefined();
  return rule!.slice(name.length).trim().split(/\s+/);
}

/** Production source files (excluding tests) under src/. */
function collectSourceFiles(dir: string, into: string[]): void {
  for (const entry of readdirSync(dir)) {
    const path = join(dir, entry);
    if (statSync(path).isDirectory()) {
      if (entry === '__tests__') continue;
      collectSourceFiles(path, into);
      continue;
    }
    if (/\.(test|spec)\.(ts|js)$/.test(entry)) continue;
    if (/\.(ts|svelte)$/.test(entry)) into.push(path);
  }
}

describe('CSP (tauri.conf.json)', () => {
  it("allows styles only from the app origin plus framework inline styles", () => {
    expect(directiveSources('style-src')).toEqual(["'self'", "'unsafe-inline'"]);
  });

  it('names no third-party font host anywhere in the CSP', () => {
    expect(csp).not.toMatch(/fonts\.(googleapis|gstatic)\.com/);
    expect(csp).not.toMatch(/(?:https?:)?\/\/[^\s;]*(fonts|typekit|use\.fontawesome)/i);
  });

  it('allows exactly one URL in the whole CSP: Tauri’s IPC endpoint', () => {
    const urls = csp.match(/(?:https?:)?\/\/[^\s;]+/g) ?? [];
    expect(urls).toEqual(['http://ipc.localhost']);
  });

  it('connect-src is NOT a blanket http:/https: allowance', () => {
    const sources = directiveSources('connect-src');
    expect(sources).not.toContain('http:');
    expect(sources).not.toContain('https:');
    expect(sources).not.toContain('*');
    // 'self'  — same-origin fetches (SvelteKit runtime)
    // ipc:    — Tauri custom-protocol IPC on Linux/macOS (`ipc://localhost/…`)
    // http://ipc.localhost — Tauri IPC on Windows/Android (WebView2 cannot
    //   fetch custom schemes; the alias loops back into the app process,
    //   never a remote host). Documented Tauri requirement — see
    //   `convertFileSrc` in @tauri-apps/api. Nothing else: all Subsonic
    //   traffic runs through Rust `invoke`.
    expect(sources).toEqual(["'self'", 'ipc:', 'http://ipc.localhost']);
  });

  it("allows scripts only from the app origin", () => {
    expect(directiveSources('script-src')).toEqual(["'self'"]);
  });

  it('denies framing and plugins', () => {
    expect(directiveSources('frame-ancestors')).toEqual(["'none'"]);
    expect(directiveSources('object-src')).toEqual(["'none'"]);
  });

  it('pins fonts to the app origin', () => {
    expect(directiveSources('font-src')).toEqual(["'self'"]);
    expect(directiveSources('default-src')).toEqual(["'self'"]);
  });

  it('keeps the media/img sinks to local schemes only (no arbitrary-host egress)', () => {
    // `<audio>`: 'self' (same-origin), blob:/data: in-memory sources, file://
    // local downloads, stream:// the credential-free server proxy (Rust signs
    // and fetches), cover:// for symmetry. NO http:/https: — a static CSP
    // cannot name the user's server origin, so it names none; remote playback
    // goes through the stream:// protocol (ticket 08).
    expect(directiveSources('media-src')).toEqual([
      "'self'",
      'blob:',
      'file:',
      'data:',
      'stream:',
      'cover:',
    ]);
    // `<img>`: cover:// (credential-free Tauri protocol), data: URIs, and
    // same-origin assets. NO http:/https: — externally hosted artist images
    // (getArtistInfo2 → image_url) are blocked by design.
    expect(directiveSources('img-src')).toEqual(["'self'", 'data:', 'cover:']);
  });

  it('includes the stream: and cover: custom protocols in the policy', () => {
    expect(csp).toContain('stream:');
    expect(csp).toContain('cover:');
  });

  it('contains no unrestricted media/img remote allowances', () => {
    // The pre-08 policy allowed `media-src http: https: blob:` and
    // `img-src … http: https: …` — arbitrary-host egress for XSS exfiltration.
    // Neither pattern may ever return, in either file.
    expect(csp).not.toMatch(/media-src[^;]*\b(?:http|https):/);
    expect(csp).not.toMatch(/img-src[^;]*\b(?:http|https):/);
    expect(csp).not.toMatch(/\bmedia-src\s+http:\s+https:/);
  });

  it('SECURITY.md quotes the exact CSP string from tauri.conf.json', () => {
    const securityMd = readFileSync(resolve(ROOT, 'SECURITY.md'), 'utf8');
    expect(securityMd, 'SECURITY.md must contain the CSP verbatim').toContain(csp);
  });

  it('no production source fetch()es a cross-origin URL directly', () => {
    const files: string[] = [];
    collectSourceFiles(resolve(ROOT, 'src'), files);
    expect(files.length).toBeGreaterThan(50); // a silent scan must not pass
    const offenders = files.filter((file) =>
      /fetch\(\s*['"`](?:https?:)?\/\//.test(readFileSync(file, 'utf8')),
    );
    expect(offenders, 'cross-origin fetch() would be blocked by connect-src').toEqual([]);
  });
});

describe('self-hosted fonts', () => {
  it('src/app.css no longer imports Google Fonts', () => {
    expect(appCss).not.toMatch(/fonts\.googleapis\.com|fonts\.gstatic\.com/);
    expect(appCss).not.toMatch(/@import\s+url\(\s*['"]?https?:/i);
  });

  it('src/app.css imports ./fonts.css ahead of tailwindcss', () => {
    const fonts = appCss.indexOf("@import './fonts.css';");
    const tailwind = appCss.indexOf("@import 'tailwindcss';");
    expect(fonts).toBeGreaterThanOrEqual(0);
    expect(tailwind).toBeGreaterThan(fonts);
  });

  it('src/fonts.css references only same-origin files that exist', () => {
    expect(fontsCss).not.toMatch(/https?:\/\//);
    const urls = [...fontsCss.matchAll(/url\('([^']+)'\)/g)].map((m) => m[1]!);
    expect(urls.length).toBeGreaterThanOrEqual(6);
    for (const url of urls) {
      expect(url.startsWith('/fonts/')).toBe(true);
      expect(existsSync(resolve(ROOT, 'static', url.slice(1))), `${url} missing`).toBe(true);
    }
  });

  it('covers every family and weight the design uses', () => {
    expect(fontsCss).toContain("font-family: 'Instrument Serif'");
    expect(fontsCss).toContain("font-family: 'DM Sans'");
    expect(fontsCss).toContain("font-family: 'JetBrains Mono'");
    // `.eyebrow` / `font-medium` `.meta` need a REAL mono medium weight.
    expect(fontsCss).toMatch(/font-family: 'JetBrains Mono';\s*font-style: normal;\s*font-weight: 500;/);
    // DM Sans covers the whole 300–700 band the old Google import requested.
    expect(fontsCss).toMatch(/font-weight: 300 700;/);
    // Every face swaps rather than blocking text render.
    expect([...fontsCss.matchAll(/@font-face/g)].length).toBe(
      [...fontsCss.matchAll(/font-display: swap;/g)].length,
    );
  });
});
