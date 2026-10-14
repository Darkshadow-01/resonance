<script lang="ts" generics="T">
  import { onMount, tick } from 'svelte';
  import type { Snippet } from 'svelte';

  /**
   * Dependency-free fixed-pitch virtualizer for long lists and card grids.
   *
   * Design notes:
   * - Lists at or under `threshold` rows render in full — virtualization is
   *   a high-volume tool, not a default (~50 rows ≈ one loaded page: below
   *   that the DOM is cheap and windowing only costs scroll fidelity).
   * - Windowing is spacer-based (top/bottom padding divs), so the scrollbar
   *   length is correct and rows keep normal document flow — keyboard focus,
   *   selection and per-row context actions behave exactly as in an
   *   unvirtualized list because every rendered row IS a real row.
   * - A11y contract: `role="list"` + `role="listitem"` wrappers carrying
   *   `aria-setsize` (total, not rendered count) and `aria-posinset`, so
   *   screen readers still announce "3 of 5,000" with 30 rows in the DOM.
   * - The row height is measured from the first rendered row (fallback:
   *   `itemHeight`), so mobile rows that grow (e.g. the 44px touch overflow
   *   in TrackRow) re-flow the window instead of drifting.
   * - Grid mode: pass `gridClass` (the caller's responsive grid classes —
   *   incl. its row-gap, mirrored by `gap`) and the root becomes the grid;
   *   windowing then steps in whole grid ROWS (items/cols), with the column
   *   count read from the resolved `grid-template-columns` so every
   *   breakpoint windows against the columns actually on screen (the
   *   declared `columns` max is the fallback where no layout exists, e.g.
   *   jsdom). Spacers span the full row (`grid-column: 1 / -1`).
   * - Arrow keys move row focus (list pattern); focusing a row also aligns
   *   the window onto it (scrollTop is adjusted before the row is queried),
   *   so the focused row is always mounted when focus lands. A user scroll
   *   that carries focus out of the window simply unmounts the row and
   *   focus falls to <body> — standard virtual-list behavior; pinning the
   *   window to a stale focus instead would blank the viewport.
   * - Scroll position is restored when the list changes identity/length
   *   (e.g. a reorder or reload that clamps the scroller).
   */
  let {
    items,
    row,
    ariaLabel,
    itemHeight = 56,
    overscan = 6,
    threshold = 50,
    gap = 2,
    gridClass = '',
    columns = 1,
  }: {
    items: T[];
    /** Renders one row's content; the wrapper supplies the listitem semantics. */
    row: Snippet<[T, number]>;
    ariaLabel?: string;
    /** Estimated row height in px, used until the first real measurement. */
    itemHeight?: number;
    /** Window units (rows/lines) kept painted above/below the viewport. */
    overscan?: number;
    /** Above this many items the list windows; at or below it renders all. */
    threshold?: number;
    /** Vertical spacing between rows, mirrored in the spacer math. */
    gap?: number;
    /**
     * CSS classes that lay the root out as a responsive grid. The classes
     * must carry the grid's own row-gap — `gap` below has to mirror it so
     * the spacer math matches the real pitch.
     */
    gridClass?: string;
    /** Widest column count of `gridClass`; used until the browser reports a resolved template. */
    columns?: number;
  } = $props();

  let rootEl: HTMLDivElement | undefined = $state(undefined);
  let scrollTop = $state(0);
  let viewportH = $state(0);
  let viewportW = $state(0);
  let measuredH = $state<number | null>(null);
  let focusedIndex = $state<number | null>(null);

  /** Measured row height, falling back to the estimate until first layout. */
  const rowH = $derived(measuredH ?? itemHeight);

  let scroller: HTMLElement | null = null;
  let lastLength = -1;

  const virtualized = $derived(items.length > threshold);
  const pitch = $derived(rowH + gap);

  /**
   * Effective column count: the resolved grid template when the browser
   * reports one, else the declared `columns` max. Reads `viewportW` so a
   * width-only resize (media query crossing) re-reads the template even
   * when clientHeight — and therefore every other input — is unchanged.
   */
  const cols = $derived.by(() => {
    if (!gridClass) return 1;
    void viewportW;
    const template = rootEl ? getComputedStyle(rootEl).gridTemplateColumns : '';
    const tracks = template ? template.trim().split(/\s+/).filter((t) => t && t !== 'none') : [];
    return tracks.length > 0 ? tracks.length : Math.max(1, columns);
  });

  /** Window units: whole grid lines in grid mode, single rows in list mode. */
  const units = $derived(gridClass ? Math.ceil(items.length / cols) : items.length);

  /** How many units the window covers, incl. overscan on both sides. */
  const visible = $derived.by(() => {
    // Before the first layout pass clientHeight is 0 — paint a fixed slice
    // (12 + overscan units) rather than the whole list.
    const view = viewportH > 0 ? viewportH : rowH * 12;
    return Math.ceil(view / pitch) + overscan * 2;
  });

  const visibleRange = $derived.by(() => {
    if (!virtualized) return { start: 0, end: units };
    const first = Math.floor(scrollTop / pitch);
    const start = Math.max(0, first - overscan);
    return { start, end: Math.min(units, start + visible) };
  });

  const entries = $derived.by(() => {
    const from = gridClass ? visibleRange.start * cols : visibleRange.start;
    const to = gridClass ? visibleRange.end * cols : visibleRange.end;
    return items.slice(from, to).map((item, i) => ({ item, index: from + i }));
  });

  const topPad = $derived.by(() => {
    const start = visibleRange.start;
    if (start <= 0) return 0;
    // A grid spacer is a grid row of its own: the row-gap beside it is
    // already inside `pitch`, so the spacer body loses one gap.
    return gridClass ? start * pitch - gap : start * pitch;
  });

  const bottomPad = $derived.by(() => {
    const rem = units - visibleRange.end;
    if (rem <= 0) return 0;
    return gridClass ? rem * pitch - gap : rem * pitch;
  });

  /** Grid spacers span the whole row so they never take a grid column. */
  function spacerStyle(height: number): string {
    return gridClass ? `height: ${height}px; grid-column: 1 / -1;` : `height: ${height}px;`;
  }

  function findScroller(): HTMLElement | null {
    let node: HTMLElement | null = rootEl?.parentElement ?? null;
    while (node) {
      const overflowY = getComputedStyle(node).overflowY;
      if (overflowY === 'auto' || overflowY === 'scroll') return node;
      node = node.parentElement;
    }
    return null;
  }

  function rowIndex(from: EventTarget | null): number | null {
    let node = from instanceof Element ? from : null;
    while (node && node !== rootEl) {
      const raw = node.getAttribute('data-vl-index');
      if (raw != null) {
        const n = Number(raw);
        return Number.isFinite(n) ? n : null;
      }
      node = node.parentElement;
    }
    return null;
  }

  /**
   * The control arrow navigation focuses for a row — the first focusable
   * inside its wrapper (or the wrapper itself when it is focusable). The
   * keydown guard below treats it as "the row" rather than "a control in
   * the row", so arrows keep moving between rows once focus lands there.
   */
  function primaryControl(wrapper: Element | null): HTMLElement | null {
    if (!wrapper) return null;
    if (wrapper.matches('button, a, [tabindex], [role="button"]')) return wrapper as HTMLElement;
    return wrapper.querySelector<HTMLElement>('[tabindex="0"], [role="button"], button, a');
  }

  async function focusRow(index: number) {
    const len = items.length;
    if (len === 0) return;
    const target = Math.max(0, Math.min(len - 1, index));
    focusedIndex = target;
    if (virtualized) {
      const { start, end } = visibleRange;
      if (target < start || target >= end) {
        // Jump (End/Home/arrow past the edge): move the window onto the
        // target BEFORE it is rendered, so the row exists to receive focus.
        // The window aligns on the target's grid line (grid mode) so the
        // line's pitch is the unit the spacers are built from.
        const unit = gridClass ? Math.floor(target / cols) : target;
        const want = Math.max(0, unit * pitch);
        scrollTop = want;
        if (scroller) scroller.scrollTop = want;
      }
    }
    await tick();
    const wrapper = rootEl?.querySelector<HTMLElement>(`[data-vl-index="${target}"]`);
    if (!wrapper) return;
    const focusable = primaryControl(wrapper);
    focusable?.focus();
    try {
      // jsdom has no scrollIntoView; the real browser scrolls the app's
      // main scroller, which feeds scrollTop back into the window.
      focusable?.scrollIntoView?.({ block: 'nearest' });
    } catch {
      /* environment without layout */
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Home' && e.key !== 'End') {
      return;
    }
    // Focus on a nested control inside a row (reorder/star/⋯): arrows belong
    // to that control's context or the native scroller, not to row
    // navigation. The row's OWN primary control is where row navigation
    // lands focus, so from there arrows keep moving between rows.
    const active = document.activeElement;
    if (active instanceof HTMLElement) {
      const wrapper = active.closest('[data-vl-index]');
      if (active !== primaryControl(wrapper) && active.closest('button, a, input, select, textarea')) {
        return;
      }
    }
    const current = rowIndex(active) ?? focusedIndex ?? 0;
    let target: number;
    if (e.key === 'ArrowDown') target = current + 1;
    else if (e.key === 'ArrowUp') target = current - 1;
    else if (e.key === 'Home') target = 0;
    else target = items.length - 1;
    if (target < 0 || target >= items.length || target === current) {
      // Still consume the key so ArrowUp/ArrowDown don't scroll the page
      // out from under the row that holds focus.
      e.preventDefault();
      return;
    }
    e.preventDefault();
    void focusRow(target);
  }

  function handleFocusin(e: FocusEvent) {
    const idx = rowIndex(e.target);
    if (idx != null) focusedIndex = idx;
  }

  function handleFocusout(e: FocusEvent) {
    const to = e.relatedTarget;
    if (to instanceof Node && rootEl?.contains(to)) return;
    focusedIndex = null;
  }

  onMount(() => {
    scroller = findScroller() ?? (document.scrollingElement as HTMLElement | null);
    scrollTop = scroller?.scrollTop ?? 0;
    viewportH = scroller?.clientHeight ?? 0;
    viewportW = window.innerWidth;

    // Keyboard/focus listeners are attached imperatively: the container is
    // a `role="list"` (non-interactive) element, and declarative handlers
    // on it trip the a11y compiler rule — same behavior, no warning.
    const container = rootEl;
    container?.addEventListener('keydown', handleKeydown);
    container?.addEventListener('focusin', handleFocusin);
    container?.addEventListener('focusout', handleFocusout);

    // Capture-phase on window: element `scroll` events don't bubble, but
    // they do propagate through capture, so one listener covers the app's
    // `#main-content` scroller and the document scroller alike.
    const onScroll = () => {
      if (!virtualized) return;
      const next = scroller?.scrollTop ?? 0;
      if (next !== scrollTop) scrollTop = next;
    };
    const onResize = () => {
      viewportH = scroller?.clientHeight ?? 0;
      viewportW = window.innerWidth;
    };
    window.addEventListener('scroll', onScroll, true);
    window.addEventListener('resize', onResize);

    return () => {
      container?.removeEventListener('keydown', handleKeydown);
      container?.removeEventListener('focusin', handleFocusin);
      container?.removeEventListener('focusout', handleFocusout);
      window.removeEventListener('scroll', onScroll, true);
      window.removeEventListener('resize', onResize);
    };
  });

  // Measure the first rendered row (real height incl. touch-sized rows) and
  // keep the window honest when the list changes. Runs post-flush, so the
  // DOM already reflects the new window when it reads.
  $effect(() => {
    void entries.length;
    void visibleRange.start;
    void rowH;
    const first = rootEl?.querySelector<HTMLElement>('[data-vl-index]');
    const measured = first?.offsetHeight ?? 0;
    if (measured > 0 && Math.abs(measured - rowH) > 0.5) measuredH = measured;
  });

  // Scroll restoration on list change: a reorder/reload can clamp the
  // scroller (or remount rows); restore the last known position when the
  // list length changes.
  $effect(() => {
    const len = items.length;
    const prev = lastLength;
    lastLength = len;
    if (prev < 0 || len === prev || !scroller || scrollTop <= 0) return;
    const want = scrollTop;
    if ((scroller.scrollTop ?? 0) !== want) {
      scroller.scrollTop = want;
      scrollTop = want;
    }
  });
</script>

<div bind:this={rootEl} class="virtual-list {gridClass}" role="list" aria-label={ariaLabel}>
  {#if virtualized && topPad > 0}
    <div aria-hidden="true" style={spacerStyle(topPad)}></div>
  {/if}

  {#each entries as entry (entry.index)}
    <div
      class="virtual-list-item"
      data-vl-index={entry.index}
      role="listitem"
      aria-setsize={items.length}
      aria-posinset={entry.index + 1}
      style={gridClass ? undefined : `margin-bottom: ${gap}px;`}
    >
      {@render row(entry.item, entry.index)}
    </div>
  {/each}

  {#if virtualized && bottomPad > 0}
    <div aria-hidden="true" style={spacerStyle(bottomPad)}></div>
  {/if}
</div>
