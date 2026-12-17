<script lang="ts">
  import { auth } from '$lib/stores/auth.svelte';
  import { setRating, enqueueRating, type RatingEntityType } from '$lib/services/rating';
  import { runMutation } from '$lib/services/mutation-policy';
  import { isRatingUnsupported, markRatingUnsupported } from '$lib/services/prefs';
  import { Star } from '@lucide/svelte';

  let {
    id,
    type,
    rating = null,
    label = '',
    class: className = '',
  }: {
    id: string;
    type: RatingEntityType;
    /** Server value from the row payload: 1..=5, null/absent = unrated. */
    rating?: number | null;
    /** Name of the item being rated — prefixed to every accessible name so a
        screen reader hears *which* track it is rating, not just "3 stars". */
    label?: string;
    class?: string;
  } = $props();

  let localOverride: number | null = $state(null);
  let pending = $state(false);
  /** Read once per mount: a server already known not to store ratings never
      gets a control (and never gets a probe either). */
  let unsupported = $state(isRatingUnsupported(auth.serverUrl));

  /** Optimistic value wins until a refetch delivers fresh server truth. */
  const value = $derived(localOverride ?? rating ?? 0);
  const named = $derived(label ? `${label} ` : '');

  async function rate(stars: number) {
    if (pending || !auth.isAuthenticated) return;
    // Activating the star that is already selected clears the rating
    // (Subsonic `setRating` 0), which is how the control reaches "unrated".
    const next = value === stars ? 0 : stars;
    pending = true;
    localOverride = next;
    try {
      const outcome = await runMutation({
        online: () => setRating(id, type, next),
        // Network/transport failure: the Rust command propagates the error on
        // purpose (it does NOT enqueue), so the outbox takes over here — the
        // local rating and the queued mutation land in one transaction.
        onOffline: () => enqueueRating({ id, type, rating: next }),
      });
      if (outcome.status === 'offline') return;
      if (outcome.value.source === 'unsupported') {
        // The server never accepted the write, so a local star would be a
        // lie the next sync would keep. Revert, remember, and disappear.
        localOverride = null;
        markRatingUnsupported(auth.serverUrl);
        unsupported = true;
        return;
      }
      localOverride = outcome.value.rating ?? next;
    } finally {
      pending = false;
    }
  }

  // A refetch that changes the server value drops the optimistic override —
  // server truth wins once it arrives (StarButton's contract, same reason).
  $effect(() => {
    void rating;
    localOverride = null;
  });
</script>

<!-- Hidden entirely (not disabled) when the server cannot store ratings:
     a control that can never work is worse than no control. -->
{#if !unsupported}
  <div class="flex items-center {className}" role="group" aria-label="{named}rating">
    {#each [1, 2, 3, 4, 5] as stars (stars)}
      <!-- Real 44px boxes, not `.touch-44` halos: five halos side by side
           would overlap and let one star steal its neighbours' taps
           (DESIGN.md §5 — "sum the reaches").
           `aria-disabled` (not `disabled`) while a write is in flight: the
           disable only lasts one round trip, and `disabled` would drop
           keyboard focus out of the star mid-rate. -->
      <button
        type="button"
        class="rating-star"
        class:is-filled={stars <= value}
        aria-label="Rate {named}{stars} {stars === 1 ? 'star' : 'stars'}"
        aria-pressed={stars === value}
        aria-disabled={pending ? 'true' : undefined}
        onclick={() => void rate(stars)}
      >
        <Star size={16} fill={stars <= value ? 'currentColor' : 'none'} aria-hidden="true" />
      </button>
    {/each}
  </div>
{/if}

<style>
  .rating-star {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-height: 2.75rem;
    min-width: 2.75rem;
    color: var(--text-tertiary);
    border-radius: var(--radius-md);
    transition:
      color var(--transition-fast),
      transform var(--transition-fast);
  }

  .rating-star:hover,
  .rating-star.is-filled {
    color: var(--color-amber-400);
  }

  .rating-star:active {
    transform: scale(0.94);
  }
</style>
