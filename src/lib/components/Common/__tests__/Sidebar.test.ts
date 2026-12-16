// @vitest-environment jsdom
import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';
import { render, cleanup, screen, within } from '@testing-library/svelte';

// Pin the current route so active-item assertions are deterministic.
const route = vi.hoisted(() => ({ pathname: '/' }));
vi.mock('$app/stores', () => ({
  page: {
    subscribe(run: (value: { url: URL }) => void) {
      run({ url: new URL(`http://localhost${route.pathname}`) });
      return () => {};
    },
  },
}));

const { authMock } = vi.hoisted(() => ({
  authMock: {
    isInsecureConnection: false,
    logout: vi.fn(),
  },
}));
vi.mock('$lib/stores/auth.svelte', () => ({ auth: authMock }));

import Sidebar from '../Sidebar.svelte';

describe('Sidebar (desktop shell)', () => {
  beforeEach(() => {
    route.pathname = '/';
    authMock.isInsecureConnection = false;
  });

  afterEach(() => cleanup());

  it('renders core navigation, your library destinations, search, and settings', () => {
    render(Sidebar);

    const nav = screen.getByRole('navigation', { name: 'Main navigation' });
    expect(nav).toBeInTheDocument();
    expect(within(nav).getByRole('link', { name: 'Home' })).toHaveAttribute('href', '/');
    expect(within(nav).getByRole('link', { name: 'Library' })).toHaveAttribute('href', '/library');
    expect(within(nav).getByRole('link', { name: 'Albums' })).toHaveAttribute(
      'href',
      '/?tab=albums',
    );
    expect(within(nav).getByRole('link', { name: 'Artists' })).toHaveAttribute(
      'href',
      '/?tab=artists',
    );
    expect(within(nav).getByRole('link', { name: 'Browse' })).toHaveAttribute('href', '/genres');

    const libraryNav = screen.getByRole('navigation', { name: 'Your library' });
    expect(libraryNav).toBeInTheDocument();
    expect(within(libraryNav).getByRole('link', { name: 'Favorites' })).toHaveAttribute(
      'href',
      '/?tab=starred',
    );
    expect(within(libraryNav).getByRole('link', { name: 'Playlists' })).toHaveAttribute(
      'href',
      '/playlists',
    );
    expect(within(libraryNav).getByRole('link', { name: 'Folders' })).toHaveAttribute(
      'href',
      '/folders',
    );
    expect(within(libraryNav).getByRole('link', { name: 'Downloads' })).toHaveAttribute(
      'href',
      '/downloads',
    );
    expect(within(libraryNav).getByRole('link', { name: 'Queue' })).toHaveAttribute(
      'href',
      '/queue',
    );

    expect(screen.getByRole('link', { name: 'Search' })).toHaveAttribute('href', '/search');
    expect(screen.getByRole('link', { name: 'Settings' })).toHaveAttribute('href', '/settings');
    expect(screen.queryByRole('button', { name: /Unencrypted/i })).not.toBeInTheDocument();
  });
});
