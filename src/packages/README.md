# Packages

Packages are **deep modules**: a lot of behaviour behind a small interface.
The public surface is the package's **entry points** — the files at the package
root. Everything in a subfolder is private.

```
src/packages/
  <name>/
    index.ts        ← entry point (public). Import this from outside.
    client.ts       ← optional second entry point (public).
    lib/            ← implementation: hidden from outside, free to import each other.
    tests/          ← co-located tests + fixtures (private).
```

Copy `example/` as a starting point, or delete it once a real package lands.

## Rules (`npm run lint:boundaries`)

1. **Entry-point boundary**: code outside a package may import only that
   package's entry points (its root files), never anything in its subfolders.
2. **Intra-package freedom**: a package's own files import each other freely.
3. **Tests through the entry points**: files under `<pkg>/tests/` may import any
   package's entry points and their own `tests/` fixtures, but never any
   package's subfolder internals (not even their own). Integration tests across
   packages are fine; deep imports are not.
4. **No cycles**: no dependency cycles.

Prefer several small entry points over one barrel `index.ts` that re-exports a
whole subtree. `lint:boundaries` runs as part of `npm run check`.
