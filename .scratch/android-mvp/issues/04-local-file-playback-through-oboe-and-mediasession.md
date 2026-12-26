# 04: Local-file playback through Oboe and MediaSession

**What to build:** A real local audio file plays audibly through the Rust decode/DSP pipeline and Oboe, with working in-app and system playback controls.

**Blocked by:** 02

**Status:** ready-for-agent


- [ ] Core supports loading a real queue/track for a local file fixture and play/pause/next/previous with coherent playback snapshots.
- [ ] Android starts the native Oboe stream from the core audio handle only when needed, stops it on teardown, and keeps the real-time callback allocation-free.
- [ ] Player screen and mini-player render real title/artist/duration/phase/position from core snapshots and atomic meters; no hardcoded track metadata.
- [ ] Media3 `SimpleBasePlayer` and foreground MediaLibraryService expose real metadata/controls to lock screen/notification.
- [ ] An emulator test plays a real FLAC fixture and verifies playback progresses, pause/resume works, and controls update system media state.
