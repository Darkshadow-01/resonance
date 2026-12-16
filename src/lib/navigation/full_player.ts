import { goto } from '$app/navigation';
import { resolve } from '$app/paths';
import { hasPreviousEntry, type BackHistory } from '$lib/utils/navigation';

/**
 * Route anchoring for the full player (ticket 25).
 *
 * `/now-playing` is a real route: opening pushes it (so Android/desktop Back
 * closes the player instead of exiting the app), closing pops back, and a
 * deep link mounts the player with no prior state at all. The opener element
 * is remembered here — module scope, because it lives in the root layout
 * while the player mounts in the route page — and focus returns to it when
 * the route unmounts (every close path: button, Escape, swipe, system Back).
 */
let trigger: HTMLElement | null = null;

/** Remember the control that opened the player (the mini dock's expand). */
export function rememberPlayerTrigger(el: HTMLElement | null): void {
  trigger = el;
}

/** Push /now-playing so history Back is the player's close button. */
export function openNowPlaying(opener: HTMLElement | null): void {
  trigger = opener;
  void goto(resolve('/now-playing'));
}

/**
 * Close: Back to wherever the player was opened from. Falls back to home on a
 * cold-start deep link (`history.length === 1` — no in-app entry behind us,
 * so `back()` would leave the app rather than close the overlay).
 */
export function closeNowPlaying(history: BackHistory = window.history): void {
  if (hasPreviousEntry(history)) history.back();
  else void goto(resolve('/'));
}

/**
 * Restore focus to the opener. Called from the route's `onDestroy`, which
 * fires on every way the player unmounts — including system Back, where no
 * `onClose` callback runs. No-op when the opener unmounted (queue cleared)
 * or the player was deep-linked (no remembered opener).
 */
export function restorePlayerFocus(): void {
  const el = trigger;
  trigger = null;
  if (el?.isConnected) el.focus();
}
