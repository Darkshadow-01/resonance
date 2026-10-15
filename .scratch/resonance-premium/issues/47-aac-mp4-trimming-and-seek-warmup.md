# 47 — AAC in MP4: the priming frames are never trimmed, and a seek rings for one frame

Type: task
Status: ready-for-agent
Priority: P1
Owner: engineering-software-architect
Blocked by: -

## Problem

Two measured defects in how AAC in MP4 is handled, both pinned by tests in
`src-tauri/src/audio/decode.rs` that name themselves as documented limits, and
both fixed by the same piece of work (giving the AAC/MP4 path the container
information it needs instead of guessing).

### 1. The priming frames are never trimmed (not gapless)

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

This same under-declaration shows up on the seek side: clamping "seek to the
end" against `total_frames` lands 239 frames (5.4 ms) short of the real end, so
`seek_to_seconds(0.3)` on this fixture stops with audio still to play. Pinned by
`seeking_past_the_end_of_aac_lands_on_the_containers_end_not_the_audios`.

Recorded as a known limit in ADR-0005's 19b/19c amendments (items 3 and 8).

### 2. A seek into AAC rings for one frame

AAC reconstructs from overlapping MDCT frames, so after a seek the decoder has no
previous frame to overlap-add with. Measured by
`an_aac_seek_carries_one_warm_up_frame` in `src-tauri/src/audio/decode.rs`,
seeking the committed fixture to 4410:

- the timeline is **right** — the tail is 7878 frames (12288 − 4410), bit-exact
  from 1024 samples in
- the **first ~768 samples are not the source's**, and they *overshoot* it:
  peak **0.6109** against the tone's **0.5000**

So the position this API reports is honest, but ~17 ms of ringing (audible as a
click, and up to +1.8 dB over full scale on loud material) is played before the
audio locks on. The fix is to decode and discard the first codec frame after an
AAC seek, not to distrust the reported position.

## Files to change

`src-tauri/src/audio/decode.rs` (trim offsets at open; one discarded frame after
a seek), plus the fixture script `scripts/audio-fixtures.sh` if a second AAC
fixture is needed to cover the no-metadata case separately.

## Implementation approach

Parse the MP4 primed-delay metadata ourselves and apply it as a head/tail trim
in `TrackDecoder`: the ISO-BMFF `edts`/`elst` edit list, and the
`iTunSMPB` / Apple `----` atom (`\r` raw `COMM` tuple `00000000 AAAA BBBB …`)
that LAME-style encoders write for exactly this. Handle both, prefer whichever
is present, and leave a stream with neither untrimmed exactly as today.

For the seek: after `format.seek(...)`, decode one AAC frame's worth of samples
into a scratch buffer and discard them before reporting the position, keeping
`position_frames` at the requested frame (the discarded frame is warm-up, not
skipped music). The trim and the warm-up are the same fix in practice — once the
priming is trimmed the seek lands on a frame boundary that has a predecessor.

The alternative — a different AAC decoder that reports priming — is a bigger
decision than this ticket and would re-open the ADR; do not take it here.

## Evidence required

1. `aac_in_mp4_carries_untrimmed_priming_frames` is **replaced** by a test that
   asserts the AAC fixture decodes to the source's 11025 frames and that its
   onset now matches the WAV fixture's — the current test is written to fail on
   purpose when this lands, which is the acceptance signal.
2. `an_aac_seek_carries_one_warm_up_frame` is replaced by one that asserts the
   peak after a seek is the tone's, not above it, and that
   `seeking_past_the_end_of_aac_lands_on_the_containers_end_not_the_audios`
   asserts the real frame count rather than the container's.
3. A regression test that a container carrying **neither** edit list nor
   `iTunSMPB` is still decoded untrimmed (no invented offsets, no panic).
4. ADR-0005's 19b amendment item 3 updated from "documented limit" to "fixed", with the
   measured frame count (and 19c's item 8 with it).
5. `cargo fmt --check`, `clippy --all-targets --all-features -- -D warnings`,
   `cargo test --all` clean.
