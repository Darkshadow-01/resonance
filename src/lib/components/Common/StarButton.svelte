<script lang="ts">
  import { auth } from '$lib/stores/auth.svelte';
  import { starEntity, unstarEntity } from '$lib/services/star';
  import { enqueueStar } from '$lib/services/star-queue';
  import { runMutation } from '$lib/services/mutation-policy';
  import { Heart } from '@lucide/svelte';

  let {
    id,
    type,
    starred = false,
    label = '',
    class: className = 'touch-44',
  }: {
    id: string;
    type: 'track' | 'album' | 'artist';
    starred?: boolean;
    /** Name of the item being favourited — goes into the accessible name so a
        screen reader hears *which* heart it is on, not just "Add to favorites". */
    label?: string;
    /** 44px touch floor by default; opt out (pass `''`) where the star sits on
        top of another tap target — see AlbumCard's hover overlay. */
    class?: string;
  } = $props();

  let localOverride: boolean | null = $state(null);
  let isUpdating = $state(false);
  let justToggled = $state(false);

  let isStarred = $derived(localOverride ?? starred);
  /** "Test Song " — keeps the accessible name a readable sentence either way. */
  let named = $derived(label ? `${label} ` : '');

  async function toggle() {
    if (isUpdating || !auth.isAuthenticated) return;
    isUpdating = true;
    justToggled = true;
    const previous = isStarred;

    try {
      localOverride = !isStarred;
      await runMutation({
        online: () => (previous ? unstarEntity(id, type) : starEntity(id, type)),
        // Offline / server unreachable: keep the optimistic state and persist
        // the toggle to the durable outbox (survives restart, replayed on
        // flush). If persisting fails, refreshStarred() reconciles the flag.
        onOffline: () => enqueueStar({ id, type, star: !previous }),
      });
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

<!-- aria-pressed: the heart is a toggle, so state is announced as pressed/not
     pressed rather than being inferred from the label alone.
     aria-disabled (not `disabled`): the disable only lasts the round-trip of
     one toggle — `disabled` would drop keyboard focus out of the button the
     moment it is pressed, and there is no way to get back to it in order. -->
<button
  type="button"
  onclick={toggle}
  class="transition-transform {className}"
  class:animate-star={justToggled}
  style="color: {isStarred ? 'var(--color-coral-500)' : 'var(--text-tertiary)'};"
  aria-label={isStarred ? `Remove ${named}from favorites` : `Add ${named}to favorites`}
  aria-pressed={isStarred}
  aria-disabled={isUpdating ? 'true' : undefined}
>
  <Heart size={18} fill={isStarred ? 'currentColor' : 'none'} aria-hidden="true" />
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
