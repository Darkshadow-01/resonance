import { invoke } from '@tauri-apps/api/core';
import type { ComfortKind, PinnedComfort, QuietRitualId, TrackRow } from './types';

export async function getPinnedComforts(): Promise<PinnedComfort[]> {
  return invoke<PinnedComfort[]>('get_pinned_comforts');
}

export async function togglePinnedComfort(input: {
  kind: ComfortKind;
  entityId: string;
  title: string;
  subtitle?: string | null;
  coverArt?: string | null;
}): Promise<boolean> {
  return invoke<boolean>('toggle_pinned_comfort', {
    kind: input.kind,
    entityId: input.entityId,
    title: input.title,
    subtitle: input.subtitle ?? null,
    coverArt: input.coverArt ?? null,
  });
}

export async function reorderPinnedComforts(items: Array<[ComfortKind, string]>): Promise<void> {
  return invoke<void>('reorder_pinned_comforts', { items });
}

export async function getQuietRitualTracks(
  ritualKind: QuietRitualId,
  limit = 25,
): Promise<TrackRow[]> {
  return invoke<TrackRow[]>('get_quiet_ritual_tracks', { ritualKind, limit });
}
