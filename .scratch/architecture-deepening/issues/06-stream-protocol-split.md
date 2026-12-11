# 06 — Split the stream bridge from the image proxy

Status: done
Type: task
Blocked by: none

## Goal

`stream_protocol.rs` becomes the `stream://` adapter it claims to be. The remote artist-image
proxy moves to its own module, still in the shell (ADR-0011 keeps it there). The magic-byte
table exists once, in the core.

## Current state (verified)

`src-tauri/src/stream_protocol.rs` — 1,439 lines, 25 tests:

- Stream adapter, ~59–385: constants, `StreamRequest`/`StreamError`, `parse_stream_target`,
  `extract_range`, `fetch_stream`, `handle_stream_request`, `relay_response`, `mint_for`,
  `mint_stream_url`.
- Remote image proxy, ~395–755: `MAX_REMOTE_IMAGE_*`, `RemoteImageError`, `is_public_ip`,
  `validate_remote_image_url`, `remote_image_client`, `sniff_image_strict` (580–594),
  `fetch_remote_image`, `RemoteImageCache`, `remote_image_response`.
- Tests, 757–1439: stream cases plus image cases (validation at 1245–1298, cache 1298,
  `remote_image_response` 1413–1439).
- Callers: `lib.rs:32` imports `stream_protocol::RemoteImageCache`; `lib.rs:191` calls
  `stream_protocol::remote_image_response`; `lib.rs:238` and `lib.rs:354` use the stream side;
  `commands/audio_engine.rs:750` uses `parse_stream_target`.
- The second table: `core/src/cover_cache.rs:504–517` (`sniff_image_mime`, defaults JPEG) and
  `stream_protocol.rs:580–594` (strict `None`). Its caller: `src-tauri/src/lib.rs:204`.

## Move

New `src-tauri/src/remote_image.rs` (in `lib.rs`: `mod remote_image;`):

- all constants and `RemoteImageError`;
- `is_public_ip`, `validate_remote_image_url`, `remote_image_client`;
- `fetch_remote_image`, `RemoteImageCache`, `remote_image_response`;
- its tests.

`lib.rs` changes imports:

```rust
use remote_image::RemoteImageCache;               // was stream_protocol::
remote_image::remote_image_response(&cache, ...)  // was stream_protocol::
```

`stream_protocol.rs` keeps `parse_stream_target` public (audio_engine uses it) and everything
else on the stream side. No other API changes.

## One sniff table

In `core/src/cover_cache.rs`:

```rust
/// Guess MIME from magic bytes; `None` when the bytes are not a known image.
pub fn sniff_image_mime(bytes: &[u8]) -> Option<&'static str>;
```

- Move the strict body from `stream_protocol.rs:580–594` (PNG, WEBP, JPEG, GIF, otherwise
  `None`).
- `src-tauri/src/lib.rs:204` (the JPEG-defaulting caller) becomes:
  `cover_cache::sniff_image_mime(&bytes).unwrap_or("image/jpeg")`.
- The image proxy calls the core function and maps `None` to `RemoteImageError::NotImage`;
  delete `sniff_image_strict`.
- Update the core tests at `cover_cache.rs:568–576`: known types return `Some`, unknown returns
  `None`.

## Tests

- Move the image tests with the module; keep the stream tests in place. 25 tests in, 25 out.
- Add one core test: unknown bytes → `None`; and one at the caller boundary that a cover fetch
  with unknown bytes still serves `image/jpeg` (behaviour-preserving evidence).
- `cargo test -p resonance` and `cargo test -p resonance-core` pass; test count unchanged except
  the added cases named in the PR.

## Out of scope

- Moving the image proxy into the core (ADR-0011 keeps SSRF policy in the shell adapter).
- Changing validation, TTL, cache size, or redirect policy.
- Changing `stream://` parsing or `mint_stream_url`.

## Definition of done

- `stream_protocol.rs` has no image constants, cache, or sniff table.
- Exactly one magic-byte table in the workspace.
- `cargo clippy --workspace --all-targets` clean.

## Risks

- `remote_image_response` is called from `lib.rs`'s custom-protocol handler; a missed import is
  a compile error, not a silent break. Fine.
- The core function is `pub`; do not duplicate the strict variant back into the shell "for
  convenience".

## Implementation amendments (found during implementation)

- **`error_response` is shared, not duplicated.** `remote_image_response` called the stream-side
  private helper, so it became `pub(crate) fn error_response` and `remote_image.rs` imports it.
  Body unchanged; this is the only non-deletion edit on the stream side.
- **The test stub was shared too.** `StubServer` / `stub` / `auth_to` served both test modules, so
  they moved verbatim to a `#[cfg(test)] mod test_support;` (fields/methods `pub(crate)`) rather
  than being duplicated. Not a behavioural change; no test body was edited by the move.
- **Image-test boundary drift.** The ticket's "validation at 1245–1298" is wrong; image tests
  start at `public_ip_matrix` (1193). Counted by name: **11 image tests, 14 stream tests** — 25 in
  / 25 out. `sniff_image_strict` is gone and no third sniff variant existed (one-table audit
  result).
- **Signature adaptation, not an assertion change.** `sniff_mime_detects_png_jpeg_webp` now compares
  `Some(...)` because the core function changed to `Option`; the unknown-bytes assertion moved into
  the new `sniff_mime_rejects_unknown_bytes` (the ticket's added core case). Behaviour is
  unchanged.
- **Boundary test limitation.** The added caller-boundary test asserts the exact call-site
  expression `sniff_image_mime(b"unknown").unwrap_or("image/jpeg") == "image/jpeg"`. A true
  end-to-end cover fetch would require extracting the inline custom-protocol handler; out of scope
  for a behaviour-preserving move.
- **Module docs moved partially.** The "Remote artist images" paragraph left the `stream_protocol`
  header for `remote_image.rs`; the stream header title dropped "+ SSRF-hardened remote images".
  Documentation truth, not behaviour.
- **E2E skip rationale.** Pure Rust-side move: no TS, e2e shim, or spec changed. There is no e2e
  surface for the Rust custom-protocol handler, so e2e was deliberately not run (same
  ticket-specific grace as 04).
- **Gates.** `cargo fmt --check` clean; `cargo clippy --workspace --all-targets` clean; core lib
  **618 passed / 3 ignored** (621 total, +1 added); shell `cargo test -p resonance` six binaries —
  lib 172 (+1 added), main 0, `design_file` 6, `live_queue` 10, `log_redaction` 3, `site_claims` 3;
  `npx prettier --check .` clean; shell-free script reports the core is Tauri-free and names no
  Tauri type.
