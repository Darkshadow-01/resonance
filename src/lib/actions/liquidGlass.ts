/**
 * Lightweight pointer-tracking specular sheen for Liquid Glass surfaces.
 * Updates CSS custom properties (--lg-mx, --lg-my) on rAF without layout reads
 * inside scroll loops and respects prefers-reduced-motion.
 */
export function liquidSheen(node: HTMLElement) {
  if (typeof window === 'undefined') return;
  const reduced = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
  const coarse = window.matchMedia?.('(hover: none)').matches;
  if (reduced || coarse) return;

  let raf = 0;
  let nextX = 50;
  let nextY = 50;

  const commit = () => {
    raf = 0;
    node.style.setProperty('--lg-mx', `${nextX.toFixed(1)}%`);
    node.style.setProperty('--lg-my', `${nextY.toFixed(1)}%`);
  };

  const onMove = (e: PointerEvent) => {
    const rect = node.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    nextX = Math.max(0, Math.min(100, ((e.clientX - rect.left) / rect.width) * 100));
    nextY = Math.max(0, Math.min(100, ((e.clientY - rect.top) / rect.height) * 100));
    if (!raf) raf = window.requestAnimationFrame(commit);
  };

  const onLeave = () => {
    nextX = 50;
    nextY = 18;
    if (!raf) raf = window.requestAnimationFrame(commit);
  };

  node.addEventListener('pointermove', onMove, { passive: true });
  node.addEventListener('pointerleave', onLeave, { passive: true });

  return {
    destroy() {
      if (raf) window.cancelAnimationFrame(raf);
      node.removeEventListener('pointermove', onMove);
      node.removeEventListener('pointerleave', onLeave);
    },
  };
}
