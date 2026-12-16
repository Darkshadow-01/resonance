import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  clearOfflineMutations,
  clearPlaylistSnapshots,
  deletePlaylistSnapshot,
  enqueueMutation,
  flushOfflineMutations,
  getPlaylistSnapshot,
  registerPlaylistSnapshot,
  resolvePlaylistSnapshot,
  savePlaylistSnapshot,
  setPlaylistSnapshot,
  type FlushReport,
} from '../offline-outbox';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}));
vi.mock('$lib/stores/toast.svelte', () => ({
  toast: { showToast: vi.fn() },
}));

const { invoke } = await import('@tauri-apps/api/core');
const { toast } = await import('$lib/stores/toast.svelte');
const mockedInvoke = vi.mocked(invoke);
const mockedToast = vi.mocked(toast.showToast);

function report(overrides: Partial<FlushReport> = {}): FlushReport {
  return {
    flushed: 0,
    failed: 0,
    dropped: 0,
    droppedPlaylists: 0,
    skipped: 0,
    conflicts: [],
    touchedPlaylists: [],
    ...overrides,
  };
}

describe('offline-outbox', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    clearPlaylistSnapshots();
    mockedInvoke.mockResolvedValue(report());
  });

  afterEach(() => {
    clearPlaylistSnapshots();
  });

  it('flush invokes flush_pending_mutations and returns the report', async () => {
    mockedInvoke.mockResolvedValue(report({ flushed: 3 }));
    const result = await flushOfflineMutations();
    expect(mockedInvoke).toHaveBeenCalledWith('flush_pending_mutations');
    expect(result?.flushed).toBe(3);
  });

  it('returns null (rows stay queued) when the backend rejects', async () => {
    mockedInvoke.mockRejectedValue(new Error('not authenticated'));
    await expect(flushOfflineMutations()).resolves.toBeNull();
  });

  it('shares one in-flight flush across concurrent calls', async () => {
    let release!: (r: FlushReport) => void;
    mockedInvoke.mockImplementation(() => new Promise((resolve) => (release = resolve)));
    const first = flushOfflineMutations();
    const second = flushOfflineMutations();
    release(report());
    await Promise.all([first, second]);
    expect(mockedInvoke).toHaveBeenCalledTimes(1);
  });

  it('toasts and drops the snapshot on playlist conflicts', async () => {
    registerPlaylistSnapshot('p1', ['t1', 't2']);
    mockedInvoke.mockResolvedValue(report({ conflicts: ['p1'] }));
    const result = await flushOfflineMutations();
    expect(result?.conflicts).toEqual(['p1']);
    expect(mockedToast).toHaveBeenCalledWith(
      expect.objectContaining({ title: 'Playlist changed on server' }),
    );
    expect(getPlaylistSnapshot('p1')).toBeUndefined();
  });

  it('toasts when playlist rows were dropped by the server', async () => {
    mockedInvoke.mockResolvedValue(report({ dropped: 1, droppedPlaylists: 1 }));
    await flushOfflineMutations();
    expect(mockedToast).toHaveBeenCalledWith(
      expect.objectContaining({ title: 'Playlist change failed' }),
    );
  });

  it('silent when only star rows were dropped', async () => {
    mockedInvoke.mockResolvedValue(report({ dropped: 2, droppedPlaylists: 0 }));
    await flushOfflineMutations();
    expect(mockedToast).not.toHaveBeenCalled();
  });

  it('invalidates snapshots for playlists the flush touched', async () => {
    registerPlaylistSnapshot('p1', ['t1']);
    registerPlaylistSnapshot('p2', ['t9']);
    mockedInvoke.mockResolvedValue(report({ flushed: 1, touchedPlaylists: ['p1'] }));
    await flushOfflineMutations();
    expect(getPlaylistSnapshot('p1')).toBeUndefined();
    // Untouched playlist keeps its snapshot.
    expect(getPlaylistSnapshot('p2')).toEqual(['t9']);
  });

  it('clearOfflineMutations deletes rows for the given server', async () => {
    await clearOfflineMutations('srv::user');
    expect(mockedInvoke).toHaveBeenCalledWith('clear_mutations_for_server', {
      serverId: 'srv::user',
    });
  });

  it('clearOfflineMutations skips empty ids', async () => {
    await clearOfflineMutations('');
    expect(mockedInvoke).not.toHaveBeenCalled();
  });

  it('enqueueMutation forwards the envelope unchanged', async () => {
    await enqueueMutation({
      entityType: 'playlist_update',
      entityId: 'p1',
      opType: 'rename',
      payload: '{"name":"New"}',
    });
    expect(mockedInvoke).toHaveBeenCalledWith('enqueue_mutation', {
      entityType: 'playlist_update',
      entityId: 'p1',
      opType: 'rename',
      payload: '{"name":"New"}',
    });
  });

  it('resolvePlaylistSnapshot prefers the persisted copy', async () => {
    registerPlaylistSnapshot('p1', ['s1', 's2']);
    mockedInvoke.mockResolvedValueOnce(['a', 'b']);
    await expect(resolvePlaylistSnapshot('p1')).resolves.toEqual(['a', 'b']);
    expect(mockedInvoke).toHaveBeenCalledWith('get_playlist_snapshot', { playlistId: 'p1' });
  });

  it('resolvePlaylistSnapshot falls back to the session map when persisted is absent', async () => {
    registerPlaylistSnapshot('p1', ['s1', 's2']);
    mockedInvoke.mockResolvedValueOnce(null);
    await expect(resolvePlaylistSnapshot('p1')).resolves.toEqual(['s1', 's2']);
  });

  it('resolvePlaylistSnapshot falls back when the persisted read rejects', async () => {
    const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
    registerPlaylistSnapshot('p1', ['s1']);
    mockedInvoke.mockRejectedValueOnce(new Error('backend down'));
    await expect(resolvePlaylistSnapshot('p1')).resolves.toEqual(['s1']);
    errSpy.mockRestore();
  });

  it('resolvePlaylistSnapshot is undefined when neither source exists', async () => {
    mockedInvoke.mockResolvedValueOnce(null);
    await expect(resolvePlaylistSnapshot('p9')).resolves.toBeUndefined();
  });

  it('savePlaylistSnapshot forwards the confirmed order', async () => {
    mockedInvoke.mockResolvedValueOnce(undefined);
    await savePlaylistSnapshot('p1', ['a', 'b']);
    expect(mockedInvoke).toHaveBeenCalledWith('save_playlist_snapshot', {
      playlistId: 'p1',
      trackIds: ['a', 'b'],
    });
  });

  it('snapshot helpers store copies', () => {
    const ids = ['t1', 't2'];
    registerPlaylistSnapshot('p1', ids);
    ids.push('mutated'); // caller mutation must not leak into the snapshot
    expect(getPlaylistSnapshot('p1')).toEqual(['t1', 't2']);
    setPlaylistSnapshot('p1', ['a']);
    expect(getPlaylistSnapshot('p1')).toEqual(['a']);
    deletePlaylistSnapshot('p1');
    expect(getPlaylistSnapshot('p1')).toBeUndefined();
  });
});
