# 47 — AAC in MP4: the priming frames are never trimmed, and a seek rings for one frame

Type: task
Status: resolved — part 1 (the priming trim) landed 2026-10-19: AAC-in-MP4 is trimmed from the `elst`
edit list, or from the iTunes `iTunSMPB` tag when there is no edit list, and a container with neither
stays untrimmed. Part 2 (the seek warm-up) landed 2026-10-19: an AAC seek asks the container for a
position one codec frame earlier, so the ringing packet is discarded as gap and the first played sample
is the source's. Both evidence rows 1 and 2 are met.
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

## Progress — part 1 (2026-10-19): the priming trim landed

Both defects were one missing input, and the missing input was the container. Where the ticket said
"symphonia reads nothing from an MP4", the measurement confirmed it and the fix reads the two places the
information actually lives.

**What changed** (all in `src-tauri/src/audio/decode.rs`):

- `TrackDecoder::open` reads the container's gapless metadata **before** handing the source to
  symphonia, then rewinds it (`read_mp4_priming`; every step is `Option`-returning and falls back to the
  old behaviour, so no container can fail an open). It walks the top-level boxes to `moov`, then
  - the **edit list** `trak` → `mdia` (sound track only, via `hdlr`) → `mdhd`/`edts` → `elst`, using
    `elst[0].media_time` as the head and `segment_duration` (movie timescale) as the presented length —
    **preferred**, because it is what ffmpeg and every ISO-BMFF muxer this repo can produce writes; or
  - the **`iTunSMPB` freeform tag** `udta` → `meta` → `ilst` → `----` (mean `com.apple.iTunes`, name
    `iTunSMPB`), whose hex value carries the delay, padding and original sample count — the **fallback**
    for a muxer that wrote no edit list.
- Once the decoder has reported the sample rate, the raw numbers become `(head, presented)` and `open`
  discards `head` frames through a new `discard_frames`, which consumes decoded frames **without**
  advancing `position_frames` (the priming was never part of the track), then records `head_frames` and
  `presented_frames`.
- `total_frames`/`duration_seconds` return the presented length when there is one; `decode_into` clamps
  to it; `seek_to_seconds` asks the container in *media* frames (adding the head back) and subtracts it
  from where the container landed, so the track-frame positions the caller sees are unchanged.

On the fixture that is `media_time = 1024` and a presented length of 11025, so `tone.m4a` decodes to the
source's **11025 frames** with the tone at the head instead of 12288 with ~23 ms of priming in front of
it, and `seek_to_seconds(0.3)` reaches the real end with nothing left to play.

**Why `iTunSMPB` was implemented rather than skipped.** The ticket asks for both. No encoder available
here emits it — `ffmpeg 8.1.3` writes `elst` and only `elst`, checked — so the fixture was assembled
deterministically rather than captured: `scripts/audio-fixtures.sh` now derives two files from `tone.m4a`
with a pure-Python box walk (no new tool dependency). The layout is **not this repo's guess**: ffmpeg's
own demuxer reads the tag, and with the edit list stripped and the tag added its decode moves by exactly
the delay (12288 → 11264), so the box layout is verified against a third-party reader.

**Two fixtures, three outcomes** (all committed, all regenerated by `scripts/audio-fixtures.sh`):

| Fixture | Signals | Decoded frames | Trimmed by |
| --- | --- | --- | --- |
| `tone.m4a` | edit list | 11025 | `elst` |
| `tone-itunsmpb.m4a` | `iTunSMPB` tag, no edit list | 11025 | the tag |
| `tone-noeditlist.m4a` | neither | 12288 | nothing (unchanged, on purpose) |

**Evidence against the list above:**

1. `aac_in_mp4_carries_untrimmed_priming_frames` is **replaced** by
   `aac_in_mp4_is_trimmed_to_the_source_length`: 11025 frames, duration 0.25 s, the onset within 8
   samples of `tone.wav`'s and under frame 64, and 219 zero-crossings against the tone's 220.
2. `seeking_past_the_end_of_aac_lands_on_the_containers_end_not_the_audios` is replaced by
   `seeking_past_the_end_of_aac_lands_on_the_tracks_real_end` (11025, nothing left to play).
   `an_aac_seek_carries_one_warm_up_frame` is replaced in part 2 (below).
3. `aac_in_mp4_without_priming_metadata_is_left_untrimmed` pins the no-metadata case at 12288, and
   `itunsmpb_value_parsing_reads_only_the_fields_a_trim_needs` covers the hex value's truncation and
   non-hex cases. All six fixtures are also decoded over the HTTP byte layer in `subsonic_source.rs`.
4. ADR-0005's item 3 and item 8 now point forward to a new **"Amendment — ticket 47, part 1"** section
   that records the fix, the two metadata sources, the fixtures and the cross-decoder verification.
5. `cargo fmt --all --check`, `clippy --all-targets --all-features -- -D warnings`, `cargo test --all`
   **676 passed / 3 ignored** (673 + three new decode tests).

**Measured, and recorded because it would otherwise mislead a later test author:** the AAC decode
*overshoots* its source in the onset region — peak **0.76** where the tone's is **0.50** — and ffmpeg's
decoder reproduces it to the sample, so it is the encoding, not this decoder. The trim test therefore
pins length, onset and pitch rather than level.

**Part 2 (open).** A seek into AAC still rings for one frame: the timeline is exact, the first ~768
samples are not the source's and overshoot to peak 0.61, and from one AAC frame in (1024 samples) the
output is bit-exact. The fix the ticket names is to decode and discard one codec frame after an AAC seek
without moving `position_frames`; it is a deliberately separate change because it touches the seek path
itself rather than the trim, and it is the one row of the evidence list still owed.

## Progress — part 2 (2026-10-19): an AAC seek no longer plays its warm-up frame

The ticket's closing hypothesis — "The trim and the warm-up are the same fix in practice — once the
priming is trimmed the seek lands on a frame boundary that has a predecessor" — is **disproved by
measurement**, which is why this was a separate slice. Trimming the priming fixed the *timeline* (the
"seek to the end" half) but not the seam: an accurate seek still lands on the packet *containing* the
requested frame, that packet is the first one decoded after the jump, and so it still has no predecessor
and its whole output still rings. Part 1's evidence already said as much
(`an_aac_seek_carries_one_warm_up_frame` stayed red-on-purpose).

**What changed** (all in `src-tauri/src/audio/decode.rs`, no fixture change needed):

- `TrackDecoder` gains `seek_pre_roll_frames`, set at open from the track's codec (`CODEC_TYPE_AAC`) to
  `AAC_SEEK_PRE_ROLL_FRAMES` (two AAC-LC frames; also one SBR frame), zero for every other codec.
- `seek_to_seconds` asks the container for `seek_frames - seek_pre_roll_frames` instead of
  `seek_frames`. The container then lands a codec frame early, the ringing packet falls **inside** the gap
  the accurate seek already decodes and discards, and the first *played* sample is the source's.
- The gap is now consumed by `discard_frames` counted in **media** frames rather than through
  `decode_into` (which stops at the presented end — the pre-rolled seek has to read past it to reach the
  target). `discard_frames` returns how many frames it actually consumed, so a truncated stream reports
  where it stopped rather than the request. This is also what makes a **seek to 0** correct on AAC: it
  now decodes and discards the priming packet instead of playing inside it.
- The returned position is unchanged — still exactly the requested track frame.

**Why the mechanism is a pre-roll, not the ticket's "discard one frame, then report the request".** Both
give the same observable outcome (position = the request, no ringing), but discarding the first packet
*and then* counting the gap from the request double-counts: playback starts up to one full packet past
the request, or, if the discard is allowed to advance `position_frames`, the reported position drifts
against the audio. Moving the *container request* instead makes the ringing packet ordinary gap, so the
position stays honest and the tail keeps its exact length. The cost is one extra packet decoded per seek,
AAC only.

**Evidence against the list above:**

1. `an_aac_seek_carries_one_warm_up_frame` — which pinned the overshoot — is **replaced** by
   `an_aac_seek_lands_on_the_source_not_on_a_ringing_frame`: it seeks `tone.m4a` to 4410, asserts the
   position is exactly 4410, that nothing in the first 768 samples exceeds the tone's peak, and that the
   **whole tail** is bit-exact against a linear decode from 4410 (not merely from one frame in, as
   before). The test is proven to **detect** the defect rather than describe it: with the pre-roll
   reverted to zero it fails, measuring peak **0.87** against the tone's 0.50 (the current fixture's
   number is higher than the 0.61 this section recorded earlier because part 1's head trim shifted the
   tone's phase at the seam).
2. ADR-0005 gains an **"Amendment — ticket 47, part 2"** section that records the pre-roll, the
   media-frame gap and the seek-to-zero fix, and the 19b/19c items now point to both amendments.
3. `cargo fmt --all --check`, `clippy --all-targets --all-features -- -D warnings`, `cargo test --all`
   **676 passed / 3 ignored** (one test replaced by one test).
