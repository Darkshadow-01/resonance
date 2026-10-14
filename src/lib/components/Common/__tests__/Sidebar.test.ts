// @vitest-environment jsdom
import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';
import { render, cleanup, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';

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

const { authMock, gotoMock } = vi.hoisted(() => ({
  authMock: {
    isInsecureConnection: false,
    logout: vi.fn(),
  },
  gotoMock: vi.fn(),
}));
vi.mock('$lib/stores/auth.svelte', () => ({ auth: authMock }));
vi.mock('$app/navigation', () => ({ goto: gotoMock }));

import Sidebar from '../Sidebar.svelte';

describe('Sidebar (desktop shell)', () => {
  beforeEach(() => {
    route.pathname = '/';
    authMock.isInsecureConnection = false;
    authMock.logout.mockResolvedValue(undefined);
    gotoMock.mockResolvedValue(undefined);
  });

  afterEach(() => cleanup());

  it('renders main navigation and settings — no HTTP indicator when secure', () => {
    render(Sidebar);

    expect(screen.getByRole('navigation', { name: 'Main navigation' })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Settings' })).toBeInTheDocument();
    // Zero visual change for HTTPS users: no trigger, empty live region.
    expect(screen.queryByRole('button')).not.toBeInTheDocument();
    expect(screen.getByRole('status').textContent).toBe('');
  });

  it('shows the persistent HTTP indicator in the footer when the connection is insecure', () => {
    authMock.isInsecureConnection = true;
    const { container } = render(Sidebar);

    const trigger = screen.getByRole('button', { name: /Unencrypted \(HTTP\)/i });
    expect(trigger).toBeVisible();
    expect(trigger.getAttribute('style')).toContain('var(--accent)');
    expect(trigger.getAttribute('style')).toContain('var(--accent-muted)');
    expect(trigger).toHaveAttribute('title', expect.stringMatching(/not encrypted \(HTTP\)/i));
    expect(screen.getByRole('status')).toHaveTextContent(/not encrypted \(HTTP\)/i);

    // Sits in the footer block, above the Settings link in document order.
    const settings = screen.getByRole('link', { name: 'Settings' });
    expect(
      trigger.compareDocumentPosition(settings) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(container).toContainElement(trigger);
  });

  it('opens the explanation and reconnects over HTTPS from the sidebar', async () => {
    const user = userEvent.setup();
    authMock.isInsecureConnection = true;
    render(Sidebar);

    await user.click(screen.getByRole('button', { name: /Unencrypted \(HTTP\)/i }));

    const panel = screen.getByRole('group', { name: /Connection not encrypted/i });
    expect(panel).toHaveTextContent(/not encrypted \(HTTP\)/i);

    await user.click(screen.getByRole('button', { name: /reconnect with HTTPS/i }));
    expect(authMock.logout).toHaveBeenCalledTimes(1);
    expect(gotoMock).toHaveBeenCalledWith('/login');
  });
});
