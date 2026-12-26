# 02: Real snapshot state lanes in CoreClient

**What to build:** Kotlin holds no fake playback/library state; all app-visible core state is driven by generated immutable snapshot types and wake notifications.

**Blocked by:** 01

**Status:** ready-for-agent


- [ ] `CoreClient` constructs and owns the real core, attaches a wake listener, and pulls only the snapshot slice whose version changed.
- [ ] Generated enums replace stringly typed seek/repeat/phase state; handwritten mirrored snapshot DTOs are removed or reduced to presentation-only view state.
- [ ] Fast meters are polled only while player UI is visible and stop when hidden/backgrounded.
- [ ] An instrumented or JVM test verifies a version bump causes the correct Flow update without manual UI mutation.
