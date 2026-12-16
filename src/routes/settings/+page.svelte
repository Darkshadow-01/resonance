<script lang="ts">
  import { onMount } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { auth } from '$lib/stores/auth.svelte';
  import CommandPalette from '$lib/components/CommandPalette/CommandPalette.svelte';
  import SettingsRail, {
    type SettingsNavSection,
  } from '$lib/components/Settings/SettingsRail.svelte';
  import ServerSection from '$lib/components/Settings/ServerSection.svelte';
  import PlaybackSection from '$lib/components/Settings/PlaybackSection.svelte';
  import AppearanceSection from '$lib/components/Settings/AppearanceSection.svelte';
  import OutputSection from '$lib/components/Settings/OutputSection.svelte';
  import StorageSection from '$lib/components/Settings/StorageSection.svelte';
  import SecurityAboutSection from '$lib/components/Settings/SecurityAboutSection.svelte';

  let hasMultiLibrary = $state(false);
  let activeSection = $state(auth.isAuthenticated ? 'server' : 'playback');

  const sections = $derived.by((): readonly SettingsNavSection[] => {
    const items: SettingsNavSection[] = [];
    if (auth.isAuthenticated) {
      items.push({ id: 'server', label: 'Server & Sync' });
      if (hasMultiLibrary) {
        items.push({ id: 'library', label: 'Libraries' });
      }
    }
    items.push(
      { id: 'playback', label: 'Playback' },
      { id: 'appearance', label: 'Theme & Vinyl' },
      { id: 'output', label: 'Audio Output' },
      { id: 'storage', label: 'Downloads & Cache' },
      { id: 'security-about', label: 'Security & Updates' },
    );
    return items;
  });

  let wasAuthenticated = auth.isAuthenticated;

  $effect(() => {
    const isAuth = auth.isAuthenticated;
    if (isAuth && !wasAuthenticated) {
      activeSection = sections[0]?.id ?? 'server';
    } else if (!sections.some((s) => s.id === activeSection) && sections[0]) {
      activeSection = sections[0].id;
    }
    wasAuthenticated = isAuth;
  });

  function scrollToSection(id: string) {
    activeSection = id;
    if (typeof document === 'undefined') return;
    const el = document.getElementById(id);
    if (el) {
      el.scrollIntoView({ behavior: 'smooth', block: 'start' });
    }
  }

  onMount(() => {
    void auth.refreshServers();
  });

  $effect(() => {
    if (typeof IntersectionObserver === 'undefined') return;
    const currentSections = sections;
    const intersecting = new SvelteSet<string>();
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            intersecting.add(entry.target.id);
          } else {
            intersecting.delete(entry.target.id);
          }
        }
        const firstVisible = currentSections.find((s) => intersecting.has(s.id));
        if (firstVisible) {
          activeSection = firstVisible.id;
        }
      },
      { rootMargin: '-8% 0px -65% 0px', threshold: 0 },
    );

    for (const section of currentSections) {
      const el = document.getElementById(section.id);
      if (el) observer.observe(el);
    }

    return () => observer.disconnect();
  });
</script>

<div class="px-4 sm:px-8 py-6 max-w-5xl mx-auto">
  <h1 class="heading heading-1 heading-serif mb-6 lg:mb-8">Settings</h1>

  <div class="grid grid-cols-1 lg:grid-cols-[13.5rem_minmax(0,1fr)] gap-6 lg:gap-10 items-start">
    <SettingsRail {sections} activeId={activeSection} onSelect={scrollToSection} />

    <div class="min-w-0">
      {#if auth.isAuthenticated}
        <ServerSection onMultiLibraryChange={(hasMulti) => (hasMultiLibrary = hasMulti)} />
      {/if}
      <PlaybackSection />
      <AppearanceSection />
      <OutputSection />
      <StorageSection />
      <SecurityAboutSection />
    </div>
  </div>
</div>

<CommandPalette />
