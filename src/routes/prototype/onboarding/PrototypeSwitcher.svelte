<script lang="ts">
  // PROTOTYPE ONLY — floating variant switcher (?variant=A|B|C).
  let {
    variants,
    current,
    onchange,
  }: {
    variants: { key: string; name: string }[];
    current: string;
    onchange: (key: string) => void;
  } = $props();

  const index = $derived(Math.max(0, variants.findIndex((v) => v.key === current)));
  const active = $derived(variants[index] ?? variants[0]!);

  function cycle(delta: number) {
    const next = variants[(index + delta + variants.length) % variants.length];
    if (next) onchange(next.key);
  }

  function isTypingTarget(target: EventTarget | null): boolean {
    if (!(target instanceof HTMLElement)) return false;
    const tag = target.tagName.toLowerCase();
    return (
      tag === 'input' ||
      tag === 'textarea' ||
      tag === 'select' ||
      target.isContentEditable ||
      target.closest('[contenteditable="true"]') !== null
    );
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
    if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return;
    if (isTypingTarget(event.target)) return;
    event.preventDefault();
    cycle(event.key === 'ArrowRight' ? 1 : -1);
  }
</script>

<svelte:window onkeydown={handleKeydown} />

<div
  class="fixed bottom-4 left-1/2 z-[200] flex -translate-x-1/2 items-center gap-1 rounded-full px-1.5 py-1.5"
  style="background: #0b0a09; border: 1px solid rgba(255,255,255,0.32); box-shadow: 0 12px 32px rgba(0,0,0,0.55); color: #fff;"
  role="group"
  aria-label="Prototype variant switcher"
>
  <button
    type="button"
    class="flex h-9 w-9 cursor-pointer items-center justify-center rounded-full text-lg leading-none transition-colors hover:bg-white/15"
    onclick={() => cycle(-1)}
    aria-label="Previous variant"
  >
    ←
  </button>
  <div class="min-w-[13.5rem] px-2 text-center leading-tight">
    <div class="font-mono text-[10px] uppercase tracking-[0.14em] text-white/70">
      Prototype · ?variant=
    </div>
    <div class="font-mono text-xs font-medium sm:text-sm">
      {active.key} ({active.name})
    </div>
  </div>
  <button
    type="button"
    class="flex h-9 w-9 cursor-pointer items-center justify-center rounded-full text-lg leading-none transition-colors hover:bg-white/15"
    onclick={() => cycle(1)}
    aria-label="Next variant"
  >
    →
  </button>
</div>
