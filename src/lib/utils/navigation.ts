/** The bits of the History API an in-page "Back" control needs. */
export type BackHistory = Pick<History, 'length' | 'back'>;

/**
 * True when there is an entry behind the current one that `history.back()`
 * can return to.
 *
 * `length === 1` is the fresh-document case (deep link / cold start in the
 * Tauri shell): there is no in-app view behind us, so callers keep their
 * stable `href` instead of hijacking the click.
 */
export function hasPreviousEntry(history: BackHistory): boolean {
  return history.length > 1;
}

/**
 * In-page "Back" handler: return to the view the user came from (search,
 * library, an artist list …) so their context survives, and fall back to the
 * anchor's own `href` (`/`) when there is no history to return to.
 *
 * Returns `true` when the default navigation was cancelled (history used).
 */
export function handleBackClick(event: { preventDefault(): void }, history: BackHistory): boolean {
  if (!hasPreviousEntry(history)) return false;
  event.preventDefault();
  history.back();
  return true;
}
