<script lang="ts">
  import { Button } from '$lib/components/ui';
  import { TOUR_STEPS, type TourStep } from '$lib/services/tour';
  import { tour } from '$lib/stores/tour.svelte';
  import { ChevronRight, Pause, Play } from '@lucide/svelte';

  interface Rect {
    top: number;
    left: number;
    width: number;
    height: number;
  }

  interface ResolvedTarget {
    el: HTMLElement;
    prompt: string;
  }

  let rect = $state<Rect | null>(null);
  let prompt = $state('');

  function resolveTarget(step: TourStep): ResolvedTarget | null {
    for (const candidate of step.targets) {
      const el = document.querySelector<HTMLElement>(candidate.selector);
      if (el) return { el, prompt: candidate.prompt };
    }
    return null;
  }

  $effect(() => {
    const status = tour.status;
    const index = tour.stepIndex;
    if (status !== 'active' && status !== 'paused') {
      rect = null;
      prompt = '';
      return;
    }
    const step = TOUR_STEPS[index];
    if (!step) return;

    const first = resolveTarget(step);
    if (first) {
      first.el.scrollIntoView({ block: 'center', inline: 'nearest' });
    }

    const measure = () => {
      const match = resolveTarget(step);
      if (!match) {
        rect = null;
        prompt = step.prompt;
        return;
      }
      const box = match.el.getBoundingClientRect();
      rect = { top: box.top, left: box.left, width: box.width, height: box.height };
      prompt = match.prompt;
    };
    measure();

    const timer = window.setInterval(measure, 200);
    window.addEventListener('resize', measure);
    window.addEventListener('scroll', measure, true);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener('resize', measure);
      window.removeEventListener('scroll', measure, true);
    };
  });

  // Performing the suggested action on the highlighted control advances the tour.
  $effect(() => {
    if (tour.status !== 'active') return;
    const step = TOUR_STEPS[tour.stepIndex];
    if (!step) return;
    const onClick = (event: MouseEvent) => {
      const node = event.target;
      if (!(node instanceof Node)) return;
      const match = resolveTarget(step);
      if (match?.el.contains(node)) tour.advance();
    };
    document.addEventListener('click', onClick, true);
    return () => document.removeEventListener('click', onClick, true);
  });
</script>

{#if rect && (tour.status === 'active' || tour.status === 'paused')}
  <div
    data-testid="tour-spotlight"
    data-area={tour.step.id}
    aria-hidden="true"
    class="pointer-events-none fixed z-[1000] rounded-xl transition-[top,left,width,height] duration-200 ease-out"
    style="top: {rect.top - 6}px; left: {rect.left - 6}px; width: {rect.width + 12}px; height: {rect.height + 12}px; outline: 2px solid var(--accent); box-shadow: 0 0 0 9999px rgba(0, 0, 0, 0.55);"
  ></div>
{/if}

{#if tour.status === 'active'}
  <div
    data-testid="tour-coachmark"
    data-step={tour.step.id}
    role="dialog"
    aria-modal="false"
    aria-label="Guided tour"
    class="fixed z-[1002] bottom-24 right-4 sm:right-6 w-[22rem] max-w-[calc(100vw-2rem)] rounded-2xl border p-5 shadow-2xl"
    style="border-color: var(--border-strong); background: var(--color-surface-2); color: var(--text-primary);"
  >
    <div class="flex items-center justify-between gap-2">
      <span class="eyebrow">{tour.step.area}</span>
      <span class="font-mono text-[11px] text-[var(--text-tertiary)]">
        Step {tour.stepIndex + 1} of {TOUR_STEPS.length}
      </span>
    </div>
    <h2 class="mt-2 heading heading-serif text-xl">{tour.step.title}</h2>
    <p class="mt-1.5 text-sm leading-relaxed text-[var(--text-secondary)]">{tour.step.body}</p>
    <p
      data-testid="tour-prompt"
      class="mt-3 rounded-lg border px-3 py-2 text-xs font-medium"
      style="border-color: var(--border); background: var(--accent-tint); color: var(--accent);"
    >
      {prompt || tour.step.prompt}
    </p>
    <div class="mt-4 flex flex-wrap items-center justify-between gap-2">
      <button
        type="button"
        class="cursor-pointer text-xs text-[var(--text-secondary)] underline-offset-4 hover:text-[var(--text-primary)] hover:underline"
        onclick={() => tour.skip()}
      >
        Skip tour
      </button>
      <div class="flex items-center gap-2">
        <Button variant="ghost" size="sm" onclick={() => tour.pause()}>
          <Pause size={13} aria-hidden="true" />
          Pause
        </Button>
        <Button size="sm" onclick={() => tour.advance()}>
          {tour.stepIndex === TOUR_STEPS.length - 1 ? 'Finish' : 'Continue'}
          <ChevronRight size={14} aria-hidden="true" />
        </Button>
      </div>
    </div>
  </div>
{:else if tour.status === 'paused'}
  <div
    data-testid="tour-paused"
    role="dialog"
    aria-modal="false"
    aria-label="Guided tour paused"
    class="fixed z-[1002] bottom-24 right-4 sm:right-6 w-[22rem] max-w-[calc(100vw-2rem)] rounded-2xl border p-5 shadow-2xl"
    style="border-color: var(--border-strong); background: var(--color-surface-2); color: var(--text-primary);"
  >
    <span class="eyebrow">Guided tour paused</span>
    <h2 class="mt-2 heading heading-serif text-xl">
      Paused at step {tour.stepIndex + 1} of {TOUR_STEPS.length}
    </h2>
    <p class="mt-1.5 text-sm leading-relaxed text-[var(--text-secondary)]">
      {tour.step.area}: {tour.step.title}
    </p>
    <div class="mt-4 flex flex-wrap items-center justify-between gap-2">
      <button
        type="button"
        class="cursor-pointer text-xs text-[var(--text-secondary)] underline-offset-4 hover:text-[var(--text-primary)] hover:underline"
        onclick={() => tour.skip()}
      >
        Skip tour
      </button>
      <Button size="sm" onclick={() => tour.resume()}>
        <Play size={13} aria-hidden="true" />
        Resume tour
      </Button>
    </div>
  </div>
{/if}
