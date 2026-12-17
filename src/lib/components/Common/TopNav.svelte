<script lang="ts">
  import { page } from '$app/stores';
  import InsecureHttpWarning from '$lib/components/Common/InsecureHttpWarning.svelte';
  import { commandPalette } from '$lib/stores/commandPalette.svelte';
  import { isNavItemActive, TOP_BAR_NAV_ITEMS } from '$lib/navigation/routes';

  const spotlightShortcut =
    typeof navigator !== 'undefined' && /mac/i.test(navigator.platform ?? '') ? '⌘K' : 'Ctrl K';
</script>

<header
  class="sticky top-0 z-40 flex items-center justify-between gap-4 min-h-[64px] py-2.5 px-5 lg:px-8 bg-[var(--color-surface-0)] border-b border-[var(--border)]"
>
  <a href="/" class="no-underline btn-tactile shrink-0 whitespace-nowrap">
    <span
      class="text-xl lg:text-2xl tracking-tight text-[var(--text-primary)]"
      style:font-family="var(--font-display)"
    >
      Resonance
    </span>
  </a>

  <nav
    aria-label="Main navigation"
    class="flex-1 min-w-0 flex justify-center overflow-x-auto scrollbar-hide"
  >
    <ul class="flex flex-nowrap items-center gap-4 lg:gap-5 list-none m-0 p-0 whitespace-nowrap">
      {#each TOP_BAR_NAV_ITEMS as item (item.href)}
        {@const active = isNavItemActive(item.href, $page.url)}
        <li class="shrink-0">
          <a
            href={item.href}
            aria-current={active ? 'page' : undefined}
            class="text-xs whitespace-nowrap no-underline btn-tactile {active
              ? 'text-[var(--text-primary)] font-medium'
              : 'text-[var(--text-tertiary)] hover:text-[var(--text-primary)]'}"
          >
            {item.label}
          </a>
        </li>
      {/each}
    </ul>
  </nav>

  <div class="flex items-center gap-3 shrink-0 whitespace-nowrap">
    <button
      type="button"
      onclick={() => commandPalette.open()}
      aria-label="Open Spotlight search, {spotlightShortcut}"
      title="Spotlight search ({spotlightShortcut})"
      class="meta px-2 py-1 rounded-md bg-[var(--color-surface-2)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] border border-[var(--border)] transition-colors duration-fast cursor-pointer shrink-0 whitespace-nowrap"
    >
      {spotlightShortcut}
    </button>
    <a
      href="/search"
      aria-label="Search"
      aria-current={isNavItemActive('/search', $page.url) ? 'page' : undefined}
      class="text-xs no-underline btn-tactile whitespace-nowrap {isNavItemActive(
        '/search',
        $page.url,
      )
        ? 'text-[var(--text-primary)] font-medium'
        : 'text-[var(--text-tertiary)] hover:text-[var(--text-primary)]'}"
    >
      Search
    </a>
    <a
      href="/settings"
      aria-label="Settings"
      aria-current={isNavItemActive('/settings', $page.url) ? 'page' : undefined}
      class="text-xs no-underline btn-tactile whitespace-nowrap {isNavItemActive(
        '/settings',
        $page.url,
      )
        ? 'text-[var(--text-primary)] font-medium'
        : 'text-[var(--text-tertiary)] hover:text-[var(--text-primary)]'}"
    >
      Settings
    </a>
    <InsecureHttpWarning variant="sidebar" />
  </div>
</header>
