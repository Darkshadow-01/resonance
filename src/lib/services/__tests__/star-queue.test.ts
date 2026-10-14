import { beforeEach, describe, expect, it, vi } from 'vitest';
import { enqueueStar } from '../star-queue';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}));

const { invoke } = await import('@tauri-apps/api/core');
const mockedInvoke = vi.mocked(invoke);

describe('star-queue (durable outbox)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockedInvoke.mockResolvedValue(1);
  });

  it('persists a track star via enqueue_mutation', async () => {
    await enqueueStar({ id: 't1', type: 'track', star: true });
    expect(mockedInvoke).toHaveBeenCalledWith('enqueue_mutation', {
      entityType: 'star_song',
      entityId: 't1',
      opType: 'star',
      payload: '{}',
    });
  });

  it('persists an album unstar with the unstar op type', async () => {
    await enqueueStar({ id: 'al-1', type: 'album', star: false });
    expect(mockedInvoke).toHaveBeenCalledWith('enqueue_mutation', {
      entityType: 'star_album',
      entityId: 'al-1',
      opType: 'unstar',
      payload: '{}',
    });
  });

  it('maps artist stars to star_artist', async () => {
    await enqueueStar({ id: 'ar-1', type: 'artist', star: true });
    expect(mockedInvoke).toHaveBeenCalledWith('enqueue_mutation', {
      entityType: 'star_artist',
      entityId: 'ar-1',
      opType: 'star',
      payload: '{}',
    });
  });

  it('swallows enqueue failure so the optimistic UI stays intact', async () => {
    const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
    mockedInvoke.mockRejectedValue(new Error('backend unavailable'));
    await expect(enqueueStar({ id: 't1', type: 'track', star: true })).resolves.toBeUndefined();
    expect(errSpy).toHaveBeenCalled();
    errSpy.mockRestore();
  });
});
