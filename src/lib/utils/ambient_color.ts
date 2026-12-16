/**
 * Sample dominant color from cover image for ambient FullPlayer background.
 * Downscale to 1x1 canvas, average non-dark pixels. Returns null if CORS-tainted.
 */
export async function extractAmbientColor(src: string): Promise<string | null> {
  if (!src || typeof document === 'undefined') return null;
  try {
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.src = src;
    await new Promise<void>((resolve, reject) => {
      if (img.complete && img.naturalWidth > 0) {
        resolve();
        return;
      }
      img.onload = () => resolve();
      img.onerror = () => reject(new Error('load failed'));
    });
    const canvas = document.createElement('canvas');
    canvas.width = 1;
    canvas.height = 1;
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    if (!ctx) return null;
    // Sample a 4x4 center crop for slightly better average.
    const side = Math.min(img.naturalWidth, img.naturalHeight);
    const sx = (img.naturalWidth - side) / 2;
    const sy = (img.naturalHeight - side) / 2;
    ctx.drawImage(img, sx, sy, side, side, 0, 0, 1, 1);
    const data = ctx.getImageData(0, 0, 1, 1).data;
    const r = data[0]!;
    const g = data[1]!;
    const b = data[2]!;
    return `rgb(${r} ${g} ${b})`;
  } catch {
    // cover:// or tainted canvas — silent fallback to blur-only background
    return null;
  }
}
