import { describe, it, expect } from 'vitest';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';

/**
 * Copy guards for ticket 33 — "plain language, one term for favoriting".
 *
 * These strings are the ones a user reads, and the ones a past release got
 * wrong: protocol names in an HTTP warning, keychain backend names in an
 * error banner, an extension name in Settings, and two competing words for
 * the same heart-shaped action. Rewording the prose keeps the test honest —
 * only the ban list and the required phrases have to stay true.
 *
 * Scan scope is every non-test `.svelte`/`.ts` file under `src/`: the
 * messages in `auth.ts` are user-facing (they are rendered verbatim by the
 * login and settings banners), and comments carry the same vocabulary only
 * by accident — which is exactly the drift this test is for.
 */
const ROOT = process.cwd();

function sourceFiles(dir: string, out: string[] = []): string[] {
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    if (statSync(full).isDirectory()) {
      if (entry === '__tests__' || entry === 'node_modules') continue;
      sourceFiles(full, out);
    } else if (/\.svelte$|\.ts$/.test(entry)) {
      out.push(full.slice(ROOT.length + 1));
    }
  }
  return out;
}

const FILES = sourceFiles(join(ROOT, 'src'));

function read(path: string): string {
  return readFileSync(join(ROOT, path), 'utf8');
}

/** `${file}:${line}: ${trimmed}` for every line matching any banned pattern. */
function offenders(patterns: RegExp[]): string[] {
  const hits: string[] = [];
  for (const file of FILES) {
    read(file)
      .split('\n')
      .forEach((line, i) => {
        if (patterns.some((p) => p.test(line))) hits.push(`${file}:${i + 1}: ${line.trim()}`);
      });
  }
  return hits;
}

describe('user-facing copy avoids implementation jargon', () => {
  it('never names the hash, the keychain backends, or the capability extension', () => {
    expect(
      offenders([
        /MD5 token/i, // the login warning used to spell out the protocol
        /\bkeyring\b/i, // backend names — say "keychain", not its implementations
        /Secret Service/i,
        /KWallet/i,
        /OpenSubsonic replayGain extension/i, // Settings: say what it does instead
        /Sync your Navidrome library/i, // empty states
        /\blogin token\b/i, // the HTTP warnings say "sign-in key"
      ]),
    ).toEqual([]);
  });

  it('keeps one term for the heart-shaped action: Favorites, never "starred"', () => {
    expect(
      offenders([
        /Starred (Albums|Artists|Tracks)/,
        /Nothing starred yet/,
        /Sort starred/,
        /Date starred/,
        /\bto star it\b/,
        /\bStars sync\b/,
      ]),
    ).toEqual([]);
  });
});

describe('required copy is present where users read it', () => {
  const home = read('src/routes/+page.svelte');
  const sort = read('src/lib/services/sort.ts');
  const landing = read('src/lib/views/Landing.svelte');

  it('the home page speaks Favorites', () => {
    for (const phrase of [
      'title="Favorite Albums"',
      'title="Favorite Artists"',
      'title="Favorite Tracks"',
      'title="No favorites yet"',
      'label="Sort favorite albums"',
      "label: 'Favorites'", // tab
    ]) {
      expect(home).toContain(phrase);
    }
  });

  it('sort options say when something joined the favorites, in either direction', () => {
    expect(sort).toContain("label: 'Date added to Favorites'");
    expect(sort).not.toContain('Date starred');
  });

  it('the landing keeps compatibility claims precise but uses Favorites too', () => {
    expect(landing).toContain('Favorites sync both ways');
    expect(landing).toContain('Subsonic-compatible'); // a real compatibility fact
  });
});

describe('the document shell carries metadata (app.html)', () => {
  const html = read('src/app.html');

  it('has a description, the theme colour, and Open Graph tags', () => {
    expect(html).toMatch(/<meta\s+name="description"/);
    // `--bg` / surface-0 in the theme's hex form.
    expect(html).toMatch(/<meta\s+name="theme-color"\s+content="#141210"/);
    expect(html).toMatch(/<meta\s+property="og:title"/);
    expect(html).toMatch(/<meta\s+property="og:description"/);
    expect(html).toContain('property="og:site_name" content="Resonance"');
  });

  it('serves the brand mark as the favicon', () => {
    expect(html).toMatch(/rel="icon" href="%sveltekit\.assets%\/mark\.svg" type="image\/svg\+xml"/);
    // The referenced file has to exist, or every request 404s.
    expect(read('static/mark.svg')).toContain('<svg');
  });
});

describe('the mark is one shape, not two', () => {
  it('BrandMark and the favicon draw the same glyph', () => {
    const glyph = (src: string): string => {
      const m = src.match(/d="([^"]+)"/);
      expect(m, 'play glyph path not found').not.toBeNull();
      return m![1];
    };
    expect(glyph(read('src/lib/components/Common/BrandMark.svelte'))).toBe(
      glyph(read('static/mark.svg')),
    );
  });
});
