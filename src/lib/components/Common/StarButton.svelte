<script lang="ts">
  import { auth } from '$lib/stores/auth.svelte';
  import { starEntity, unstarEntity } from '$lib/services/star';
  import { Heart } from '@lucide/svelte';

  let {
    id,
    type,
    starred = false,
  }: { id: string; type: 'track' | 'album' | 'artist'; starred?: boolean } = $props();

  let localOverride: boolean | null = $state(null);
  let isUpdating = $state(false);

  let isStarred = $derived(localOverride ?? starred);

  async function toggle() {
    if (isUpdating || !auth.isAuthenticated) return;
    isUpdating = true;
    const previous = isStarred;

    try {
      localOverride = !isStarred;
      if (previous) {
        await unstarEntity(id, type);
      } else {
        await starEntity(id, type);
      }
    } catch {
      localOverride = previous;
    } finally {
      isUpdating = false;
    }
  }

  $effect(() => {
    void starred;
    localOverride = null;
  });
</script>

<button
  onclick={toggle}
  disabled={isUpdating}
  class="transition-colors {isStarred
    ? 'text-red-500 hover:text-red-400'
    : 'text-zinc-500 hover:text-white'}"
  aria-label={isStarred ? 'Remove from favorites' : 'Add to favorites'}
>
  <Heart size={18} fill={isStarred ? 'currentColor' : 'none'} />
</button>
