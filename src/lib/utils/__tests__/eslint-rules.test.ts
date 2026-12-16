import { describe, it, expect } from 'vitest';
import { Linter } from 'eslint';
import config, { designPlugin, redactPlugin } from '../../../../eslint.config.js';

/**
 * Runs the repo's three custom ESLint rules through ESLint's own `Linter`.
 *
 * The config file alone only proves the rules are *wired* ('error', right
 * glob). These cases prove each one actually fires on a violation and stays
 * quiet on the documented exemptions (a comment naming a hex, an already
 * sanitized error) — otherwise a rule that silently matches nothing would
 * look identical to a working one in CI.
 */

const linter = new Linter();

type RuleName = 'design/no-raw-hex' | 'design/no-transition-all' | 'redact/no-raw-error-text';

function violations(rule: RuleName, code: string): string[] {
  const messages = linter.verify(code, {
    plugins: { design: designPlugin, redact: redactPlugin },
    rules: { [rule]: 'error' },
  });
  return messages.filter((m) => m.ruleId === rule).map((m) => m.message);
}

describe('design/no-raw-hex', () => {
  it('reports a raw hex colour in source', () => {
    const hits = violations('design/no-raw-hex', `const accent = '#E8A43A';`);
    expect(hits).toHaveLength(1);
    expect(hits[0]).toContain('#E8A43A');
  });

  it('stays quiet when a comment names the hex', () => {
    expect(violations('design/no-raw-hex', `/* #E8A43A is the amber token */`)).toEqual([]);
  });

  it('stays quiet on CSS var usage', () => {
    expect(violations('design/no-raw-hex', `const c = 'var(--color-surface-0)';`)).toEqual([]);
  });
});

describe('design/no-transition-all', () => {
  it('reports the transition-all utility', () => {
    expect(violations('design/no-transition-all', `const c = 'transition-all';`)).toHaveLength(1);
  });

  it('reports a raw transition: all declaration', () => {
    expect(
      violations('design/no-transition-all', `const c = 'transition: all 200ms';`),
    ).toHaveLength(1);
  });

  it('accepts the curated transition utilities', () => {
    expect(
      violations('design/no-transition-all', `const c = 'transition-colors duration-fast';`),
    ).toEqual([]);
  });

  it('stays quiet when a comment quotes the banned class', () => {
    expect(violations('design/no-transition-all', `// transition-all is banned here`)).toEqual([]);
  });
});

describe('redact/no-raw-error-text', () => {
  it('reports a caught error reaching console.error', () => {
    const hits = violations(
      'redact/no-raw-error-text',
      `try { work(); } catch (e) { console.error(e); }`,
    );
    expect(hits).toHaveLength(1);
  });

  it('reports .catch callback logging the rejection reason', () => {
    const hits = violations(
      'redact/no-raw-error-text',
      `promise.catch((err) => console.error(err.message));`,
    );
    expect(hits.length).toBeGreaterThan(0);
  });

  it('accepts an already-sanitized value', () => {
    expect(
      violations(
        'redact/no-raw-error-text',
        `try { work(); } catch (e) { console.error(sanitizeErrorMessage(e)); }`,
      ),
    ).toEqual([]);
  });

  it('accepts a static message', () => {
    expect(violations('redact/no-raw-error-text', `console.error('sync failed');`)).toEqual([]);
  });
});

describe('rule wiring in eslint.config.js', () => {
  const flat = config as Array<{
    files?: string[];
    rules?: Record<string, string>;
  }>;

  it('enables both design rules as errors on components only', () => {
    const design = flat.find((c) => c.rules?.['design/no-raw-hex']);
    expect(design).toBeDefined();
    expect(design?.files).toEqual(['**/*.svelte']);
    expect(design?.rules?.['design/no-raw-hex']).toBe('error');
    expect(design?.rules?.['design/no-transition-all']).toBe('error');
  });

  it('enables the redaction rule on shipped code and exempts tests', () => {
    const shipped = flat.find((c) => c.rules?.['redact/no-raw-error-text'] === 'error');
    expect(shipped?.files).toEqual(['**/*.ts', '**/*.svelte', '**/*.svelte.ts']);
    const tests = flat.find((c) => c.rules?.['redact/no-raw-error-text'] === 'off');
    expect(tests?.files).toEqual(['**/*.test.ts', '**/*.spec.ts']);
  });
});
