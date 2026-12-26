# 10: Offline mutation outbox and reconnect sync

**What to build:** User mutations such as stars, ratings, scrobbles, and playlist edits survive offline periods and flush exactly once when connectivity returns.

**Blocked by:** 03, 04

**Status:** ready-for-agent


- [ ] Mutations are written to the durable SQLite outbox with idempotency keys and retry/backoff state.
- [ ] Android queues mutations while offline and flushes via core when connectivity is restored/foregrounded; conflicts fail visibly without losing data.
- [ ] Verified on emulator: perform a mutation offline, reconnect, confirm server receives it once and local outbox clears; restart persistence works.
