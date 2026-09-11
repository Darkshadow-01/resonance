import { describe, it, expect, beforeEach, vi } from 'vitest';

const store: Record<string, string> = {};

vi.stubGlobal('localStorage', {
  getItem: (key: string) => store[key] ?? null,
  setItem: (key: string, value: string) => {
    store[key] = value;
  },
  removeItem: (key: string) => {
    delete store[key];
  },
  clear: () => {
    for (const k of Object.keys(store)) delete store[k];
  },
});

import { getRestoreQueueOnStartup, setRestoreQueueOnStartup } from '$lib/services/prefs';

describe('Settings — restore queue on startup binding', () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it('initializes checked state to true when pref is absent (default)', () => {
    const restoreQueue = getRestoreQueueOnStartup();
    expect(restoreQueue).toBe(true);
  });

  it('initializes checked state to true when pref is explicitly true', () => {
    setRestoreQueueOnStartup(true);
    const restoreQueue = getRestoreQueueOnStartup();
    expect(restoreQueue).toBe(true);
  });

  it('initializes checked state to false when pref is false', () => {
    setRestoreQueueOnStartup(false);
    const restoreQueue = getRestoreQueueOnStartup();
    expect(restoreQueue).toBe(false);
  });

  it('persists toggle from true → false (simulates unchecking)', () => {
    setRestoreQueueOnStartup(true);
    const spy = vi.spyOn(localStorage, 'setItem');

    const newVal = false;
    setRestoreQueueOnStartup(newVal);

    expect(spy).toHaveBeenCalledWith('aurora.restore_queue_on_startup', 'false');
    expect(getRestoreQueueOnStartup()).toBe(false);
    spy.mockRestore();
  });

  it('persists toggle from false → true (simulates checking)', () => {
    setRestoreQueueOnStartup(false);
    const spy = vi.spyOn(localStorage, 'setItem');

    const newVal = true;
    setRestoreQueueOnStartup(newVal);

    expect(spy).toHaveBeenCalledWith('aurora.restore_queue_on_startup', 'true');
    expect(getRestoreQueueOnStartup()).toBe(true);
    spy.mockRestore();
  });

  it('round-trips: write false, read false, write true, read true', () => {
    setRestoreQueueOnStartup(false);
    expect(getRestoreQueueOnStartup()).toBe(false);

    setRestoreQueueOnStartup(true);
    expect(getRestoreQueueOnStartup()).toBe(true);
  });

  it('default after clear is true (fresh install behavior)', () => {
    setRestoreQueueOnStartup(false);
    localStorage.clear();
    expect(getRestoreQueueOnStartup()).toBe(true);
  });
});
