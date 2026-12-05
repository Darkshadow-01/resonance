<script lang="ts">
  /**
   * The page footer.
   *
   * Doc frames "Mobile 01 · Home", "Tablet 01 · Home" and "Desktop 01 · Home"
   * all close with the same frame: a hairline, the wordmark, the line under it,
   * the link columns, and the copyright. It is the one surface every screen
   * shares besides the shell — and on a phone it is where the **wordmark**
   * lives, because the tab bar has no room for one.
   *
   * The column is the app's own destinations. The doc's "About" and "Follow"
   * columns point at a docs site and social accounts that this build does not
   * have; an invented link is worse than a missing column — and the app's
   * About section lives in Settings, where it belongs.
   */
  const listen = [
    { href: '/', label: 'Home' },
    { href: '/search', label: 'Search' },
    { href: '/genres', label: 'Browse' },
    { href: '/playlists', label: 'Playlists' },
    { href: '/downloads', label: 'Downloads' },
  ];

</script>

<!--
  The doc's closing frame: a hairline across the content width, the wordmark
  in the display face, the line under it, then the columns.

  The wordmark is a link home, and the link columns are the app's own routes.
-->
<footer class="mt-10 border-t border-[var(--border)] pt-8 pb-2 text-[var(--text-muted)]">
  <div class="flex flex-col gap-8 md:flex-row md:items-start md:gap-10">
    <div class="md:max-w-[22rem]">
      <a href="/" class="no-underline btn-tactile inline-block">
        <span
          class="text-xl tracking-tight text-[var(--text-primary)]"
          style:font-family="var(--font-display)"
        >
          Resonance
        </span>
      </a>
      <p class="mt-2 text-xs text-[var(--text-muted)]">
        Records, essays and rooms worth sitting with.
      </p>
    </div>

    <div class="flex gap-8 md:gap-12">
      <nav aria-label="Listen">
        <p class="eyebrow mb-2 text-[var(--text-muted)]">Listen</p>
        <ul class="list-none m-0 p-0 flex flex-col gap-1.5">
          {#each listen as item (item.href)}
            <li>
              <a
                href={item.href}
                class="text-sm no-underline btn-tactile text-[var(--text-tertiary)] hover:text-[var(--text-primary)]"
              >
                {item.label}
              </a>
            </li>
          {/each}
        </ul>
      </nav>
    </div>
  </div>

  <p class="mt-8 meta text-[var(--text-muted)]">
    © 2026 Resonance · Made for listening
  </p>
</footer>
