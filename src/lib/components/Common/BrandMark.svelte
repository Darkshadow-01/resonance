<script lang="ts">
  let { size = 24 }: { size?: number } = $props();
</script>

<!--
  The Resonance mark: the groove mark — a needle point (solid dot) with two
  recorded grooves lifting away from it, both open toward the stylus so the
  shape reads as a platter, not a target (brand-guidelines mark brief).
  Decorative by default — the wordmark next to it carries the name — so it is
  hidden from assistive tech. The same geometry ships as the favicon
  (static/mark.svg); keep the two in sync (the copy test compares the first
  path's `d`, so path order matters).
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
  <path d="M16 12.2a3.8 3.8 0 1 0 0 7.6 3.8 3.8 0 0 0 0-7.6Z" fill="var(--accent)" />
  <path
    d="M17.84 8.01A8.2 8.2 0 1 0 23.99 14.16"
    stroke="var(--accent)"
    stroke-width="2.4"
    stroke-linecap="round"
  />
  <path
    d="M19.19 2.16A14.2 14.2 0 1 0 29.84 12.81"
    stroke="var(--accent)"
    stroke-width="2.4"
    stroke-linecap="round"
  />
</svg>
