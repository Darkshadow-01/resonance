# 09: Offline downloads and offline-first playback

**What to build:** Users can download tracks/albums/playlists, manage storage, and play downloaded music with no network.

**Blocked by:** 03, 04

**Status:** ready-for-agent


- [ ] Core download worker writes `.part` files with resumable HTTP ranges, verifies length/integrity, atomically promotes completed files, and updates SQLite.
- [ ] Pin reference counts prevent removing a track still needed by an album/playlist; LRU eviction respects pins and storage cap.
- [ ] Android WorkManager schedules downloads (Wi-Fi/metering aware) and exposes real download state/progress + delete actions.
- [ ] Playback prefers a completed local download and works in airplane mode; verified on emulator by downloading then disconnecting network.
