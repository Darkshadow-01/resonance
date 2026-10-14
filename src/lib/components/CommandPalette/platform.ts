/** Platform helpers for rendering the palette's shortcut hints. */

/** True on Apple platforms (where the modifier is ⌘). */
export function isMac(): boolean {
  if (typeof navigator === 'undefined') return false;
  const platform =
    (navigator as Navigator & { userAgentData?: { platform?: string } }).userAgentData?.platform ??
    navigator.platform ??
    '';
  return /mac|iphone|ipad|ipod/i.test(platform);
}

/**
 * Label for the palette hotkey: `⌘K` on Apple platforms, `Ctrl K` elsewhere.
 * DESIGN.md §3 pins the hint to JetBrains Mono (`.meta`), §4 to the chip form.
 */
export function paletteShortcutLabel(): string {
  return isMac() ? '⌘K' : 'Ctrl K';
}
