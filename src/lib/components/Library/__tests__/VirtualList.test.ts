// @vitest-environment jsdom
import { describe, it, expect, afterEach } from 'vitest';
import { render, cleanup, fireEvent, waitFor } from '@testing-library/svelte';
import { tick } from 'svelte';
import VirtualListHarness from './VirtualListHarness.svelte';

type Row = { id: number };

const rows = (n: number): Row[] => Array.from({ length: n }, (_, i) => ({ id: i }));

afterEach(cleanup);

/** Every mounted row wrapper (`data-vl-index` is the window's contract). */
function mountedRows(container: Element): HTMLElement[] {
  return [...container.querySelectorAll<HTMLElement>('[data-vl-index]')];
}

function scrollerOf(container: Element): HTMLElement {
  return container.querySelector<HTMLElement>('[data-testid="harness-scroller"]')!;
}

function activeRowIndex(): string | null {
  const row = document.activeElement?.closest('[data-vl-index]');
  return row instanceof HTMLElement ? row.getAttribute('data-vl-index') : null;
}

async function scrollTo(scroller: HTMLElement, top: number): Promise<void> {
  scroller.scrollTop = top;
  await fireEvent.scroll(scroller);
}

describe('VirtualList', () => {
  it('windows a large list — only a bounded slice of a 1000-row list reaches the DOM', () => {
    const { container } = render(VirtualListHarness, { props: { items: rows(1000) } });

    const mounted = mountedRows(container);
    expect(mounted.length).toBeGreaterThan(0);
    expect(mounted.length).toBeLessThan(60);

    // A11y contract survives windowing: setsize is the FULL list, not the window.
    expect(mounted[0]).toHaveAttribute('aria-setsize', '1000');
    expect(mounted[0]).toHaveAttribute('aria-posinset', '1');
    expect(mounted[0]).toHaveAttribute('role', 'listitem');
  });

  it('renders a short list in full — at the threshold, no windowing, no spacers', () => {
    const { container } = render(VirtualListHarness, { props: { items: rows(50) } });

    expect(mountedRows(container)).toHaveLength(50);
    expect(container.querySelector('.virtual-list > [aria-hidden="true"]')).toBeNull();
  });

  it('windows just past the threshold — one row more starts the window', () => {
    const { container } = render(VirtualListHarness, { props: { items: rows(51) } });

    const mounted = mountedRows(container);
    expect(mounted.length).toBeGreaterThan(0);
    expect(mounted.length).toBeLessThan(51);
    expect(container.querySelector('.virtual-list > [aria-hidden="true"]')).not.toBeNull();
  });

  it('arrow keys walk rows over the window — focus moves and the next row mounts', async () => {
    const { container } = render(VirtualListHarness, { props: { items: rows(200) } });
    const mounted = mountedRows(container);
    const last = mounted[mounted.length - 1]!;
    const lastIndex = Number(last.getAttribute('data-vl-index'));

    last.querySelector<HTMLButtonElement>('[data-testid="row-primary"]')!.focus();
    expect(activeRowIndex()).toBe(String(lastIndex));

    await fireEvent.keyDown(last, { key: 'ArrowDown' });

    // The window jumps first, so the row beyond the edge exists to take focus.
    await waitFor(() => expect(activeRowIndex()).toBe(String(lastIndex + 1)));
    expect(container.querySelector(`[data-vl-index="${lastIndex + 1}"]`)).not.toBeNull();
  });

  it('End/Home jump the window to the last/first row and arrows step from there', async () => {
    const { container } = render(VirtualListHarness, { props: { items: rows(200) } });
    const list = container.querySelector('.virtual-list')!;

    await fireEvent.keyDown(list, { key: 'End' });
    await waitFor(() => expect(activeRowIndex()).toBe('199'));

    await fireEvent.keyDown(document.activeElement!, { key: 'ArrowUp' });
    await waitFor(() => expect(activeRowIndex()).toBe('198'));

    await fireEvent.keyDown(document.activeElement!, { key: 'Home' });
    await waitFor(() => expect(activeRowIndex()).toBe('0'));
  });

  it('keeps arrows away from nested row controls (star/⋯), which own their keys', async () => {
    const { container } = render(VirtualListHarness, { props: { items: rows(200) } });
    const action = mountedRows(container)[0]!.querySelector<HTMLButtonElement>(
      '[data-testid="row-action"]',
    )!;
    action.focus();

    await fireEvent.keyDown(action, { key: 'ArrowDown' });
    await tick();

    expect(document.activeElement).toBe(action);
    expect(activeRowIndex()).toBe('0');
  });

  it('restores the scroll position when the list length changes', async () => {
    const { container, rerender } = render(VirtualListHarness, { props: { items: rows(200) } });
    const scroller = scrollerOf(container);

    await scrollTo(scroller, 500);
    // Window followed the scroll: row 0 fell out of the top (500px / 58px
    // pitch = row 8, minus 6 overscan → first mounted row is 2).
    await waitFor(() => expect(mountedRows(container)[0]).toHaveAttribute('data-vl-index', '2'));

    // Simulate the clamp a real browser applies when the list is replaced.
    scroller.scrollTop = 0;
    rerender({ items: rows(240) });

    await waitFor(() => expect(scroller.scrollTop).toBe(500));
  });

  describe('grid mode', () => {
    it('windows a card grid by whole lines — bounded DOM, grid classes on the root', () => {
      const { container } = render(VirtualListHarness, {
        props: {
          items: rows(1000),
          gridClass: 'grid grid-cols-3 sm:grid-cols-4 gap-5',
          columns: 6,
          itemHeight: 240,
          gap: 20,
        },
      });

      const mounted = mountedRows(container);
      expect(mounted.length).toBeGreaterThan(0);
      // 12 visible + 2×6 overscan lines × 6 columns = 144 cards, not 1000.
      expect(mounted.length).toBeLessThan(200);
      expect(container.querySelector('.virtual-list')).toHaveClass('grid', 'grid-cols-3');
      // Row spacing belongs to the grid's own gap, not an inline margin.
      expect(mounted[0]!.getAttribute('style')).toBeNull();
    });

    it('steps the window in grid lines and spans spacers across the row', async () => {
      const { container } = render(VirtualListHarness, {
        props: {
          items: rows(1000),
          gridClass: 'grid grid-cols-3 sm:grid-cols-4 gap-5',
          columns: 6,
          itemHeight: 240,
          gap: 20,
        },
      });
      const scroller = scrollerOf(container);

      // 2600px / 260px pitch = line 10, minus 6 overscan → line 4 → item 24.
      await scrollTo(scroller, 2600);
      await waitFor(() => expect(mountedRows(container)[0]).toHaveAttribute('data-vl-index', '24'));

      const spacer = container.querySelector<HTMLElement>('.virtual-list > [aria-hidden="true"]')!;
      // 4 hidden lines × 260px pitch − one grid gap beside the spacer.
      expect(spacer).toHaveStyle({ height: '1020px', gridColumn: '1 / -1' });
    });

    it('renders a short grid in full at the threshold', () => {
      const { container } = render(VirtualListHarness, {
        props: {
          items: rows(30),
          gridClass: 'grid grid-cols-3 gap-5',
          columns: 6,
          gap: 20,
        },
      });

      expect(mountedRows(container)).toHaveLength(30);
      expect(container.querySelector('.virtual-list > [aria-hidden="true"]')).toBeNull();
    });
  });
});
