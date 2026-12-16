// @vitest-environment jsdom
import { describe, it, expect, vi, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent } from '@testing-library/svelte';

import CollectionTransport from '../CollectionTransport.svelte';

afterEach(() => cleanup());

/**
 * The launch review's item 8: the album and the playlist heroes carried the same
 * job with two geometries. Rendering both from this one component is what makes
 * the parity structural — these tests pin the geometry and the contract both
 * pages rely on.
 */
describe('CollectionTransport', () => {
  it('renders a labelled primary Play and a secondary Shuffle', () => {
    render(CollectionTransport, {
      props: {
        playLabel: 'Play album',
        pauseLabel: 'Pause album',
        shuffleLabel: 'Shuffle play album',
        onPlay: vi.fn(),
        onShuffle: vi.fn(),
      },
    });

    const play = screen.getByRole('button', { name: 'Play album' });
    expect(play.className).toContain('btn-primary');
    expect(play.className).toContain('rounded-full');
    expect(play.className).toContain('px-6');
    expect(play.className).toContain('py-2.5');
    expect(play).toHaveTextContent('Play');

    const shuffle = screen.getByRole('button', { name: 'Shuffle play album' });
    // Same geometry as the album's: identical size, secondary treatment.
    expect(shuffle.className).toContain('btn-secondary');
    expect(shuffle.className).toContain('rounded-full');
    expect(shuffle.className).toContain('px-6');
    expect(shuffle.className).toContain('py-2.5');
  });

  it('becomes Pause while this collection is the one playing', () => {
    render(CollectionTransport, {
      props: {
        playLabel: 'Play album',
        pauseLabel: 'Pause album',
        shuffleLabel: 'Shuffle play album',
        playing: true,
        onPlay: vi.fn(),
        onShuffle: vi.fn(),
      },
    });

    expect(screen.getByRole('button', { name: 'Pause album' })).toHaveTextContent('Pause');
    expect(screen.queryByRole('button', { name: 'Play album' })).toBeNull();
  });

  it('wires the callbacks and marks both controls disabled together', async () => {
    const onPlay = vi.fn();
    const onShuffle = vi.fn();
    render(CollectionTransport, {
      props: {
        playLabel: 'Play playlist',
        shuffleLabel: 'Shuffle play playlist',
        onPlay,
        onShuffle,
      },
    });

    await fireEvent.click(screen.getByRole('button', { name: 'Play playlist' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Shuffle play playlist' }));
    expect(onPlay).toHaveBeenCalledTimes(1);
    expect(onShuffle).toHaveBeenCalledTimes(1);

    cleanup();
    render(CollectionTransport, {
      props: {
        playLabel: 'Play playlist',
        shuffleLabel: 'Shuffle play playlist',
        disabled: true,
        onPlay,
        onShuffle,
      },
    });
    expect(screen.getByRole('button', { name: 'Play playlist' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Shuffle play playlist' })).toBeDisabled();
  });

  it('derives the pause label from the play label when none is given', () => {
    render(CollectionTransport, {
      props: {
        playLabel: 'Play playlist',
        shuffleLabel: 'Shuffle play playlist',
        playing: true,
        onPlay: vi.fn(),
        onShuffle: vi.fn(),
      },
    });

    expect(screen.getByRole('button', { name: 'Pause playlist' })).toBeInTheDocument();
  });

  it('can render Play alone for a caller with no shuffle path', () => {
    render(CollectionTransport, {
      props: {
        playLabel: 'Play album',
        shuffleLabel: 'Shuffle play album',
        showShuffle: false,
        onPlay: vi.fn(),
      },
    });

    expect(screen.getByRole('button', { name: 'Play album' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Shuffle play album' })).toBeNull();
  });
});
