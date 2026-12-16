/**
 * Keyboard contract for the app's seek sliders (`role="slider"`, `aria-valuenow`
 * expressed as a 0-100 percentage), following the WAI-ARIA APG slider pattern:
 *
 * - ←/→/↑/↓  ±5s
 * - PageUp/PageDown  ±10s
 * - Home/End  start / end of the track
 *
 * Returns true when the key belongs to that set so the caller can
 * `preventDefault()`: both sliders live inside scrollable surfaces, and an
 * unconsumed arrow or Page key would scroll the page instead of seeking.
 * Everything else is returned untouched for the caller to ignore.
 *
 * The step sizes are deliberate: ±5s is a usable "skip a bit" jump and Page's
 * ±10s gives the coarse step APG asks for, both clamped to [0, duration].
 */
export function applySeekKeys(
  event: KeyboardEvent,
  seek: (seconds: number) => void,
  currentTime: number,
  duration: number,
): boolean {
  let next: number;
  switch (event.key) {
    case 'ArrowRight':
    case 'ArrowUp':
      next = currentTime + 5;
      break;
    case 'ArrowLeft':
    case 'ArrowDown':
      next = currentTime - 5;
      break;
    case 'PageUp':
      next = currentTime + 10;
      break;
    case 'PageDown':
      next = currentTime - 10;
      break;
    case 'Home':
      next = 0;
      break;
    case 'End':
      next = duration;
      break;
    default:
      return false;
  }
  if (!Number.isFinite(next) || !Number.isFinite(duration)) return false;
  seek(Math.max(0, Math.min(duration, next)));
  return true;
}
