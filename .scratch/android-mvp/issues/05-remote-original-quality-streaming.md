# 05: Remote original-quality streaming

**What to build:** Selecting a synced server track streams the original file over HTTP range requests and plays through the same Rust/Oboe pipeline.

**Blocked by:** 03, 04

**Status:** ready-for-agent


- [ ] Core resolves a playable source for a synced track, preferring a completed local download and otherwise opening original-quality remote streaming.
- [ ] HTTP/2 client uses bounded per-host stream concurrency and range-backed reading with a bounded read-ahead window.
- [ ] Android UI initiates playback of real synced tracks and shows real metadata plus the active signal path.
- [ ] Verified on emulator by streaming original-quality FLAC/AAC/MP3 from the test server; original quality remains the default.
