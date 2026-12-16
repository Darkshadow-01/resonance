<script lang="ts">
  const listen = [
    { href: '/', label: 'Home' },
    { href: '/library', label: 'Library' },
    { href: '/search', label: 'Search' },
    { href: '/genres', label: 'Browse' },
    { href: '/queue', label: 'Queue' },
  ];

  const collection = [
    { href: '/?tab=albums', label: 'Albums' },
    { href: '/?tab=artists', label: 'Artists' },
    { href: '/playlists', label: 'Playlists' },
    { href: '/folders', label: 'Folders' },
    { href: '/downloads', label: 'Downloads' },
    { href: '/settings', label: 'Settings' },
  ];
</script>

<footer class="mt-10 border-t border-[var(--border)] pt-8 pb-2 text-[var(--text-muted)]">
  <div class="flex flex-col gap-8 md:flex-row md:items-start md:gap-12">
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

    <div class="flex gap-10 md:gap-14">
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

      <nav aria-label="Collection">
        <p class="eyebrow mb-2 text-[var(--text-muted)]">Collection</p>
        <ul class="list-none m-0 p-0 flex flex-col gap-1.5">
          {#each collection as item (item.href)}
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

  <p class="mt-8 meta text-[var(--text-muted)]">© 2026 Resonance · Made for listening</p>
</footer>
