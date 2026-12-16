// @vitest-environment jsdom
import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';
import { render, cleanup, screen, fireEvent, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';

const { authMock, gotoMock } = vi.hoisted(() => ({
  authMock: {
    isInsecureConnection: false,
    logout: vi.fn(),
  },
  gotoMock: vi.fn(),
}));

vi.mock('$lib/stores/auth.svelte', () => ({ auth: authMock }));
vi.mock('$app/navigation', () => ({ goto: gotoMock }));

import InsecureHttpWarning from '../InsecureHttpWarning.svelte';

describe('InsecureHttpWarning (persistent HTTP security indicator)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    authMock.isInsecureConnection = false;
    authMock.logout.mockResolvedValue(undefined);
    gotoMock.mockResolvedValue(undefined);
  });

  afterEach(() => cleanup());

  it('renders nothing visible for a secure (HTTPS) connection — zero visual change', () => {
    authMock.isInsecureConnection = false;
    const { container } = render(InsecureHttpWarning);

    // No trigger, no panel, no text — only the empty (sr-only) live region
    // that lets a later warning be announced.
    expect(container.querySelector('button')).toBeNull();
    expect(container.textContent!.trim()).toBe('');
    const status = screen.getByRole('status');
    expect(status.textContent).toBe('');
    expect(status).toHaveAttribute('aria-live', 'polite');
  });

  it('shows a visible-at-rest amber indicator with a plain-word accessible name', () => {
    authMock.isInsecureConnection = true;
    render(InsecureHttpWarning);

    const trigger = screen.getByRole('button');
    // Visible at rest — no hover required, and the amber accent is inline.
    expect(trigger).toBeVisible();
    expect(trigger.getAttribute('style')).toContain('var(--accent-muted)');
    expect(trigger.getAttribute('style')).toContain('var(--accent)');
    expect(trigger.textContent).toContain('Unencrypted (HTTP)');

    // Accessible name: visible label prefix + the risk in plain words.
    expect(trigger).toHaveAccessibleName(/Unencrypted \(HTTP\)/i);
    expect(trigger).toHaveAccessibleName(/not encrypted/i);
    expect(trigger).toHaveAccessibleName(/HTTPS options/i);
    // `title` states the risk too (tooltip / AT fallback).
    expect(trigger).toHaveAttribute('title', expect.stringMatching(/not encrypted \(HTTP\)/i));

    // Live region for screen readers.
    const status = screen.getByRole('status');
    expect(status).toHaveAttribute('aria-live', 'polite');
    expect(status).toHaveTextContent(/not encrypted \(HTTP\)/i);
  });

  it('starts collapsed with aria-expanded=false and no dangling aria-controls', () => {
    authMock.isInsecureConnection = true;
    render(InsecureHttpWarning);

    const trigger = screen.getByRole('button');
    expect(trigger).toHaveAttribute('aria-expanded', 'false');
    expect(trigger).not.toHaveAttribute('aria-controls');
    expect(screen.queryByRole('group')).not.toBeInTheDocument();
  });

  it('opens an explanation panel with the risk and an HTTPS reconnect action', async () => {
    const user = userEvent.setup();
    authMock.isInsecureConnection = true;
    render(InsecureHttpWarning);

    const trigger = screen.getByRole('button');
    await user.click(trigger);

    expect(trigger).toHaveAttribute('aria-expanded', 'true');
    expect(trigger.getAttribute('aria-controls')).toBe('insecure-http-panel-sidebar');

    const panel = screen.getByRole('group', { name: /Connection not encrypted/i });
    expect(panel).toHaveTextContent(/not encrypted \(HTTP\)/i);
    expect(panel).toHaveTextContent(/read your sign-in key/i);
    expect(panel).toHaveTextContent(/stays visible for every session/i);

    const action = screen.getByRole('button', { name: /reconnect with HTTPS/i });
    expect(action).toHaveTextContent('Sign out and reconnect with HTTPS');
    // Explains what the action will do before the user takes it.
    expect(panel).toHaveTextContent(/removes this server's saved credentials/i);
  });

  it('the reconnect action signs out and navigates to the login screen', async () => {
    const user = userEvent.setup();
    authMock.isInsecureConnection = true;
    render(InsecureHttpWarning);

    await user.click(screen.getByRole('button'));
    await user.click(screen.getByRole('button', { name: /reconnect with HTTPS/i }));

    expect(authMock.logout).toHaveBeenCalledTimes(1);
    expect(gotoMock).toHaveBeenCalledWith('/login');
  });

  it('Close dismisses the explanation (the indicator itself stays)', async () => {
    const user = userEvent.setup();
    authMock.isInsecureConnection = true;
    render(InsecureHttpWarning);

    await user.click(screen.getByRole('button'));
    await user.click(screen.getByRole('button', { name: 'Close' }));

    expect(screen.queryByRole('group')).not.toBeInTheDocument();
    // Dismissible-but-recurring: the trigger never goes away.
    expect(screen.getByRole('button')).toBeInTheDocument();
  });

  it('Escape closes the panel and returns focus to the indicator', async () => {
    const user = userEvent.setup();
    authMock.isInsecureConnection = true;
    render(InsecureHttpWarning);

    const trigger = screen.getByRole('button');
    await user.click(trigger);
    expect(screen.getByRole('group')).toBeInTheDocument();

    // Focus moved into the opened panel…
    await waitFor(() => {
      expect(document.activeElement).toHaveAttribute('tabindex', '-1');
    });

    fireEvent.keyDown(document, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('group')).not.toBeInTheDocument());
    expect(document.activeElement).toBe(trigger);
  });

  it('dock variant anchors above the pill, out of flow, labelled "HTTP"', () => {
    authMock.isInsecureConnection = true;
    render(InsecureHttpWarning, { props: { variant: 'dock' } });

    const trigger = screen.getByRole('button');
    const wrapper = trigger.parentElement!;

    // Out of flow: the five destinations can never shift.
    expect(wrapper.className).toContain('absolute');
    expect(wrapper.getAttribute('style')).toContain('bottom: calc(100% + 0.5rem)');
    expect(trigger.textContent).toContain('HTTP');
    // ≥44px real box (the dock's neighbours sit within a halo of it).
    expect(trigger.className).toContain('min-h-11');
    expect(trigger).toHaveAccessibleName(/HTTP/i);
    expect(trigger).toHaveAccessibleName(/not encrypted/i);
  });

  it('renders no trigger in the dock variant when the connection is secure', () => {
    authMock.isInsecureConnection = false;
    const { container } = render(InsecureHttpWarning, { props: { variant: 'dock' } });

    expect(container.querySelector('button')).toBeNull();
    expect(container.textContent!.trim()).toBe('');
  });
});
