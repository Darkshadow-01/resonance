<script lang="ts">
  export interface SettingsNavSection {
    readonly id: string;
    readonly label: string;
  }

  let {
    sections,
    activeId,
    onSelect,
  }: {
    sections: readonly SettingsNavSection[];
    activeId: string;
    onSelect: (id: string) => void;
  } = $props();
</script>

<aside class="lg:sticky lg:top-20" aria-label="Settings navigation">
  <nav
    aria-label="Settings sections"
    class="flex lg:flex-col gap-1.5 overflow-x-auto lg:overflow-visible pb-2 lg:pb-0 scrollbar-hide"
  >
    {#each sections as section (section.id)}
      {@const active = activeId === section.id}
      <a
        href="#{section.id}"
        onclick={(e) => {
          e.preventDefault();
          onSelect(section.id);
        }}
        aria-current={active ? 'location' : undefined}
        class="whitespace-nowrap shrink-0 px-3 py-2 rounded-lg text-sm font-medium transition-colors duration-fast no-underline border {active
          ? 'bg-[var(--accent-tint)] text-[var(--accent)] border-[var(--accent-tint-border)]'
          : 'border-transparent text-[var(--text-secondary)] hover:bg-[var(--color-surface-2)] hover:text-[var(--text-primary)]'}"
      >
        {section.label}
      </a>
    {/each}
  </nav>
</aside>
