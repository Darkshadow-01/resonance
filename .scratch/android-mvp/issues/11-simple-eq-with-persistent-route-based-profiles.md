# 11: Simple EQ with persistent route-based profiles

**What to build:** Users can adjust a five-band graphic EQ, persist profiles, and have output-route rules automatically select the right profile.

**Blocked by:** 04

**Status:** ready-for-agent


- [ ] Core DSP applies a 5-band graphic EQ with smooth parameter changes and headroom/limiter safety; profile save/load persists in SQLite and survives restart.
- [ ] Android EQ screen edits real core state and reflects active profile/signal summary; no local-only slider.
- [ ] Android reports normalized output route signatures; core resolves rules and switches profiles on route change (e.g. wired/USB/Bluetooth/speaker).
- [ ] Verified on emulator/unit tests: change EQ, restart app and confirm persistence; route change triggers configured profile.
