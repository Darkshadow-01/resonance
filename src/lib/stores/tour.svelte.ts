import { read, write } from '$lib/services/storage';
import {
  DEFAULT_TOUR_STATE,
  TOUR_STEPS,
  TOUR_STORAGE_KEY,
  decodeTourState,
  type TourState,
  type TourStatus,
} from '$lib/services/tour';

const initial = read(TOUR_STORAGE_KEY, decodeTourState, { ...DEFAULT_TOUR_STATE });

class TourStore {
  status = $state<TourStatus>(initial.status);
  stepIndex = $state(initial.stepIndex);

  get step() {
    return TOUR_STEPS[this.stepIndex] ?? TOUR_STEPS[0]!;
  }

  get total() {
    return TOUR_STEPS.length;
  }

  private persist(): void {
    const state: TourState = { status: this.status, stepIndex: this.stepIndex };
    write(TOUR_STORAGE_KEY, JSON.stringify(state));
  }

  /** Starts (or restarts) the tour from the first step. */
  replay(): void {
    this.status = 'active';
    this.stepIndex = 0;
    this.persist();
  }

  /** Advances one step; completing the last step finishes the tour. */
  advance(): void {
    if (this.status !== 'active') return;
    if (this.stepIndex >= TOUR_STEPS.length - 1) {
      this.status = 'completed';
    } else {
      this.stepIndex += 1;
    }
    this.persist();
  }

  pause(): void {
    if (this.status !== 'active') return;
    this.status = 'paused';
    this.persist();
  }

  /** Resumes a paused or skipped tour at its saved step. */
  resume(): void {
    if (this.status !== 'paused' && this.status !== 'skipped') return;
    this.status = 'active';
    this.persist();
  }

  /** Hides the tour but keeps the current step for a later resume. */
  skip(): void {
    if (this.status !== 'active' && this.status !== 'paused') return;
    this.status = 'skipped';
    this.persist();
  }
}

export const tour = new TourStore();
