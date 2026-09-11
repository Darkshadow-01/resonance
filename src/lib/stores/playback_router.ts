import { buildSubsonicUrl } from '../services/subsonic';
import type { TrackRow } from '../services/types';
import type { QueuedTrack } from './queue_manager';

export interface AuthLike {
  serverUrl: string | null;
  username: string | null;
  token: string | null;
  salt: string | null;
}

export interface DownloadsLike {
  getFilePath(trackId: string): string | null;
}

export class PlaybackRouter {
  private auth: AuthLike;
  private downloads: DownloadsLike;

  constructor(auth: AuthLike, downloads: DownloadsLike) {
    this.auth = auth;
    this.downloads = downloads;
  }

  async resolveSource(track: TrackRow): Promise<{ url: string; isLocal: boolean }> {
    const localPath = this.downloads.getFilePath(track.id);
    if (localPath) {
      return { url: `file://${localPath}`, isLocal: true };
    }
    return { url: this.buildStreamUrl(track.id), isLocal: false };
  }

  buildStreamUrl(trackId: string): string {
    if (!this.auth.serverUrl || !this.auth.username || !this.auth.token || !this.auth.salt)
      return '';
    const url = buildSubsonicUrl(
      this.auth.serverUrl,
      'stream',
      this.auth.username,
      this.auth.token,
      this.auth.salt,
    );
    url.searchParams.set('id', trackId);
    return url.toString();
  }

  toQueuedTrack(track: TrackRow): QueuedTrack {
    return {
      id: track.id,
      url: this.buildStreamUrl(track.id),
      title: track.title,
      artist: track.artist ?? '',
      duration: track.duration,
      cover_art: track.cover_art,
      starred: track.starred,
    };
  }
}

import { auth } from './auth.svelte';
import { downloads } from './downloads.svelte';

export const playbackRouter = new PlaybackRouter(auth, downloads);
