# 04 — One facet predicate, not three

Status: done
Type: task
Blocked by: none (adjacent to 03; land it immediately after)

## Goal

Delete the two dead/duplicated facet implementations in TypeScript and keep the surviving SQL
and shim paths honest with one cross-language conformance fixture.

This ticket is mostly **deletion**: the route fallback is unreachable, and one evaluator has no
production caller.

## Current state (verified)

- Canonical SQL: `src-tauri/core/src/queries/discovery.rs:425–670` (`browse_library_facets_inner`).
  Genre and year inherit from the album: `COALESCE(t.genre, al.genre)`, `COALESCE(t.year,
  al.year)`. Lossless is path-extension based (`LOSSLESS_PATH_SQL`, 19–27); downloaded is
  `track_downloads.status = 'completed'` (29–34).
- Route fallback: `src/routes/search/+page.svelte:385–433` — `hasBackendFacets`,
  `scopedTracks`, `scopedAlbums`, `scopedArtists`. `hasBackendFacets` is
  `typeof queries.browseLibraryFacets === 'function'`; the real module and both shims define it,
  and the route tests mock it, so the fallback is **always false/unreachable**.
- Supporting dead code in the same file: `downloadedIds` (277–279),
  `downloadedAlbumNames` (280–282), `downloadedArtistNames` (283–285), `matchesDecade` (314–319),
  plus the `downloads` and `parseTrackAudioFormat` imports used only by those.
- Unused evaluator: `src/lib/services/smartFilters.ts:113–149` (`evaluateSmartFilter`). Its only
  caller is `src/lib/services/__tests__/smartFilters.test.ts:104`.
- Shim: `src/lib/tauri-web-shim.ts:1037–1166` — a third implementation, which does inherit album
  genre/year.

## Delete

1. `src/routes/search/+page.svelte`:
   - `hasBackendFacets`, `scopedTracks`, `scopedAlbums`, `scopedArtists`;
   - `downloadedIds`, `downloadedAlbumNames`, `downloadedArtistNames`, `matchesDecade`;
   - the `downloads` and `parseTrackAudioFormat` imports;
   - make `visibleArtists/Albums/Tracks` read `results.*` directly; the section filter
     (`filter === 'all' || filter === 'tracks'`) stays.
2. `src/lib/services/smartFilters.ts`: `evaluateSmartFilter`.
3. `src/lib/services/__tests__/smartFilters.test.ts`: the `evaluateSmartFilter` case (77–124) and
   its import. Keep persist/delete/describe/serialize cases.

No behaviour changes: the deleted route code never ran with the shipped query module.

## Share the shim predicate

New `src/lib/services/libraryFacets.ts`:

```ts
export interface DemoLibrary {
  artists: ArtistRow[];
  albums: AlbumRow[];
  tracks: TrackRow[];
  downloadedTrackIds: string[];
}

export function browseFacets(lib: DemoLibrary, params: BrowseFacetsParams): SearchResults;
```

- Move the body of `browse_library_facets` (`tauri-web-shim.ts:1037–1166`) into it; the handler
  becomes a call.
- Match the SQL's inheritance: `genre = track.genre ?? album.genre`, `year = track.year ??
  album.year`, `downloaded` from the provided id set.
- For the shim's demo, **lossless means the path extension** (`.flac`, `.wav`, `.aiff`, `.aif`,
  `.alac`, `.dsf`, `.dff`), mirroring `LOSSLESS_PATH_SQL`. Do not use the bitrate heuristic:
  the fixture would disagree with SQL for a high-bitrate lossy file.
- Keep artist/album section semantics and `has_more` exactly as the SQL path.

## Conformance fixture

New `test-vectors/facet-conformance.json`:

- seed: artists, albums (with genre/year), tracks (some with `genre: null` and `year: null` so
  album inheritance is exercised), completed downloads;
- cases: genre only, decade only, genre + decade, lossless only, downloaded only, query + facet,
  empty window, pagination (`limit`/`offset`, `has_more`);
- expected: ordered ids per section.

Runners:

- Rust: `src-tauri/core/tests/facet_conformance.rs`, seeding in-memory SQLite and calling
  `browse_library_facets_inner`. Reuse the seeding shape from the tests in `discovery.rs`
  (around 673).
- TS: `src/lib/services/__tests__/libraryFacets.conformance.test.ts`, calling `browseFacets`
  with the same seed.

No shared runtime predicate: the fixture is the contract.

## Tests

- The facet fixture in both languages.
- Search page tests already mock `browseLibraryFacets`; keep them and assert the facet
  parameters are still sent. No test deletion is expected there.
- Shim tests still pass through `installWebTauriShim`.
- `evaluateSmartFilter` removal: no production imports remain (`grep`).

## Out of scope

- Moving sort or pagination out of the pages.
- Changing SQL facet semantics.
- Querying the server for facets.

## Definition of done

- `hasBackendFacets`, `scoped*`, `matchesDecade`, `evaluateSmartFilter` are gone.
- One facet fixture passes in Rust and TS.
- A search with an album-only genre returns that album's tracks in the browser demo **and** the
  SQL path.

## Risks

- The fallback has a subtle `searchSource === 'server'` comment; deleting it is safe only because
  facet-active searches always call `browseLibraryFacets`. Verify with a route test that a
  facet-active search never calls `searchLibrary`.
- The fixture's lossless rows must carry a real path; without one both sides return nothing and
  the case proves nothing.

## Implementation amendments (found during implementation)

- **Demo ordering is this PR's one intentional behavioural delta.** `browseFacets` now reproduces
  the SQL `ORDER BY`s (artists by name; albums by `created DESC`; tracks by album, track, title), so
  the browser demo's result order matches the desktop SQL order. The UI-dependency check found no
  positional indexing, newest-first assumptions, or order-tied test expectations; the e2e search
  assertions are role/text based.
- **FTS ranking is not reimplemented.** Query-present ordering uses the same deterministic column
  sorts. The Rust path ranks by `bm25` when a query is present, so the query+facet fixture case is
  marked `unordered` and compares membership only; ordered comparison stays on no-query cases.
  Recorded in the fixture via `unordered: true`.
- **`browse_library_facets_inner` is now `pub`.** The named integration runner
  (`src-tauri/core/tests/facet_conformance.rs`) cannot call a `pub(crate)` function; the command
  wrapper still owns the lock and server id. Doc comment records the reason.
- **Removals beyond the ticket's list:** in `smartFilters.ts`, the now-unused
  `parseTrackAudioFormat` import and `TrackRow` type import; in `smartFilters.test.ts`, the
  `TrackRow` import and `makeTrack` helper (only the `evaluateSmartFilter` case used them).
- **Fixture is 13 cases**, including album-only genre/year inheritance, path-based lossless with a
  320 kbps mp3, a pending download, a track genre that overrides its album's for the track/artist
  sections while the album section still matches on its own genre, section filtering, pagination
  `has_more` on both the first and last page, an empty window, and a no-match facet.
- **No route test added:** the existing Lossless test already asserts `searchLibrary` is not called
  for a facet-active search.
