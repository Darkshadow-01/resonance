/**
 * Reactive viewport shell tier (ticket 29).
 *
 * ONE pair of queries decides both the shell and the audio controller, so
 * crossing a boundary swaps them together.
 *
 * The three tiers are the design document's own (design/resonance-design-system.figcraft):
 *
 * | Tier    | Width      | Shell                                                    |
 * | ------- | ---------- | -------------------------------------------------------- |
 * | mobile  | ≤ 767px    | a full-width text tab bar at the bottom edge             |
 * | tablet  | 768–1099px | a text nav bar in the top edge, beside the wordmark       |
 * | desktop | ≥ 1100px   | a text rail down the left edge                            |
 *
 * That is Apple's own shape — `tab-bars.md › Best practices`: "a tab bar
 * converts to a sidebar on larger sizes" — with the middle step the design
 * adds: the tablet tier keeps the *content* full width and moves the
 * navigation to the top, which is what a 834px portrait window wants, and
 * what a squeezed sidebar does not.
 *
 * The desktop tier starts at 1100px rather than 768px because the design's
 * desktop rail is 248px wide: below 1100px a rail would eat a quarter of the
 * window, and the design's tablet tier exists for exactly that width.
 *
 * `ssr = false` (+layout.ts): this module only ever evaluates in a browser,
 * but the guards keep it import-safe in plain-Node test environments.
 */
const MOBILE_QUERY = '(max-width: 767px)';
const TABLET_QUERY = '(min-width: 768px) and (max-width: 1099px)';

class ViewportStore {
  /** True while the viewport is ≤767px wide → mobile shell + native audio. */
  isMobile = $state(false);
  /** True while the viewport is 768–1099px wide → tablet shell. */
  isTablet = $state(false);
  /** True once `init()` has read the queries and attached the listeners. */
  isReady = $state(false);

  private mobileMq: MediaQueryList | null = null;
  private tabletMq: MediaQueryList | null = null;

  constructor() {
    // Seed from the real queries so the first paint on a phone is already the
    // mobile shell — the old onMount() sniff flashed the sidebar for a frame.
    this.read();
  }

  /** Idempotent: re-reads the queries and (re)attaches the listeners. */
  init(): void {
    this.detach();
    this.read();
    if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
      this.mobileMq = window.matchMedia(MOBILE_QUERY);
      this.tabletMq = window.matchMedia(TABLET_QUERY);
      this.mobileMq.addEventListener('change', this.handleChange);
      this.tabletMq.addEventListener('change', this.handleChange);
    }
    this.isReady = true;
  }

  /** Detach the listeners; the flags keep their last values. */
  destroy(): void {
    this.detach();
    this.isReady = false;
  }

  private read(): void {
    const match =
      typeof window !== 'undefined' && typeof window.matchMedia === 'function'
        ? (query: string) => window.matchMedia(query)
        : null;
    const mobile = match?.(MOBILE_QUERY)?.matches ?? false;
    // The tiers are exclusive by construction, not by the queries happening
    // not to overlap: the mobile tier wins, and the tablet tier is only ever
    // "not mobile and not wide".
    this.isMobile = mobile;
    this.isTablet = !mobile && (match?.(TABLET_QUERY)?.matches ?? false);
  }

  private detach(): void {
    this.mobileMq?.removeEventListener('change', this.handleChange);
    this.tabletMq?.removeEventListener('change', this.handleChange);
    this.mobileMq = null;
    this.tabletMq = null;
  }

  private handleChange = (event: MediaQueryListEvent): void => {
    this.read();
    // The listener fires for the query that changed; the other one may still
    // be true, so re-read rather than trust the event.
    void event;
  };
}

export const viewport = new ViewportStore();
