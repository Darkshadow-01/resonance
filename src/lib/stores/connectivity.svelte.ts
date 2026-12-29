/**
 * Automatic offline detection (`navigator.onLine` + browser online/offline
 * events). Services read `connectivity.online` to skip network calls while
 * offline; the shell renders the indicator and reconciles on reconnect.
 */
class ConnectivityStore {
  online: boolean =
    $state(typeof navigator === 'undefined' ? true : navigator.onLine !== false);

  private started = false;
  private onOnline = () => {
    this.online = true;
  };
  private onOffline = () => {
    this.online = false;
  };

  init(): void {
    if (this.started || typeof window === 'undefined') return;
    this.started = true;
    this.online = navigator.onLine !== false;
    window.addEventListener('online', this.onOnline);
    window.addEventListener('offline', this.onOffline);
  }

  destroy(): void {
    if (!this.started || typeof window === 'undefined') return;
    this.started = false;
    window.removeEventListener('online', this.onOnline);
    window.removeEventListener('offline', this.onOffline);
  }
}

export const connectivity = new ConnectivityStore();
