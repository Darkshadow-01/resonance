// @vitest-environment jsdom
import { describe, it, expect, afterEach } from 'vitest';
import { render, screen, cleanup } from '@testing-library/svelte';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import InlineError from '../InlineError.svelte';

describe('InlineError', () => {
  afterEach(() => cleanup());

  it('renders the message over the error token', () => {
    render(InlineError, { props: { message: 'Could not reach the server.' } });
    const alert = screen.getByRole('alert');
    expect(alert).toHaveTextContent('Could not reach the server.');
    expect(alert.getAttribute('style')).toContain('var(--error-light)');
  });

  it('takes placement from class without losing the base treatment', () => {
    render(InlineError, { props: { message: 'Failed', class: 'mt-3' } });
    const alert = screen.getByRole('alert');
    expect(alert.className).toContain('mt-3');
    expect(alert.className).toContain('text-sm');
    expect(alert.getAttribute('style')).toContain('var(--error-light)');
  });
});

/**
 * The other half of the review's "designed empty/error states … sharing one
 * component and voice": the *inline* error line.
 *
 * Five copies of it lived in the settings route. The duplication was the lesser
 * problem — the announcement (`role="alert"`) was a detail each copy had to
 * remember, so the next one could be an unannounced `<p>`. This does not try to
 * detect "an error line"; it pins the treatment, so writing it inline in a
 * route fails here and the reviewer is pointed at the component instead.
 *
 * The `it` below asserts the guard is not vacuous: if the treatment string were
 * renamed out of `InlineError.svelte`, the first test would pass by seeing
 * nothing at all.
 */
const ROOT = process.cwd();
const TREATMENT = 'style="color: var(--error-light);" role="alert"';

function svelteFiles(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) {
      return name === '__tests__' || name === 'node_modules' ? [] : svelteFiles(path);
    }
    return name.endsWith('.svelte') ? [path] : [];
  });
}

describe('the inline error treatment is owned by a component', () => {
  const files = svelteFiles(join(ROOT, 'src'));

  it('is never written inline in a route', () => {
    const offenders = files
      .filter((file) => readFileSync(file, 'utf8').includes(TREATMENT))
      .map((file) => relative(ROOT, file))
      .filter((file) => file.startsWith('src/routes/'));
    expect(offenders, 'inline error markup belongs in InlineError.svelte').toEqual([]);
  });

  it('has an owner in src/lib/components, so the test above cannot pass vacuously', () => {
    const owners = files
      .filter((file) => readFileSync(file, 'utf8').includes(TREATMENT))
      .map((file) => relative(ROOT, file));
    expect(owners).toContain('src/lib/components/Common/InlineError.svelte');
  });
});
