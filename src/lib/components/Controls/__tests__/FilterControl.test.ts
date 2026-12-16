// @vitest-environment jsdom
import { describe, it, expect, vi, afterEach } from 'vitest';
import { render, screen, fireEvent, within, cleanup } from '@testing-library/svelte';
import FilterControl from '../FilterControl.svelte';

afterEach(cleanup);

const options = [
  { value: 'Jazz', label: 'Jazz' },
  { value: 'Rock', label: 'Rock' },
];

interface ControlProps {
  options: readonly Array<{ value: string; label: string }>;
  value?: string;
  label?: string;
  allLabel?: string;
  disabled?: boolean;
  loading?: boolean;
  error?: string;
  onchange: (value: string) => void;
}

function renderControl(overrides: Partial<ControlProps> = {}) {
  return render(FilterControl, {
    options,
    value: '',
    label: 'Genre',
    onchange: vi.fn(),
    ...overrides,
  } as ControlProps);
}

describe('FilterControl rendering', () => {
  it('prepends an All entry and lists the options', () => {
    renderControl();
    const select = screen.getByLabelText('Genre') as HTMLSelectElement;
    expect([...select.options].map((o) => o.value)).toEqual(['', 'Jazz', 'Rock']);
    expect([...select.options].map((o) => o.textContent)).toEqual(['All', 'Jazz', 'Rock']);
    expect(select.value).toBe('');
  });

  it('marks the active filter with data-active (amber tint hook)', () => {
    renderControl({ value: 'Jazz' });
    expect(screen.getByLabelText('Genre')).toHaveAttribute('data-active', 'true');
  });

  it('clears the active marker when back on All', () => {
    renderControl({ value: '' });
    expect(screen.getByLabelText('Genre')).not.toHaveAttribute('data-active');
  });
});

describe('FilterControl interaction', () => {
  it('emits the chosen value', async () => {
    const onchange = vi.fn();
    renderControl({ onchange });
    await fireEvent.change(screen.getByLabelText('Genre'), { target: { value: 'Rock' } });
    expect(onchange).toHaveBeenCalledWith('Rock');
  });

  it('emits empty string when returning to All', async () => {
    const onchange = vi.fn();
    renderControl({ value: 'Jazz', onchange });
    await fireEvent.change(screen.getByLabelText('Genre'), { target: { value: '' } });
    expect(onchange).toHaveBeenCalledWith('');
  });

  it('shows a reset that clears an active filter', async () => {
    const onchange = vi.fn();
    renderControl({ value: 'Jazz', onchange });
    await fireEvent.click(screen.getByRole('button', { name: 'Clear genre filter' }));
    expect(onchange).toHaveBeenCalledWith('');
  });

  it('hides reset when no filter is active', () => {
    renderControl({ value: '' });
    expect(screen.queryByRole('button', { name: /Clear/ })).toBeNull();
  });
});

describe('FilterControl states', () => {
  it('loading: rendered, disabled and announced busy', () => {
    renderControl({ options: [], loading: true });
    const select = screen.getByLabelText('Genre');
    expect(select).toBeDisabled();
    expect(select).toHaveAttribute('aria-busy', 'true');
  });

  it('error: rendered, disabled, message in a role=alert', () => {
    renderControl({ options: [], error: 'Filter could not be applied.' });
    const select = screen.getByLabelText('Genre');
    expect(select).toBeDisabled();
    expect(screen.getByRole('alert')).toHaveTextContent('Filter could not be applied.');
  });

  it('empty + idle: renders nothing (the list EmptyState owns the moment)', () => {
    const { container } = renderControl({ options: [] });
    expect(container.querySelector('select')).toBeNull();
    expect(screen.queryByRole('group', { name: 'Genre controls' })).toBeNull();
  });

  it('disabled prop makes the control inert in the DOM', () => {
    renderControl({ disabled: true, value: 'Jazz' });
    expect(screen.getByLabelText('Genre')).toBeDisabled();
    expect(screen.getByRole('button', { name: /Clear/ })).toBeDisabled();
  });

  it('group is named for AT', () => {
    renderControl();
    expect(screen.getByRole('group', { name: 'Genre controls' })).toBeInTheDocument();
    expect(within(screen.getByRole('group')).getByLabelText('Genre')).toBeInTheDocument();
  });
});
