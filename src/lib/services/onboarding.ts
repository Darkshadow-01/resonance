import { read, write } from './storage';

export type OnboardingStep = 'welcome' | 'connect' | 'sync';
export type OnboardingPath = 'demo' | 'server' | null;
export type OnboardingStatus = 'pending' | 'skipped' | 'completed';

export interface OnboardingState {
  status: OnboardingStatus;
  step: OnboardingStep;
  path: OnboardingPath;
  /** Non-secret connection details so a reload resumes on the right step. */
  serverUrl: string;
  username: string;
  /** Ticket 15 consumes this flag/event to start the guided tour. */
  tourPending: boolean;
}

const PREF_ONBOARDING = 'resonance.onboarding';
export const ONBOARDING_TOUR_EVENT = 'resonance:tour-requested';
const STEPS: readonly OnboardingStep[] = ['welcome', 'connect', 'sync'];

const DEFAULT_STATE: OnboardingState = {
  status: 'pending',
  step: 'welcome',
  path: null,
  serverUrl: '',
  username: '',
  tourPending: false,
};

function decodeState(raw: string): OnboardingState {
  try {
    const parsed = JSON.parse(raw) as Partial<OnboardingState>;
    if (!parsed || typeof parsed !== 'object') return { ...DEFAULT_STATE };
    return {
      status:
        parsed.status === 'skipped' || parsed.status === 'completed' ? parsed.status : 'pending',
      step: STEPS.includes(parsed.step as OnboardingStep)
        ? (parsed.step as OnboardingStep)
        : 'welcome',
      path: parsed.path === 'demo' || parsed.path === 'server' ? parsed.path : null,
      serverUrl: typeof parsed.serverUrl === 'string' ? parsed.serverUrl : '',
      username: typeof parsed.username === 'string' ? parsed.username : '',
      tourPending: parsed.tourPending === true,
    };
  } catch {
    return { ...DEFAULT_STATE };
  }
}

export function getOnboardingState(): OnboardingState {
  return read(PREF_ONBOARDING, decodeState, { ...DEFAULT_STATE });
}

export function saveOnboardingState(patch: Partial<OnboardingState>): OnboardingState {
  const next = { ...getOnboardingState(), ...patch };
  write(PREF_ONBOARDING, JSON.stringify(next));
  return next;
}

/** True once onboarding was finished or explicitly skipped. */
export function isOnboardingDone(): boolean {
  return getOnboardingState().status !== 'pending';
}

export function skipOnboarding(): OnboardingState {
  return saveOnboardingState({ status: 'skipped' });
}

/** Completes setup and queues the guided tour hook for ticket 15. */
export function completeOnboarding(): OnboardingState {
  const next = saveOnboardingState({ status: 'completed', tourPending: true });
  if (typeof window !== 'undefined') {
    window.dispatchEvent(new CustomEvent(ONBOARDING_TOUR_EVENT));
  }
  return next;
}

export function replayOnboarding(): OnboardingState {
  return saveOnboardingState({
    status: 'pending',
    step: 'welcome',
    path: null,
    serverUrl: '',
    username: '',
    tourPending: false,
  });
}

export function consumeTourPending(): boolean {
  const state = getOnboardingState();
  if (!state.tourPending) return false;
  saveOnboardingState({ tourPending: false });
  return true;
}
