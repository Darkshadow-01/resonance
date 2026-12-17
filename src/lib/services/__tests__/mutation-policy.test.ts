import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('$lib/stores/toast.svelte', () => ({
  toast: { showToast: vi.fn() },
}));

const { toast } = await import('$lib/stores/toast.svelte');
const { runMutation } = await import('../mutation-policy');
const mockedToast = vi.mocked(toast.showToast);

describe('runMutation', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('returns the online value and does not enqueue', async () => {
    const onOffline = vi.fn();
    const onOnline = vi.fn();
    const outcome = await runMutation({
      online: async () => 42,
      onOffline,
      onOnline,
    });
    expect(outcome).toEqual({ status: 'online', value: 42 });
    expect(onOffline).not.toHaveBeenCalled();
    expect(onOnline).toHaveBeenCalledWith(42);
  });

  it('falls back to onOffline when the online call rejects', async () => {
    const onOffline = vi.fn();
    const outcome = await runMutation({
      online: async () => {
        throw new Error('offline');
      },
      onOffline,
    });
    expect(outcome).toEqual({ status: 'offline' });
    expect(onOffline).toHaveBeenCalledOnce();
  });

  it('runs onOnline outside the offline catch', async () => {
    const onOffline = vi.fn();
    const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
    const outcome = await runMutation({
      online: async () => 'ok',
      onOffline,
      onOnline: async () => {
        throw new Error('snapshot save failed');
      },
    });
    expect(outcome).toEqual({ status: 'online', value: 'ok' });
    expect(onOffline).not.toHaveBeenCalled();
    expect(errSpy).toHaveBeenCalled();
    errSpy.mockRestore();
  });

  it('shows the shared offline queued and failed wording when announced', async () => {
    const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
    await runMutation({
      online: async () => {
        throw new Error('offline');
      },
      onOffline: async () => {},
      announce: 'Playlist change',
    });
    expect(mockedToast).toHaveBeenCalledWith({
      type: 'info',
      title: 'Offline',
      message: 'Playlist change queued — will sync when reconnected.',
    });

    mockedToast.mockClear();
    await runMutation({
      online: async () => {
        throw new Error('offline');
      },
      onOffline: async () => {
        throw new Error('disk full');
      },
      announce: 'Playlist change',
    });
    expect(mockedToast).toHaveBeenCalledWith({
      type: 'error',
      title: 'Offline',
      message: 'Could not queue the change — it was not saved.',
    });
    expect(errSpy).toHaveBeenCalled();
    errSpy.mockRestore();
  });
});
