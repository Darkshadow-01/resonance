import type { QueuedTrack } from './queue';
import type { TrackRow } from './types';
import {
  classifyJukeboxError,
  formatOutputServerLabel,
  jukeboxControl,
  jukeboxEntriesToQueuedTracks,
  mergeJukeboxStatus,
  type JukeboxCommand,
  type JukeboxStatus,
  type OutputTarget,
} from './jukebox';
import { sanitizeErrorMessage } from '../utils/redact';

export type ControllerKind = 'engine' | 'native' | 'html';
export type LocalOutputTarget = Extract<OutputTarget, { kind: 'local' }>;
export type JukeboxOutputTarget = Extract<OutputTarget, { kind: 'jukebox' }>;

export interface JukeboxProjection {
  readonly status: JukeboxStatus;
  readonly queue: QueuedTrack[];
  readonly currentIndex: number | null;
  readonly currentTrack: QueuedTrack | null;
  readonly isPlaying: boolean;
  readonly volume: number;
  readonly currentTime: number | null;
  readonly duration: number;
}

export interface JukeboxObserver {
  onTarget(target: JukeboxOutputTarget): void;
  onProjection(projection: JukeboxProjection): void;
  onToast(title: string, message: string): void;
  captureTrackMeta(tracks: TrackRow[]): void;
  onTime(seconds: number): void;
}

export interface LocalPlaybackHost {
  playTrack(track: TrackRow, queue: TrackRow[]): Promise<void>;
  togglePlay(): void;
  playNext(): Promise<void>;
  playPrevious(seekThreshold: number): Promise<void>;
  toggleShuffle(): Promise<void>;
  seek(time: number): void;
  setVolume(volume: number): void;
  removeFromQueue(index: number): Promise<void>;
  moveTrack(fromIndex: number, toIndex: number): Promise<void>;
  addToQueue(track: TrackRow): Promise<void>;
  clearQueue(): Promise<void>;
  playTrackInQueue(index: number): Promise<void>;
  play(): Promise<void> | void;
  pause(): void;
}

export interface PlaybackOutput {
  readonly kind: 'local' | 'jukebox';
  playTrack(track: TrackRow, queue: TrackRow[]): Promise<void>;
  togglePlay(): void;
  playNext(): Promise<void>;
  playPrevious(seekThreshold: number): Promise<void>;
  toggleShuffle(): Promise<void>;
  seek(time: number): void;
  setVolume(volume: number): void;
  removeFromQueue(index: number): Promise<void>;
  moveTrack(fromIndex: number, toIndex: number): Promise<void>;
  addToQueue(track: TrackRow): Promise<void>;
  clearQueue(): Promise<void>;
  playTrackInQueue(index: number): Promise<void>;
  play(): Promise<void> | void;
  pause(): Promise<void> | void;
  controllerChanged(controllerKind: ControllerKind, deviceName?: string | null): void;
  deviceChanged(deviceName: string | null): void;
  close(options?: { stopServer?: boolean }): void;
  refreshJukebox?(): Promise<void>;
  syncQueueToJukebox?(songIds: readonly string[], currentIndex: number | null): Promise<void>;
  shuffleJukebox?(): Promise<void>;
  clearJukebox?(): Promise<void>;
}

export class LocalOutput implements PlaybackOutput {
  readonly kind = 'local' as const;
  private target: LocalOutputTarget;

  constructor(
    private readonly host: LocalPlaybackHost,
    target: LocalOutputTarget,
    private readonly onTarget: (target: LocalOutputTarget) => void,
  ) {
    this.target = target;
  }

  async playTrack(track: TrackRow, queue: TrackRow[]): Promise<void> {
    await this.host.playTrack(track, queue);
  }

  togglePlay(): void {
    this.host.togglePlay();
  }

  async playNext(): Promise<void> {
    await this.host.playNext();
  }

  async playPrevious(seekThreshold: number): Promise<void> {
    await this.host.playPrevious(seekThreshold);
  }

  async toggleShuffle(): Promise<void> {
    await this.host.toggleShuffle();
  }

  seek(time: number): void {
    this.host.seek(time);
  }

  setVolume(volume: number): void {
    this.host.setVolume(volume);
  }

  async removeFromQueue(index: number): Promise<void> {
    await this.host.removeFromQueue(index);
  }

  async moveTrack(fromIndex: number, toIndex: number): Promise<void> {
    await this.host.moveTrack(fromIndex, toIndex);
  }

  async addToQueue(track: TrackRow): Promise<void> {
    await this.host.addToQueue(track);
  }

  async clearQueue(): Promise<void> {
    await this.host.clearQueue();
  }

  async playTrackInQueue(index: number): Promise<void> {
    await this.host.playTrackInQueue(index);
  }

  play(): Promise<void> | void {
    return this.host.play();
  }

  pause(): void {
    this.host.pause();
  }

  controllerChanged(controllerKind: ControllerKind, deviceName?: string | null): void {
    this.target = {
      kind: 'local',
      controllerKind,
      deviceName: deviceName === undefined ? this.target.deviceName : deviceName,
    };
    this.onTarget(this.target);
  }

  deviceChanged(deviceName: string | null): void {
    this.target = { ...this.target, deviceName };
    this.onTarget(this.target);
  }

  close(): void {
    // The local controller and queue outlive the output adapter.
  }
}

export interface JukeboxOutputOptions {
  serverUrl: string;
  observer: JukeboxObserver;
  control?: (command: JukeboxCommand) => Promise<JukeboxStatus>;
  pollIntervalMs?: number;
}

export interface JukeboxConnectInput {
  getQueue: () => { songIds: readonly string[]; currentIndex: number | null };
  onTakeOver: () => void;
}

export class JukeboxOutput implements PlaybackOutput {
  readonly kind = 'jukebox' as const;
  private readonly serverName: string;
  private readonly observer: JukeboxObserver;
  private readonly control: (command: JukeboxCommand) => Promise<JukeboxStatus>;
  private readonly pollIntervalMs: number;

  private status: JukeboxStatus | null = null;
  private queue: QueuedTrack[] = [];
  private currentIndex: number | null = null;
  private currentTime = 0;
  private playing = false;
  private lastError: string | null = null;
  private syncing = false;
  private closed = false;
  private pollTimer: ReturnType<typeof setInterval> | null = null;
  private pollInFlight = false;

  constructor(options: JukeboxOutputOptions) {
    this.serverName = formatOutputServerLabel(options.serverUrl);
    this.observer = options.observer;
    this.control = options.control ?? jukeboxControl;
    this.pollIntervalMs = options.pollIntervalMs ?? 2000;
  }

  async connect(input: JukeboxConnectInput): Promise<boolean> {
    try {
      let status = await this.control({ action: 'get' });
      input.onTakeOver();
      const { songIds, currentIndex } = input.getQueue();
      if (status.entries.length === 0 && songIds.length > 0) {
        await this.control({ action: 'set', songIds });
        const targetIdx = currentIndex ?? 0;
        if (targetIdx > 0 && targetIdx < songIds.length) {
          await this.control({ action: 'skip', index: targetIdx, offset: 0 });
        }
        status = await this.control({ action: 'get' });
      }
      this.applyStatus(status);
      this.startPolling();
      return true;
    } catch (err) {
      const classified = classifyJukeboxError(err);
      this.observer.onToast('Server Jukebox unavailable', sanitizeErrorMessage(classified.message));
      return false;
    }
  }

  async playTrack(track: TrackRow, queue: TrackRow[]): Promise<void> {
    const sourceList = queue.length > 0 ? queue : [track];
    this.observer.captureTrackMeta(sourceList);
    const songIds = sourceList.map((t) => t.id);
    const startIdx = Math.max(0, songIds.indexOf(track.id));
    await this.runCommand({ action: 'set', songIds });
    if (startIdx > 0) {
      await this.runCommand({ action: 'skip', index: startIdx, offset: 0 });
    }
    await this.runCommand({ action: 'start' }, { refreshPlaylist: true });
  }

  togglePlay(): void {
    const playing = this.status?.playing ?? this.playing;
    void this.runCommand({ action: playing ? 'stop' : 'start' });
  }

  async playNext(): Promise<void> {
    const len = this.status?.entries.length ?? this.queue.length;
    if (len === 0) return;
    const curr = this.status?.currentIndex ?? this.currentIndex ?? 0;
    const nextIdx = curr + 1 < len ? curr + 1 : 0;
    await this.runCommand({ action: 'skip', index: nextIdx, offset: 0 }, { refreshPlaylist: true });
  }

  async playPrevious(seekThreshold: number): Promise<void> {
    const len = this.status?.entries.length ?? this.queue.length;
    if (len === 0) return;
    const curr = this.status?.currentIndex ?? this.currentIndex ?? 0;
    const pos = this.status?.positionSecs ?? this.currentTime;
    if (pos > seekThreshold) {
      await this.runCommand({ action: 'skip', index: curr, offset: 0 });
      return;
    }
    const prevIdx = curr > 0 ? curr - 1 : len - 1;
    await this.runCommand({ action: 'skip', index: prevIdx, offset: 0 }, { refreshPlaylist: true });
  }

  async toggleShuffle(): Promise<void> {
    await this.runCommand({ action: 'shuffle' }, { refreshPlaylist: true });
  }

  seek(time: number): void {
    const idx = this.status?.currentIndex ?? this.currentIndex;
    if (idx === null || idx < 0) return;
    const clamped = Math.max(0, Math.round(time));
    this.currentTime = clamped;
    this.observer.onTime(clamped);
    void this.runCommand({ action: 'skip', index: idx, offset: clamped });
  }

  setVolume(volume: number): void {
    void this.runCommand({ action: 'setGain', gain: volume });
  }

  async removeFromQueue(index: number): Promise<void> {
    await this.runCommand({ action: 'remove', index }, { refreshPlaylist: true });
  }

  async moveTrack(_fromIndex: number, _toIndex: number): Promise<void> {
    // The Subsonic jukebox protocol has no reorder operation.
  }

  async addToQueue(track: TrackRow): Promise<void> {
    this.observer.captureTrackMeta([track]);
    await this.runCommand({ action: 'add', songIds: [track.id] }, { refreshPlaylist: true });
  }

  async clearQueue(): Promise<void> {
    await this.clearJukebox();
  }

  async playTrackInQueue(index: number): Promise<void> {
    await this.runCommand({ action: 'skip', index, offset: 0 });
    await this.runCommand({ action: 'start' }, { refreshPlaylist: true });
  }

  async play(): Promise<void> {
    await this.runCommand({ action: 'start' });
  }

  async pause(): Promise<void> {
    await this.runCommand({ action: 'stop' });
  }

  controllerChanged(): void {
    // Local controller changes don't alter the remote output.
  }

  deviceChanged(): void {
    // Local device changes don't alter the remote output.
  }

  async refreshJukebox(): Promise<void> {
    await this.runCommand({ action: 'get' });
  }

  async syncQueueToJukebox(songIds: readonly string[], currentIndex: number | null): Promise<void> {
    if (songIds.length === 0) return;
    await this.control({ action: 'set', songIds });
    const targetIdx = currentIndex ?? 0;
    if (targetIdx > 0 && targetIdx < songIds.length) {
      await this.control({ action: 'skip', index: targetIdx, offset: 0 });
    }
    await this.runCommand({ action: 'get' });
  }

  async shuffleJukebox(): Promise<void> {
    await this.runCommand({ action: 'shuffle' }, { refreshPlaylist: true });
  }

  async clearJukebox(): Promise<void> {
    await this.runCommand({ action: 'clear' }, { refreshPlaylist: true });
  }

  close(options: { stopServer?: boolean } = {}): void {
    if (this.closed) return;
    this.closed = true;
    this.stopPolling();
    if (options.stopServer) {
      void this.control({ action: 'stop' }).catch(() => {});
    }
  }

  private startPolling(): void {
    this.stopPolling();
    if (this.closed || typeof setInterval === 'undefined') return;
    this.pollTimer = setInterval(() => {
      void this.poll();
    }, this.pollIntervalMs);
  }

  private stopPolling(): void {
    if (this.pollTimer !== null) {
      clearInterval(this.pollTimer);
      this.pollTimer = null;
    }
    this.pollInFlight = false;
  }

  private async poll(): Promise<void> {
    if (this.closed || this.pollInFlight) return;
    this.pollInFlight = true;
    try {
      const prev = this.status;
      let status = await this.control({ action: 'status' });
      if (this.closed) return;
      const indexChanged = prev?.currentIndex !== status.currentIndex;
      const missingEntries = status.currentIndex !== null && (!prev || prev.entries.length === 0);
      if (indexChanged || missingEntries) {
        status = await this.control({ action: 'get' });
        if (this.closed) return;
      }
      this.applyStatus(status);
    } catch (err) {
      if (!this.closed) {
        const classified = classifyJukeboxError(err);
        this.lastError = classified.message;
        this.syncing = false;
        this.publishTarget();
      }
    } finally {
      this.pollInFlight = false;
    }
  }

  private async runCommand(
    command: JukeboxCommand,
    opts: { refreshPlaylist?: boolean } = {},
  ): Promise<JukeboxStatus | null> {
    if (this.closed) return null;
    this.syncing = true;
    this.publishTarget();
    try {
      let status = await this.control(command);
      if (this.closed) return null;
      if (opts.refreshPlaylist && !status.hasEntries) {
        status = await this.control({ action: 'get' });
        if (this.closed) return null;
      }
      this.applyStatus(status);
      return status;
    } catch (err) {
      if (this.closed) return null;
      const classified = classifyJukeboxError(err);
      this.lastError = classified.message;
      this.syncing = false;
      this.publishTarget();
      this.observer.onToast('Server Jukebox error', sanitizeErrorMessage(classified.message));
      return null;
    }
  }

  private applyStatus(raw: JukeboxStatus): void {
    if (this.closed) return;
    const merged = mergeJukeboxStatus(this.status, raw);
    this.status = merged;
    this.lastError = null;
    this.syncing = false;
    this.publishTarget();

    const projected = jukeboxEntriesToQueuedTracks(merged.entries);
    const idx =
      merged.currentIndex !== null &&
      merged.currentIndex >= 0 &&
      merged.currentIndex < projected.length
        ? merged.currentIndex
        : projected.length > 0
          ? 0
          : null;
    const active = idx !== null ? (projected[idx] ?? null) : null;
    if (merged.positionSecs !== null) this.currentTime = merged.positionSecs;
    this.playing = merged.playing;
    this.currentIndex = idx;
    this.queue = projected;
    this.observer.onProjection({
      status: merged,
      queue: projected,
      currentIndex: idx,
      currentTrack: active,
      isPlaying: merged.playing,
      volume: merged.gain,
      currentTime: merged.positionSecs,
      duration: active?.duration ?? 0,
    });
  }

  private publishTarget(): void {
    this.observer.onTarget({
      kind: 'jukebox',
      serverName: this.serverName,
      status: this.status,
      lastError: this.lastError,
      syncing: this.syncing,
    });
  }
}
