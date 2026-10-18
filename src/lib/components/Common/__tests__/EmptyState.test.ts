// @vitest-environment jsdom
import { describe, it, expect, vi, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent } from '@testing-library/svelte';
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

  // Density, not voice. A route whose whole content is absent is a page-level
  // event; a section that is empty inside an otherwise-populated page is a
  // note. These pin that the difference is only the air around it.
  it('is a page-level event by default', () => {
    render(EmptyState, { props: { title: 'Empty' } });
    const status = screen.getByRole('status');
    expect(status.className).toContain('py-24');
  });

  it('is a quiet note at section density and still announces', () => {
    render(EmptyState, { props: { title: 'Empty', size: 'section' } });
    const status = screen.getByRole('status');
    expect(status.className).toContain('py-10');
    expect(status.className).not.toContain('py-24');
    expect(status).toHaveAttribute('aria-live', 'polite');
  });

  it('keeps the same voice at section density as at page density', () => {
    render(EmptyState, { props: { title: 'Nothing played yet', size: 'section' } });
    const title = screen.getByText('Nothing played yet');
    expect(title.tagName).toBe('H2');
    expect(title.className).toContain('heading-3');
    expect(title.className).toContain('heading-serif');
  });

  it('scales the icon down with the density', () => {
    const { container } = render(EmptyState, {
      props: { title: 'Empty', icon: MockIcon, size: 'section' },
    });
    const iconContainer = container.querySelector('[aria-hidden="true"]');
    expect(iconContainer!.className).toContain('w-11');
    expect(iconContainer!.className).not.toContain('w-16');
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

  it('fires the primary action callback when activated and renders a type=button (sub-item A)', () => {
    const onclick = vi.fn();
    render(EmptyState, {
      props: {
        title: 'Empty',
        action: { label: 'Sync library', onclick },
      },
    });
    const btn = screen.getByRole('button', { name: 'Sync library' });
    // Never a stray form submit: standalone actions are type="button".
    expect(btn).toHaveAttribute('type', 'button');

    fireEvent.click(btn);

    expect(onclick).toHaveBeenCalledTimes(1);
  });

  it('fires the secondary action callback when activated (sub-item A)', () => {
    const onclick = vi.fn();
    render(EmptyState, {
      props: {
        title: 'Empty',
        secondaryAction: { label: 'Dismiss', onclick },
      },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));
    expect(onclick).toHaveBeenCalledTimes(1);
  });

  it('renders no control at all for a label-only action (runtime guard, sub-item A)', () => {
    const { container } = render(EmptyState, {
      props: {
        title: 'Empty',
        // The prop type forbids an action without href/onclick at compile time;
        // cast it past the types to prove the runtime guard refuses to render
        // a button that does nothing.
        action: { label: 'Nothing to do' } as unknown as { label: string; href: string },
      },
    });
    expect(container.querySelector('button')).toBeNull();
    expect(container.querySelector('a[href]')).toBeNull();
    // The empty-state content itself still renders — only the dead control is dropped.
    expect(screen.getByRole('status')).toHaveTextContent('Empty');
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
