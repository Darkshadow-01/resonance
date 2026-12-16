// @vitest-environment jsdom
import { describe, it, expect, afterEach } from 'vitest';
import { render, screen, cleanup } from '@testing-library/svelte';
import Artwork from '../Artwork.svelte';

function MockIcon() {
  return { $$render: () => '<svg data-testid="mock-icon"></svg>' };
}

describe('Artwork', () => {
  afterEach(() => {
    cleanup();
  });

  it('renders image when src is provided', () => {
    const { container } = render(Artwork, {
      props: { src: 'https://example.com/cover.jpg', alt: 'Album cover' },
    });
    const img = container.querySelector('img');
    expect(img).toBeInTheDocument();
    expect(img!.getAttribute('src')).toBe('https://example.com/cover.jpg');
    expect(img!.getAttribute('alt')).toBe('Album cover');
  });

  it('shows fallback icon when src is absent', () => {
    const { container } = render(Artwork, {
      props: { fallbackIcon: MockIcon },
    });
    const fallback = container.querySelector('[aria-hidden="true"]');
    expect(fallback).toBeInTheDocument();
  });

  it('shows fallback icon when image fails to load', async () => {
    const { container } = render(Artwork, {
      props: { src: 'https://broken.url/img.jpg', fallbackIcon: MockIcon },
    });
    const img = container.querySelector('img');
    expect(img).toBeInTheDocument();
    const errorEvent = new Event('error');
    img!.dispatchEvent(errorEvent);
    const fallback = container.querySelector('[aria-hidden="true"]');
    expect(fallback).toBeInTheDocument();
  });

  it('applies className to container', () => {
    const { container } = render(Artwork, {
      props: { className: 'w-10 h-10 rounded-lg' },
    });
    const artwork = container.firstChild as HTMLElement;
    expect(artwork.className).toContain('w-10');
    expect(artwork.className).toContain('h-10');
    expect(artwork.className).toContain('rounded-lg');
  });

  it('applies overflow-hidden and bg-elevated', () => {
    const { container } = render(Artwork, {
      props: {},
    });
    const artwork = container.firstChild as HTMLElement;
    expect(artwork.className).toContain('overflow-hidden');
    expect(artwork.className).toContain('bg-[var(--bg-elevated)]');
  });

  // The reserved slot: a cover must occupy its box before its bytes arrive, or
  // the grid reflows around it and the fallback icon renders in a zero-height
  // box. `aspect` is the guarantee; the guards below are what stop a future
  // call site from relying on a parent that happens to be sized.
  it('reserves a square slot by default', () => {
    const { container } = render(Artwork, { props: {} });
    const artwork = container.firstChild as HTMLElement;
    expect(artwork.className).toContain('aspect-square');
  });

  it('reserves a 16:9 slot when aspect is "video"', () => {
    const { container } = render(Artwork, { props: { aspect: 'video' } });
    const artwork = container.firstChild as HTMLElement;
    expect(artwork.className).toContain('aspect-video');
    expect(artwork.className).not.toContain('aspect-square');
  });

  it('opts out of the reserved slot only when explicitly asked', () => {
    const { container } = render(Artwork, { props: { aspect: 'none' } });
    const artwork = container.firstChild as HTMLElement;
    expect(artwork.className).not.toContain('aspect-square');
    expect(artwork.className).not.toContain('aspect-video');
  });

  it('keeps a caller-supplied fixed size alongside the reserved aspect', () => {
    // A resolved width *and* height win over `aspect-ratio`, so pairing them is
    // a no-op rather than a conflict — which is why the default could be
    // added without touching any existing call site.
    const { container } = render(Artwork, {
      props: { className: 'w-9 h-9 rounded-lg' },
    });
    const artwork = container.firstChild as HTMLElement;
    expect(artwork.className).toContain('w-9');
    expect(artwork.className).toContain('h-9');
    expect(artwork.className).toContain('aspect-square');
  });

  it('image has opacity transition when fadeIn is true', () => {
    const { container } = render(Artwork, {
      props: { src: 'https://example.com/cover.jpg', fadeIn: true },
    });
    const img = container.querySelector('img');
    expect(img!.className).toContain('transition-opacity');
  });

  it('image has no transition when fadeIn is false', () => {
    const { container } = render(Artwork, {
      props: { src: 'https://example.com/cover.jpg', fadeIn: false },
    });
    const img = container.querySelector('img');
    expect(img!.className).not.toContain('transition-opacity');
  });

  it('shows gradient overlay when showGradient is true', () => {
    const { container } = render(Artwork, {
      props: { showGradient: true },
    });
    const gradient = container.querySelector('[style*="linear-gradient"]');
    expect(gradient).toBeInTheDocument();
  });

  it('does not show gradient by default', () => {
    const { container } = render(Artwork, {
      props: {},
    });
    const gradient = container.querySelector('[style*="linear-gradient"]');
    expect(gradient).toBeNull();
  });

  it('shows play affordance when showPlayAffordance is true', () => {
    const { container } = render(Artwork, {
      props: { showPlayAffordance: true },
    });
    const playIcon = container.querySelector('polygon');
    expect(playIcon).toBeInTheDocument();
  });

  it('does not show play affordance by default', () => {
    const { container } = render(Artwork, {
      props: {},
    });
    const playIcon = container.querySelector('polygon');
    expect(playIcon).toBeNull();
  });

  it('renders letter fallback when letterFallback is provided', () => {
    render(Artwork, {
      props: { letterFallback: 'M' },
    });
    expect(screen.getByText('M')).toBeInTheDocument();
  });

  it('fallback icon has aria-hidden="true"', () => {
    const { container } = render(Artwork, {
      props: { fallbackIcon: MockIcon },
    });
    const fallback = container.querySelector('[aria-hidden="true"]');
    expect(fallback).toBeInTheDocument();
  });

  it('has role="img" when ariaLabel is provided', () => {
    const { container } = render(Artwork, {
      props: { ariaLabel: 'Album artwork' },
    });
    const artwork = container.firstChild as HTMLElement;
    expect(artwork.getAttribute('role')).toBe('img');
  });

  it('has no role when ariaLabel is not provided', () => {
    const { container } = render(Artwork, {
      props: {},
    });
    const artwork = container.firstChild as HTMLElement;
    expect(artwork.getAttribute('role')).toBeNull();
  });

  it('image has loading="lazy"', () => {
    const { container } = render(Artwork, {
      props: { src: 'https://example.com/cover.jpg' },
    });
    const img = container.querySelector('img');
    expect(img!.getAttribute('loading')).toBe('lazy');
  });

  it('image has object-cover class', () => {
    const { container } = render(Artwork, {
      props: { src: 'https://example.com/cover.jpg' },
    });
    const img = container.querySelector('img');
    expect(img!.className).toContain('object-cover');
  });
});
