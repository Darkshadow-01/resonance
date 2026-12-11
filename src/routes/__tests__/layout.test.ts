// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, cleanup, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { createRawSnippet, tick } from 'svelte';

/**
 * Root layout: shell + controller follow ONE media query (ticket 29) and the
 * full player is route-anchored (ticket 25).
 *
 * matchMedia is installed before any import (vi.hoisted) so the viewport store
 * seeds from it; tests flip `mq.state.matches` and fire the change listeners
 * exactly like a real resize crossing 768px.
 */
const mq = vi.hoisted(() => {
  type Listener = (e: { matches: boolean }) => void;
  const listeners = new Set<Listener>();
  // The viewport, so the shell's three tiers are each reachable: the mock
  // answers each query from it instead of every query matching. `matches` is
  // the phone switch (the tests' idiom); `width` is the exact width, for the
  // tablet tier between 768 and 1099.
  const state = { matches: false, width: 1280 };
  const matches = (query: string) => {
    if (query.includes('max-width: 767px')) return state.matches;
    if (query.includes('min-width: 768px'))
      return !state.matches && state.width >= 768 && state.width <= 1099;
    return false;
  };
  const matchMedia = (query: string) => ({
    get matches() {
      return matches(query);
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
    /** The phone viewport, or the desktop one. */
    set(mobile: boolean) {
      state.matches = mobile;
      state.width = mobile ? 390 : 1280;
      for (const l of [...listeners]) l({ matches: mobile });
    },
    /** An exact width, so the tablet tier (768–1099) is reachable too. */
    setWidth(width: number) {
      state.width = width;
      state.matches = width <= 767;
      for (const l of [...listeners]) l({ matches: state.matches });
    },
  };
});

const { mockGoto, mockPlayer, mockAuth, mockCapabilities, mockDownloads } = vi.hoisted(() => ({
  mockGoto: vi.fn(),
  mockPlayer: {
    currentTrack: {
      id: 't1',
      title: 'Night Drive',
      artist: 'Neon Coast',
      cover_art: null,
      duration: 210,
    },
    isPlaying: false,
    currentTime: 0,
    duration: 210,
    buffered: [] as { start: number; end: number }[],
    shuffle: false,
    repeat: 'off',
    playbackRate: 1,
    volume: 1,
    init: vi.fn(),
    setController: vi.fn(),
    togglePlay: vi.fn(),
    playNext: vi.fn(),
    playPrevious: vi.fn(),
    seek: vi.fn(),
  },
  mockAuth: {
    isInitialized: true,
    isAuthenticated: true,
    serverUrl: 'https://navidrome.example.com',
    username: 'alice',
    isInsecureConnection: false,
    init: vi.fn(() => Promise.resolve()),
    logout: vi.fn(),
  },
  mockCapabilities: {
    supportsLyrics: false,
    load: vi.fn(),
    reset: vi.fn(),
  },
  // Ticket 15: the layout owns the global download-progress listener.
  mockDownloads: {
    startProgress: vi.fn(() => Promise.resolve()),
    destroy: vi.fn(),
  },
}));

vi.mock('$app/navigation', () => ({ goto: mockGoto, onNavigate: vi.fn() }));
vi.mock('$app/stores', () => ({
  page: {
    subscribe(run: (value: { url: URL; params: Record<string, string> }) => void) {
      run({ url: new URL('http://localhost/'), params: {} });
      return () => {};
    },
  },
}));
vi.mock('$lib/stores/player.svelte', () => ({ player: mockPlayer }));
vi.mock('$lib/stores/auth.svelte', () => ({ auth: mockAuth }));
vi.mock('$lib/stores/capabilities.svelte', () => ({ capabilities: mockCapabilities }));
vi.mock('$lib/stores/downloads.svelte', () => ({ downloads: mockDownloads }));
// Tagged classes: the test asserts WHICH controller kind the store received.
// The engine's `start()` is the fallback's signal (19f-d-3b), so the mock can
// refuse to open a device as a real one would.
const mockEngine = vi.hoisted(() => ({
  startFails: false,
  /** Hold `start()` open, so a crossing can supersede it mid-flight. */
  manualStart: false,
  starts: 0,
  disposes: 0,
  pending: [] as Array<() => void>,
}));
const mockToast = vi.hoisted(() => ({ showToast: vi.fn() }));
vi.mock('$lib/stores/toast.svelte', () => ({ toast: mockToast }));
vi.mock('$lib/stores/audio_controller', () => ({
  HtmlAudioController: class {
    readonly kind = 'html';
    dispose() {}
  },
  NativeAudioController: class {
    readonly kind = 'native';
    dispose() {}
  },
  RustAudioController: class {
    readonly kind = 'engine';
    dispose() {
      mockEngine.disposes += 1;
    }
    start() {
      mockEngine.starts += 1;
      if (mockEngine.startFails) {
        return Promise.reject({ type: 'System', message: 'no output device' });
      }
      if (mockEngine.manualStart) {
        return new Promise<void>((resolve) => mockEngine.pending.push(resolve));
      }
      return Promise.resolve();
    }
  },
}));
vi.mock('$lib/services/scrobble', () => ({ flushScrobbles: vi.fn(() => Promise.resolve()) }));
vi.mock('$lib/services/offline-outbox', () => ({
  flushOfflineMutations: vi.fn(() => Promise.resolve()),
}));
// Ticket 23F: the layout must trigger the global-handler install; the
// handlers themselves are covered in src/lib/services/__tests__/error-log.
vi.mock('$lib/services/errorLog', () => ({ installGlobalErrorHandlers: vi.fn(() => true) }));
vi.mock('$lib/services/sync', () => ({
  onSyncProgress: vi.fn(() => Promise.resolve(() => {})),
  applySyncProgress: vi.fn(),
  cancelSync: vi.fn(),
}));
vi.mock('$lib/services/coverart', () => ({ getCoverArtUrl: vi.fn(() => null) }));

import { installGlobalErrorHandlers } from '$lib/services/errorLog';
import { setPlatformOverrideForTesting } from '$lib/navigation/platform';
import Layout from '../+layout.svelte';

const children = createRawSnippet(() => ({
  render: () => '<section id="page">page</section>',
}));

async function mount() {
  const view = render(Layout, { children });
  await tick();
  await tick();
  return view;
}

function sidebar() {
  // The desktop rail is an <aside>; the tablet tier's bar is a <header>, so
  // the two never answer to the same element even though only one of them
  // is mounted at a time.
  return document.querySelector('aside');
}
function bottomNav() {
  return screen.queryByLabelText('Bottom navigation');
}
function topNav() {
  return document.querySelector('header nav');
}
function lastControllerKind(store: 'init' | 'setController') {
  const calls = mockPlayer[store].mock.calls;
  return calls.length ? (calls[calls.length - 1][0] as { kind: string }).kind : null;
}

/** The engine path settles on a microtask (its `start()` is awaited). */
const flush = () => new Promise<void>((resolve) => setTimeout(resolve, 0));

beforeEach(() => {
  vi.clearAllMocks();
  setPlatformOverrideForTesting(null);
  mq.listeners.clear();
  mq.state.matches = false; // desktop by default
  mockEngine.startFails = false;
  mockEngine.manualStart = false;
  mockEngine.starts = 0;
  mockEngine.disposes = 0;
  mockEngine.pending = [];
});

afterEach(() => {
  cleanup();
  setPlatformOverrideForTesting(null);
  mq.state.matches = false;
});

describe('layout shell (ticket 29.1)', () => {
  it('desktop: sidebar rendered, bottom nav absent', async () => {
    await mount();

    expect(sidebar()).not.toBeNull();
    expect(bottomNav()).toBeNull();
    expect(screen.getByText('page')).toBeInTheDocument();
  });

  it('shrinking past 768px swaps sidebar → bottom nav', async () => {
    await mount();
    expect(sidebar()).not.toBeNull();

    mq.set(true); // resize handler: viewport store flips
    await tick();

    expect(sidebar()).toBeNull();
    expect(bottomNav()).not.toBeNull();
  });

  it('the tablet tier gets the top nav, not the rail', async () => {
    await mount();
    mq.setWidth(834); // the design's tablet width
    await tick();

    // The doc's three shells: a bottom tab bar, a top nav bar, a left rail.
    expect(sidebar()).toBeNull();
    expect(bottomNav()).toBeNull();
    expect(topNav()).not.toBeNull();
  });

  it('growing past 768px swaps back (both directions)', async () => {
    await mount();
    mq.set(true);
    await tick();
    expect(bottomNav()).not.toBeNull();

    mq.set(false);
    await tick();

    expect(sidebar()).not.toBeNull();
    expect(bottomNav()).toBeNull();
  });
});

describe('audio controller follows platform identity, not viewport width (Rank 1)', () => {
  it('inits once with the native Rust engine on desktop and NEVER swaps to native plugin across 768px resizes', async () => {
    setPlatformOverrideForTesting('desktop');
    await mount();
    await flush();

    expect(mockPlayer.init).toHaveBeenCalledTimes(1);
    expect(lastControllerKind('init')).toBe('engine');
    expect(mockEngine.starts).toBe(1);
    expect(mockPlayer.setController).not.toHaveBeenCalled();

    mq.set(true); // narrow desktop window (≤767px) → chrome switches to BottomNav, engine stays
    await tick();
    await flush();
    expect(bottomNav()).not.toBeNull();
    expect(mockPlayer.setController).not.toHaveBeenCalled();

    mq.set(false); // wide desktop window again → still the same engine instance
    await tick();
    await flush();
    expect(sidebar()).not.toBeNull();
    expect(mockPlayer.init).toHaveBeenCalledTimes(1);
    expect(mockPlayer.setController).not.toHaveBeenCalled();
    expect(mockEngine.starts).toBe(1);
  });

  it('boots straight onto the native Rust engine when a desktop window starts narrow (≤767px)', async () => {
    setPlatformOverrideForTesting('desktop');
    mq.state.matches = true; // narrow desktop window at startup
    await mount();
    await flush();

    expect(mockPlayer.init).toHaveBeenCalledTimes(1);
    expect(lastControllerKind('init')).toBe('engine');
    expect(mockEngine.starts).toBe(1);
    expect(mockPlayer.setController).not.toHaveBeenCalled();
  });

  it('selects NativeAudioController on mobile OSes (Android / iOS) without starting the desktop engine', async () => {
    setPlatformOverrideForTesting('android');
    mq.state.matches = true;
    await mount();
    await flush();

    expect(mockPlayer.init).toHaveBeenCalledTimes(1);
    expect(lastControllerKind('init')).toBe('native');
    expect(mockEngine.starts).toBe(0);
    expect(mockPlayer.setController).not.toHaveBeenCalled();
  });

  /**
   * 19f-d-3b — the fallback earns its keep. `RustAudioController.start()` rejects
   * when the device cannot be opened (the engine returns that failure rather than
   * hiding it), and a controller that will never make a sound must not be the one
   * the player is holding.
   */
  it('falls back to the <audio> element when the engine cannot open a device', async () => {
    setPlatformOverrideForTesting('desktop');
    mockEngine.startFails = true;
    await mount();
    await flush();

    expect(lastControllerKind('init')).toBe('html');
    // Nothing left listening behind the device that failed to open.
    expect(mockEngine.disposes).toBeGreaterThan(0);
    // …and it says so, rather than quietly sounding different from yesterday.
    expect(mockToast.showToast).toHaveBeenCalledWith(
      expect.objectContaining({ type: 'warning', title: 'Audio engine unavailable' }),
    );
  });

  it('does not bind an engine controller if superseded/unmounted before start() resolves', async () => {
    setPlatformOverrideForTesting('desktop');
    mockEngine.manualStart = true;
    const view = await mount();
    await tick();

    expect(mockPlayer.init).not.toHaveBeenCalled();
    expect(mockEngine.starts).toBe(1);

    // Resize across 768px while engine start is in flight: desktop stays on engine (no extra start).
    mq.set(true);
    await tick();
    expect(mockEngine.starts).toBe(1);

    for (const resolve of mockEngine.pending) resolve();
    await flush();

    expect(mockPlayer.init).toHaveBeenCalledTimes(1);
    expect(lastControllerKind('init')).toBe('engine');
    view.unmount();
  });
});

describe('global error handlers install at bootstrap (ticket 23F)', () => {
  it('the root layout script installs them exactly once per mount (idempotent install)', async () => {
    await mount();
    expect(vi.mocked(installGlobalErrorHandlers)).toHaveBeenCalledTimes(1);
  });
});

describe('full player is route-anchored (ticket 25)', () => {
  it('the mini dock expand control pushes /now-playing', async () => {
    await mount();

    const user = userEvent.setup();
    await user.click(screen.getByRole('button', { name: 'Open full player' }));

    expect(mockGoto).toHaveBeenCalledWith('/now-playing');
  });
});

describe('global download progress listener (ticket 15)', () => {
  it('attaches on mount and detaches on unmount', async () => {
    const view = await mount();

    expect(mockDownloads.startProgress).toHaveBeenCalledTimes(1);
    expect(mockDownloads.destroy).not.toHaveBeenCalled();

    view.unmount();

    // Without this, progress rows would freeze the moment the user leaves
    // /downloads (the listener is only ever attached once, globally).
    expect(mockDownloads.destroy).toHaveBeenCalledTimes(1);
  });
});
