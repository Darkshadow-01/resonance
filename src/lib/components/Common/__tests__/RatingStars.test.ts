// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent, waitFor } from '@testing-library/svelte';

const { mockSetRating, mockEnqueueRating, authState } = vi.hoisted(() => ({
  mockSetRating: vi.fn(),
  mockEnqueueRating: vi.fn(),
  authState: { isAuthenticated: true, serverUrl: 'https://navidrome.example.com' },
}));

vi.mock('$lib/stores/auth.svelte', () => ({
  auth: {
    get isAuthenticated() {
      return authState.isAuthenticated;
    },
    get serverUrl() {
      return authState.serverUrl;
    },
  },
}));

vi.mock('$lib/services/rating', () => ({
  setRating: (...args: unknown[]) => mockSetRating(...args),
  enqueueRating: (...args: unknown[]) => mockEnqueueRating(...args),
}));

// `prefs` stays REAL (localStorage-backed) — the point of the capability flag
// is that it survives a reload, so a mock would assert nothing.

import RatingStars from '../RatingStars.svelte';

const RATING_KEY = 'resonance.rating_unsupported.https://navidrome.example.com';

afterEach(() => {
  cleanup();
  localStorage.removeItem(RATING_KEY);
  authState.isAuthenticated = true;
  vi.clearAllMocks();
});

beforeEach(() => {
  mockSetRating.mockResolvedValue({ source: 'server', rating: 4 });
  mockEnqueueRating.mockResolvedValue(undefined);
});

describe('RatingStars (ticket 35 five-star control)', () => {
  it('exposes five stars in a group named after the item', () => {
    render(RatingStars, { id: 't1', type: 'track', rating: 0, label: 'Test Song' });
    const group = screen.getByRole('group', { name: 'Test Song rating' });
    expect(group).toBeTruthy();
    expect(screen.getAllByRole('button')).toHaveLength(5);
    expect(screen.getByRole('button', { name: 'Rate Test Song 3 stars' })).toBeTruthy();
  });

  it('marks the server value as pressed, not merely coloured', () => {
    render(RatingStars, { id: 't1', type: 'track', rating: 3, label: 'Song' });
    expect(
      screen.getByRole('button', { name: 'Rate Song 3 stars' }).getAttribute('aria-pressed'),
    ).toBe('true');
    expect(
      screen.getByRole('button', { name: 'Rate Song 4 stars' }).getAttribute('aria-pressed'),
    ).toBe('false');
  });

  it('sends the chosen value for the entity type it was given', async () => {
    render(RatingStars, { id: 'al-1', type: 'album', rating: 0, label: 'Album' });
    await fireEvent.click(screen.getByRole('button', { name: 'Rate Album 4 stars' }));
    await waitFor(() => expect(mockSetRating).toHaveBeenCalledWith('al-1', 'album', 4));
    expect(
      screen.getByRole('button', { name: 'Rate Album 4 stars' }).getAttribute('aria-pressed'),
    ).toBe('true');
  });

  it('clears the rating when the selected star is activated again', async () => {
    render(RatingStars, { id: 't1', type: 'track', rating: 4, label: 'Song' });
    await fireEvent.click(screen.getByRole('button', { name: 'Rate Song 4 stars' }));
    await waitFor(() => expect(mockSetRating).toHaveBeenCalledWith('t1', 'track', 0));
  });

  it('does nothing when there is no signed-in server', async () => {
    authState.isAuthenticated = false;
    render(RatingStars, { id: 't1', type: 'track', rating: 0, label: 'Song' });
    await fireEvent.click(screen.getByRole('button', { name: 'Rate Song 2 stars' }));
    await Promise.resolve();
    expect(mockSetRating).not.toHaveBeenCalled();
    expect(mockEnqueueRating).not.toHaveBeenCalled();
  });

  /**
   * The Rust command propagates transport errors on purpose so an
   * `unsupported` answer and an offline one are never confused. This is the
   * offline half: the star stays lit and the outbox takes the write.
   */
  it('falls back to the outbox when the server write fails', async () => {
    mockSetRating.mockRejectedValueOnce(new Error('offline'));
    render(RatingStars, { id: 't1', type: 'track', rating: 0, label: 'Song' });
    await fireEvent.click(screen.getByRole('button', { name: 'Rate Song 2 stars' }));
    await waitFor(() =>
      expect(mockEnqueueRating).toHaveBeenCalledWith({ id: 't1', type: 'track', rating: 2 }),
    );
    expect(
      screen.getByRole('button', { name: 'Rate Song 2 stars' }).getAttribute('aria-pressed'),
    ).toBe('true');
  });

  it('reverts, remembers, and disappears when the server cannot store ratings', async () => {
    mockSetRating.mockResolvedValueOnce({ source: 'unsupported', rating: null });
    render(RatingStars, { id: 't1', type: 'track', rating: 0, label: 'Song' });
    await fireEvent.click(screen.getByRole('button', { name: 'Rate Song 5 stars' }));

    await waitFor(() => expect(screen.queryByRole('group')).toBeNull());
    expect(localStorage.getItem(RATING_KEY)).toBe('true');
    // Nothing was written locally, so nothing may be queued either.
    expect(mockEnqueueRating).not.toHaveBeenCalled();
  });

  it('never shows the control again for a server already flagged', () => {
    localStorage.setItem(RATING_KEY, 'true');
    render(RatingStars, { id: 't1', type: 'track', rating: 5, label: 'Song' });
    expect(screen.queryByRole('group')).toBeNull();
    expect(screen.queryAllByRole('button')).toHaveLength(0);
  });

  it('locks the stars for the round trip instead of dropping focus', async () => {
    mockSetRating.mockImplementation(() => new Promise(() => {}));
    render(RatingStars, { id: 't1', type: 'track', rating: 0, label: 'Song' });
    const star = screen.getByRole('button', { name: 'Rate Song 1 star' });
    await fireEvent.click(star);
    await waitFor(() => expect(star.getAttribute('aria-disabled')).toBe('true'));
    expect(star.hasAttribute('disabled')).toBe(false);
  });

  it('still works when no label is supplied', () => {
    render(RatingStars, { id: 't1', type: 'track', rating: null });
    expect(screen.getByRole('group', { name: 'rating' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Rate 5 stars' })).toBeTruthy();
  });
});
