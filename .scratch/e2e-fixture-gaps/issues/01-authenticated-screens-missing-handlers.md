# 01 — authenticated-screens e2e failures: missing shim handlers + pageerror

Status: needs-triage
Type: task
Blocked by: none

## Symptoms

`npx playwright test tests/e2e/authenticated-screens.spec.ts` fails 4 of 22 (desktop and
phone, both `home shows the shelf tabs and the seeded library` and `search filters the seeded
library and renders results`).

Two causes are visible in the failure output:

1. The fixture's `afterEach` rejects unmatched IPC commands:
   `get_library_decades` (search test) and `get_local_discovery` (home test) have no handler in
   `tests/e2e/fixtures/shim.ts`. Both handlers exist in the browser shim
   (`src/lib/tauri-web-shim.ts`).
2. A page error: `Cannot read properties of undefined (reading 'length')`. Likely downstream of an
   unmatched command returning the default `[]`/`undefined` to a caller that expects a shaped
   payload, but this is unconfirmed.

## Reproduction

```
npx playwright test tests/e2e/authenticated-screens.spec.ts
```

## Pre-existing

Reproduced on the tree before the ticket-03 shim changes (stash the shim diff, rerun — same 4
failures). Not caused by tickets 02–04.

## Suspected fix

- Add `get_library_decades` and `get_local_discovery` handlers to the e2e shim, matching the
  browser shim's shapes (and the Rust commands).
- Establish the source of the pageerror afterwards; it may disappear with the handlers, or reveal
  a second gap.

## Out of scope

Do not fix in ticket 04 (facets). Filed separately so the ticket-04 diff stays deletions + one
predicate.
