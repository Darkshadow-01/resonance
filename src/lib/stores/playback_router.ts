import { buildSubsonicUrl } from '../services/subsonic';
import { auth } from './auth.svelte';
import { downloads } from './downloads.svelte';
import type { TrackRow } from '../services/types';
import type { QueuedTrack } from './queue_manager';

export class PlaybackRouter {
  async resolveSource(track: TrackRow): Promise<{ url: string; isLocal: boolean }> {
    const localPath = downloads.getFilePath(track.id);
    if (localPath) {
      return { url: `file://${localPath}`, isLocal: true };
    }
    return { url: this.buildStreamUrl(track.id), isLocal: false };
  }

  resolveQueuedSource(track: QueuedTrack): string {
    return track.url;
  }

  buildStreamUrl(trackId: string): string {
    if (!auth.serverUrl || !auth.username || !auth.token || !auth.salt) return '';
    const url = buildSubsonicUrl(auth.serverUrl, 'stream', auth.username, auth.token, auth.salt);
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

export const playbackRouter = new PlaybackRouter();
