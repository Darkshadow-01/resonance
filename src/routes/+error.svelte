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
      class="w-16 h-16 rounded-2xl flex items-center justify-center mx-auto mb-6"
      style="background: var(--error-muted); border: 1px solid var(--error);"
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
        style="color: var(--error-light);"
        aria-hidden="true"
      >
        <circle cx="12" cy="12" r="10" />
        <line x1="12" y1="8" x2="12" y2="12" />
        <line x1="12" y1="16" x2="12.01" y2="16" />
      </svg>
    </div>

    <h2 class="text-xl font-bold mb-2" style="color: var(--text-primary);">Something went wrong</h2>

    {#if error?.message}
      <p class="text-sm mb-6" style="color: var(--text-secondary);">{error.message}</p>
    {:else}
      <p class="text-sm mb-6" style="color: var(--text-secondary);">
        An unexpected error occurred. Please try again.
      </p>
    {/if}

    <div class="flex gap-3 justify-center">
      <button
        onclick={retry}
        class="px-5 py-2.5 text-sm font-medium rounded-lg transition-colors"
        style="background: var(--accent); color: var(--color-white);"
      >
        Try Again
      </button>
      <a
        href="/"
        class="px-5 py-2.5 text-sm font-medium rounded-lg transition-colors"
        style="background: var(--bg-elevated); color: var(--text-secondary);"
      >
        Go Home
      </a>
    </div>
  </div>
</div>
