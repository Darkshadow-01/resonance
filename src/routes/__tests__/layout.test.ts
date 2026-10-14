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
vi.mock('$lib/stores/audio_controller', () => ({
  HtmlAudioController: class {
    readonly kind = 'html';
  },
  NativeAudioController: class {
    readonly kind = 'native';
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
  return screen.queryByLabelText('Main navigation');
}
function bottomNav() {
  return screen.queryByLabelText('Bottom navigation');
}
function lastControllerKind(store: 'init' | 'setController') {
  const calls = mockPlayer[store].mock.calls;
  return calls.length ? (calls[calls.length - 1][0] as { kind: string }).kind : null;
}

beforeEach(() => {
  vi.clearAllMocks();
  mq.listeners.clear();
  mq.state.matches = false; // desktop by default
});

afterEach(() => {
  cleanup();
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

describe('audio controller follows the viewport (ticket 29.1)', () => {
  it('inits once with <audio> on desktop, then swaps native ↔ html across 768px', async () => {
    await mount();

    expect(mockPlayer.init).toHaveBeenCalledTimes(1);
    expect(lastControllerKind('init')).toBe('html');
    expect(mockPlayer.setController).not.toHaveBeenCalled();

    mq.set(true); // → mobile: native plugin
    await tick();
    expect(lastControllerKind('setController')).toBe('native');

    mq.set(false); // → desktop: back to <audio>
    await tick();
    expect(lastControllerKind('setController')).toBe('html');

    // Re-entrant same-kind runs must not re-init or re-swap.
    expect(mockPlayer.init).toHaveBeenCalledTimes(1);
    expect(mockPlayer.setController).toHaveBeenCalledTimes(2);
  });

  it('inits with the NATIVE controller first when the viewport starts mobile', async () => {
    mq.state.matches = true; // boot on a phone: ≤767px before first paint
    await mount();

    expect(mockPlayer.init).toHaveBeenCalledTimes(1);
    expect(lastControllerKind('init')).toBe('native');
    expect(mockPlayer.setController).not.toHaveBeenCalled();

    mq.set(false); // grow past 768px → <audio>
    await tick();
    expect(lastControllerKind('setController')).toBe('html');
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
