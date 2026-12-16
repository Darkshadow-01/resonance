import { describe, it, expect, vi, beforeEach, afterEach, afterAll } from 'vitest';

vi.useFakeTimers();
afterAll(() => vi.useRealTimers());

const { ToastStore } = await import('../toast.svelte');

describe('ToastStore', () => {
  let store: InstanceType<typeof ToastStore>;

  beforeEach(() => {
    store = new ToastStore();
  });

  afterEach(() => {
    vi.clearAllTimers();
  });

  describe('showToast', () => {
    it('adds a toast to the list', () => {
      store.showToast({ type: 'success', title: 'Done', message: 'Saved' });
      expect(store.toasts).toHaveLength(1);
      expect(store.toasts[0].type).toBe('success');
      expect(store.toasts[0].title).toBe('Done');
      expect(store.toasts[0].message).toBe('Saved');
    });

    it('returns an id', () => {
      const id = store.showToast({ type: 'info', title: 'Hi', message: 'Hello' });
      expect(id).toBe('toast-1');
    });

    it('assigns sequential ids', () => {
      const id1 = store.showToast({ type: 'info', title: 'A', message: '' });
      const id2 = store.showToast({ type: 'info', title: 'B', message: '' });
      expect(id1).toBe('toast-1');
      expect(id2).toBe('toast-2');
    });

    it('sets createdAt timestamp', () => {
      const before = Date.now();
      store.showToast({ type: 'info', title: 'T', message: 'M' });
      expect(store.toasts[0].createdAt).toBeGreaterThanOrEqual(before);
    });

    it('uses default timeout of 5000', () => {
      store.showToast({ type: 'info', title: 'T', message: 'M' });
      expect(store.toasts[0].timeout).toBe(5000);
    });

    it('auto-dismisses after timeout', () => {
      store.showToast({ type: 'info', title: 'T', message: 'M', timeout: 1000 });
      expect(store.toasts).toHaveLength(1);
      vi.advanceTimersByTime(1000);
      expect(store.toasts).toHaveLength(0);
    });

    it('does not auto-dismiss when timeout is 0', () => {
      store.showToast({ type: 'info', title: 'T', message: 'M', timeout: 0 });
      vi.advanceTimersByTime(10000);
      expect(store.toasts).toHaveLength(1);
    });
  });

  describe('dismissToast', () => {
    it('removes toast by id', () => {
      const id = store.showToast({ type: 'info', title: 'T', message: 'M' });
      expect(store.toasts).toHaveLength(1);
      store.dismissToast(id);
      expect(store.toasts).toHaveLength(0);
    });

    it('does nothing for unknown id', () => {
      store.showToast({ type: 'info', title: 'T', message: 'M' });
      store.dismissToast('toast-999');
      expect(store.toasts).toHaveLength(1);
    });
  });
});
