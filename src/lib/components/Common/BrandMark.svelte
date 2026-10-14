<script lang="ts">
  let { size = 24 }: { size?: number } = $props();
</script>

<!--
  The Resonance mark: amber tile + play glyph (brand-guidelines §3).
  Decorative by default — the wordmark next to it carries the name — so it is
  hidden from assistive tech. The same shape ships as the favicon
  (static/mark.svg); keep the two in sync (the copy test compares the path).
-->
<svg
  width={size}
  height={size}
  viewBox="0 0 32 32"
  fill="none"
  xmlns="http://www.w3.org/2000/svg"
  aria-hidden="true"
  focusable="false"
>
  <rect width="32" height="32" rx="8" fill="var(--accent)" />
  <path
    d="M12.8 9.7c0-.82.92-1.31 1.6-.86l8.4 5.04c.67.4.67 1.32 0 1.72l-8.4 5.04c-.68.45-1.6-.04-1.6-.86V9.7Z"
    fill="var(--color-surface-0)"
  />
</svg>
