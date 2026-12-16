<script lang="ts">
  import { page } from '$app/stores';
  import { goto } from '$app/navigation';
  import { sanitizeErrorMessage } from '$lib/utils/redact';

  let error = $page.error;

  function retry() {
    goto($page.url.pathname, { invalidateAll: true });
  }
</script>

<div class="min-h-[60vh] flex items-center justify-center p-4">
  <div class="max-w-md w-full text-center">
    <div
      class="w-16 h-16 rounded-2xl flex items-center justify-center mx-auto mb-6"
      style="background: var(--error-muted); border: var(--border-w) solid var(--error);"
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

    <!-- h1: the error page is a document of its own — an h2-only page leaves
         screen-reader users without a top-level heading to land on. -->
    <h1 class="heading heading-2 heading-serif mb-2">Something went wrong</h1>

    {#if error?.message}
      <p class="text-sm mb-6" style="color: var(--text-secondary);">
        {sanitizeErrorMessage(error)}
      </p>
    {:else}
      <p class="text-sm mb-6" style="color: var(--text-secondary);">
        An unexpected error occurred. Please try again.
      </p>
    {/if}

    <div class="flex gap-3 justify-center">
      <button
        onclick={retry}
        class="px-5 py-2.5 text-sm font-medium rounded-full transition-colors btn-primary touch-44"
      >
        Try Again
      </button>
      <a
        href="/"
        class="btn btn-secondary px-5 py-2.5 text-sm font-medium rounded-lg transition-colors touch-44"
      >
        Go Home
      </a>
    </div>
  </div>
</div>
