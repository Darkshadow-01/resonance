/**
 * Reactive viewport shell flag (ticket 29).
 *
 * ONE query — `(max-width: 767px)` — decides both the shell (bottom nav vs
 * sidebar) and the audio controller (native plugin on mobile, the native Rust
 * engine on desktop — ticket 56), so crossing 768px in either direction swaps
 * them together. The root layout reacts to `isMobile`; nothing else reads the
 * media query directly.
 *
 * `ssr = false` (+layout.ts): this module only ever evaluates in a browser,
 * but the guards keep it import-safe in plain-Node test environments.
 */
const MOBILE_QUERY = '(max-width: 767px)';

class ViewportStore {
  /** True while the viewport is ≤767px wide → mobile shell + native audio. */
  isMobile = $state(false);
  /** True once `init()` has read the query and attached the change listener. */
  isReady = $state(false);

  private mq: MediaQueryList | null = null;

  constructor() {
    // Seed from the real query so the first paint on a phone is already the
    // mobile shell — the old onMount() sniff flashed the sidebar for a frame.
    this.read();
  }

  /**
   * Idempotent: re-reads the query and (re)attaches the change listener.
   * Called from the layout's onMount; calling it again just re-syncs.
   */
  init(): void {
    this.detach();
    this.read();
    if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
      this.mq = window.matchMedia(MOBILE_QUERY);
      this.mq.addEventListener('change', this.handleChange);
    }
    this.isReady = true;
  }

  /** Detach the listener; `isMobile` keeps its last value. */
  destroy(): void {
    this.detach();
    this.isReady = false;
  }

  private read(): void {
    const mq =
      typeof window !== 'undefined' && typeof window.matchMedia === 'function'
        ? window.matchMedia(MOBILE_QUERY)
        : null;
    this.isMobile = mq?.matches ?? false;
  }

  private detach(): void {
    this.mq?.removeEventListener('change', this.handleChange);
    this.mq = null;
  }

  private handleChange = (event: MediaQueryListEvent): void => {
    this.isMobile = event.matches;
  };
}

export const viewport = new ViewportStore();
