// @vitest-environment jsdom
import { describe, it, expect, beforeEach, vi } from 'vitest';

const { mockGetPinned, mockTogglePinned, mockReorderPinned, mockShowToast } = vi.hoisted(() => ({
  mockGetPinned: vi.fn(),
  mockTogglePinned: vi.fn(),
  mockReorderPinned: vi.fn(),
  mockShowToast: vi.fn(),
}));

vi.mock('../../services/pinned', () => ({
  getPinnedComforts: mockGetPinned,
  togglePinnedComfort: mockTogglePinned,
  reorderPinnedComforts: mockReorderPinned,
}));

vi.mock('../toast.svelte', () => ({
  toast: { showToast: mockShowToast },
}));

import { PinnedComfortsStore } from '../pinned.svelte';

describe('PinnedComfortsStore', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('loads comforts and reports pinned membership', async () => {
    mockGetPinned.mockResolvedValue([
      {
        kind: 'album',
        entity_id: 'al-1',
        title: 'Glass Hours',
        subtitle: 'Aurora Vale',
        cover_art: null,
        sort_order: 0,
        created_at: '2026-01-01T00:00:00Z',
      },
    ]);

    const store = new PinnedComfortsStore();
    await store.load();

    expect(store.loaded).toBe(true);
    expect(store.isPinned('album', 'al-1')).toBe(true);
    expect(store.isPinned('playlist', 'al-1')).toBe(false);
  });

  it('reverts optimistic reorder if backend call fails', async () => {
    const first = {
      kind: 'album' as const,
      entity_id: 'al-1',
      title: 'A',
      subtitle: null,
      cover_art: null,
      sort_order: 0,
      created_at: '2026-01-01T00:00:00Z',
    };
    const second = {
      kind: 'artist' as const,
      entity_id: 'ar-1',
      title: 'B',
      subtitle: null,
      cover_art: null,
      sort_order: 1,
      created_at: '2026-01-01T00:00:00Z',
    };
    mockGetPinned.mockResolvedValue([first, second]);
    mockReorderPinned.mockRejectedValue(new Error('db busy'));

    const store = new PinnedComfortsStore();
    await store.load();
    await store.reorder([second, first]);

    expect(store.items.map((i) => i.entity_id)).toEqual(['al-1', 'ar-1']);
    expect(mockShowToast).toHaveBeenCalledWith(
      expect.objectContaining({ type: 'error', title: 'Could not reorder pinned comforts' }),
    );
  });
});
