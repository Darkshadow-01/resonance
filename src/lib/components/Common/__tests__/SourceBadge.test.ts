// @vitest-environment jsdom
import { describe, it, expect } from 'vitest';
import { render, screen, cleanup } from '@testing-library/svelte';
import { afterEach } from 'vitest';
import SourceBadge from '../SourceBadge.svelte';
import SectionHeader from '../SectionHeader.svelte';

afterEach(cleanup);

describe('SourceBadge (ticket 34 provenance chip)', () => {
  it('says Server and explains the server answer on hover', () => {
    render(SourceBadge, { props: { source: 'server' } });
    const badge = screen.getByText('Server');
    expect(badge).toHaveAttribute('data-source', 'server');
    expect(badge.getAttribute('title')).toMatch(/your music server/i);
  });

  it('says Local and states it is not from the server', () => {
    render(SourceBadge, { props: { source: 'local' } });
    const badge = screen.getByText('Local');
    expect(badge).toHaveAttribute('data-source', 'local');
    expect(badge.getAttribute('title')).toMatch(/not from the server/i);
  });

  it('never mislabels local data as a server answer', () => {
    const { container } = render(SourceBadge, { props: { source: 'local' } });
    expect(container.textContent).not.toContain('Server');
  });
});

describe('SectionHeader badge slot', () => {
  it('renders the provenance chip beside the title when asked', () => {
    render(SectionHeader, { props: { title: 'Top Songs', count: 3, badge: 'server' } });
    expect(screen.getByRole('heading', { name: 'Top Songs' })).toBeInTheDocument();
    expect(screen.getByText('Server')).toBeInTheDocument();
    expect(screen.getByText('3')).toBeInTheDocument();
  });

  it('renders no chip when the prop is omitted (every existing caller)', () => {
    render(SectionHeader, { props: { title: 'Recently Added', count: 6 } });
    expect(screen.getByRole('heading', { name: 'Recently Added' })).toBeInTheDocument();
    expect(screen.queryByText('Server')).not.toBeInTheDocument();
    expect(screen.queryByText('Local')).not.toBeInTheDocument();
  });
});
