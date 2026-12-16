// @vitest-environment jsdom
import { describe, it, expect, afterEach } from 'vitest';
import { render, cleanup } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import Heading from '../Heading.svelte';

function textSnippet(text: string) {
  return createRawSnippet(() => ({
    render: () => `<span>${text}</span>`,
  }));
}

describe('Heading', () => {
  afterEach(() => cleanup());

  it('renders h1 by default', () => {
    const { container } = render(Heading, {
      props: { children: textSnippet('Hello') },
    });
    const el = container.querySelector('h1');
    expect(el).toBeInTheDocument();
    expect(el).toHaveTextContent('Hello');
    expect(el!.className).toContain('heading-1');
    expect(el!.className).toContain('heading-serif');
  });

  it('renders correct level tag', () => {
    const { container } = render(Heading, {
      props: { level: 3, children: textSnippet('Section') },
    });
    const el = container.querySelector('h3');
    expect(el).toBeInTheDocument();
    expect(el!.className).toContain('heading-3');
  });

  it('omits serif class when serif=false', () => {
    const { container } = render(Heading, {
      props: { level: 2, serif: false, children: textSnippet('Sans') },
    });
    const el = container.querySelector('h2')!;
    expect(el.className).not.toContain('heading-serif');
    expect(el.className).toContain('heading-2');
  });

  it('merges extra class names', () => {
    const { container } = render(Heading, {
      props: { level: 1, class: 'mb-8', children: textSnippet('Title') },
    });
    const el = container.querySelector('h1')!;
    expect(el.className).toContain('mb-8');
  });

  it('renders without children', () => {
    const { container } = render(Heading, { props: { level: 4 } });
    const el = container.querySelector('h4');
    expect(el).toBeInTheDocument();
    expect(el!.className).toContain('heading-4');
  });
});
