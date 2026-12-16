// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent, waitFor } from '@testing-library/svelte';

const { mockStarEntity, mockUnstarEntity, mockEnqueueStar } = vi.hoisted(() => ({
  mockStarEntity: vi.fn(),
  mockUnstarEntity: vi.fn(),
  mockEnqueueStar: vi.fn(),
}));

vi.mock('$lib/stores/auth.svelte', () => ({
  auth: { isAuthenticated: true },
}));
vi.mock('$lib/services/star', () => ({
  starEntity: mockStarEntity,
  unstarEntity: mockUnstarEntity,
}));
vi.mock('$lib/services/star-queue', () => ({ enqueueStar: mockEnqueueStar }));

import StarButton from '../StarButton.svelte';

describe('StarButton (issue 28)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockStarEntity.mockResolvedValue(undefined);
    mockUnstarEntity.mockResolvedValue(undefined);
    mockEnqueueStar.mockResolvedValue(undefined);
  });

  afterEach(() => {
    cleanup();
  });

  it('names the item it toggles, using the app’s “favorites” wording', () => {
    render(StarButton, { props: { id: 't1', type: 'track', label: 'Slow Tide' } });

    // Without the item title the label is the same on every row of a list.
    const star = screen.getByRole('button', { name: 'Add Slow Tide to favorites' });
    expect(star).toHaveAttribute('type', 'button');
  });

  it('reports the pressed state, not just the label', () => {
    const { rerender } = render(StarButton, {
      props: { id: 't1', type: 'track', label: 'Slow Tide', starred: false },
    });
    expect(screen.getByRole('button')).toHaveAttribute('aria-pressed', 'false');

    rerender({ id: 't1', type: 'track', label: 'Slow Tide', starred: true });
    expect(screen.getByRole('button')).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByRole('button')).toHaveAttribute(
      'aria-label',
      'Remove Slow Tide from favorites',
    );
  });

  it('marks itself disabled while the request is in flight, without becoming unfocusable', async () => {
    let finish: () => void = () => {};
    mockStarEntity.mockImplementation(
      () =>
        new Promise<void>((resolve) => {
          finish = resolve;
        }),
    );

    render(StarButton, { props: { id: 't1', type: 'track', label: 'Slow Tide' } });
    const star = screen.getByRole('button', { name: 'Add Slow Tide to favorites' });
    expect(star).not.toHaveAttribute('aria-disabled');

    await fireEvent.click(star);
    expect(star).toHaveAttribute('aria-disabled', 'true');
    // `disabled` would drop keyboard focus the moment it is applied — the
    // toggle then cannot be reached again in order.
    expect(star).not.toBeDisabled();

    finish();
    await waitFor(() => expect(star).not.toHaveAttribute('aria-disabled'));
  });

  it('favourites on activate', async () => {
    render(StarButton, { props: { id: 't1', type: 'track', label: 'Slow Tide' } });
    await fireEvent.click(screen.getByRole('button'));

    expect(mockStarEntity).toHaveBeenCalledWith('t1', 'track');
    expect(screen.getByRole('button')).toHaveAttribute('aria-pressed', 'true');
  });
});
