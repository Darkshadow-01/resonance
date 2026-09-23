// @vitest-environment jsdom
import { describe, it, expect, afterEach } from 'vitest';
import { render, cleanup } from '@testing-library/svelte';
import Skeleton from '../Skeleton.svelte';

describe('Skeleton', () => {
  afterEach(() => cleanup());

  it('renders a block with default styles', () => {
    const { container } = render(Skeleton);
    const el = container.querySelector('.skeleton');
    expect(el).toBeInTheDocument();
    expect(el!.getAttribute('aria-hidden')).toBe('true');
    expect(el!.getAttribute('style')).toContain('width: 100%');
    expect(el!.getAttribute('style')).toContain('height: 1rem');
  });

  it('applies custom width, height, radius', () => {
    const { container } = render(Skeleton, {
      props: { width: '10rem', height: '2rem', radius: '9999px' },
    });
    const el = container.querySelector('.skeleton')!;
    expect(el.getAttribute('style')).toContain('width: 10rem');
    expect(el.getAttribute('style')).toContain('height: 2rem');
    expect(el.getAttribute('style')).toContain('border-radius: 9999px');
  });

  it('accepts extra class names', () => {
    const { container } = render(Skeleton, { props: { class: 'aspect-square' } });
    const el = container.querySelector('.skeleton')!;
    expect(el.className).toContain('aspect-square');
  });

  it('is hidden from assistive tech', () => {
    const { container } = render(Skeleton);
    expect(container.querySelector('[aria-hidden="true"]')).toBeInTheDocument();
  });
});
