# 47 — AAC in MP4 is not gapless: the priming frames are never trimmed

Type: task
Status: ready-for-agent
Priority: P1
Owner: engineering-software-architect
Blocked by: -

## Problem

`symphonia` reads encoder delay/padding from a LAME header for MP3 and trims it
(`enable_gapless: true`), but it reads **nothing** from an MP4/AAC container:
`CodecParameters.delay` and `.padding` are both `None`, so there is nothing to
trim and `TrackDecoder` returns the encoder's entire output.

Measured on the committed fixture (0.25 s / 44.1 kHz / mono, 11025 source
frames), pinned by `aac_in_mp4_carries_untrimmed_priming_frames` in
`src-tauri/src/audio/decode.rs`:

- decoded frames **12288** (12 × 1024), not 11025
- `total_frames()` **12049** — the container's own number, itself wrong
- the tone does not start until about frame **1025**

Cost: roughly **23 ms of priming samples at the head of every AAC track**, so
consecutive AAC tracks do not join sample-exactly even with the gapless rule
satisfied, and the UI overstates the duration. AAC-in-MP4 is exactly what a
Navidrome `format=aac` transcode serves, so this is the common case for a
Navidrome user, not a corner.

Recorded as a known limit in ADR-0005's 19b amendment.

## Files to change

`src-tauri/src/audio/decode.rs` (trim offsets at open), plus the fixture script
`scripts/audio-fixtures.sh` if a second AAC fixture is needed to cover the
no-metadata case separately.

## Implementation approach

Parse the MP4 primed-delay metadata ourselves and apply it as a head/tail trim
in `TrackDecoder`: the ISO-BMFF `edts`/`elst` edit list, and the
`iTunSMPB` / Apple `----` atom (`\r` raw `COMM` tuple `00000000 AAAA BBBB …`)
that LAME-style encoders write for exactly this. Handle both, prefer whichever
is present, and leave a stream with neither untrimmed exactly as today.

The alternative — a different AAC decoder that reports priming — is a bigger
decision than this ticket and would re-open the ADR; do not take it here.

## Evidence required

1. `aac_in_mp4_carries_untrimmed_priming_frames` is **replaced** by a test that
   asserts the AAC fixture decodes to the source's 11025 frames and that its
   onset now matches the WAV fixture's — the current test is written to fail on
   purpose when this lands, which is the acceptance signal.
2. A regression test that a container carrying **neither** edit list nor
   `iTunSMPB` is still decoded untrimmed (no invented offsets, no panic).
3. ADR-0005's 19b amendment item 3 updated from "documented limit" to "fixed",
   with the measured frame count.
4. `cargo fmt --check`, `clippy --all-targets --all-features -- -D warnings`,
   `cargo test --all` clean.
