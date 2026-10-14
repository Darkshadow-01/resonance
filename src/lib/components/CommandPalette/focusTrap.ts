/**
 * Keep Tab/Shift+Tab cycling through the focusable elements of one dialog
 * container — focus may move *within* the surface but never leaks out of it.
 */
export function cycleFocus(container: HTMLElement, shiftKey: boolean): void {
  const focusable = [
    ...container.querySelectorAll<HTMLElement>(
      'input, button, [href], select, textarea, [tabindex]:not([tabindex="-1"])',
    ),
  ].filter((el) => !el.hasAttribute('disabled') && el.getAttribute('aria-hidden') !== 'true');

  if (focusable.length === 0) return;

  const active = document.activeElement;
  const index = active instanceof HTMLElement ? focusable.indexOf(active) : -1;

  let next: HTMLElement;
  if (shiftKey) {
    next = index <= 0 ? focusable[focusable.length - 1]! : focusable[index - 1]!;
  } else {
    next = index === -1 || index === focusable.length - 1 ? focusable[0]! : focusable[index + 1]!;
  }
  next.focus();
}
