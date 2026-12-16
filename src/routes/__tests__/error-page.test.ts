// @vitest-environment jsdom
import { describe, it, expect, vi, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent } from '@testing-library/svelte';
import { goto } from '$app/navigation';

const pageState = vi.hoisted(() => ({
  error: { message: 'Something exploded' } as { message: string } | null,
  url: 'http://localhost/oops',
}));

vi.mock('$app/stores', () => ({
  page: {
    subscribe(run: (value: unknown) => void) {
      run({ error: pageState.error, url: new URL(pageState.url), params: {} });
      return () => {};
    },
  },
}));
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));

import ErrorPage from '../+error.svelte';

describe('Error page (issue 28)', () => {
  afterEach(() => {
    cleanup();
    pageState.error = { message: 'Something exploded' };
  });

  it('starts with exactly one h1 — an h2-only page has no top-level heading', () => {
    render(ErrorPage);

    const h1s = screen.getAllByRole('heading', { level: 1 });
    expect(h1s).toHaveLength(1);
    expect(h1s[0]).toHaveTextContent('Something went wrong');
    expect(screen.queryByRole('heading', { level: 2 })).not.toBeInTheDocument();
  });

  it('falls back to a plain sentence when the error carries no message', () => {
    pageState.error = null;
    render(ErrorPage);

    expect(screen.getByText('An unexpected error occurred. Please try again.')).toBeInTheDocument();
    expect(screen.getAllByRole('heading', { level: 1 })).toHaveLength(1);
  });

  it('offers a retry that reloads the current route', async () => {
    render(ErrorPage);

    await fireEvent.click(screen.getByRole('button', { name: 'Try Again' }));
    expect(goto).toHaveBeenCalledWith('/oops', { invalidateAll: true });
  });
});
