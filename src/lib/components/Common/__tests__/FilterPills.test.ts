// @vitest-environment jsdom
import { describe, it, expect, afterEach, vi } from 'vitest';
import { render, cleanup } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import FilterPills from '../FilterPills.svelte';

const options = [
  { id: 'all', label: 'All', count: 12 },
  { id: 'artists', label: 'Artists', count: 3 },
  { id: 'tracks', label: 'Tracks', count: 7 },
];

describe('FilterPills (decision 6 — pill filter row with counts)', () => {
  afterEach(() => cleanup());

  it('renders one pill per option with its mono count', () => {
    const { container } = render(FilterPills, {
      options,
      value: 'all',
      onchange: () => {},
      label: 'Filter results',
    });

    const group = container.querySelector('[role="group"]')!;
    expect(group).toHaveAccessibleName('Filter results');

    const buttons = container.querySelectorAll('button');
    expect(buttons).toHaveLength(3);
    expect(buttons[0]!.textContent).toContain('All');
    expect(buttons[0]!.textContent).toContain('12');
    expect(buttons[1]!.textContent).toContain('Artists');
    expect(buttons[1]!.textContent).toContain('3');
  });

  it('every pill is type="button" (would otherwise submit any wrapping <form>)', () => {
    const { container } = render(FilterPills, {
      options,
      value: 'all',
      onchange: () => {},
      label: 'Filter results',
    });

    for (const button of container.querySelectorAll('button')) {
      expect(button).toHaveAttribute('type', 'button');
    }
  });

  it('marks only the active pill with aria-pressed and a surface step', () => {
    const { container } = render(FilterPills, {
      options,
      value: 'tracks',
      onchange: () => {},
      label: 'Filter results',
    });

    const buttons = container.querySelectorAll('button');
    expect(buttons[0]).toHaveAttribute('aria-pressed', 'false');
    expect(buttons[2]).toHaveAttribute('aria-pressed', 'true');
    expect(buttons[2]!.getAttribute('style')).toContain('var(--color-surface-3)');
    expect(buttons[2]!.getAttribute('style')).toContain('var(--border)');
    // Inactive pills sit one surface step down with no border.
    expect(buttons[0]!.getAttribute('style')).toContain('var(--color-surface-1)');
    expect(buttons[0]!.getAttribute('style')).toContain('transparent');
  });

  it('never paints a pill amber — amber is reserved for the one primary action', () => {
    const { container } = render(FilterPills, {
      options,
      value: 'all',
      onchange: () => {},
      label: 'Filter results',
    });

    for (const button of container.querySelectorAll('button')) {
      const style = button.getAttribute('style')!;
      expect(style).not.toContain('var(--accent)');
      expect(style).not.toContain('backdrop-filter');
    }
  });

  it('reports the clicked pill id through onchange', async () => {
    const user = userEvent.setup();
    const onchange = vi.fn();
    const { container } = render(FilterPills, {
      options,
      value: 'all',
      onchange,
      label: 'Filter results',
    });

    await user.click(container.querySelectorAll('button')[1]!);
    expect(onchange).toHaveBeenCalledWith('artists');
  });
});
