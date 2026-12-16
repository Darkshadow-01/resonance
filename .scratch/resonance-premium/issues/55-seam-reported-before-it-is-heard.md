# 55 — A gapless seam is reported up to one ring-depth before it is heard

Type: task
Status: ready-for-agent
Priority: P3
Owner: engineering-senior-developer
Blocked by: -

## Problem

Slice 19f-c2-b-1 joined two tracks through one filter and reported the join the
only way the outside world can see it: `Engine::track_generation()` bumps, the
duration becomes the new track's and the position restarts at zero. That happens
when the seam is **produced**, and the ring holds 750 ms of audio, so for up to
750 ms afterwards the listener is still hearing the *previous* track while the
engine already says the next one is playing.

The position does not run ahead — `update_position` subtracts the ring's lead and
clamps at zero, so it reads 0:00 across the overlap — but "which track is
playing" and "how far into it" are both wrong by up to the jitter budget. It is
bounded and it lands exactly where the boundary is genuinely ambiguous, which is
why it shipped; it is not nothing, because a scrobble and a "now playing" line
read the same counter.

## Why it needs a clock rather than a flag

The audible boundary is not a moment, it is a quantity of buffered audio: at the
seam the ring holds `N` samples of the previous track, and the transition becomes
audible after `N` device frames. A flag cannot express "still the old track"; a
position can, and the engine already computes one of those.

## Implementation approach

1. **Carry the seam's lead.** At `adopt`, record how many samples were in the ring
   (they are the previous track's remaining audio) alongside the previous track's
   identity and length.
2. **Derive the track boundary from the audible clock** rather than from the
   produce step: while the lead has not drained, the status reports the previous
   track's position approaching its end; once it has, the generation bumps and the
   new track's position begins. `update_position` already computes the audible
   moment, so this is a change of what it writes, not new machinery.
3. **Decide the pathological case explicitly.** Two seams inside one jitter budget
   (tracks shorter than the ring) can both be in flight at once; one slot cannot
   represent that. Either keep a bounded list of boundaries or state which is
   dropped, in the code rather than in a comment.

## Evidence required

1. A test that with a device that never consumes, the status still reports the
   *previous* track's identity and a position inside it until the ring's lead has
   drained, and only then the new one — the same shape as c1's "position reads
   0.00 s with a full ring" test.
2. The end-to-end claim restated: two 0.25 s tracks on the real device still
   finish at the second track's end with the same underrun count (the seam is
   still not a stall).
3. The short-track case: two tracks shorter than the jitter budget are stated in
   the test that pins them, whichever way the code resolves it.

## Notes

Everything else about the seam is settled and measured: the join is
bit-identical to one continuous stream, a format change costs only the
converter's zero-padded tail, and the position never runs ahead. This is the
reporting half only.
