export class SyncProgressStore {
  isSyncing = $state(false);
  albumsProcessed = $state(0);
  albumsTotal = $state(0);
  percent = $state(0);
  lastSyncedAt: number | null = $state(null);
  error: string | null = $state(null);

  startSync(total: number = 0) {
    this.isSyncing = true;
    this.albumsProcessed = 0;
    this.albumsTotal = total;
    this.percent = 0;
    this.error = null;
  }

  updateProgress(processed: number) {
    if (!this.isSyncing) return;
    this.albumsProcessed = processed;
    this.percent =
      this.albumsTotal > 0 ? Math.round((processed / this.albumsTotal) * 100) : 0;
  }

  completeSync() {
    this.isSyncing = false;
    this.albumsProcessed = this.albumsTotal;
    this.percent = 100;
    this.lastSyncedAt = Date.now();
    this.error = null;
  }

  failSync(error: string) {
    this.isSyncing = false;
    this.error = error;
  }
}

export const syncProgress = new SyncProgressStore();
