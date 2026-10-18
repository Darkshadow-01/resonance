import { describe, it, expect } from 'vitest';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';

/**
 * One family of empty states (the launch review's "designed empty/error states
 * for every route … sharing one component and voice").
 *
 * `EmptyState.svelte` is the only owner of an empty state's accessible
 * announcement — `role="status"` + `aria-live="polite"` — and of its density
 * (`size="page"` for a route whose whole content is absent, `"section"` for a
 * slot empty inside an otherwise-populated page). A hand-rolled state loses the
 * announcement *silently*: the review found three (the queue, listening
 * history, the genre year filter) whose copy never reached a screen reader at
 * all, because a `<p>` in a `<div>` says nothing to anything.
 *
 * "Is this an empty state?" is not decidable from a template, so this does not
 * try to decide it. It pins the copy instead: the strings below are what a user
 * reads and what the tests query, and each must live in a file that renders it
 * through the component. Copy-pasting one of them back into raw markup fails
 * here, which is the regression that actually happened.
 *
 * A failure means either a new empty state was hand-rolled (render it through
 * `EmptyState`) or the copy moved and this list is stale (move it with the
 * copy — a phrase with no owner is a failure, not a silent pass).
 */
const ROOT = process.cwd();
const EMPTY_STATE_IMPORT = '$lib/components/Common/EmptyState.svelte';

function svelteFiles(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) {
      // `__tests__` holds assertions *about* this copy, not the copy itself.
      return name === '__tests__' || name === 'node_modules' ? [] : svelteFiles(path);
    }
    return name.endsWith('.svelte') ? [path] : [];
  });
}

const FILES = svelteFiles(join(ROOT, 'src'));

describe('empty states render through EmptyState', () => {
  it('scans the app rather than a subset of it', () => {
    // A floor plus sentinels: the floor catches "walked almost nothing", the
    // sentinels prove the walk descends into both nested routes and components.
    expect(FILES.length).toBeGreaterThan(40);
    const scanned = FILES.map((file) => relative(ROOT, file));
    expect(scanned).toContain('src/routes/+page.svelte');
    expect(scanned).toContain('src/lib/components/Player/QueueList.svelte');
  });

  it.each([
    'Queue is empty',
    'Your library is empty',
    'Nothing played yet',
    'No results for',
    'Search your library',
    'No albums found',
    'No albums match this filter',
    'No albums in this genre',
    'No albums from',
    'No artists found',
    'No playlists found',
    'No downloads yet',
    'No genres yet',
    'No favorites yet',
    'This playlist is empty',
    'No errors recorded',
    // Not-found and load-failure states are the same shape to a reader, so they
    // belong to the same family and announce the same way.
    'Album not found',
    'Artist not found',
    'Track not found',
    'Playlist not found',
    'Artists could not be loaded',
  ])('"%s" appears only where EmptyState is imported', (phrase) => {
    const owners = FILES.filter((file) => readFileSync(file, 'utf8').includes(phrase)).map((file) =>
      relative(ROOT, file),
    );

    expect(owners, `no file renders "${phrase}" any more`).not.toHaveLength(0);

    const offenders = owners.filter(
      (file) => !readFileSync(join(ROOT, file), 'utf8').includes(EMPTY_STATE_IMPORT),
    );
    expect(offenders, `"${phrase}" is rendered without EmptyState`).toEqual([]);
  });
});
