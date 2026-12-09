import '@testing-library/jest-dom/vitest';
import { afterEach, vi } from 'vitest';

// Slice 8 — `isolate: false` compatibility.
//
// With a shared worker (isolate: false), the module cache persists across test
// files. A SUT module evaluated during file A freezes its imports to file A's
// mock instances — so file B, which configures ITS OWN factory's spies, would
// be asserting against objects the code under test never calls. Classic shape:
// play_stats.test.ts imports play_stats.ts → ./discovery, so when
// discovery.test.ts later runs, discovery.ts still holds play_stats's `invoke`
// mock ("unexpected command in reconcile" leaking across files).
//
// Resetting the module cache at each test boundary makes the next file
// re-evaluate its import graph against its own vi.mock factories. Static
// imports already bound in the current file are unaffected (references stay
// live), so this only costs a re-eval for files that dynamically import —
// the jsdom environment itself stays warm, which is where the bulk of the
// isolate: false speedup comes from.
afterEach(() => {
  vi.resetModules();

  // The Tauri-bridge detection is a live `window` property; a file that sets
  // it (updater) would otherwise make the next file's "non-Tauri fallback"
  // take the desktop branch.
  if (typeof globalThis.window !== 'undefined') {
    const win = globalThis.window;
    delete win.__TAURI_INTERNALS__;
    delete win.__RESONANCE_WEB_SHIM__;
    delete win.__TAURI_SHIM__;
  }

  // Restore `document.activeElement` if a test shadowed it with an OWN data
  // property (Object.defineProperty(document, 'activeElement', {value})).
  // jsdom's real activeElement is a prototype getter fed by focus()/blur();
  // an own property masks it for every later file in this shared worker —
  // focus() would still update internal state, but reads return the stale
  // shadow ("expected null to be <button>"). Deleting the own property
  // re-exposes the getter; when not shadowed this is a no-op.
  if (typeof document !== 'undefined' && Object.hasOwn(document, 'activeElement')) {
    delete document.activeElement;
  }
});
