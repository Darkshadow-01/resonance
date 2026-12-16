import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('$lib/services/offline-outbox', () => ({ enqueueMutation: vi.fn() }));

const { invoke } = await import('@tauri-apps/api/core');
const { enqueueMutation } = await import('$lib/services/offline-outbox');
const { setRating, enqueueRating } = await import('../rating');

const mockedInvoke = vi.mocked(invoke);
const mockedEnqueue = vi.mocked(enqueueMutation);

describe('rating service (ticket 35)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockedInvoke.mockResolvedValue({ source: 'server', rating: 4 });
    mockedEnqueue.mockResolvedValue(undefined);
  });

  it('writes through set_rating with the documented arg shape', async () => {
    await expect(setRating('t1', 'track', 4)).resolves.toEqual({
      source: 'server',
      rating: 4,
    });
    expect(mockedInvoke).toHaveBeenCalledWith('set_rating', {
      id: 't1',
      entityType: 'track',
      rating: 4,
    });
  });

  it('passes the album entity type and the clear value 0', async () => {
    await setRating('al-1', 'album', 0);
    expect(mockedInvoke).toHaveBeenCalledWith('set_rating', {
      id: 'al-1',
      entityType: 'album',
      rating: 0,
    });
  });

  /**
   * The Rust command propagates network errors on purpose — it does NOT
   * enqueue. A test that stubs the error away would let a future "the
   * backend enqueues now" change slip through unnoticed.
   */
  it('propagates transport errors to the caller instead of enqueueing', async () => {
    mockedInvoke.mockRejectedValueOnce(new Error('offline'));
    await expect(setRating('t1', 'track', 2)).rejects.toThrow('offline');
    expect(mockedEnqueue).not.toHaveBeenCalled();
  });

  it('queues a track rating as rating_song/set with the value in the payload', async () => {
    await enqueueRating({ id: 't1', type: 'track', rating: 3 });
    expect(mockedEnqueue).toHaveBeenCalledWith({
      entityType: 'rating_song',
      entityId: 't1',
      opType: 'set',
      payload: '{"rating":3}',
    });
  });

  it('queues an album rating as rating_album/set', async () => {
    await enqueueRating({ id: 'al-1', type: 'album', rating: 0 });
    expect(mockedEnqueue).toHaveBeenCalledWith({
      entityType: 'rating_album',
      entityId: 'al-1',
      opType: 'set',
      payload: '{"rating":0}',
    });
  });

  it('never rejects when the enqueue itself fails', async () => {
    const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
    mockedEnqueue.mockRejectedValueOnce(new Error('db locked'));
    await expect(enqueueRating({ id: 't1', type: 'track', rating: 1 })).resolves.toBeUndefined();
    expect(errSpy).toHaveBeenCalled();
    errSpy.mockRestore();
  });
});
