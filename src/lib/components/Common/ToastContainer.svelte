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

<!-- Top/right offsets carry the same `env(..., 0)` + class-fallback pair as
     the bottom dock: with `viewport-fit=cover` the toasts would otherwise sit
     under the status bar / cutout (right inset matters in landscape). -->
<div
  class="fixed z-[60] flex flex-col gap-2 pointer-events-none left-3 right-3 sm:left-auto sm:right-4"
  style="top: calc(0.75rem + env(safe-area-inset-top, 0));"
>
  {#each toast.toasts as t (t.id)}
    {@const colors = TOAST_COLORS[t.type]}
    <div
      class="pointer-events-auto border border-[var(--border)] border-l-4 rounded-2xl shadow-xl px-3.5 py-2.5 flex items-center gap-3 w-full sm:min-w-[300px] sm:max-w-[400px]"
      style="background: var(--color-surface-1); border-left-color: {colors.border}; color: {colors.text};"
      role="alert"
    >
      <div class="text-base font-bold">{getIcon(t.type)}</div>
      <div class="flex-1 min-w-0">
        <div class="font-semibold text-sm leading-snug">{t.title}</div>
        <div class="text-xs opacity-85 mt-0.5 leading-snug">{t.message}</div>
      </div>
      <button
        onclick={() => toast.dismissToast(t.id)}
        class="text-current opacity-50 hover:opacity-100 transition-opacity touch-44 shrink-0"
        aria-label="Dismiss"
      >
        ✕
      </button>
    </div>
  {/each}
</div>
