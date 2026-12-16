<script lang="ts">
  import { getQuietRitualTracks } from '$lib/services/pinned';
  import type { QuietRitualId } from '$lib/services/types';
  import { player } from '$lib/stores/player.svelte';
  import { toast } from '$lib/stores/toast.svelte';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import SectionHeader from '$lib/components/Common/SectionHeader.svelte';
  import { Moon, Compass, Sparkles, Play } from '@lucide/svelte';

  interface RitualSpec {
    id: QuietRitualId;
    title: string;
    description: string;
    icon: typeof Moon;
  }

  const RITUALS: RitualSpec[] = [
    {
      id: 'unwind',
      title: 'Unwind',
      description: 'Soft acoustic, ambient, and mellow favorites.',
      icon: Sparkles,
    },
    {
      id: 'focus',
      title: 'Deep Focus',
      description: 'Longer instrumental and atmospheric albums.',
      icon: Compass,
    },
    {
      id: 'night_revisit',
      title: 'Night Revisit',
      description: 'Familiar tracks saved for quiet hours.',
      icon: Moon,
    },
  ];

  let loadingId = $state<QuietRitualId | null>(null);

  async function startRitual(ritual: RitualSpec) {
    if (loadingId) return;
    loadingId = ritual.id;
    try {
      const tracks = await getQuietRitualTracks(ritual.id, 25);
      const first = tracks[0];
      if (!first) {
        toast.showToast({
          type: 'info',
          title: ritual.title,
          message: 'Sync your library first to start this ritual.',
        });
        return;
      }
      await player.playTrack(first, tracks);
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: `Could not start ${ritual.title}`,
        message: sanitizeErrorMessage(e, 'Try again'),
      });
    } finally {
      loadingId = null;
    }
  }
</script>

<section class="mb-10" aria-label="Quiet Rituals">
  <SectionHeader title="Quiet Rituals" />
  <div class="grid grid-cols-1 md:grid-cols-3 gap-4">
    {#each RITUALS as ritual (ritual.id)}
      <button
        type="button"
        onclick={() => void startRitual(ritual)}
        disabled={loadingId !== null}
        class="group text-left rounded-2xl p-5 border border-[var(--border)] bg-[var(--color-surface-2)] hover:border-[var(--border-strong)] hover:bg-[var(--color-surface-3)] transition-colors btn-tactile flex items-start justify-between gap-4 disabled:opacity-60"
      >
        <div class="min-w-0">
          <div class="flex items-center gap-2 mb-2 text-[var(--accent)]">
            <ritual.icon size={15} />
            <span class="eyebrow text-[var(--text-muted)]">Ritual</span>
          </div>
          <h3 class="heading heading-3 heading-serif text-[var(--text-primary)]">{ritual.title}</h3>
          <p class="text-sm mt-1 text-[var(--text-tertiary)]">{ritual.description}</p>
        </div>
        <span
          class="w-9 h-9 rounded-full flex items-center justify-center shrink-0 bg-[var(--color-surface-3)] text-[var(--text-secondary)] group-hover:bg-[var(--accent)] group-hover:text-[var(--button-primary-text)] transition-colors"
          aria-hidden="true"
        >
          <Play size={14} fill="currentColor" />
        </span>
      </button>
    {/each}
  </div>
</section>
