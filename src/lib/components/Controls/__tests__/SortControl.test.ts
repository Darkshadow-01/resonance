// @vitest-environment jsdom
import { describe, it, expect, vi, afterEach } from 'vitest';
import { render, screen, fireEvent, cleanup } from '@testing-library/svelte';
import SortControl from '../SortControl.svelte';
import type { SortDirection, SortOption } from '$lib/services/sort';

afterEach(cleanup);

const options: SortOption[] = [
  { value: 'added', label: 'Date added' },
  { value: 'title', label: 'Title' },
  { value: 'artist', label: 'Artist' },
];

interface ControlProps {
  options: readonly SortOption[];
  value: string;
  direction?: SortDirection;
  label?: string;
  disabled?: boolean;
  defaultValue?: string;
  defaultDirection?: SortDirection;
  onchange: (value: string, direction: SortDirection) => void;
}

function renderControl(overrides: Partial<ControlProps> = {}) {
  return render(SortControl, {
    options,
    value: 'added',
    direction: 'desc',
    label: 'Sort albums',
    onchange: vi.fn(),
    ...overrides,
  } as ControlProps);
}

describe('SortControl rendering', () => {
  it('renders a labelled native select with every option', () => {
    renderControl();
    const select = screen.getByLabelText('Sort albums') as HTMLSelectElement;
    expect(select.tagName).toBe('SELECT');
    expect([...select.options].map((o) => o.value)).toEqual(['added', 'title', 'artist']);
    expect([...select.options].map((o) => o.textContent)).toEqual([
      'Date added',
      'Title',
      'Artist',
    ]);
    expect(select.value).toBe('added');
  });

  it('exposes a named group for AT', () => {
    renderControl();
    expect(screen.getByRole('group', { name: 'Sort albums controls' })).toBeInTheDocument();
  });

  it('shows the current direction and lets the user flip it', async () => {
    const onchange = vi.fn();
    renderControl({ direction: 'asc', onchange });
    const dir = screen.getByRole('button', { name: /Sorted ascending/ });
    expect(dir).toHaveAttribute('aria-pressed', 'false');
    await fireEvent.click(dir);
    expect(onchange).toHaveBeenCalledWith('added', 'desc');
  });

  it('passes desc → asc on toggle', async () => {
    const onchange = vi.fn();
    renderControl({ direction: 'desc', onchange });
    await fireEvent.click(screen.getByRole('button', { name: /Sorted descending/ }));
    expect(onchange).toHaveBeenCalledWith('added', 'asc');
  });
});

describe('SortControl interaction', () => {
  it('adopts the new key’s default direction when the key changes', async () => {
    const onchange = vi.fn();
    renderControl({ value: 'added', direction: 'desc', onchange });
    const select = screen.getByLabelText('Sort albums') as HTMLSelectElement;
    await fireEvent.change(select, { target: { value: 'title' } });
    // 'added' was desc — switching to 'title' must give A→Z, not Z→A.
    expect(onchange).toHaveBeenCalledWith('title', 'asc');
  });

  it('keeps the current direction when the key’s default is desc', async () => {
    const onchange = vi.fn();
    renderControl({ value: 'title', direction: 'asc', onchange });
    const select = screen.getByLabelText('Sort albums') as HTMLSelectElement;
    await fireEvent.change(select, { target: { value: 'added' } });
    expect(onchange).toHaveBeenCalledWith('added', 'desc');
  });

  it('keeps the direction when the same key is re-picked', async () => {
    const onchange = vi.fn();
    renderControl({ value: 'title', direction: 'desc', onchange });
    const select = screen.getByLabelText('Sort albums') as HTMLSelectElement;
    await fireEvent.change(select, { target: { value: 'title' } });
    expect(onchange).toHaveBeenCalledWith('title', 'desc');
  });

  it('disables the whole toolbar while the list is loading', () => {
    renderControl({ disabled: true });
    expect(screen.getByLabelText('Sort albums')).toBeDisabled();
    expect(screen.getByRole('button', { name: /Sorted/ })).toBeDisabled();
  });
});

describe('SortControl reset', () => {
  it('has no reset button while at the default', () => {
    renderControl({
      value: 'added',
      direction: 'desc',
      defaultValue: 'added',
      defaultDirection: 'desc',
    });
    expect(screen.queryByRole('button', { name: /Reset/ })).toBeNull();
  });

  it('offers reset when only the direction differs, restoring both', async () => {
    const onchange = vi.fn();
    renderControl({
      value: 'added',
      direction: 'asc',
      defaultValue: 'added',
      defaultDirection: 'desc',
      onchange,
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Reset sort albums to default' }));
    expect(onchange).toHaveBeenCalledWith('added', 'desc');
  });

  it('offers reset when the key differs', async () => {
    const onchange = vi.fn();
    renderControl({
      value: 'title',
      direction: 'asc',
      defaultValue: 'added',
      defaultDirection: 'desc',
      onchange,
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Reset sort albums to default' }));
    expect(onchange).toHaveBeenCalledWith('added', 'desc');
  });

  it('omits reset entirely when no default is supplied', () => {
    renderControl({ value: 'title' });
    expect(screen.queryByRole('button', { name: /Reset/ })).toBeNull();
  });
});
