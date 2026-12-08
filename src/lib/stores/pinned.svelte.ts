import { getPinnedComforts, togglePinnedComfort, reorderPinnedComforts } from '../services/pinned';
import type { ComfortKind, PinnedComfort } from '../services/types';
import { sanitizeErrorMessage } from '../utils/redact';
import { toast } from './toast.svelte';

export class PinnedComfortsStore {
  items: PinnedComfort[] = $state([]);
  loaded: boolean = $state(false);
  isSaving: boolean = $state(false);

  isPinned(kind: ComfortKind, entityId: string | null | undefined): boolean {
    if (!entityId) return false;
    return this.items.some((item) => item.kind === kind && item.entity_id === entityId);
  }

  async load(): Promise<void> {
    try {
      const rows = await getPinnedComforts();
      this.items = Array.isArray(rows) ? rows : [];
      this.loaded = true;
    } catch {
      // Keep existing items when offline or before server selection settles.
    }
  }

  async toggle(input: {
    kind: ComfortKind;
    entityId: string;
    title: string;
    subtitle?: string | null;
    coverArt?: string | null;
  }): Promise<boolean> {
    if (this.isSaving) return this.isPinned(input.kind, input.entityId);
    this.isSaving = true;
    try {
      const nowPinned = await togglePinnedComfort(input);
      await this.load();
      toast.showToast({
        type: 'info',
        title: nowPinned ? 'Pinned to comforts' : 'Removed from comforts',
        message: input.title,
      });
      return nowPinned;
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Could not update pinned comforts',
        message: sanitizeErrorMessage(e, 'Up to 5 pinned comforts supported'),
      });
      return this.isPinned(input.kind, input.entityId);
    } finally {
      this.isSaving = false;
    }
  }

  async reorder(items: PinnedComfort[]): Promise<void> {
    const prev = this.items;
    this.items = items;
    try {
      await reorderPinnedComforts(items.map((item) => [item.kind, item.entity_id]));
    } catch (e: unknown) {
      this.items = prev;
      toast.showToast({
        type: 'error',
        title: 'Could not reorder pinned comforts',
        message: sanitizeErrorMessage(e, 'Try again'),
      });
    }
  }
}

export const pinned = new PinnedComfortsStore();
