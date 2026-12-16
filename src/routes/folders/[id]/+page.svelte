<script lang="ts">
  import { page } from '$app/stores';
  import DirectoryListing from '$lib/components/Library/DirectoryListing.svelte';
  import CommandPalette from '$lib/components/CommandPalette/CommandPalette.svelte';
  import { ArrowLeft } from '@lucide/svelte';

  // SvelteKit hands back the decoded param, so it is the raw server id — the
  // link encoded it only so that an id containing `/` or `#` still routes here.
  const directoryId = $derived($page.params.id ?? '');
</script>

<div class="px-8 py-6 max-w-5xl mx-auto">
  <a
    href="/folders"
    class="inline-flex items-center gap-1.5 text-sm mb-6 no-underline transition-colors btn-tactile touch-44"
    style="color: var(--text-tertiary);"
  >
    <ArrowLeft size={16} />
    Folders
  </a>

  <DirectoryListing {directoryId} />
</div>

<CommandPalette />
