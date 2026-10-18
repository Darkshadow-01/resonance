<script lang="ts">
  import DirectoryListing from '$lib/components/Library/DirectoryListing.svelte';
  import CommandPalette from '$lib/components/CommandPalette/CommandPalette.svelte';
</script>

<div class="px-8 py-6 max-w-5xl mx-auto">
  <DirectoryListing directoryId={null} />
</div>

<CommandPalette />
