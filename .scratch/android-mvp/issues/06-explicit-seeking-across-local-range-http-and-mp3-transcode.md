# 06: Explicit seeking across local, range HTTP, and MP3 transcode

**What to build:** Seeking behaves predictably in every playback mode and never hangs or lies about seekability.

**Blocked by:** 05

**Status:** done


- [x] Local files seek exactly; remote original streams seek via range HTTP; MP3 bandwidth-saver streams restart at server-supported time offsets when available.
- [x] When transcode time offsets are unsupported, seeking clamps to the buffered frontier and the UI clearly communicates that limit.
- [x] Superseded HTTP requests/streams are cancelled promptly; seek rate limiting/debouncing avoids server thrashing.
- [x] Tests cover the seek capability planner and transcode restart; emulator verification covers local, range, and transcode seek behavior.
