    # 02 — MD5(password+salt) moved into Rust

    Type: task
    Status: resolved
    Priority: P0
    Owner: security-secrets-credential-engineer, engineering-identity-access-engineer
    Blocked by: -

    ## Problem

    Raw password handled in frontend JS via `SparkMD5.hash(password + salt)` at `src/lib/services/auth.ts:48`; a compromised npm dependency could capture the plaintext password.

    ## Files to change

    `src-tauri/src/commands/` new command module, `src-tauri/src/lib.rs` registration, `src/lib/services/auth.ts`, `src/routes/login/+page.svelte`, `package.json` (remove spark-md5 + @types/spark-md5)

    ## Implementation approach

    Add `derive_subsonic_token(password, salt) -> {token, salt}` Tauri command using a Rust md5 implementation (already in dependency tree via subsonic client or add `md5` crate). Login flow invokes it once and stores only token+salt. Delete `generateToken` and the spark-md5 dependency entirely.

    ## Acceptance criteria

    - password never present in frontend state, logs, errors, diagnostics
- spark-md5 removed from package.json
- login still works against Subsonic (same MD5 semantics)

    ## Tests required

    Unit: command returns token == md5(password+salt) for known vectors (use test-vectors/ if present). Frontend: password string absent from module state after login. Negative: grep test asserting no spark-md5 import.

    ## CI gate

    cargo test + vitest + npm audit (one less dep)

    ## Evidence required

    test names; `grep -r spark-md5 src/` empty; package.json diff
