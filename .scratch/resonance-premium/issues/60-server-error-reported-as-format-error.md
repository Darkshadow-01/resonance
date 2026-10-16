# 60 — the engine reports a server's error body as "unsupported audio format"

Type: task
Status: ready-for-agent
Priority: P2 (P1 while ticket 59's phases are verified through this error channel)
Owner: engineering-senior-developer
Blocked by: —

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

## Direction (decide, do not guess)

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

## Tests required

- A fake `stream://` source (no network, no device) returning a canned
  `subsonic-response` failure body → the error carries the server's message and is
  not classified as a format problem.
- The same source returning a 404, a `text/html` body, and an empty 200 body →
  classified, not swallowed.
- The existing unsupported-format test stays green (the real codec case).

## Evidence required

The fake-source tests, plus the 2026-10-16 device reproduction re-run against the
fix once a real library exists again (ticket 59, phase 2).
