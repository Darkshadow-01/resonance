<script lang="ts">
  import { cva, type VariantProps } from 'class-variance-authority';
  import type { HTMLButtonAttributes, HTMLAnchorAttributes } from 'svelte/elements';
  import type { Snippet } from 'svelte';
  import { cn } from '$lib/utils/cn';

  export const buttonVariants = cva(
    'inline-flex items-center justify-center gap-2 whitespace-nowrap shrink-0 rounded-full text-sm font-medium transition-[transform,background-color,border-color,color,box-shadow,filter] duration-200 ease-[cubic-bezier(0.16,1,0.3,1)] focus-visible:outline-2 focus-visible:outline-[var(--accent)] focus-visible:outline-offset-2 active:scale-[0.97] disabled:pointer-events-none disabled:opacity-50 cursor-pointer no-underline select-none',
    {
      variants: {
        variant: {
          default:
            'bg-[var(--accent)] text-[var(--color-surface-0)] shadow-[inset_0_1px_0_rgba(255,255,255,0.34),0_6px_20px_-6px_var(--accent-glow)] hover:brightness-110',
          glass:
            'lg-pill text-[var(--text-primary)] hover:bg-[rgba(255,255,255,0.12)] hover:border-[rgba(255,255,255,0.28)]',
          secondary:
            'bg-[var(--color-surface-2)] text-[var(--text-primary)] border border-[var(--border)] hover:bg-[var(--color-surface-3)] hover:border-[var(--border-strong)]',
          outline:
            'bg-transparent text-[var(--text-secondary)] border border-[var(--border-strong)] hover:text-[var(--text-primary)] hover:bg-[rgba(255,255,255,0.06)]',
          ghost:
            'bg-transparent text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[rgba(255,255,255,0.08)]',
          destructive:
            'bg-[var(--button-danger-bg)] text-white hover:bg-[var(--button-danger-bg-hover)]',
        },
        size: {
          default: 'h-10 px-5 py-2',
          sm: 'h-8 px-3.5 text-xs',
          lg: 'h-11 px-7 text-sm font-semibold',
          icon: 'h-9 w-9 p-0',
          'icon-sm': 'h-8 w-8 p-0',
        },
      },
      defaultVariants: {
        variant: 'default',
        size: 'default',
      },
    },
  );

  type Variant = VariantProps<typeof buttonVariants>['variant'];
  type Size = VariantProps<typeof buttonVariants>['size'];

  interface Props {
    variant?: Variant;
    size?: Size;
    href?: string;
    class?: string;
    type?: HTMLButtonAttributes['type'];
    disabled?: boolean;
    children?: Snippet;
    onclick?: (e: MouseEvent) => void;
    'aria-label'?: string;
    'aria-pressed'?: boolean | 'true' | 'false';
    'aria-expanded'?: boolean | 'true' | 'false';
    'data-tour'?: string;
    title?: string;
  }

  let {
    variant = 'default',
    size = 'default',
    href,
    class: className = '',
    type = 'button',
    disabled = false,
    children,
    onclick,
    ...rest
  }: Props & Omit<HTMLButtonAttributes & HTMLAnchorAttributes, keyof Props> = $props();
</script>

{#if href}
  <a {href} class={cn(buttonVariants({ variant, size }), className)} {...rest}>
    {@render children?.()}
  </a>
{:else}
  <button
    {type}
    {disabled}
    {onclick}
    class={cn(buttonVariants({ variant, size }), className)}
    {...rest}
  >
    {@render children?.()}
  </button>
{/if}
