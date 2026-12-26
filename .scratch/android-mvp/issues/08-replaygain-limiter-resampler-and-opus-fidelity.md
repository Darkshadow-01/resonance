# 08: ReplayGain, limiter, resampler, and Opus fidelity

**What to build:** Playback is sample-rate-aware, loudness-safe, and supports Opus/Ogg in addition to the existing lossless/lossy codecs.

**Blocked by:** 04

**Status:** ready-for-agent


- [ ] Resampling engages only when source and output sample rates differ; matching rates bypass it.
- [ ] Opus decoding works for supported Opus streams (Ogg/WebM containers as applicable).
- [ ] ReplayGain track/album modes apply correct linear gain with automatic clipping protection/limiter; signal summary reflects active gain/resampling.
- [ ] Rust audio tests cover rate-mismatch bypass/engage, ReplayGain math/limiting, and Opus fixture decode; emulator path reports signal path accurately.
