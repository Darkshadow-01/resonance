// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup } from '@testing-library/svelte';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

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

vi.mock('$lib/services/download', async (importOriginal) => ({
  ...(await importOriginal<typeof import('$lib/services/download')>()),
  downloadAlbumTracks: vi.fn(),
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
    // The doc card renders the name twice by design — once over the sleeve
    // (serif overlay) and once as the caption below it — so plural queries.
    expect(screen.getAllByText('Test Album').length).toBeGreaterThanOrEqual(1);
    expect(screen.getAllByText(/Test Artist/i).length).toBeGreaterThanOrEqual(1);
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

  it('takes its accessible name from its content, not from an aria-label', () => {
    // WCAG 2.5.3 (Label in Name): the accessible name must *contain* the visible
    // label. The card renders the album, the artist and — on shelves that ask for
    // it — a date line, so the old fixed `aria-label="Open album X by Y"` could
    // never contain what it rendered. Name from content is the only form that
    // cannot drift; `tests/e2e/a11y.spec.ts` fails if a label is reintroduced.
    render(AlbumCard, { props: { album: makeAlbum() } });
    const link = screen.getByRole('link');
    expect(link.getAttribute('aria-label')).toBeNull();
    // The doc card overlays an uppercase artist meta on the sleeve and repeats
    // the caption below, so the name carries both spellings — match loosely.
    expect(link).toHaveAccessibleName(/Test Album/);
    expect(link).toHaveAccessibleName(/Test Artist/i);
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

  it('star sits outside the link, toggles, and names the album', () => {
    render(AlbumCard, { props: { album: makeAlbum() } });
    // A button inside an anchor is invalid, and the browser resolves the
    // conflict by navigating: activating the star would open the album.
    const star = screen.getByRole('button', { name: 'Add Test Album to favorites' });
    expect(star.closest('a')).toBeNull();
    expect(star).toHaveAttribute('aria-pressed', 'false');
    expect(star).toHaveAttribute('type', 'button');
  });

  it('overlay controls are revealed on focus and without hover', () => {
    // P0-8: opacity-0 controls were focusable but never became visible, and
    // coarse pointers have no hover to reveal them at all.
    const source = readFileSync(
      resolve(process.cwd(), 'src/lib/components/Library/AlbumCard.svelte'),
      'utf8',
    );
    expect(source.match(/focus-within:opacity-100/g)?.length).toBeGreaterThanOrEqual(2);
    expect(source.match(/\[@media\(hover:none\)\]:opacity-100/g)?.length).toBeGreaterThanOrEqual(2);
  });

  it('truncated card text exposes its full text on hover', () => {
    render(AlbumCard, { props: { album: makeAlbum({ artist: 'A'.repeat(200) }) } });
    expect(screen.getByRole('heading', { level: 3 })).toHaveAttribute('title', 'Test Album');
    // The sleeve meta line renders "<artist> · <year>" (the caption shows the
    // artist alone), so the combined tooltip lives on the meta paragraph.
    const metas = screen.getAllByText(/A{200}/);
    expect(metas.some((el) => el.getAttribute('title') === `${'A'.repeat(200)} · 2024`)).toBe(true);
  });

  it('handles long title with truncation class', () => {
    const longTitle = 'A'.repeat(200);
    render(AlbumCard, { props: { album: makeAlbum({ name: longTitle }) } });
    const heading = screen.getByRole('heading', { level: 3 });
    expect(heading.className).toContain('truncate');
  });

  it('handles missing artist gracefully', () => {
    render(AlbumCard, { props: { album: makeAlbum({ artist: '' }) } });
    expect(screen.getAllByText('Test Album').length).toBeGreaterThanOrEqual(1);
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
