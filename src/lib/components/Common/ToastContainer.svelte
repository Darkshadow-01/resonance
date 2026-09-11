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

  function getStyles(type: Toast['type']) {
    const base =
      'border-l-4 rounded-lg shadow-lg p-4 mb-2 flex items-start gap-3 min-w-[300px] max-w-[400px]';
    switch (type) {
      case 'success':
        return {
          className: base,
          bg: 'var(--toast-success-bg)',
          border: 'var(--toast-success-border)',
          text: 'var(--color-green-100)',
        };
      case 'error':
        return {
          className: base,
          bg: 'var(--toast-error-bg)',
          border: 'var(--toast-error-border)',
          text: 'var(--color-red-100)',
        };
      case 'warning':
        return {
          className: base,
          bg: 'var(--toast-warning-bg)',
          border: 'var(--toast-warning-border)',
          text: 'var(--color-yellow-100)',
        };
      case 'info':
        return {
          className: base,
          bg: 'var(--accent-muted)',
          border: 'var(--accent)',
          text: 'var(--color-blue-100)',
        };
    }
  }
</script>

<div class="fixed top-4 right-4 z-50 flex flex-col gap-2">
  {#each toast.toasts as t (t.id)}
    {@const styles = getStyles(t.type)}
    <div
      class={styles.className}
      style="background: {styles.bg}; border-left-color: {styles.border}; color: {styles.text};"
      role="alert"
    >
      <div class="text-lg font-bold">{getIcon(t.type)}</div>
      <div class="flex-1">
        <div class="font-semibold">{t.title}</div>
        <div class="text-sm opacity-90">{t.message}</div>
      </div>
      <button
        onclick={() => toast.dismissToast(t.id)}
        class="text-current opacity-50 hover:opacity-100"
        aria-label="Dismiss"
      >
        ✕
      </button>
    </div>
  {/each}
</div>
