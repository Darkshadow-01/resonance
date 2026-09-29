<script lang="ts">
  import { auth } from '$lib/stores/auth.svelte';
  import { starEntity, unstarEntity } from '$lib/services/star';
  import { enqueueStar } from '$lib/services/star-queue';
  import { Heart } from '@lucide/svelte';

  let {
    id,
    type,
    starred = false,
    class: className = 'touch-44',
  }: {
    id: string;
    type: 'track' | 'album' | 'artist';
    starred?: boolean;
    /** 44px touch floor by default; opt out (pass `''`) where the star sits on
        top of another tap target — see AlbumCard's hover overlay. */
    class?: string;
  } = $props();

  let localOverride: boolean | null = $state(null);
  let isUpdating = $state(false);
  let justToggled = $state(false);

  let isStarred = $derived(localOverride ?? starred);

  async function toggle() {
    if (isUpdating || !auth.isAuthenticated) return;
    isUpdating = true;
    justToggled = true;
    const previous = isStarred;

    try {
      localOverride = !isStarred;
      if (previous) {
        await unstarEntity(id, type);
      } else {
        await starEntity(id, type);
      }
    } catch {
      // Offline / server unreachable: keep the optimistic state and persist
      // the toggle to the durable outbox (survives restart, replayed on
      // flush). If persisting fails, refreshStarred() reconciles the flag.
      await enqueueStar({ id, type, star: !previous });
    } finally {
      isUpdating = false;
      setTimeout(() => (justToggled = false), 300);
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
  class="transition-transform {className}"
  class:animate-star={justToggled}
  style="color: {isStarred ? 'var(--color-coral-500)' : 'var(--text-tertiary)'};"
  aria-label={isStarred ? 'Remove from favorites' : 'Add to favorites'}
>
  <Heart size={18} fill={isStarred ? 'currentColor' : 'none'} />
</button>

<style>
  .animate-star {
    animation: star-pop 300ms cubic-bezier(0.34, 1.56, 0.64, 1);
    will-change: transform;
  }

  @keyframes star-pop {
    0% {
      transform: scale(1);
    }
    40% {
      transform: scale(1.3);
    }
    100% {
      transform: scale(1);
    }
  }
</style>
