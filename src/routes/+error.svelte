<script lang="ts">
  import { page } from '$app/stores';
  import { goto } from '$app/navigation';

  let error = $page.error;

  function retry() {
    goto($page.url.pathname, { invalidateAll: true });
  }
</script>

<div class="min-h-[60vh] flex items-center justify-center p-4">
  <div class="max-w-md w-full text-center">
    <div
      class="w-16 h-16 rounded-2xl bg-red-500/10 border border-red-500/20 flex items-center justify-center mx-auto mb-6"
    >
      <svg
        xmlns="http://www.w3.org/2000/svg"
        width="24"
        height="24"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
        class="text-red-400"
      >
        <circle cx="12" cy="12" r="10" />
        <line x1="12" y1="8" x2="12" y2="12" />
        <line x1="12" y1="16" x2="12.01" y2="16" />
      </svg>
    </div>

    <h2 class="text-xl font-bold text-white mb-2">Something went wrong</h2>

    {#if error?.message}
      <p class="text-zinc-400 text-sm mb-6">{error.message}</p>
    {:else}
      <p class="text-zinc-400 text-sm mb-6">An unexpected error occurred. Please try again.</p>
    {/if}

    <div class="flex gap-3 justify-center">
      <button
        onclick={retry}
        class="px-5 py-2.5 bg-blue-600 hover:bg-blue-500 text-white text-sm font-medium rounded-lg transition-colors"
      >
        Try Again
      </button>
      <a
        href="/"
        class="px-5 py-2.5 bg-zinc-800 hover:bg-zinc-700 text-zinc-300 text-sm font-medium rounded-lg transition-colors"
      >
        Go Home
      </a>
    </div>
  </div>
</div>
