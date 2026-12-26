# 07: Gapless queue preloading and queue controls

**What to build:** Albums/queues play gaplessly across track boundaries and queue controls mutate core-owned queue truth.

**Blocked by:** 04

**Status:** ready-for-agent


- [ ] Core queue supports set queue, current/next/previous, remove/reorder, shuffle with deterministic seed, and repeat modes; the facade exposes what the UI needs.
- [ ] At the preload threshold the worker resolves and preloads the next track so track transitions occur without a network wait or audible gap.
- [ ] Android queue UI reflects core snapshots and triggers core commands; state persists across app restart.
- [ ] Verified with local fixtures across an album boundary, including shuffle/repeat behavior and queue edits.
