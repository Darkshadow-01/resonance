import { describe, it, expect } from 'vitest';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';

/**
 * Sub-item F contract: the tertiary/muted text tokens must clear WCAG AA
 * (4.5:1) on the base canvas and the raised surfaces, with the one residual
 * gap (muted on Surface 3) documented as >=3:1. Asserted against the shipped
 * stylesheet, not a copy of the hex values.
 */
const tokensCss = readFileSync(resolve(process.cwd(), 'src/design-tokens.css'), 'utf8');

function token(name: string): string {
  const match = tokensCss.match(new RegExp(`${name}:\\s*(#[0-9a-fA-F]{6})`));
  if (!match) throw new Error(`token ${name} not found in design-tokens.css`);
  return match[1];
}

function luminance(hex: string): number {
  const channels = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
  const linear = channels.map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2];
}

function ratio(fg: string, bg: string): number {
  const [hi, lo] = [luminance(fg), luminance(bg)].sort((a, b) => b - a);
  return (hi + 0.05) / (lo + 0.05);
}

const surfaces = {
  canvas: token('--color-surface-0'),
  s1: token('--color-surface-1'),
  s2: token('--color-surface-2'),
  s3: token('--color-surface-3'),
};

const text = {
  primary: token('--text-primary'),
  secondary: token('--text-secondary'),
  tertiary: token('--text-tertiary'),
  muted: token('--text-muted'),
};

describe('text token contrast (WCAG 2.1)', () => {
  it('reads the expected hex values from design-tokens.css', () => {
    // Guards against the test silently passing on a regex that stopped matching.
    expect(text.tertiary.toLowerCase()).toBe('#95908b');
    expect(text.muted.toLowerCase()).toBe('#8f8a85');
    expect(surfaces.canvas.toLowerCase()).toBe('#141210');
  });

  it('secondary/tertiary/muted reach >=4.5:1 on the base canvas', () => {
    for (const name of ['secondary', 'tertiary', 'muted'] as const) {
      expect(ratio(text[name], surfaces.canvas), `${name} on canvas`).toBeGreaterThanOrEqual(4.5);
    }
  });

  it('tertiary reaches >=4.5:1 on surfaces 1-3', () => {
    for (const surface of ['s1', 's2', 's3'] as const) {
      expect(
        ratio(text.tertiary, surfaces[surface]),
        `tertiary on ${surface}`,
      ).toBeGreaterThanOrEqual(4.5);
    }
  });

  it('muted reaches >=4.5:1 on surfaces 1-2 and the documented >=3:1 on surface 3', () => {
    expect(ratio(text.muted, surfaces.s1)).toBeGreaterThanOrEqual(4.5);
    expect(ratio(text.muted, surfaces.s2)).toBeGreaterThanOrEqual(4.5);
    // Documented residual (DESIGN.md §2): muted on Surface 3 sits between
    // 3:1 and 4.5:1; closing it would collapse the tertiary step.
    expect(ratio(text.muted, surfaces.s3)).toBeGreaterThanOrEqual(3);
    expect(ratio(text.muted, surfaces.s3)).toBeLessThan(4.5);
  });

  it('keeps the hierarchy: primary > secondary > tertiary > muted on canvas', () => {
    const ordered = [text.primary, text.secondary, text.tertiary, text.muted].map((fg) =>
      ratio(fg, surfaces.canvas),
    );
    for (let i = 1; i < ordered.length; i++) {
      expect(ordered[i]).toBeLessThan(ordered[i - 1]);
    }
  });

  it('legacy values that failed AA are gone', () => {
    expect(tokensCss).not.toMatch(/--text-tertiary:\s*#807a74/i);
    expect(tokensCss).not.toMatch(/--text-muted:\s*#6b6560/i);
  });
});

/* ============================================================
   Ticket 24 — security CTA tokens, interaction states, WCAG AA
   ============================================================ */

const appCss = readFileSync(resolve(process.cwd(), 'src/app.css'), 'utf8');
/** Comments stripped — selector/outline counts below must ignore prose. */
const appCssCode = appCss.replace(/\/\*[\s\S]*?\*\//g, '');
const loginSrc = readFileSync(resolve(process.cwd(), 'src/routes/login/+page.svelte'), 'utf8');

/** Any token value (hex, var(), rgba…), not just the hex-only `token()`. */
function tokenValue(name: string): string {
  const match = tokensCss.match(new RegExp(`${name}:\\s*([^;]+);`));
  if (!match) throw new Error(`token ${name} not found in design-tokens.css`);
  return match[1].trim();
}

function hexChannels(hex: string): [number, number, number] {
  return [
    parseInt(hex.slice(1, 3), 16),
    parseInt(hex.slice(3, 5), 16),
    parseInt(hex.slice(5, 7), 16),
  ];
}

function luminanceRGB(r: number, g: number, b: number): number {
  const linear = [r, g, b].map((v) => {
    const c = v / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2];
}

function ratioL(a: number, b: number): number {
  const [hi, lo] = [a, b].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

describe('security CTA fills — white label at WCAG AA (every state)', () => {
  const whiteL = luminanceRGB(...hexChannels(tokenValue('--color-white')));

  const fills: Record<string, string> = {
    'yellow-600 (login "Connect Anyway")': tokenValue('--color-yellow-600'),
    'yellow-600 hover': tokenValue('--color-yellow-600-hover'),
    'red-600 (login "Connect Over HTTP")': tokenValue('--color-red-600'),
    'red-600 hover': tokenValue('--color-red-600-hover'),
  };

  it('the tokens exist (this is what made the CTAs invisible)', () => {
    expect(fills['yellow-600 (login "Connect Anyway")']).toMatch(/^#[0-9a-fA-F]{6}$/);
    expect(fills['red-600 (login "Connect Over HTTP")']).toMatch(/^#[0-9a-fA-F]{6}$/);
    expect(fills['yellow-600 hover']).toMatch(/^#[0-9a-fA-F]{6}$/);
    expect(fills['red-600 hover']).toMatch(/^#[0-9a-fA-F]{6}$/);
  });

  it('normal and hover fills reach >=4.5:1 with white text', () => {
    for (const [name, bg] of Object.entries(fills)) {
      const r = ratioL(whiteL, luminanceRGB(...hexChannels(bg)));
      expect(r, `${name} (white on ${bg})`).toBeGreaterThanOrEqual(4.5);
    }
  });

  it('disabled is covered by opacity (WCAG 1.4.3 exempts inactive controls)', () => {
    // The disabled state changes opacity only — now asserted against the
    // `.btn:disabled` rule every variant (incl. warning/danger) inherits,
    // since the login CTAs moved onto those classes in ticket 24 and the
    // attribute-selector bridge that used to mirror the rule is deleted.
    expect(appCss).toMatch(/\.btn:disabled\s*\{[^}]*opacity:\s*0\.5/);
  });
});

describe('.btn-danger — solid red-600 fill, white label (WCAG AA)', () => {
  const whiteL = luminanceRGB(...hexChannels(tokenValue('--color-white')));

  /** Follow one level of var() indirection to the token it names. */
  function resolvedToken(name: string): string {
    const value = tokenValue(name);
    const ref = value.match(/^var\((--[\w-]+)\)$/);
    return ref ? tokenValue(ref[1]) : value;
  }

  it('normal and hover fills reach >=4.5:1 with white text (surface-independent)', () => {
    for (const state of ['--button-danger-bg', '--button-danger-bg-hover']) {
      const bg = resolvedToken(state);
      expect(bg).toMatch(/^#[0-9a-fA-F]{6}$/);
      const r = ratioL(whiteL, luminanceRGB(...hexChannels(bg)));
      expect(r, `${state} (white on ${bg})`).toBeGreaterThanOrEqual(4.5);
    }
    expect(tokenValue('--button-danger-text')).toBe('var(--color-white)');
  });

  it('is wired to its tokens (class and token cannot drift apart)', () => {
    expect(appCss).toMatch(/\.btn-danger\s*\{[^}]*var\(--button-danger-bg\)/);
    expect(appCss).toMatch(/\.btn-danger\s*\{[^}]*var\(--button-danger-text\)/);
  });
});

describe('CTA interaction states in app.css (ticket 24)', () => {
  it('semantic warning/danger buttons carry the full state set', () => {
    // background + text + hover for each variant…
    expect(appCss).toMatch(/\.btn-warning\s*\{/);
    expect(appCss).toMatch(/\.btn-warning:hover:not\(:disabled\)/);
    expect(appCss).toMatch(/\.btn-warning\s*\{[^}]*var\(--button-warning-bg\)/);
    expect(appCss).toMatch(/\.btn-danger\s*\{/);
    expect(appCss).toMatch(/\.btn-danger:hover:not\(:disabled\)/);
    // …pressed + disabled come from the `.btn` base every variant attaches to…
    expect(appCss).toMatch(/\.btn:active:not\(:disabled\)/);
    expect(appCss).toMatch(/\.btn:disabled\s*\{/);
    // …and the bridge that used to cover the (pre-class) login CTAs is gone:
    // no attribute-selector bridge may come back — the class set above is the
    // only path to these fills.
    expect(appCssCode).not.toMatch(/button\[style\*=/);
    expect(loginSrc).not.toMatch(/style="[^"]*--color-(yellow|red)-600/);
  });

  it('uses the repo’s one focus-ring convention — no per-button outline', () => {
    // Exactly one *drawing* outline (the global :focus-visible ring); the
    // halo variant's `outline: none` suppresses that ring and must not count.
    const drawingOutlines = (appCssCode.match(/outline:[^;]+/g) ?? []).filter(
      (decl) => !decl.includes('none'),
    );
    expect(drawingOutlines).toHaveLength(1);
    expect(appCss).toMatch(
      /:focus-visible\s*\{\s*outline: 2px solid var\(--accent\);\s*outline-offset: 2px;/,
    );
    // The one halo variant suppresses the ring and reads the shared token…
    expect(appCss).toMatch(/\.focus-halo:focus-visible\s*\{[^}]*outline:\s*none/);
    expect(appCss).toMatch(/\.focus-halo:focus-visible\s*\{[^}]*var\(--focus-halo\)/);
    // …and no other component may paste a ring of its own.
    expect(appCss.match(/box-shadow:\s*0 0 0 3px rgba\(/g) ?? []).toHaveLength(0);
  });
});

describe('token reference integrity (the bug behind the invisible CTAs)', () => {
  it('every var(--…) referenced under src/ is defined somewhere under src/', () => {
    const files: string[] = [];
    const walk = (dir: string): void => {
      for (const entry of readdirSync(dir)) {
        const full = join(dir, entry);
        if (statSync(full).isDirectory()) walk(full);
        else if (/\.(svelte|css|ts)$/.test(full)) files.push(full);
      }
    };
    walk(resolve(process.cwd(), 'src'));

    const defined = new Set<string>();
    const referenced = new Map<string, Set<string>>();
    for (const file of files) {
      const src = readFileSync(file, 'utf8').replace(/\/\*[\s\S]*?\*\//g, '');
      for (const m of src.matchAll(/(--[\w-]+)\s*:/g)) defined.add(m[1]);
      for (const m of src.matchAll(/var\((--[\w-]+)/g)) {
        if (!referenced.has(m[1])) referenced.set(m[1], new Set());
        referenced.get(m[1])!.add(relative(process.cwd(), file));
      }
    }

    const missing = [...referenced.entries()]
      .filter(([name]) => !defined.has(name))
      .map(([name, where]) => `${name} (from ${[...where].join(', ')})`);
    expect(missing).toEqual([]);
  });

  it('the login security CTAs render through the tested button variants, not inline fills', () => {
    // These two CTAs used to paste `var(--color-yellow-600)` /
    // `var(--color-red-600)` straight into a `style=` attribute — the copies
    // that drifted and once rendered invisible. They now attach the shared
    // classes, so the class is the contract: `.btn-warning` →
    // `--button-warning-bg` → yellow-600 (and danger → red-600), each
    // asserted above with its white label at >=4.5:1.
    expect(loginSrc).toContain('btn btn-warning');
    expect(loginSrc).toContain('btn btn-danger');
    expect(loginSrc).not.toMatch(/style="background: var\(--color-(yellow|red)-600\)/);
    // tokenValue() above throws when a token is missing — keep the var-ref
    // audit honest for the names the variants resolve to.
    expect(tokenValue('--button-warning-bg')).toMatch(/yellow-600/);
    expect(tokenValue('--button-danger-bg')).toMatch(/red-600/);
  });
});
