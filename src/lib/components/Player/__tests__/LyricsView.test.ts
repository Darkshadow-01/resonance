// @vitest-environment jsdom
import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';
import { render, screen, cleanup, fireEvent, waitFor } from '@testing-library/svelte';

const { mockSeek, mockFetchLyrics } = vi.hoisted(() => ({
  mockSeek: vi.fn(),
  mockFetchLyrics: vi.fn(),
}));

vi.mock('$lib/stores/player.svelte', () => ({
  player: {
    currentTime: 5,
    seek: mockSeek,
  },
}));

vi.mock('$lib/services/lyrics', () => ({
  fetchLyrics: mockFetchLyrics,
}));

vi.mock('$lib/stores/capabilities.svelte', () => ({
  capabilities: { supportsLyrics: true },
}));

import LyricsView from '../LyricsView.svelte';

describe('LyricsView', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => {
    cleanup();
  });

  it('fetches synced lyrics, shows provenance, and seeks when a lyric line is clicked', async () => {
    mockFetchLyrics.mockResolvedValue({
      displayArtist: 'Debussy',
      displayTitle: 'Clair de Lune',
      lang: 'eng',
      offset: 0,
      synced: true,
      source: 'lrclib',
      line: [
        { start: 0, value: 'First line' },
        { start: 12000, value: 'Second line' },
      ],
    });

    render(LyricsView, {
      props: {
        track: { id: 'tr-1', title: 'Clair de Lune', artist: 'Debussy', duration: 300 },
      },
    });

    await waitFor(() => expect(screen.getByText('Synced · LRCLIB')).toBeInTheDocument());
    await fireEvent.click(screen.getByRole('button', { name: 'Second line' }));
    expect(mockSeek).toHaveBeenCalledWith(12);
  });
});
