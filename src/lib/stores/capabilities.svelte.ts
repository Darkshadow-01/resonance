import { getOpenSubsonicExtensions } from '../services/playlists';

/**
 * OpenSubsonic server capability cache.
 * Loads once per active server (best-effort). Empty list after a completed
 * probe = server lacks OpenSubsonic (or endpoint failed) → gate features off.
 * Failed probe (IPC error) leaves `loaded=false` → features stay optimistic-on.
 */
export class CapabilitiesStore {
  extensions: string[] = $state([]);
  loaded: boolean = $state(false);

  /** True when probe completed and extension is present (or not yet probed). */
  has(extension: string): boolean {
    if (!this.loaded) return true;
    return this.extensions.includes(extension);
  }

  get supportsLyrics(): boolean {
    return this.has('songLyrics');
  }

  get supportsReplayGain(): boolean {
    return this.has('replayGain');
  }

  async load(): Promise<void> {
    try {
      this.extensions = await getOpenSubsonicExtensions();
      this.loaded = true;
    } catch {
      // Probe failed — keep optimistic (features shown) until next successful load.
      this.loaded = false;
    }
  }

  reset(): void {
    this.extensions = [];
    this.loaded = false;
  }
}

export const capabilities = new CapabilitiesStore();
