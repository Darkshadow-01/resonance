<script lang="ts">
  import type { Component } from 'svelte';

  /**
   * A call to action must be functional: `href` renders a real `<a>`,
   * `onclick` renders a real `<button>`. The intersection requires at least
   * one of them, so a label-only action (which could only render a dead
   * control) is a compile error; the template guard below backs that up at
   * runtime for anything cast past the types.
   */
  type EmptyStateAction = { label: string; href?: string; onclick?: () => void } & (
    { href: string } | { onclick: () => void }
  );

  let {
    title,
    description,
    icon: IconComponent,
    action,
    secondaryAction,
  }: {
    title: string;
    description?: string;
    icon?: Component;
    action?: EmptyStateAction;
    secondaryAction?: EmptyStateAction;
  } = $props();
</script>

<div
  role="status"
  aria-live="polite"
  class="flex flex-col items-center justify-center py-24 px-6 text-center mx-auto max-w-md motion-safe:animate-fade-in"
>
  {#if IconComponent}
    <div
      class="mb-6 flex items-center justify-center w-16 h-16 rounded-full"
      style="background: var(--accent-muted); color: var(--accent);"
      aria-hidden="true"
    >
      <IconComponent size={28} strokeWidth={1.5} />
    </div>
  {/if}

  <h2 class="heading heading-3 heading-serif mb-2">
    {title}
  </h2>

  {#if description}
    <p class="text-sm leading-relaxed mb-6" style="color: var(--text-tertiary);">
      {description}
    </p>
  {/if}

  {#if action || secondaryAction}
    <div class="flex flex-col sm:flex-row items-center gap-3">
      {#each [action, secondaryAction] as btn, i (i)}
        {#if btn}
          {@const primary = btn === action}
          {#if btn.href}
            <a
              href={btn.href}
              class="px-5 py-2.5 rounded-full text-sm font-medium hover:scale-[1.02] active:scale-[0.98] touch-44{primary
                ? ' btn btn-primary'
                : ' btn btn-secondary'}"
            >
              {btn.label}
            </a>
          {:else if btn.onclick}
            <!-- `type="button"`: never a stray form submit if this ever renders
                 inside a form. The `:else if` skips a non-functional action
                 instead of rendering a button that does nothing. -->
            <button
              type="button"
              onclick={btn.onclick}
              class="px-5 py-2.5 rounded-full text-sm font-medium hover:scale-[1.02] active:scale-[0.98] touch-44{primary
                ? ' btn btn-primary'
                : ' btn btn-secondary'}"
            >
              {btn.label}
            </button>
          {/if}
        {/if}
      {/each}
    </div>
  {/if}
</div>
