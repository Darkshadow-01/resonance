import { defineConfig } from 'vite';
import { sveltekit } from '@sveltejs/kit/vite';
import tailwindcss from '@tailwindcss/vite';
import path from 'path';

const host = process.env.TAURI_DEV_HOST;

// https://vite.dev/config/
export default defineConfig(async () => ({
  plugins: [sveltekit(), tailwindcss()],

  resolve: {
    alias: [
      { find: /^svelte$/, replacement: path.resolve('node_modules/svelte/src/index-client.js') },
    ],
  },

  test: {
    include: ['src/**/*.{test,spec}.{js,ts}'],
    setupFiles: ['./vitest-setup.js'],
    // jsdom component tests drive userEvent sequences, debounced effects and
    // IntersectionObserver round trips; under a loaded machine the suite's wall
    // time already swings from ~150s to ~225s, and Vitest's 5s default was
    // tripped by tests that were still making progress. 15s still fails a
    // genuinely hung test, it just stops punishing legitimate async work.
    testTimeout: 15000,
    // Slice 8: shared worker environment — no per-file jsdom boot, modules
    // evaluated once per worker. Measured ~7m30s → 2m44s per full run.
    // Two cross-file leak classes made this green instead of opting out;
    // both are fixed centrally in vitest-setup.js, NOT per test file:
    //   1. module cache: a SUT first evaluated under file A keeps A's mock
    //      bindings, so file B configured spies the code never called →
    //      afterEach vi.resetModules() rebinds each file to its own factories;
    //   2. shared document: Object.defineProperty(document,'activeElement')
    //      shadows the prototype getter focus() is read through → afterEach
    //      deletes the own property (typeof-guarded: node-env files).
    // The deterministic harness for regressions: `vitest run
    // --no-file-parallelism` forces every pair into one worker (0 failures
    // is the gate); parallel scheduling only samples a subset of pairings.
    isolate: false,
    coverage: {
      provider: 'v8',
      reporter: ['text', 'html', 'lcov'],
      include: ['src/lib/**/*.{ts,js}', 'src/routes/**/*.{ts,js}'],
      exclude: ['src/lib/**/__tests__/**', 'src/**/*.d.ts'],
      // Ratchet (slice 7): floors set ~1–2 pts below the 2026-10-14 baseline
      // (85.84 stmts / 80.28 branch / 83.91 funcs / 88.75 lines) so coverage
      // cannot silently regress — an untested new module trips these. Raise
      // them when coverage genuinely improves; never lower without noting why.
      thresholds: {
        statements: 85,
        branches: 78,
        functions: 82,
        lines: 87,
      },
    },
  },

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: 'ws',
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. tell Vite to ignore watching `src-tauri`
      ignored: ['**/src-tauri/**'],
    },
  },
}));
