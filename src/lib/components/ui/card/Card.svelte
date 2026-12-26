<script lang="ts">
  import { cva, type VariantProps } from 'class-variance-authority';
  import type { Snippet } from 'svelte';
  import { cn } from '$lib/utils/cn';
  import { liquidSheen } from '$lib/actions/liquidGlass';

  const cardVariants = cva('rounded-2xl transition-[border-color,background-color,transform,box-shadow] duration-200 ease-[cubic-bezier(0.16,1,0.3,1)]', {
    variants: {
      variant: {
        glass: 'lg-card',
        surface: 'bg-[var(--bg-surface)] border border-[var(--border)]',
        elevated: 'bg-[var(--color-surface-2)] border border-[var(--border-strong)] shadow-[var(--shadow-lg)]',
        ghost: 'bg-transparent border border-transparent',
      },
      interactive: {
        true: 'hover:border-[rgba(255,255,255,0.22)] hover:-translate-y-0.5',
        false: '',
      },
    },
    defaultVariants: {
      variant: 'glass',
      interactive: false,
    },
  });

  type Variant = VariantProps<typeof cardVariants>['variant'];

  let {
    variant = 'glass',
    interactive = false,
    class: className = '',
    sheen = true,
    children,
  }: {
    variant?: Variant;
    interactive?: boolean;
    class?: string;
    sheen?: boolean;
    children?: Snippet;
  } = $props();
</script>

{#if sheen && variant === 'glass'}
  <div use:liquidSheen class={cn(cardVariants({ variant, interactive }), className)}>
    {@render children?.()}
  </div>
{:else}
  <div class={cn(cardVariants({ variant, interactive }), className)}>
    {@render children?.()}
  </div>
{/if}
