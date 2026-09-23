// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup } from '@testing-library/svelte';

vi.mock('$lib/stores/auth.svelte', () => ({
  auth: {
    serverUrl: 'https://navidrome.example.com',
    token: 'testtoken',
    salt: 'testsalt',
  },
}));

vi.mock('$lib/services/coverart', () => ({
  getCoverArtUrl: vi.fn(
    (_auth: unknown, _coverArt: unknown, _size: unknown) => 'https://example.com/cover.jpg',
  ),
  handleImageError: vi.fn(),
}));

vi.mock('$lib/services/download', () => ({
  downloadAlbumTracks: vi.fn(),
}));

vi.mock('$lib/components/Common/StarButton.svelte', () => ({
  default: function StubStarButton() {
    return { $$render: () => '' };
  },
}));

import AlbumCard from '../AlbumCard.svelte';

function makeAlbum(overrides: Record<string, unknown> = {}) {
  return {
    id: 'album-1',
    name: 'Test Album',
    artist: 'Test Artist',
    artist_id: 'artist-1',
    song_count: 10,
    duration: 3000,
    created: '2024-01-01',
    cover_art: 'cover-123',
    year: 2024,
    genre: 'Rock',
    starred: null,
    ...overrides,
  };
}

describe('AlbumCard', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => {
    cleanup();
  });

  it('renders album title and artist', () => {
    render(AlbumCard, { props: { album: makeAlbum() } });
    expect(screen.getByText('Test Album')).toBeInTheDocument();
    expect(screen.getByText(/Test Artist/)).toBeInTheDocument();
  });

  it('renders artwork img when cover URL is available', () => {
    render(AlbumCard, { props: { album: makeAlbum() } });
    const img = screen.getByRole('presentation');
    expect(img).toBeInTheDocument();
    expect(img.getAttribute('src')).toContain('example.com/cover');
  });

  it('contains link to album detail page', () => {
    render(AlbumCard, { props: { album: makeAlbum() } });
    const link = screen.getByRole('link');
    expect(link.getAttribute('href')).toBe('/album/album-1');
  });

  it('link has correct aria-label', () => {
    render(AlbumCard, { props: { album: makeAlbum() } });
    const link = screen.getByRole('link');
    expect(link.getAttribute('aria-label')).toBe('Open album Test Album by Test Artist');
  });

  it('renders download button with accessible name', () => {
    render(AlbumCard, { props: { album: makeAlbum() } });
    const downloadBtn = screen.getByRole('button', { name: /Download album Test Album/ });
    expect(downloadBtn).toBeInTheDocument();
  });

  it('renders star button', () => {
    const { container } = render(AlbumCard, { props: { album: makeAlbum() } });
    const starContainer = container.querySelector('[class*="rounded-full"]');
    expect(starContainer).toBeTruthy();
  });

  it('handles long title with truncation class', () => {
    const longTitle = 'A'.repeat(200);
    render(AlbumCard, { props: { album: makeAlbum({ name: longTitle }) } });
    const heading = screen.getByRole('heading', { level: 3 });
    expect(heading.className).toContain('truncate');
  });

  it('handles missing artist gracefully', () => {
    render(AlbumCard, { props: { album: makeAlbum({ artist: '' }) } });
    expect(screen.getByText('Test Album')).toBeInTheDocument();
  });

  it('article has CSS classes', () => {
    const { container } = render(AlbumCard, { props: { album: makeAlbum() } });
    const article = container.querySelector('article');
    expect(article).toBeTruthy();
    expect(article!.className).toContain('group');
    expect(article!.className).toContain('relative');
  });

  it('no nested interactive elements inside link', () => {
    const { container } = render(AlbumCard, { props: { album: makeAlbum() } });
    const link = container.querySelector('a');
    const buttonsInsideLink = link!.querySelectorAll('button');
    const linksInsideLink = link!.querySelectorAll('a');
    expect(buttonsInsideLink.length).toBe(0);
    expect(linksInsideLink.length).toBe(0);
  });

  it('download button is outside the link', () => {
    const { container } = render(AlbumCard, { props: { album: makeAlbum() } });
    const link = container.querySelector('a');
    const article = container.querySelector('article');
    const downloadBtn = article!.querySelector('button');
    expect(downloadBtn).toBeTruthy();
    expect(link!.contains(downloadBtn)).toBe(false);
  });

  it('year is displayed when available', () => {
    render(AlbumCard, { props: { album: makeAlbum({ year: 2024 }) } });
    expect(screen.getByText(/2024/)).toBeInTheDocument();
  });

  it('year is hidden when not available', () => {
    render(AlbumCard, { props: { album: makeAlbum({ year: null }) } });
    expect(screen.queryByText(/2024/)).not.toBeInTheDocument();
  });
});
