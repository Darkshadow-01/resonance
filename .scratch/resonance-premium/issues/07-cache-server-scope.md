    # 07 — Cache/storage commands scoped by server_id

    Type: task
    Status: resolved
    Priority: P0
    Owner: engineering-database-optimizer
    Blocked by: 03

    ## Problem

    `clear_cache` and `get_storage_usage` (`commands/download.rs:33,38`) affect/report across servers; wiping one server destroys another's downloads/covers. Wipe path lacks `secure_delete`/`VACUUM` hygiene (item 12).

    ## Files to change

    `src-tauri/src/commands/download.rs`, `src-tauri/src/download_manager.rs`, `src-tauri/src/db.rs`, `src-tauri/src/cover_cache.rs`, callers in settings/downloads UI

    ## Implementation approach

    Thread `server_id` through clear/usage: delete only rows + files owned by that server (covers keyed per server or refcounted; downloads have server_id). Add `PRAGMA secure_delete = ON` at connection setup; run `VACUUM` after wipe when safe. Verify WAL/SHM perms stay 0600. Document plaintext-at-rest decision in PRIVACY.md (no SQLCipher claim).

    ## Acceptance criteria

    - clear(A) leaves B's downloads/covers
- storage usage reports per server
- secure_delete ON; VACUUM after wipe
- WAL/SHM 0600 verified
- docs do not imply at-rest encryption

    ## Tests required

    Rust tests: two-server fixture, clear A, B intact. Permission test on DB/WAL/SHM after open. Docs assertions.

    ## CI gate

    cargo test + vitest

    ## Evidence required

    test names; ls -l permissions output; PRIVACY.md diff
