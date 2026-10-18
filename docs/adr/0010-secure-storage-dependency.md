# ADR-0010: The credential-owning dependency is audited and pinned exactly

## Status

Accepted (2026-10-18).

Amends nothing. Fulfils the launch review's item 5 ("dependency + credential-plugin
audit") in the half `deny.toml` and cargo-deny do not cover: a **read of the one
third-party crate that holds every user's credentials**, and an **exact pin** on it.
The review's own wording was that `tauri-plugin-secure-storage` is "a single point of
trust for your entire credential model" — this is that sentence made into a decision
with a file behind it.

## Context

The app stores, per server, a `username`, a `token` and a `salt` in the **OS
keyring** through `tauri-plugin-secure-storage` (`src/lib/services/auth.ts`;
`src-tauri/src/lib.rs:230` registers the plugin). Everything else — the SQLite
library, the queue, downloads, preferences — is deliberately credential-free, so
this one dependency is the whole credential surface. Until this ADR it carried a
caret (`"1.5.0"`) and no written audit.

`deny.toml` already gates the _licence set_, the _registry_ (`unknown-git = "deny"`),
and wildcards, and `cargo audit`/`npm audit` run as separate CI jobs. None of those
reads the credential path or freezes the version, which is what the review asked for.

## The audit (read from the vendored source — `tauri-plugin-secure-storage 1.5.0`)

- **Licence:** MIT (`Cargo.toml`), inside `deny.toml`'s allow list.
- **Desktop path** (`src/desktop.rs`): a thin wrapper over the `keyring` crate **v3**
  with the `sync-secret-service` feature on Linux — i.e. the Secret Service
  (D-Bus) — `apple-native` on macOS, `windows-native` on Windows. The secret is
  handed to the OS keyring and is never written to a file by this crate.
  - **Service name is the Tauri `product_name`** (`resonance`), account name is the
    `prefixed_key` the JS wrapper sends (`servers`, `active_server_id`, and the
    legacy flat keys). No secret travels in the account name.
- **Mobile path** (`src/mobile.rs`): an Android plugin handle
  (`nl.thatzokay.secureStorage` / `SecureStoragePlugin`) or an iOS binding; no
  desktop code runs there. Per ADR-0009 / ticket 49 the Android store **fails to
  write** today — that is a platform limitation already recorded, not a regression here.
- **Error handling worth naming, because the app depends on it:** `desktop.rs`
  collapses a keyring _read error_ into `data: None` (`Err(_) => data: None`), so at
  the IPC boundary an unavailable keychain and an absent key are indistinguishable.
  `auth.ts` already treats that honestly — `readServers()` returns a `failed` status
  rather than "empty", and `requireServers()` throws `KeychainError('read')` instead
  of returning `[]`, so a locked keychain cannot silently look like a signed-out
  state. `Entry::new(...).unwrap()` and the `println!`/`eprintln` of a failed set
  are the crate's own; the printed value is the `keyring` error, never the password,
  but it is a plain stdout write inside a dependency — noted, not relied on.
- **No network, no telemetry, no dynamic code, `unsafe` confined to nothing this
  crate exposes.** Its Rust dependencies in the graph are `keyring 3`, `serde`,
  `tauri` and `thiserror` — all already in the audited graph.

## Decision

1. **Pin it exactly:** `tauri-plugin-secure-storage = "=1.5.0"` in
   `src-tauri/Cargo.toml`. The credential path is audited against 1.5.0; a patch
   bump must be a deliberate, re-audited change, not a `cargo update` side effect.
2. **Keep the pin inert-by-default:** no other plugin is pinned this way (they are
   not credential owners), so the exception is visible where it is made.
3. **Guard both halves with a test** that reads the repo, so the pin and the audit
   cannot silently rot: `src/lib/utils/__tests__/secure-storage-pin.test.ts`
   asserts the exact requirement, that this ADR exists, and that `deny.toml` still
   denies unknown registries/git.
4. **Re-audit on any bump.** A version change to this crate is, by definition, a
   change to the file this ADR describes; update this ADR in the same commit or
   state why the finding is unchanged.

## Consequences

- A `cargo update` can no longer move the credential crate on its own.
- The npm wrapper `tauri-plugin-secure-storage-api` is a stateless IPC shim (it
  sends command names and the `prefixed_key`); it holds no secret itself and its
  version is already frozen by `package-lock.json` + `npm ci`. The pin above is the
  one that matters, and it is the one now written down.
- If the plugin is ever deprecated, the fallback is the same `keyring` v3 crate
  directly (its dependency is public and the calls are three: `Entry::new`,
  `get_password`/`set_password`, `delete_credential`), so the migration is small by
  design rather than a rewrite.
