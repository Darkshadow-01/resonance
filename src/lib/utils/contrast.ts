/**
 * WCAG 2.1 relative luminance and contrast-ratio maths.
 *
 * Extracted from `__tests__/contrast.test.ts` (identical formulas, identical
 * signatures) so the slice-18 glass probe and the design ratchet can measure
 * against the shipped tokens instead of carrying a third copy. Pure functions,
 * no DOM and no test-framework imports — safe in a Node script, a vitest case
 * and a Playwright spec alike.
 */

/** An sRGB colour, 0–255 per channel. */
export type Rgb = [number, number, number];

export const BLACK: Rgb = [0, 0, 0];
export const WHITE: Rgb = [255, 255, 255];

/** `#rrggbb` → channel triple. */
export function hexChannels(hex: string): Rgb {
  return [
    parseInt(hex.slice(1, 3), 16),
    parseInt(hex.slice(3, 5), 16),
    parseInt(hex.slice(5, 7), 16),
  ];
}

/** sRGB channel (0–255) → linear-light, the per-channel WCAG step. */
function linearise(value: number): number {
  const c = value / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}

/** WCAG 2.1 relative luminance for channels already in 0–255. */
export function luminanceRGB(r: number, g: number, b: number): number {
  return 0.2126 * linearise(r) + 0.7152 * linearise(g) + 0.0722 * linearise(b);
}

/** WCAG 2.1 relative luminance for a `#rrggbb` string. */
export function luminance(hex: string): number {
  return luminanceRGB(...hexChannels(hex));
}

/** Contrast ratio between two luminances. */
export function ratioL(a: number, b: number): number {
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}

/** Contrast ratio between two `#rrggbb` colours. */
export function ratio(fg: string, bg: string): number {
  return ratioL(luminance(fg), luminance(bg));
}

/** Contrast ratio between two channel triples. */
export function ratioRGB(a: Rgb, b: Rgb): number {
  return ratioL(luminanceRGB(...a), luminanceRGB(...b));
}

/**
 * Composite `over` onto `under` at `alpha` — straight source-over alpha
 * blending in sRGB, which is what a CSS `rgba()` fill does. A translucent
 * surface over an unknown backdrop is exactly this, with `under` set to the
 * worst case (pure white artwork, then pure black artwork).
 */
export function compositeOver(over: Rgb, alpha: number, under: Rgb): Rgb {
  const [or, og, ob] = over;
  const [ur, ug, ub] = under;
  return [
    or * alpha + ur * (1 - alpha),
    og * alpha + ug * (1 - alpha),
    ob * alpha + ub * (1 - alpha),
  ];
}

/**
 * Parse a `#rrggbb` or `rgb()/rgba()` token value, so tests can assert on the
 * *shipped* colour instead of a copy of it. Throws on anything else rather than
 * guessing — a silently-wrong parse would make a contrast assertion meaningless.
 */
export function parseCssColor(value: string): { rgb: Rgb; alpha: number } {
  const text = value.trim();
  if (/^#[\da-fA-F]{6}$/.test(text)) return { rgb: hexChannels(text), alpha: 1 };

  const functional = text.match(
    /^rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*(?:,\s*([\d.]+)\s*)?\)$/,
  );
  if (functional) {
    const [, r, g, b, a] = functional;
    if (r === undefined || g === undefined || b === undefined) {
      throw new Error(`parseCssColor: unreadable channels in "${value}"`);
    }
    return { rgb: [Number(r), Number(g), Number(b)], alpha: a === undefined ? 1 : Number(a) };
  }

  throw new Error(`parseCssColor: unsupported colour "${value}"`);
}
