<script lang="ts">
  import { toast, type Toast } from '$lib/stores/toast.svelte';

  function getIcon(type: Toast['type']) {
    switch (type) {
      case 'success':
        return '\u2713';
      case 'error':
        return '\u2715';
      case 'warning':
        return '\u26A0';
      case 'info':
        return '\u2139';
    }
  }

  const TOAST_COLORS: Record<Toast['type'], { bg: string; border: string; text: string }> = {
    success: {
      bg: 'var(--toast-success-bg)',
      border: 'var(--toast-success-border)',
      text: 'var(--success-light)',
    },
    error: {
      bg: 'var(--toast-error-bg)',
      border: 'var(--toast-error-border)',
      text: 'var(--error-light)',
    },
    warning: {
      bg: 'var(--toast-warning-bg)',
      border: 'var(--toast-warning-border)',
      text: 'var(--warning-light)',
    },
    info: { bg: 'var(--accent-muted)', border: 'var(--accent)', text: 'var(--accent-light)' },
  };
</script>

<!-- Top/right offsets carry the same `env(..., 0px)` + class-fallback pair as
     the bottom dock: with `viewport-fit=cover` the toasts would otherwise sit
     under the status bar / cutout (right inset matters in landscape). -->
<div
  class="fixed top-4 right-4 z-[60] flex flex-col gap-2"
  style="top: calc(1rem + env(safe-area-inset-top, 0px)); right: calc(1rem + env(safe-area-inset-right, 0px));"
>
  {#each toast.toasts as t (t.id)}
    {@const colors = TOAST_COLORS[t.type]}
    <div
      class="border-l-4 rounded-xl shadow-lg p-4 mb-2 flex items-start gap-3 min-w-[300px] max-w-[400px]"
      style="background: {colors.bg}; border-left-color: {colors.border}; color: {colors.text};"
      role="alert"
    >
      <div class="text-lg font-bold">{getIcon(t.type)}</div>
      <div class="flex-1">
        <div class="font-semibold text-sm">{t.title}</div>
        <div class="text-sm opacity-80 mt-0.5">{t.message}</div>
      </div>
      <button
        onclick={() => toast.dismissToast(t.id)}
        class="text-current opacity-40 hover:opacity-100 transition-opacity touch-44"
        aria-label="Dismiss"
      >
        ✕
      </button>
    </div>
  {/each}
</div>
