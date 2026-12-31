import { defineConfig } from 'vite';
import { sveltekit } from '@sveltejs/kit/vite';
import tailwindcss from '@tailwindcss/vite';
import path from 'path';

const host = process.env.TAURI_DEV_HOST;

/**
 * Guard SvelteKit's client `window.fetch = ...` wrapper against host sandboxes
 * (such as iframe preview proxies) that expose `window.fetch` via a getter-only
 * property descriptor, which otherwise throws `TypeError: Cannot set property
 * fetch of #<Window> which has only a getter` during client boot.
 */
function safeSvelteKitFetcherPlugin() {
  return {
    name: 'safe-sveltekit-fetcher',
    enforce: 'pre',
    transform(code, id) {
      const normalized = id.split('?')[0].replace(/\\/g, '/');
      if (!normalized.endsWith('/@sveltejs/kit/src/runtime/client/fetcher.js')) {
        return null;
      }
      const startMarker = 'if (DEV && BROWSER) {';
      const startIdx = code.indexOf(startMarker);
      if (startIdx === -1) return null;
      const tail = code.slice(startIdx);
      const endMatch = /\r?\nconst cache = new Map\(\);/.exec(tail);
      if (!endMatch) return null;
      const endIdx = startIdx + endMatch.index;
      const block = code.slice(startIdx, endIdx);
      const guarded = [
        'const __canPatchFetch = (() => {',
        '  if (!BROWSER) return false;',
        '  try {',
        "    const d = Object.getOwnPropertyDescriptor(window, 'fetch');",
        "    return !d || Boolean(d.writable || typeof d.set === 'function');",
        '  } catch {',
        '    return false;',
        '  }',
        '})();',
        'if (__canPatchFetch) {',
        '  try {',
        block,
        '  } catch {}',
        '}',
      ].join('\n');
      return {
        code: code.slice(0, startIdx) + guarded + code.slice(endIdx),
        map: null,
      };
    },
  };
}

// https://vite.dev/config/
export default defineConfig(async () => ({
  plugins: [safeSvelteKitFetcherPlugin(), sveltekit(), tailwindcss()],

  // E2E-only hooks in the web shim (Playwright mocks). Normal builds leave this
  // false so the hook branches are dropped from the bundle.
  define: {
    __RESONANCE_E2E__: JSON.stringify(process.env.RESONANCE_E2E === '1'),
  },

  resolve: {
    alias: [
      { find: /^svelte$/, replacement: path.resolve('node_modules/svelte/src/index-client.js') },
    ],
  },

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 3000,
    strictPort: true,
    host: host || '0.0.0.0',
    allowedHosts: true,
    hmr: host
      ? {
          protocol: 'ws',
          host,
          port: 1421,
        }
      : false,
    watch: {
      // 3. tell Vite to ignore watching `src-tauri`
      ignored: ['**/src-tauri/**'],
    },
  },
}));
