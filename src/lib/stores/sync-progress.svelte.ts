export class SyncProgressStore {
  private state: {
    isSyncing: boolean;
    albumsProcessed: number;
    albumsTotal: number;
    percent: number;
    lastSyncedAt: number | null;
    error: string | null;
  } = $state({
    isSyncing: false,
    albumsProcessed: 0,
    albumsTotal: 0,
    percent: 0,
    lastSyncedAt: null,
    error: null,
  });

  get isSyncing() {
    return this.state.isSyncing;
  }
  get albumsProcessed() {
    return this.state.albumsProcessed;
  }
  get albumsTotal() {
    return this.state.albumsTotal;
  }
  get percent() {
    return this.state.percent;
  }
  get lastSyncedAt() {
    return this.state.lastSyncedAt;
  }
  get error() {
    return this.state.error;
  }

  startSync(total: number = 0) {
    this.state = {
      isSyncing: true,
      albumsProcessed: 0,
      albumsTotal: total,
      percent: 0,
      lastSyncedAt: this.state.lastSyncedAt,
      error: null,
    };
  }

  updateProgress(processed: number) {
    if (!this.state.isSyncing) return;

    const percent =
      this.state.albumsTotal > 0 ? Math.round((processed / this.state.albumsTotal) * 100) : 0;

    this.state = {
      ...this.state,
      albumsProcessed: processed,
      percent,
    };
  }

  completeSync() {
    this.state = {
      isSyncing: false,
      albumsProcessed: this.state.albumsTotal,
      albumsTotal: this.state.albumsTotal,
      percent: 100,
      lastSyncedAt: Date.now(),
      error: null,
    };
  }

  failSync(error: string) {
    this.state = {
      ...this.state,
      isSyncing: false,
      error,
    };
  }
}

export function createSyncProgressStore(): SyncProgressStore {
  return new SyncProgressStore();
}

export const syncProgress = createSyncProgressStore();
