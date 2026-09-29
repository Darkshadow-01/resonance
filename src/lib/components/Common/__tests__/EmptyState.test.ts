// @vitest-environment jsdom
import { describe, it, expect, vi, afterEach } from 'vitest';
import { render, screen, cleanup } from '@testing-library/svelte';
import EmptyState from '../EmptyState.svelte';

function MockIcon() {
  return { $$render: () => '<svg data-testid="mock-icon"></svg>' };
}

describe('EmptyState', () => {
  afterEach(() => {
    cleanup();
  });

  it('renders title text as a serif heading-3 (review finding 4)', () => {
    render(EmptyState, { props: { title: 'No results found' } });
    expect(screen.getByRole('status')).toHaveTextContent('No results found');
    const title = screen.getByText('No results found');
    expect(title.tagName).toBe('H2');
    expect(title.className).toContain('heading-3');
    expect(title.className).toContain('heading-serif');
  });

  it('renders description when provided', () => {
    render(EmptyState, {
      props: {
        title: 'Empty',
        description: 'Try something else.',
      },
    });
    expect(screen.getByText('Try something else.')).toBeInTheDocument();
  });

  it('does not render description when not provided', () => {
    render(EmptyState, { props: { title: 'Empty' } });
    expect(screen.queryByRole('status').querySelector('p')).toBeNull();
  });

  it('renders icon container when icon provided', () => {
    const { container } = render(EmptyState, {
      props: {
        title: 'Empty',
        icon: MockIcon,
      },
    });
    const iconContainer = container.querySelector('[aria-hidden="true"]');
    expect(iconContainer).toBeInTheDocument();
    expect(iconContainer!.className).toContain('rounded-full');
  });

  it('does not render icon when not provided', () => {
    const { container } = render(EmptyState, { props: { title: 'Empty' } });
    expect(container.querySelector('[data-testid="mock-icon"]')).toBeNull();
  });

  it('renders primary action as button when no href', () => {
    const onclick = vi.fn();
    render(EmptyState, {
      props: {
        title: 'Empty',
        action: { label: 'Try again', onclick },
      },
    });
    const btn = screen.getByRole('button', { name: 'Try again' });
    expect(btn).toBeInTheDocument();
  });

  it('renders primary action as link when href provided', () => {
    render(EmptyState, {
      props: {
        title: 'Empty',
        action: { label: 'Go home', href: '/' },
      },
    });
    const link = screen.getByRole('link', { name: 'Go home' });
    expect(link).toBeInTheDocument();
    expect(link.getAttribute('href')).toBe('/');
  });

  it('renders secondary action when provided', () => {
    const onclick = vi.fn();
    render(EmptyState, {
      props: {
        title: 'Empty',
        secondaryAction: { label: 'Dismiss', onclick },
      },
    });
    expect(screen.getByRole('button', { name: 'Dismiss' })).toBeInTheDocument();
  });

  it('renders secondary action as link when href provided', () => {
    render(EmptyState, {
      props: {
        title: 'Empty',
        secondaryAction: { label: 'Learn more', href: '/help' },
      },
    });
    const link = screen.getByRole('link', { name: 'Learn more' });
    expect(link.getAttribute('href')).toBe('/help');
  });

  it('does not render actions when none provided', () => {
    const { container } = render(EmptyState, { props: { title: 'Empty' } });
    expect(container.querySelector('button')).toBeNull();
    expect(container.querySelector('a[href]')).toBeNull();
  });

  it('has role="status" for screen reader announcements', () => {
    render(EmptyState, { props: { title: 'Empty' } });
    expect(screen.getByRole('status')).toBeInTheDocument();
  });

  it('icon has aria-hidden="true"', () => {
    const { container } = render(EmptyState, {
      props: {
        title: 'Empty',
        icon: MockIcon,
      },
    });
    const iconContainer = container.querySelector('[aria-hidden="true"]');
    expect(iconContainer).toBeInTheDocument();
  });

  it('renders both primary and secondary actions together', () => {
    const onclick1 = vi.fn();
    const onclick2 = vi.fn();
    render(EmptyState, {
      props: {
        title: 'Empty',
        action: { label: 'Primary', onclick: onclick1 },
        secondaryAction: { label: 'Secondary', onclick: onclick2 },
      },
    });
    expect(screen.getByRole('button', { name: 'Primary' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Secondary' })).toBeInTheDocument();
  });
});
