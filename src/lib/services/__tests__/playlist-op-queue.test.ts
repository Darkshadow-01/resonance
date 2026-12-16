import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { runPlaylistMutation, type PlaylistOp } from '../playlist-op-queue';
import {
  clearPlaylistSnapshots,
  getPlaylistSnapshot,
  registerPlaylistSnapshot,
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

const emptyReport: FlushReport = {
  flushed: 0,
  failed: 0,
  dropped: 0,
  droppedPlaylists: 0,
  skipped: 0,
  conflicts: [],
  touchedPlaylists: [],
};

/** Commands resolve undefined; flush resolves an empty report. */
function useOnlineBackend() {
  mockedInvoke.mockImplementation(async (cmd: string) =>
    cmd === 'flush_pending_mutations' ? emptyReport : undefined,
  );
}

/** Every command rejects once (offline), everything after succeeds. */
function goOfflineForFirstCall() {
  mockedInvoke.mockRejectedValueOnce(new Error('network down'));
}

/** Online, except the persisted snapshot read returns `ids`. */
function useBackendWithPersisted(ids: string[]) {
  mockedInvoke.mockImplementation(async (cmd: string) => {
    if (cmd === 'flush_pending_mutations') return emptyReport;
    if (cmd === 'get_playlist_snapshot') return ids;
    return undefined;
  });
}

function enqueueCalls(): [string, Record<string, unknown>][] {
  return mockedInvoke.mock.calls.filter((c) => c[0] === 'enqueue_mutation') as [
    string,
    Record<string, unknown>,
  ][];
}

describe('playlist-op-queue (durable outbox)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    clearPlaylistSnapshots();
    useOnlineBackend();
  });

  afterEach(() => {
    clearPlaylistSnapshots();
  });

  it('returns true when the server confirms', async () => {
    const applied = await runPlaylistMutation({
      kind: 'add-track',
      playlistId: 'p1',
      trackId: 't1',
    });
    expect(applied).toBe(true);
    expect(mockedInvoke).toHaveBeenCalledWith('add_track_to_playlist', {
      playlistId: 'p1',
      trackId: 't1',
    });
  });

  it('a confirmed mutation triggers an outbox flush', async () => {
    await runPlaylistMutation({ kind: 'rename', playlistId: 'p1', name: 'New' });
    expect(mockedInvoke).toHaveBeenCalledWith('flush_pending_mutations');
  });

  it('returns false and persists to the outbox when offline', async () => {
    goOfflineForFirstCall();
    const applied = await runPlaylistMutation({
      kind: 'remove-track',
      playlistId: 'p1',
      index: 2,
    });
    expect(applied).toBe(false);
    expect(enqueueCalls()).toEqual([
      [
        'enqueue_mutation',
        {
          entityType: 'playlist_remove_tracks',
          entityId: 'p1',
          opType: 'remove',
          payload: '{"indexes":[2]}',
        },
      ],
    ]);
    expect(mockedToast).toHaveBeenCalledWith(expect.objectContaining({ title: 'Offline' }));
  });

  it('attaches the snapshot to queued mutations for conflict detection', async () => {
    registerPlaylistSnapshot('p1', ['t1', 't2']);
    goOfflineForFirstCall();
    await runPlaylistMutation({ kind: 'remove-track', playlistId: 'p1', index: 0 });
    const [call] = enqueueCalls();
    expect(JSON.parse(call[1].payload as string)).toEqual({
      indexes: [0],
      baseTrackIds: ['t1', 't2'],
    });
  });

  it('omits the snapshot when the playlist page never registered one', async () => {
    goOfflineForFirstCall();
    await runPlaylistMutation({ kind: 'remove-track', playlistId: 'p9', index: 0 });
    const [call] = enqueueCalls();
    expect(JSON.parse(call[1].payload as string)).toEqual({ indexes: [0] });
  });

  it('create queues with an empty entity id (server assigns it)', async () => {
    goOfflineForFirstCall();
    const applied = await runPlaylistMutation({ kind: 'create', playlistId: '', name: 'Mix' });
    expect(applied).toBe(false);
    const [call] = enqueueCalls();
    expect(call[1]).toMatchObject({
      entityType: 'playlist_create',
      entityId: '',
      opType: 'create',
    });
    expect(JSON.parse(call[1].payload as string)).toEqual({ name: 'Mix' });
  });

  it('maps every mutation kind to its outbox envelope', async () => {
    const cases: [PlaylistOp, string, string, string, object][] = [
      [
        { kind: 'rename', playlistId: 'p1', name: 'N' },
        'playlist_update',
        'p1',
        'rename',
        { name: 'N' },
      ],
      [{ kind: 'delete', playlistId: 'p1' }, 'playlist_delete', 'p1', 'delete', {}],
      [
        { kind: 'add-track', playlistId: 'p1', trackId: 't1' },
        'playlist_add_tracks',
        'p1',
        'add',
        { trackIds: ['t1'] },
      ],
      [
        { kind: 'reorder', playlistId: 'p1', trackIds: ['a', 'b'] },
        'playlist_reorder_tracks',
        'p1',
        'reorder',
        { trackIds: ['a', 'b'] },
      ],
    ];
    for (const [op, entityType, entityId, opType, payload] of cases) {
      mockedInvoke.mockClear();
      goOfflineForFirstCall();
      const applied = await runPlaylistMutation(op);
      expect(applied).toBe(false);
      const [call] = enqueueCalls();
      expect(call[1]).toMatchObject({ entityType, entityId, opType });
      expect(JSON.parse(call[1].payload as string)).toEqual(payload);
    }
  });

  it('shows an error toast when even the durable enqueue fails', async () => {
    const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
    mockedInvoke.mockRejectedValue(new Error('network down'));
    const applied = await runPlaylistMutation({
      kind: 'rename',
      playlistId: 'p1',
      name: 'New',
    });
    expect(applied).toBe(false);
    expect(mockedToast).toHaveBeenCalledWith(
      expect.objectContaining({ title: 'Offline', message: expect.stringContaining('not saved') }),
    );
    expect(errSpy).toHaveBeenCalled();
    errSpy.mockRestore();
  });

  it('attaches the persisted baseline when the session map is empty', async () => {
    useBackendWithPersisted(['a', 'b']);
    goOfflineForFirstCall();
    await runPlaylistMutation({ kind: 'remove-track', playlistId: 'p1', index: 0 });
    const [call] = enqueueCalls();
    expect(JSON.parse(call[1].payload as string)).toEqual({
      indexes: [0],
      baseTrackIds: ['a', 'b'],
    });
  });

  it('persisted baseline wins over a conflicting session snapshot', async () => {
    registerPlaylistSnapshot('p1', ['s1', 's2']);
    useBackendWithPersisted(['a', 'b']);
    goOfflineForFirstCall();
    await runPlaylistMutation({ kind: 'remove-track', playlistId: 'p1', index: 0 });
    const [call] = enqueueCalls();
    expect(JSON.parse(call[1].payload as string)).toEqual({
      indexes: [0],
      baseTrackIds: ['a', 'b'],
    });
  });

  it('persists the post-op order after a confirmed add / remove / reorder', async () => {
    const cases: [PlaylistOp, string[]][] = [
      [{ kind: 'add-track', playlistId: 'p1', trackId: 't4' }, ['t1', 't2', 't3', 't4']],
      [{ kind: 'remove-track', playlistId: 'p1', index: 1 }, ['t1', 't3']],
      [{ kind: 'reorder', playlistId: 'p1', trackIds: ['t3', 't1', 't2'] }, ['t3', 't1', 't2']],
    ];
    for (const [op, expected] of cases) {
      mockedInvoke.mockClear();
      useBackendWithPersisted(['t1', 't2', 't3']);
      await expect(runPlaylistMutation(op)).resolves.toBe(true);
      expect(mockedInvoke).toHaveBeenCalledWith('save_playlist_snapshot', {
        playlistId: 'p1',
        trackIds: expected,
      });
    }
  });

  it('a snapshot-save rejection does not re-enqueue a confirmed mutation', async () => {
    const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
    registerPlaylistSnapshot('p1', ['t1']);
    mockedInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === 'flush_pending_mutations') return emptyReport;
      if (cmd === 'get_playlist_snapshot') return ['t1'];
      if (cmd === 'save_playlist_snapshot') throw new Error('disk full');
      return undefined;
    });

    await expect(
      runPlaylistMutation({ kind: 'add-track', playlistId: 'p1', trackId: 't2' }),
    ).resolves.toBe(true);

    // The server call proceeded and nothing was queued: no base was invented
    // for a retry the server already applied.
    expect(mockedInvoke).toHaveBeenCalledWith('add_track_to_playlist', {
      playlistId: 'p1',
      trackId: 't2',
    });
    expect(enqueueCalls()).toEqual([]);
    expect(mockedInvoke).toHaveBeenCalledWith('flush_pending_mutations');
    expect(errSpy).toHaveBeenCalled();
    errSpy.mockRestore();
  });

  it('updates the snapshot after an online remove so later checks stay accurate', async () => {
    registerPlaylistSnapshot('p1', ['t1', 't2', 't3']);
    await runPlaylistMutation({ kind: 'remove-track', playlistId: 'p1', index: 1 });
    expect(getPlaylistSnapshot('p1')).toEqual(['t1', 't3']);
  });

  it('drops the snapshot after an online delete', async () => {
    registerPlaylistSnapshot('p1', ['t1']);
    await runPlaylistMutation({ kind: 'delete', playlistId: 'p1' });
    expect(getPlaylistSnapshot('p1')).toBeUndefined();
  });
});
