// @vitest-environment jsdom
import { describe, it, expect, afterEach } from 'vitest';
import { render, screen, cleanup } from '@testing-library/svelte';
import SectionHeader from '../SectionHeader.svelte';

describe('SectionHeader', () => {
  afterEach(() => cleanup());

  it('keeps the full section title reachable when it truncates', () => {
    render(SectionHeader, { props: { title: 'Recently played' } });

    const heading = screen.getByRole('heading', { level: 2, name: 'Recently played' });
    expect(heading).toHaveClass('truncate');
    expect(heading).toHaveAttribute('title', 'Recently played');
  });

  it('renders the quiet count beside the title', () => {
    render(SectionHeader, { props: { title: 'Albums', count: 12 } });

    expect(screen.getByText('Albums')).toHaveAttribute('title', 'Albums');
    expect(screen.getByText('12')).toBeInTheDocument();
  });
});
