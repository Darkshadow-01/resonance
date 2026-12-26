# 03: Server connect and paged library browsing

**What to build:** A user can add an OpenSubsonic server on Android, sync the library into SQLite, and browse real paged albums with artwork.

**Blocked by:** 02

**Status:** done


- [x] Server credentials are kept in Android Keystore-backed storage, never plain preferences/SQLite; connection errors are surfaced safely without leaking secrets.
- [x] Core exposes and performs OpenSubsonic connection and delta sync into the SQLite schema; sync progress appears in the library snapshot.
- [x] The Android library grid displays real keyset-paged album rows from the core (no fixed placeholder list) with stable keys and paged loading.
- [x] Cover art loads via Coil 3 with exact-size hardware bitmap decoding and a bounded cache.
- [x] Verified on emulator against a test OpenSubsonic server or deterministic local fixture server, including scrolling beyond the first page.
