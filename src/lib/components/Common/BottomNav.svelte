<script lang="ts">
  import { page } from '$app/stores';
  import InsecureHttpWarning from '$lib/components/Common/InsecureHttpWarning.svelte';

  const navItems = [
    { href: '/', label: 'Home' },
    { href: '/search', label: 'Search' },
    { href: '/library', label: 'Library' },
    { href: '/downloads', label: 'Downloads' },
    { href: '/queue', label: 'Queue' },
  ];

  const LIBRARY_TABS = new Set(['albums', 'artists', 'starred']);
  const LIBRARY_ROUTES = [
    '/library',
    '/playlists',
    '/playlist/',
    '/folders',
    '/genres',
    '/album/',
    '/artist/',
  ];

  function isActive(href: string, url: URL) {
    const pathname = url.pathname;
    const tab = url.searchParams.get('tab');
    if (href === '/') {
      return pathname === '/' && (!tab || !LIBRARY_TABS.has(tab));
    }
    if (href === '/library') {
      return (
        LIBRARY_ROUTES.some((prefix) => pathname.startsWith(prefix)) ||
        (pathname === '/' && Boolean(tab && LIBRARY_TABS.has(tab)))
      );
    }
    return pathname.startsWith(href);
  }
</script>

<nav
  class="fixed left-0 right-0 bottom-0 z-40 flex items-stretch bg-[var(--color-surface-1)] border-t border-[var(--border)] pb-[env(safe-area-inset-bottom,0)]"
  aria-label="Bottom navigation"
>
  {#each navItems as item (item.href)}
    {@const active = isActive(item.href, $page.url)}
    <a
      href={item.href}
      aria-current={active ? 'page' : undefined}
      class="relative flex flex-1 items-center justify-center h-12 text-2xs no-underline btn-tactile {active
        ? 'font-semibold text-[var(--text-primary)]'
        : 'text-[var(--text-tertiary)]'}"
    >
      {#if active}
        <span
          aria-hidden="true"
          class="absolute left-1/2 -translate-x-1/2 top-3 h-0.5 w-1.5"
          style="background: var(--accent);"
        ></span>
      {/if}
      {item.label}
    </a>
  {/each}

  <InsecureHttpWarning variant="dock" />
</nav>
