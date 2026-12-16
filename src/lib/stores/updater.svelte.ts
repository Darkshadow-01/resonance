import { getUpdateCheckEnabled, setUpdateCheckEnabled } from '$lib/services/prefs';
import { sanitizeErrorMessage } from '$lib/utils/redact';

export interface UpdateInfo {
  version: string;
  notes: string | null;
}

export type UpdateStatus = 'idle' | 'checking' | 'downloading' | 'installing' | 'error';

/**
 * The one network host besides the user's own server: the GitHub Releases
 * `latest.json` pinned in `tauri.conf.json`. The check never sends an
 * identifier — the plugin GETs the JSON and compares versions in the shell.
 *
 * Absent in a browser (the web build is banned) and under the e2e fixture shim,
 * where `__TAURI_INTERNALS__` exists but is mocked: an unmatched IPC command
 * there would fail the suite's "every call has a handler" afterEach, and a real
 * one would be a network call no test asked for.
 */
function isUpdaterAvailable(): boolean {
  return (
    typeof window !== 'undefined' &&
    '__TAURI_INTERNALS__' in window &&
    !('__RESONANCE_WEB_SHIM__' in window) &&
    !('__TAURI_SHIM__' in window)
  );
}

export class UpdaterStore {
  available = $state<UpdateInfo | null>(null);
  status = $state<UpdateStatus>('idle');
  /** Download progress, 0–100, or `null` when the server sent no length. */
  progress = $state<number | null>(null);
  error = $state<string | null>(null);
  /** True once a check has completed, so "up to date" is never claimed untried. */
  checked = $state(false);
  /** Persisted opt-out for the startup check; set from Settings → About. */
  checkOnStartup = $state(getUpdateCheckEnabled());

  private pending: import('@tauri-apps/plugin-updater').Update | null = null;
  private startupChecked = false;

  setCheckOnStartup(value: boolean): void {
    this.checkOnStartup = value;
    setUpdateCheckEnabled(value);
  }

  /** One check per launch; the manual button bypasses the guard. */
  async check({ manual = false } = {}): Promise<boolean> {
    if (!isUpdaterAvailable()) {
      if (manual) {
        this.status = 'error';
        this.error = 'Updates are only available in the desktop app.';
      }
      return false;
    }
    if (!manual) {
      if (this.startupChecked) return this.available !== null;
      this.startupChecked = true;
    }

    this.status = 'checking';
    this.error = null;
    try {
      const { check } = await import('@tauri-apps/plugin-updater');
      const update = await check();
      if (update) {
        this.pending = update;
        this.available = { version: update.version, notes: update.body ?? null };
        this.status = 'idle';
        return true;
      }
      this.pending = null;
      this.available = null;
      this.status = 'idle';
      return false;
    } catch (e) {
      this.status = 'error';
      this.error = sanitizeErrorMessage(e);
      return false;
    } finally {
      this.checked = true;
    }
  }

  /** Download the pending update, install it, and relaunch into it. */
  async install(): Promise<void> {
    const update = this.pending;
    if (!update) return;

    this.status = 'downloading';
    this.progress = null;
    this.error = null;
    try {
      let total = 0;
      let received = 0;
      await update.downloadAndInstall((event) => {
        if (event.event === 'Started') {
          total = event.data.contentLength ?? 0;
          received = 0;
          this.progress = total > 0 ? 0 : null;
        } else if (event.event === 'Progress') {
          received += event.data.chunkLength;
          if (total > 0) {
            this.progress = Math.min(100, Math.round((received / total) * 100));
          }
        } else if (event.event === 'Finished') {
          this.progress = 100;
          this.status = 'installing';
        }
      });
      const { relaunch } = await import('@tauri-apps/plugin-process');
      await relaunch();
    } catch (e) {
      this.status = 'error';
      this.error = sanitizeErrorMessage(e);
    }
  }

  dismiss(): void {
    this.available = null;
  }
}

export const updater = new UpdaterStore();
