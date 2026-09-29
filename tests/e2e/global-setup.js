import { rm } from 'node:fs/promises';
import { URL } from 'node:url';

/**
 * Wipes the screenshot folder before every run so `test-results/screenshots/`
 * in the report only ever contains shots from the current run — a deleted
 * screen can't survive as a stale PNG.
 *
 * Kept as plain JavaScript on purpose: `node:*` imports are not in this repo's
 * tsconfig `types`, so a `.ts` global setup would fail `svelte-check`.
 */
export default async function globalSetup() {
  await rm(new URL('../../test-results/screenshots', import.meta.url), {
    recursive: true,
    force: true,
  });
}
