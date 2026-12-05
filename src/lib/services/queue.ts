import { invoke } from '@tauri-apps/api/core';

/**
 * The queue's wire shapes — what the shell's commands answer with.
 *
 * The rules live in the core (`resonance-core`'s `queue.rs`); the Tauri shell
 * holds the value and these are the commands it exposes. The webview keeps no
 * copy of the rules: it asks, and renders the answer.
 */

/** What happens at the end of the queue. */
export type RepeatMode = 'off' | 'all' | 'one';

/**
 * One track in the queue.
 *
 * **No stream URL.** A track is an id and some text; the URL is minted when
 * it plays, because a queue that carried one would carry a credential with
 * it. The ReplayGain tags ride along because the webview's player needs them
 * before the track opens.
 */
export interface QueuedTrack {
  id: string;
  title: string;
  artist: string;
  duration: number;
  cover_art: string | null;
  starred: string | null;
  track_gain?: number | null;
  album_gain?: number | null;
  track_peak?: number | null;
  album_peak?: number | null;
  /**
   * The resolved play URL — the **webview's** own field.
   *
   * The queue lives in the core, and the core's queue carries no URL: a queue
   * that carried one would carry a credential with it. The webview is what
   * plays the track, so the webview keeps the URL beside the queue and
   * strips it before handing a track to the shell.
   */
  url?: string;
}

/** The queue as it is right now — what a shell renders. */
export interface QueueSnapshot {
  queue: QueuedTrack[];
  current_index: number | null;
  current_track: QueuedTrack | null;
  /** The track that would play next, without moving the cursor. */
  peek_next: QueuedTrack | null;
  shuffle: boolean;
  repeat: RepeatMode;
}

/**
 * What a queue operation did.
 *
 * `moved_to` is the answer a snapshot cannot carry: *did the cursor move, and
 * to what?* A queue at its last track with repeat off still has a current
 * track — it is simply that nothing follows it, and a caller asking "what
 * plays next?" has to be able to tell those apart.
 */
export interface QueueOutcome {
  snapshot: QueueSnapshot;
  moved_to: QueuedTrack | null;
}

export async function queueState(): Promise<QueueSnapshot> {
  return await invoke<QueueSnapshot>('queue_state');
}

export async function queuePlayTrack(
  track: QueuedTrack,
  tracks: QueuedTrack[],
): Promise<QueueOutcome> {
  return await invoke<QueueOutcome>('queue_play_track', {
    track: withoutUrl(track),
    tracks: tracks.map(withoutUrl),
  });
}

/** A track as the core knows it: no URL. */
function withoutUrl(track: QueuedTrack): QueuedTrack {
  const copy = { ...track };
  delete copy.url;
  return copy;
}

export async function queueNext(): Promise<QueueOutcome> {
  return await invoke<QueueOutcome>('queue_next');
}

export async function queuePrevious(): Promise<QueueOutcome> {
  return await invoke<QueueOutcome>('queue_previous');
}

export async function queueToggleShuffle(): Promise<QueueOutcome> {
  return await invoke<QueueOutcome>('queue_toggle_shuffle');
}

export async function queueToggleRepeat(): Promise<QueueOutcome> {
  return await invoke<QueueOutcome>('queue_toggle_repeat');
}

export async function queueRemove(index: number): Promise<QueueOutcome> {
  return await invoke<QueueOutcome>('queue_remove', { index });
}

export async function queueAdd(track: QueuedTrack): Promise<QueueOutcome> {
  return await invoke<QueueOutcome>('queue_add', { track: withoutUrl(track) });
}

export async function queueJumpTo(index: number): Promise<QueueOutcome> {
  return await invoke<QueueOutcome>('queue_jump_to', { index });
}

export async function queueMove(from: number, to: number): Promise<QueueOutcome> {
  return await invoke<QueueOutcome>('queue_move', { from, to });
}

export async function queueClear(): Promise<QueueOutcome> {
  return await invoke<QueueOutcome>('queue_clear');
}

export async function queueRestore(
  tracks: QueuedTrack[],
  index: number,
  shuffle: boolean,
  repeat: RepeatMode,
): Promise<QueueOutcome> {
  return await invoke<QueueOutcome>('queue_restore', {
    tracks: tracks.map(withoutUrl),
    index,
    shuffle,
    repeat,
  });
}
