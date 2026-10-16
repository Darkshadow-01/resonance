//! The HTTP [`RangeFetcher`]: Navidrome's bytes for the native engine (ADR-0005,
//! slice 19f-b).
//!
//! ## Why this is not inside `audio/`
//!
//! `audio/source.rs` defines the byte layer as a trait and says why: the engine
//! must be able to fetch a track without the module knowing what a credential or a
//! Subsonic URL is, which is how 19c was verified with no network at all. The
//! implementation that *does* need those things therefore lives out here, next to
//! `stream_protocol`, and implements that trait — the same split as the webview
//! path, where the protocol owns the HTTP and the player just asks for a URL.
//!
//! ## Why it reuses `stream_protocol` rather than opening a second client
//!
//! One HTTP client means one timeout, one connect timeout and one redirect policy
//! to audit, and that policy's job is SSRF hardening: a redirect may not leave the
//! configured host. A second client built here would be a second chance to get that
//! wrong, and the credentialed URL is minted through the same
//! [`crate::subsonic_client::mint_stream_url`] the webview proxy uses, so `u`/`t`/`s`
//! exist in exactly one place. This module adds no HTTP of its own: it decides
//! *which* window to ask for, and hands the rest to
//! [`stream_protocol::fetch_stream_with_cap`].
//!
//! ## Why it is synchronous, and how the bridge works
//!
//! `RangeFetcher` is synchronous because symphonia is: `MediaSource` is
//! `Read + Seek`, and a decoder that reads a header between two seeks cannot await.
//! So the async fetch is bridged with [`tokio::runtime::Handle::block_on`], and that
//! dictates the one precondition worth stating out loud: **`read_range` must be
//! called from a thread that is allowed to block** — the engine's decode thread —
//! and never from inside a runtime's async context. Tokio panics in that case
//! rather than deadlocking, which is the failure mode to want: a hung decode thread
//! would look exactly like a slow network.
//!
//! ## What the server is asked, and what happens when it does not answer
//!
//! One probe (`bytes=0-0`) decides the mode, once:
//!
//! * **It honours `Range`** — the usual case, and what Navidrome behind Go's
//!   `ServeContent` does. The total length is read out of `Content-Range`, and every
//!   read after that is one request for one window, so a seek costs one request and
//!   memory stays at the block the caller asked for.
//! * **It ignores `Range`** (a proxy that strips the header, a static file host) —
//!   then no window read is possible *and* seeking is impossible, so the whole
//!   track is fetched into memory once (up to the same 64 MB the webview proxy
//!   allows) and served from there. This fallback is not defensive politeness: an
//!   MP4 keeps its sample tables in a trailing atom, so symphonia seeks to the end
//!   of the file before it can decode the first sample, and a transport that cannot
//!   be seeked cannot open such a file at all.
//!
//! Nothing is invented either way: an unparseable `Content-Range` is an error, not a
//! guessed length, and a read that starts at or past the declared end returns no
//! bytes without asking the network (so a 416 cannot happen for a known-length
//! track, and a 416 from an empty track stays an error rather than becoming a silent
//! empty read).

use crate::audio::source::{MemoryFetcher, RangeFetcher, SourceError};
use crate::stream_protocol::{
    self, parse_stream_target, ProxiedStream, StreamError, StreamRequest,
};
use crate::subsonic_client::AuthConfig;
use std::sync::{Mutex, MutexGuard};
use tokio::runtime::Handle;

/// How the transport resolved: asked once, then fixed for the life of the track.
enum Transport {
    /// The probe has not run yet.
    Unresolved,
    /// The server honours `Range`; every read is a request for one window.
    Ranges { len: u64 },
    /// The server ignores `Range`; the whole track is in memory.
    Buffered(MemoryFetcher),
}

/// What one response body means for the window that was requested.
enum Ranged {
    /// Serve these bytes: the window (possibly short, at the end of the track).
    Window(Vec<u8>),
    /// The server ignored `Range` and sent the whole track from byte 0.
    Whole(Vec<u8>),
}

/// Classify a response body against the window that was asked for.
///
/// A `206` is a window, and is **trimmed** to the window because a server is
/// allowed to answer with a wider range than requested. Treating a `200` as a
/// window would be the worst kind of bug here: the bytes would be the *first*
/// `wanted` bytes of the track, served as if they were the bytes at `start` —
/// wrong audio, correctly delivered. So a `200` is the whole track, always.
fn classify(status: u16, mut body: Vec<u8>, wanted: usize) -> Ranged {
    if status == 200 {
        return Ranged::Whole(body);
    }
    body.truncate(wanted);
    Ranged::Window(body)
}

/// `bytes 0-1023/4096` → `4096`. An unknown total (`bytes 0-1023/*`) or anything
/// unparseable is `None`, never a guess.
fn total_from_content_range(content_range: Option<&str>) -> Option<u64> {
    content_range?.rsplit_once('/')?.1.trim().parse().ok()
}

/// Streams one Subsonic track over HTTP ranges, for the native engine.
///
/// Built once per track from the credential-free `stream://` URL the player
/// already uses, so the bitrate policy (`format=raw` vs `maxBitRate=N`) and the id
/// validation are the same ones the webview path applies.
pub struct SubsonicRangeFetcher {
    auth: AuthConfig,
    request: StreamRequest,
    /// The app's runtime, used only to drive one fetch at a time from the decode
    /// thread. See the module docs for the blocking precondition.
    runtime: Handle,
    transport: Mutex<Transport>,
}

impl SubsonicRangeFetcher {
    /// Build a fetcher for a `stream://` URL.
    ///
    /// The URL is validated here exactly as the proxy validates it, so a fetcher
    /// cannot exist for a target the rest of the app would refuse — and the first
    /// network request still waits until a length or a window is actually wanted.
    pub fn new(auth: AuthConfig, stream_url: &str, runtime: Handle) -> Result<Self, SourceError> {
        let request = parse_stream_target(stream_url)
            .map_err(|err| SourceError::Transport(err.message().to_string()))?;
        Ok(Self {
            auth,
            request,
            runtime,
            transport: Mutex::new(Transport::Unresolved),
        })
    }

    fn lock(&self) -> Result<MutexGuard<'_, Transport>, SourceError> {
        self.transport
            .lock()
            .map_err(|_| SourceError::Transport("stream transport lock poisoned".to_string()))
    }

    /// One upstream request, run to completion on the app's runtime.
    fn get(&self, range: Option<&str>) -> Result<ProxiedStream, SourceError> {
        let fetch = stream_protocol::fetch_stream_with_cap(
            &self.auth,
            &self.request,
            range,
            stream_protocol::MAX_STREAM_BUFFER_BYTES,
        );
        self.runtime
            .block_on(fetch)
            .map_err(|err: StreamError| SourceError::Transport(err.message().to_string()))
    }

    /// Ask the server what it can do, once.
    fn probe(&self) -> Result<Transport, SourceError> {
        let response = self.get(Some("bytes=0-0"))?;
        match response.status {
            206 => {
                let len = total_from_content_range(response.content_range.as_deref()).ok_or_else(
                    || SourceError::Transport("range response carried no total size".to_string()),
                )?;
                // The probed byte is dropped: the decoder re-reads block 0 through
                // its own cache, and one wasted byte is cheaper than a special case
                // that hands the source a body it did not ask for.
                Ok(Transport::Ranges { len })
            }
            200 => Ok(Transport::Buffered(MemoryFetcher::new(response.body))),
            status => Err(SourceError::Transport(format!(
                "stream probe answered {status}"
            ))),
        }
    }
}

impl RangeFetcher for SubsonicRangeFetcher {
    /// The track's length in bytes, probing the server on first ask.
    ///
    /// `None` (unknown length) on a probe failure rather than a panic: callers
    /// treat it as "read until a short block", and the read that follows reports
    /// the real error. Nothing is cached on failure, so a transient outage is not
    /// remembered as an unknown length.
    fn byte_len(&self) -> Option<u64> {
        let mut transport = self.lock().ok()?;
        if matches!(*transport, Transport::Unresolved) {
            *transport = self.probe().ok()?;
        }
        match &*transport {
            Transport::Ranges { len } => Some(*len),
            Transport::Buffered(memory) => memory.byte_len(),
            Transport::Unresolved => None,
        }
    }

    fn read_range(&self, start: u64, len: usize) -> Result<Vec<u8>, SourceError> {
        if len == 0 {
            return Ok(Vec::new());
        }
        let mut transport = self.lock()?;
        if matches!(*transport, Transport::Unresolved) {
            *transport = self.probe()?;
        }
        if let Transport::Buffered(memory) = &*transport {
            return memory.read_range(start, len);
        }
        let total = match &*transport {
            Transport::Ranges { len } => *len,
            // `probe` above either resolves the transport or returns, so this arm
            // is unreachable in practice — and an error still beats a panic here.
            Transport::Unresolved | Transport::Buffered(_) => {
                return Err(SourceError::Transport(
                    "stream transport did not resolve".to_string(),
                ))
            }
        };
        if start >= total {
            return Ok(Vec::new());
        }
        // Clamp to the last byte that exists, so a block read at the end of the
        // track is a normal 206 instead of a 416 the server may or may not send.
        let end = start.saturating_add(len as u64 - 1).min(total - 1);
        let wanted = (end - start + 1) as usize;
        let response = self.get(Some(&format!("bytes={start}-{end}")))?;
        match classify(response.status, response.body, wanted) {
            Ranged::Window(bytes) => Ok(bytes),
            Ranged::Whole(whole) => {
                let memory = MemoryFetcher::new(whole);
                let bytes = memory.read_range(start, len)?;
                *transport = Transport::Buffered(memory);
                Ok(bytes)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::audio::decode::TrackDecoder;
    use crate::audio::source::BlockSource;
    use crate::test_helpers::http_mocks::{DownloadBehavior, DownloadServer};
    use crate::test_helpers::shared::test_auth;
    use std::path::Path;
    use std::sync::OnceLock;

    /// One runtime for the whole test binary.
    ///
    /// `stream_protocol::stream_client()` is a process-wide client, and a client is
    /// bound to the runtime whose reactor registered its sockets — so a runtime per
    /// test would leave later tests handing sockets to a driver that has shut down.
    /// One runtime that lives until the process exits is the honest fixture.
    fn test_runtime() -> Handle {
        static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
        RUNTIME
            .get_or_init(|| {
                tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                    .unwrap()
            })
            .handle()
            .clone()
    }

    fn patterned(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i % 251) as u8).collect()
    }

    fn fetcher_for(server: &DownloadServer, stream_url: &str) -> SubsonicRangeFetcher {
        let mut auth = test_auth();
        auth.server_url = server.base_url();
        SubsonicRangeFetcher::new(auth, stream_url, test_runtime()).unwrap()
    }

    // ------------------------------------------------------------------
    // Pure decisions
    // ------------------------------------------------------------------

    #[test]
    fn a_total_length_is_read_from_content_range_and_never_guessed() {
        assert_eq!(
            total_from_content_range(Some("bytes 0-0/12345")),
            Some(12345)
        );
        assert_eq!(
            total_from_content_range(Some("bytes 100-199/1000")),
            Some(1000)
        );
        for unknown in [
            None,
            Some("bytes 0-1023/*"),
            Some("bytes 0-1023"),
            Some(""),
            Some("nonsense"),
        ] {
            assert_eq!(total_from_content_range(unknown), None, "{unknown:?}");
        }
    }

    #[test]
    fn a_200_is_the_whole_track_and_a_206_is_a_window() {
        // A 206 wider than the window is trimmed — the caller asked for a window
        // and must not receive the rest of the track as if it were that window.
        match classify(206, patterned(100), 8) {
            Ranged::Window(bytes) => assert_eq!(bytes, patterned(100)[..8].to_vec()),
            Ranged::Whole(_) => panic!("a 206 must be a window"),
        }
        // A 206 shorter than the window is the end of the track, passed through.
        match classify(206, patterned(3), 8) {
            Ranged::Window(bytes) => assert_eq!(bytes.len(), 3),
            Ranged::Whole(_) => panic!("a 206 must be a window"),
        }
        // A 200 is never trimmed: those bytes start at offset 0, not at `start`.
        match classify(200, patterned(100), 8) {
            Ranged::Whole(bytes) => assert_eq!(bytes.len(), 100),
            Ranged::Window(_) => panic!("a 200 must be the whole track"),
        }
    }

    #[test]
    fn an_invalid_stream_url_is_refused_before_any_request() {
        for url in [
            "stream://evil.example/tr-1",
            "stream://localhost/a/b",
            "stream://localhost/..%2Fx",
            "file:///etc/passwd",
            "stream://localhost/tr-1?maxBitRate=abc",
        ] {
            let err = match SubsonicRangeFetcher::new(test_auth(), url, test_runtime()) {
                Ok(_) => panic!("{url} must be refused"),
                Err(err) => err,
            };
            assert!(matches!(err, SourceError::Transport(_)), "{url} → {err:?}");
        }
    }

    // ------------------------------------------------------------------
    // Against a real (stub) server, over a real runtime
    // ------------------------------------------------------------------

    #[test]
    fn probes_once_then_reads_the_window_it_asked_for() {
        let body = patterned(5000);
        let server = DownloadServer::start(DownloadBehavior {
            body: body.clone(),
            ..Default::default()
        });
        let fetcher = fetcher_for(&server, "stream://localhost/tr-1?maxBitRate=320");

        assert_eq!(fetcher.byte_len(), Some(5000));
        assert_eq!(server.hit_count(), 1, "one probe, no reads yet");
        assert!(
            server.hits()[0].to_lowercase().contains("range: bytes=0-0"),
            "the probe must ask for one byte: {}",
            server.hits()[0]
        );

        let window = fetcher.read_range(100, 8).unwrap();
        assert_eq!(window, body[100..108].to_vec());
        assert_eq!(server.hit_count(), 2);
        assert!(
            server.hits()[1]
                .to_lowercase()
                .contains("range: bytes=100-107"),
            "the read must ask for exactly the window: {}",
            server.hits()[1]
        );

        // The stub (like a coalescing server) answers with the whole tail rather
        // than the eight bytes asked for; the fetcher still returns eight.
        assert!(
            server.hits()[1].len() < 2048,
            "sanity: the request itself must stay a window"
        );
        assert_eq!(fetcher.read_range(4999, 1).unwrap(), vec![body[4999]]);
    }

    #[test]
    fn a_window_at_the_end_is_clamped_and_never_asks_past_it() {
        let body = patterned(1000);
        let server = DownloadServer::start(DownloadBehavior {
            body: body.clone(),
            ..Default::default()
        });
        let fetcher = fetcher_for(&server, "stream://localhost/tr-1");
        assert_eq!(fetcher.byte_len(), Some(1000));

        let tail = fetcher.read_range(995, 100).unwrap();
        assert_eq!(tail, body[995..1000].to_vec());
        assert!(
            server.hits()[1]
                .to_lowercase()
                .contains("range: bytes=995-999"),
            "the request must stop at the last byte: {}",
            server.hits()[1]
        );

        // Past the end: no bytes and no request — a 416 cannot happen here.
        let before = server.hit_count();
        assert!(fetcher.read_range(1000, 64).unwrap().is_empty());
        assert!(fetcher.read_range(9_999, 64).unwrap().is_empty());
        assert_eq!(server.hit_count(), before, "past-the-end costs no request");
    }

    #[test]
    fn a_zero_length_window_is_empty_and_costs_no_request() {
        let server = DownloadServer::start(DownloadBehavior::default());
        let fetcher = fetcher_for(&server, "stream://localhost/tr-1");
        assert!(fetcher.read_range(0, 0).unwrap().is_empty());
        assert_eq!(server.hit_count(), 0);
    }

    #[test]
    fn a_server_that_ignores_range_is_fetched_once_and_served_from_memory() {
        let body = patterned(4000);
        let server = DownloadServer::start(DownloadBehavior {
            body: body.clone(),
            honor_range: false,
            ..Default::default()
        });
        let fetcher = fetcher_for(&server, "stream://localhost/tr-1");

        // The probe is answered with the whole body (a 200), so the length comes
        // from that body and seeking is served from it.
        assert_eq!(fetcher.byte_len(), Some(4000));
        assert_eq!(server.hit_count(), 1);
        assert_eq!(fetcher.read_range(200, 4).unwrap(), body[200..204].to_vec());
        assert_eq!(fetcher.read_range(0, 16).unwrap(), body[0..16].to_vec());
        assert_eq!(
            server.hit_count(),
            1,
            "a non-seekable server must be read exactly once"
        );
    }

    #[test]
    fn an_unreachable_server_is_an_error_not_an_empty_read() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener); // nothing listens here now

        let mut auth = test_auth();
        auth.server_url = format!("http://{addr}");
        let fetcher =
            SubsonicRangeFetcher::new(auth, "stream://localhost/tr-1", test_runtime()).unwrap();

        assert_eq!(fetcher.byte_len(), None, "a failed probe knows no length");
        let err = fetcher.read_range(0, 16).unwrap_err();
        assert!(matches!(err, SourceError::Transport(_)), "{err:?}");
    }

    #[test]
    fn an_empty_track_stays_an_error_rather_than_a_silent_empty_read() {
        // A `bytes=0-0` probe of a zero-byte resource is out of range (416), which
        // `stream_protocol` reports as a failed fetch. Surfacing that is the point:
        // an empty read here would look to the decoder like a zero-length track.
        let server = DownloadServer::start(DownloadBehavior {
            body: Vec::new(),
            ..Default::default()
        });
        let fetcher = fetcher_for(&server, "stream://localhost/tr-1");
        assert_eq!(fetcher.byte_len(), None);
        assert!(matches!(
            fetcher.read_range(0, 16).unwrap_err(),
            SourceError::Transport(_)
        ));
    }

    // ------------------------------------------------------------------
    // Symphonia over HTTP, which is the real consumer of all of the above
    // ------------------------------------------------------------------

    /// The committed fixtures and what a correct decode of each must produce. The
    /// MP4 number is larger because AAC-in-MP4 carries untrimmed priming frames —
    /// a measured limit with its own test in `decode.rs` (ticket 47), stated here
    /// so a change in it cannot pass unnoticed.
    const FIXTURES: [(&str, usize); 4] = [
        ("tone.wav", 11_025),
        ("tone.flac", 11_025),
        ("tone.mp3", 11_025),
        ("tone.m4a", 12_288),
    ];

    fn fixture_bytes(name: &str) -> Vec<u8> {
        std::fs::read(format!(
            "{}/tests/fixtures/audio/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap_or_else(|err| panic!("failed to read {name}: {err}"))
    }

    fn decode_out(mut decoder: TrackDecoder) -> Vec<f32> {
        let channels = decoder.channels().max(1);
        let mut out = vec![0.0f32; 1024 * channels];
        let mut samples = Vec::new();
        loop {
            let frames = decoder
                .decode_into(&mut out)
                .unwrap_or_else(|err| panic!("decode failed: {err}"));
            if frames == 0 {
                break;
            }
            samples.extend_from_slice(&out[..frames * channels]);
        }
        samples
    }

    /// The reference: the same bytes straight off disk.
    fn decode_from_file(name: &str) -> Vec<f32> {
        decode_out(
            TrackDecoder::open_file(Path::new(&format!(
                "{}/tests/fixtures/audio/{name}",
                env!("CARGO_MANIFEST_DIR")
            )))
            .unwrap(),
        )
    }

    /// The same track fetched over HTTP, through the block source the engine uses.
    fn decode_over_http(name: &str, honor_range: bool) -> (Vec<f32>, usize) {
        let server = DownloadServer::start(DownloadBehavior {
            body: fixture_bytes(name),
            honor_range,
            ..Default::default()
        });
        let fetcher = fetcher_for(&server, "stream://localhost/tr-1");
        let decoder = TrackDecoder::open(Box::new(BlockSource::new(fetcher)), None)
            .unwrap_or_else(|err| panic!("failed to open {name} over http: {err}"));
        (decode_out(decoder), server.hit_count())
    }

    #[test]
    fn every_fixture_decodes_identically_over_http_ranges() {
        for (name, expected) in FIXTURES {
            let (over_http, requests) = decode_over_http(name, true);
            assert_eq!(over_http.len(), expected, "{name} over http");
            assert_eq!(
                over_http,
                decode_from_file(name),
                "{name} must decode to the same samples over http as from disk"
            );
            // Two requests for any of these four, measured: the length probe, then
            // the block that holds the file. The block cache is what keeps it at two
            // rather than one request per decoder read — and it is why even MP4,
            // whose sample table sits at the *end* of the file, needs no extra
            // request when the tail lands inside the block already cached.
            assert_eq!(requests, 2, "{name} should take a probe plus one block");
        }
    }

    #[test]
    fn a_server_that_ignores_range_still_decodes_the_track() {
        // This is the case the buffered fallback exists for, and MP4 is why it is
        // not optional: the sample table lives in a trailing atom, so symphonia
        // seeks to the end of the file before it can decode the first frame. A
        // transport that cannot be seeked cannot open this file at all — yet it
        // decodes here, from memory, byte-identically to the file path, and the
        // whole track costs exactly one request (the probe that returned it).
        for name in ["tone.m4a", "tone.flac"] {
            let (over_http, requests) = decode_over_http(name, false);
            assert_eq!(over_http, decode_from_file(name), "{name} without ranges");
            assert_eq!(requests, 1, "{name} should be fetched exactly once");
        }
    }
}
