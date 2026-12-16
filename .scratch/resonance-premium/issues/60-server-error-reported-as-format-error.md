# 60 — the engine reports a server's error body as "unsupported audio format"

Type: task
Status: resolved
Priority: P2
Owner: engineering-senior-developer
Blocked by: —

## Fix (this slice)

Three pieces, all in the byte layer where the response is already in hand:

1. `SourceError::Server { status, message }` — "the request succeeded and bytes
   arrived, but they are the server *talking about* the track". `Display` reads
   `the server answered HTTP 200 without audio: <the server's words>`, and it maps
   to `AppError::Network`, not `Playback` (`EngineError::Source`'s existing stage),
   so the frontend retries a fetch and holds the queue rather than treating the
   track as terminally unplayable.
2. `not_audio(status, content_type, body)` in `subsonic_source.rs`: the Subsonic
   envelope's `error.message` (three tiny `serde` structs — a classification, not a
   second client), then the media type, then an empty body on a **whole-body**
   response only, because an empty body is a legal answer to a range request past
   the end. `audio/*`, `video/*` (an audio-only M4A is served as `video/mp4`), the
   octet-stream types and a *missing* header all pass as audio — unknown is not
   "not audio", and the decoder is a better judge of that than this function.
3. `RangeFetcher::preflight()` (default: nothing to resolve) is called by
   `Pipeline::open` **before** `TrackDecoder::open`, and `SubsonicRangeFetcher`
   implements it as "run the probe now". This is the whole point: symphonia's probe
   swallows both a failed read and unrecognised bytes into the same
   `no suitable format reader found` (its marker scan is `while let Ok(byte)` and
   falls through to `unsupported_error`), so the engine had to be told before the
   decoder was built. The probe result is cached, so it costs no extra request —
   the same `bytes=0-0` the length probe would have made, read one step earlier.
   The window path (`read_range`) classifies too, for a session that expires
   mid-track.

**Measured, with no network and no device** (a stub HTTP server in-process):

| Test | What it pins |
| --- | --- |
| `a_response_that_is_not_the_track_is_classified_by_what_it_is` | the envelope's message comes through verbatim; `text/html`, a non-envelope JSON body and an empty 200 are classified; an empty 206 is not; six audio types pass |
| `preflight_reports_a_server_error_document_and_passes_a_real_track` | a stub answering `200 application/json` with the envelope → `SourceError::Server { status: 200, message: …no such file or directory }`, exactly one request; a stub answering `206 audio/flac` → `preflight()` is `Ok` and the transport is already resolved |
| `a_server_error_document_fails_the_load_as_a_fetch_error_not_a_format_one` | through the engine's real `load`: the error is `Source(Server{..})`, `engine.state()` is `Failed`, and `.to_string()` **does not contain the word "format"** — the sentence a genuinely unsupported codec produces |
| `the_engines_stage_survives_the_crossing` (extended) | the new stage reaches the app as `AppError::Network` and carries the server's message — not `AppError::Playback` |

`cargo fmt --check`, `clippy --all-targets --all-features -- -D warnings`,
`cargo test --all` **647 + 1 passed / 3 ignored** (644 + 3 new).

**The device re-run happened, so this is claimed rather than owed.** Phase 2 of
ticket 59 seeded a track into the server, so the reproduction was repeated on the
SM-M526B against the real Navidrome with the APK built from this slice: loading the
id whose file the server has lost returns

```text
Network: the server answered HTTP 200 without audio: Internal Server Error: open
/music/_smoketest/test_song.flac: no such file or directory
```

with the engine left `failed` — the server's own words, `AppError::Network`
(ticket 04's retryable kind) rather than `Playback`, and not the word "format".
What is still outside this ticket: the webview path (`<audio>` over `stream://`) is
untouched — it meets the same error document through the element's own error codes,
which ticket 19 classifies.

## Problem

`audio_engine_load` has two failures that are indistinguishable to the caller and
could not be further apart in cause: a genuinely unsupported codec, and **anything
else that is not audio**. Any HTTP 200 body reaches symphonia's probe — a Subsonic
error envelope, an HTML login page, an empty response, a proxy's 404 page — and the
only thing the user or the developer sees is the decoder's:

```text
Playback: Unsupported audio format: core (probe): no suitable format reader found
```

Measured on the phone 2026-10-16 (ticket 59, phase 2), for a track whose file the
server had lost: the server answered `HTTP 200, Content-Type: application/json` and

```json
{"subsonic-response":{"status":"failed","version":"1.16.1","type":"navidrome",
 "serverVersion":"0.63.2 (be10f89c)","openSubsonic":true,"error":{"code":0,
 "message":"Internal Server Error: open /music/_smoketest/test_song.flac: no such file or directory"}}}
```

The engine fetched that response and reported a format problem. The same opacity
produces the opposite mistake: a real Opus file (symphonia has no Opus decoder —
ADR-0005) yields the identical string to a server that just lost the file, so
neither can be acted on.

## Why this matters

- It is the difference between "your server does not have that file" and "we cannot
  play this format" — different owners, different fixes, and the second one is not
  true.
- Ticket 59's phases 2–3, and 19f-e's `Player` adapter over the engine, are verified
  **through this channel**; a misleading error costs a debugging session each time,
  which is what happened on 2026-10-16.
- Ticket 04 owns `AppError`'s kinds and ticket 22 owns the controller surface. This
  is the engine-side half of the same classification problem, and it is the half
  that never had a ticket.

## Direction taken

The engine already fetches the bytes before symphonia sees them, so the decision
belongs there, ahead of the probe:

1. Inspect the **response**, not only its body: HTTP status, `Content-Type`, and for
   a Subsonic server the `subsonic-response` envelope. A non-2xx status, or a 2xx
   whose body is `application/json` / `text/*` / XML carrying a
   `subsonic-response`, is not a codec failure — classify it against ticket 04's
   kinds and carry the server's own `message` through.
2. Keep "unsupported format" for the case it describes: bytes symphonia recognises
   as a container it has no decoder for (Opus, and whatever else the format registry
   lacks).
3. Do not grow a Subsonic model to do it. A bounded check for classification, not a
   second client.

## Acceptance criteria

- A load answered with a Subsonic error envelope fails with the **server's message**
  and a kind that says server/not-found — not `Playback`, and not the word "format".
- A load whose bytes are a real container with no registered decoder still fails as
  unsupported format, named.
- No behaviour change for a successful load: same decode path, same underrun
  accounting.

## Tests required (all written — see the Fix table)

- A fake `stream://` source (no network, no device) returning a canned
  `subsonic-response` failure body → the error carries the server's message and is
  not classified as a format problem.
- The same source returning a 404, a `text/html` body, and an empty 200 body →
  classified, not swallowed.
- The existing unsupported-format test stays green (the real codec case).

## Evidence required

Written, and the 2026-10-16 device reproduction is recorded above — re-run against
the fix, on the phone, once ticket 59's phase 2 had a track to serve (the same pass
that removed the need for ticket 59's block).
