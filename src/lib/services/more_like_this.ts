import { toast } from '$lib/stores/toast.svelte';
import { player } from '$lib/stores/player.svelte';
import { sanitizeErrorMessage } from '$lib/utils/redact';
import { getSimilarSongs } from './discovery';

/**
 * Ticket 34 — "More like this" shared by the two surfaces that expose it
 * (the TrackRow overflow menu item and the album page's action button).
 *
 * Seeded from a track id (the backend's similar-tracks commands are
 * track-scoped — an album seeds from its first track), plays the similar set
 * as a queue and labels provenance in the toast. Degradation is part of the
 * contract, never a crash and never a fabricated server answer:
 *
 * - `source: 'server'` with rows  → play + "Server" in the toast.
 * - `source: 'unsupported'`       → friendly "not offered" info toast.
 * - empty server answer           → friendly "none found" info toast.
 * - rejected command              → sanitized error toast.
 */
export async function playMoreLikeThis(trackId: string, count = 12): Promise<void> {
  try {
    const similar = await getSimilarSongs(trackId, count);
    const [seed] = similar.tracks;
    if (similar.source === 'server' && seed) {
      player.playTrack(seed, similar.tracks);
      toast.showToast({
        type: 'success',
        title: 'More like this',
        message: `Playing ${similar.tracks.length} similar tracks \u00b7 Server`,
      });
      return;
    }
    if (similar.source === 'unsupported') {
      toast.showToast({
        type: 'info',
        title: 'More like this',
        message: 'This server does not offer similar tracks',
      });
      return;
    }
    toast.showToast({
      type: 'info',
      title: 'More like this',
      message: 'No similar tracks found',
    });
  } catch (e: unknown) {
    toast.showToast({
      type: 'error',
      title: 'More like this failed',
      message: sanitizeErrorMessage(e, 'Could not fetch similar tracks'),
    });
  }
}
