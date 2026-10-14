// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach } from 'vitest';

/**
 * matchMedia harness: installed BEFORE the store module is imported (vi.hoisted
 * runs above static imports), and every MediaQueryList it hands out reads the
 * live `state` so tests can flip the breakpoint and fire change listeners.
 */
const mq = vi.hoisted(() => {
  type Listener = (e: { matches: boolean }) => void;
  const listeners = new Set<Listener>();
  const state = { matches: false };
  const matchMedia = (query: string) => ({
    get matches() {
      return state.matches;
    },
    media: query,
    onchange: null,
    addEventListener: (_type: string, l: Listener) => {
      listeners.add(l);
    },
    removeEventListener: (_type: string, l: Listener) => {
      listeners.delete(l);
    },
    addListener: (l: Listener) => {
      listeners.add(l);
    },
    removeListener: (l: Listener) => {
      listeners.delete(l);
    },
    dispatchEvent: () => false,
  });
  window.matchMedia = matchMedia as unknown as typeof window.matchMedia;
  return {
    state,
    listeners,
    set(matches: boolean) {
      state.matches = matches;
      for (const l of [...listeners]) l({ matches });
    },
  };
});

import { viewport } from '../viewport.svelte';

beforeEach(() => {
  viewport.destroy();
  mq.listeners.clear();
  mq.state.matches = false;
});

describe('viewport store', () => {
  it('reads the query and attaches one listener on init (idempotent)', () => {
    mq.state.matches = true;
    expect(viewport.isReady).toBe(false);

    viewport.init();
    viewport.init(); // second call must not stack listeners

    expect(viewport.isReady).toBe(true);
    expect(viewport.isMobile).toBe(true);
    expect(mq.listeners.size).toBe(1);
  });

  it('tracks media-query changes so crossing 768px is reactive', () => {
    viewport.init();
    expect(viewport.isMobile).toBe(false);

    mq.set(true); // shrink past 768px
    expect(viewport.isMobile).toBe(true);

    mq.set(false); // grow back
    expect(viewport.isMobile).toBe(false);
  });

  it('stops tracking after destroy (isMobile keeps its last value)', () => {
    viewport.init();
    mq.set(true);
    expect(viewport.isMobile).toBe(true);

    viewport.destroy();
    expect(viewport.isReady).toBe(false);
    expect(mq.listeners.size).toBe(0);

    mq.set(false);
    expect(viewport.isMobile).toBe(true); // frozen — no listener left
  });
});
