<script lang="ts">
  import { page } from '$app/stores';
  import InsecureHttpWarning from '$lib/components/Common/InsecureHttpWarning.svelte';
  import { isNavItemActive, MOBILE_BOTTOM_NAV_ITEMS } from '$lib/navigation/routes';
  import { Home, Library, Download, ListMusic, Search } from '@lucide/svelte';

  const dockTabItems = MOBILE_BOTTOM_NAV_ITEMS.filter((item) => item.href !== '/search');
  const searchItem =
    MOBILE_BOTTOM_NAV_ITEMS.find((item) => item.href === '/search') ??
    ({ href: '/search', label: 'Search' } as const);

  const ICON_BY_HREF = {
    '/': Home,
    '/library': Library,
    '/downloads': Download,
    '/queue': ListMusic,
  } as const;

  const searchActive = $derived(isNavItemActive(searchItem.href, $page.url, 'bottom'));
</script>

<nav
  class="fixed left-3 right-3 z-40 pointer-events-none flex items-center gap-2 bottom-[calc(0.5rem+env(safe-area-inset-bottom,0))]"
  aria-label="Bottom navigation"
>
  <div
    class="pointer-events-auto relative flex-1 min-w-0 h-12 px-1.5 rounded-full glass glass-liquid-pill flex items-center justify-around gap-0.5"
  >
    {#each dockTabItems as item (item.href)}
      {@const active = isNavItemActive(item.href, $page.url, 'bottom')}
      {@const Icon = ICON_BY_HREF[item.href as keyof typeof ICON_BY_HREF] ?? Home}
      <a
        href={item.href}
        aria-current={active ? 'page' : undefined}
        class="relative flex flex-1 min-w-0 flex-col items-center justify-center gap-0.5 min-h-11 rounded-full text-2xs leading-none no-underline btn-tactile {active
          ? 'glass-liquid-active font-semibold text-[var(--accent)]'
          : 'text-[var(--text-primary)]/80 hover:text-[var(--text-primary)]'}"
      >
        <Icon size={17} strokeWidth={active ? 2.25 : 1.75} aria-hidden="true" />
        <span class="truncate max-w-full px-1">{item.label}</span>
      </a>
    {/each}

    <InsecureHttpWarning variant="dock" />
  </div>

  <a
    href={searchItem.href}
    aria-label={searchItem.label}
    aria-current={searchActive ? 'page' : undefined}
    class="pointer-events-auto shrink-0 w-12 h-12 min-w-11 min-h-11 rounded-full glass glass-liquid-circle flex items-center justify-center no-underline btn-tactile {searchActive
      ? 'glass-liquid-active text-[var(--accent)]'
      : 'text-[var(--text-primary)]'}"
  >
    <Search size={19} strokeWidth={searchActive ? 2.4 : 2} aria-hidden="true" />
  </a>
</nav>
