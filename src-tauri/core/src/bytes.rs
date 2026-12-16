//! Fetching a track's bytes from the server.
//!
//! This is the last thing standing between the domain and a native shell:
//! the player needs *bytes*, and the webview path gets them through an HTTP
//! bridge (`stream://`) that only exists because a webview can only fetch
//! over HTTP.
//!
//! So the fetching moves here and the bridge becomes an adapter: the core
//! mints the credentialed URL, applies the SSRF policy, does the range
//! request, and says what came back — and a shell that is not a webview
//! asks the core directly and gets the same bytes.
//!
//! # What is deliberately *not* here
//!
//! The `stream://` URI's own shape — the id validation, `maxBitRate`, the
//! transcode flag — is a *webview protocol*, and it stays with the webview.
//! What is here is the part a shell needs: bytes, a status, and the headers
//! that make a range request work.

use std::fmt;
use std::sync::OnceLock;
use std::time::Duration;

use crate::subsonic_client::{mint_stream_url_with_format, AuthConfig};

/// The cap on a buffered whole track. 64 MiB is longer than any track the
/// engine can decode, and a cap is a memory bound, not a politeness.
pub const MAX_STREAM_BUFFER_BYTES: usize = 64 * 1024 * 1024;

/// How long a whole track may take to arrive.
const STREAM_FETCH_TIMEOUT: Duration = Duration::from_secs(120);

/// Why a byte fetch failed.
///
/// Three cases, and a shell must tell them apart: the credentials need
/// renewing, the track is not there, or the body did not fit the caller's
/// cap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ByteError {
    /// The server refused the credentials (401).
    Unauthorized,
    /// The server refused the request (403) — authenticated, but not allowed.
    Forbidden,
    /// The track is not there (404).
    NotFound,
    /// The server could not be reached, or did not answer successfully.
    ///
    /// **Not** the same as [`ByteError::NotFound`]: a track that is gone
    /// should be skipped, and a server that is gone should hold the queue.
    /// Flattening the two meant a listener's whole queue could be lost to an
    /// outage.
    Unavailable,
    /// The body was larger than the cap the caller passed.
    TooLarge,
}

impl fmt::Display for ByteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ByteError::Unauthorized => write!(f, "stream unauthorized"),
            ByteError::Forbidden => write!(f, "stream forbidden"),
            ByteError::NotFound => write!(f, "track not found"),
            ByteError::Unavailable => write!(f, "server unreachable"),
            ByteError::TooLarge => write!(f, "stream exceeds proxy buffer cap"),
        }
    }
}

impl std::error::Error for ByteError {}

/// A fetched body, with the headers a caller needs to relay it or to range
/// over it.
#[derive(Debug, Clone)]
pub struct TrackBytes {
    pub status: u16,
    pub content_type: String,
    /// `Content-Range`, when the server answered a range request.
    pub content_range: Option<String>,
    /// `Accept-Ranges`, when the server said it does ranges.
    pub accept_ranges: Option<String>,
    pub body: Vec<u8>,
}

/// Fetch the bytes of one track.
///
/// `max_bit_rate` is kbps; `0` means "no cap", the same vocabulary the
/// `stream://` URI uses. `range` is an HTTP `Range` header value, passed
/// through untouched; the caller validates it. `cap` bounds the buffered
/// body: the webview proxy asks for a whole track under
/// [`MAX_STREAM_BUFFER_BYTES`], and the engine's range fetcher asks for a
/// window under its own, smaller cap.
pub async fn fetch_track_bytes(
    auth: &AuthConfig,
    track_id: &str,
    max_bit_rate: u32,
    transcode: bool,
    range: Option<&str>,
    cap: usize,
) -> Result<TrackBytes, ByteError> {
    fetch_track_bytes_with_format(auth, track_id, max_bit_rate, transcode, "mp3", range, cap).await
}

/// [`fetch_track_bytes`] with explicit transcode target format (`"mp3"` or `"opus"`).
pub async fn fetch_track_bytes_with_format(
    auth: &AuthConfig,
    track_id: &str,
    max_bit_rate: u32,
    transcode: bool,
    transcode_format: &str,
    range: Option<&str>,
    cap: usize,
) -> Result<TrackBytes, ByteError> {
    // The credentialed URL exists only as a local binding — never logged,
    // never returned to a caller.
    let url =
        mint_stream_url_with_format(auth, track_id, max_bit_rate, transcode, transcode_format);
    let mut upstream = stream_client().get(&url);
    if let Some(range) = range {
        upstream = upstream.header(reqwest::header::RANGE, range);
    }
    let mut res = upstream.send().await.map_err(|_| ByteError::Unavailable)?;
    let status = res.status().as_u16();
    // The status is kept, because "the track is gone" and "the server is
    // gone" are different failures with different consequences.
    match status {
        401 => return Err(ByteError::Unauthorized),
        403 => return Err(ByteError::Forbidden),
        404 => return Err(ByteError::NotFound),
        _ => {}
    }
    if !(200..300).contains(&status) {
        return Err(ByteError::Unavailable);
    }
    let content_type = res
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.is_empty())
        .unwrap_or("audio/mpeg")
        .to_string();
    let content_range = header_str(res.headers(), reqwest::header::CONTENT_RANGE);
    let accept_ranges = header_str(res.headers(), reqwest::header::ACCEPT_RANGES);

    let mut body: Vec<u8> = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| ByteError::Unavailable)? {
        if body.len().saturating_add(chunk.len()) > cap {
            return Err(ByteError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }

    Ok(TrackBytes {
        status,
        content_type,
        content_range,
        accept_ranges,
        body,
    })
}

/// The shared client for proxied streams: same-host redirects only (≤3
/// hops), long enough a timeout to buffer a full track.
///
/// One client means one timeout, one connect timeout and one redirect policy
/// to audit, and that policy's job is SSRF hardening: a redirect may not
/// leave the host the request started on.
fn stream_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        #[allow(clippy::expect_used)]
        let client = reqwest::Client::builder()
            .timeout(STREAM_FETCH_TIMEOUT)
            .connect_timeout(Duration::from_secs(10))
            // SSRF hardening: a malicious or misconfigured server must not
            // 302 us into an internal network — same host only, max 3 hops.
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() > 3 {
                    return attempt.error("too many redirects");
                }
                let origin_host = attempt
                    .previous()
                    .first()
                    .and_then(|u| u.host_str())
                    .map(|s| s.to_string());
                let next_host = attempt.url().host_str().map(|s| s.to_string());
                match (origin_host, next_host) {
                    (Some(a), Some(b)) if a == b => attempt.follow(),
                    _ => attempt.error("cross-host redirect blocked"),
                }
            }))
            .build()
            .expect("failed to build stream HTTP client");
        client
    })
}

fn header_str(
    headers: &reqwest::header::HeaderMap,
    name: reqwest::header::HeaderName,
) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
}

/// `text/html; charset=utf-8` → `text/html`.
fn media_type(content_type: &str) -> String {
    content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

/// Is this a type a server sends for the track itself?
///
/// `video/*` is in the list because an audio-only MP4/M4A is routinely served
/// as `video/mp4`, and the octet-stream types are what a server falls back
/// to when it does not know. An **empty** type is "unknown", not "not audio"
/// — this is a net, not a verdict, and the decoder is a better judge of
/// bytes than a header is.
fn is_audio_type(media_type: &str) -> bool {
    media_type.is_empty()
        || media_type.starts_with("audio/")
        || media_type.starts_with("video/")
        || matches!(
            media_type,
            "application/octet-stream" | "binary/octet-stream" | "application/ogg"
        )
}

/// The `error.message` of a Subsonic envelope, when the body is one.
///
/// Three tiny structs rather than a Subsonic model: the job is to classify a
/// response and quote the server, not to become a second client. `null`
/// fields and a body that is not JSON at all are both `None`.
fn subsonic_error_message(body: &[u8]) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Envelope {
        #[serde(rename = "subsonic-response")]
        response: Response,
    }
    #[derive(serde::Deserialize)]
    struct Response {
        #[serde(default)]
        error: Option<Body>,
    }
    #[derive(serde::Deserialize)]
    struct Body {
        #[serde(default)]
        message: Option<String>,
    }

    let envelope: Envelope = serde_json::from_slice(body).ok()?;
    envelope.response.error?.message
}

/// What a response means when it is *not* the track: `None` for audio,
/// `Some` with the reason — and the server's own words wherever it
/// published them — otherwise.
///
/// `status` is used only for the empty-body rule, because an empty body is a
/// legal answer to a *range* request (nothing left at that offset) and never
/// a legal answer to a whole-track one.
///
/// Measured origin: every load on the phone returned `Unsupported audio
/// format: core (probe): no suitable format reader found` while the server
/// was answering `200 application/json` with
/// `{"subsonic-response":{…,"error":{"code":0,"message":"Internal Server
/// Error: open /music/…: no such file or directory"}}}` — the same sentence a
/// real Opus file produces, and a sentence that names the wrong owner. The
/// check is the fix: a body that is an error envelope is classified before
/// any decoder sees it.
pub fn audio_response_problem(status: u16, content_type: &str, body: &[u8]) -> Option<String> {
    if let Some(message) = subsonic_error_message(body) {
        return Some(message);
    }
    let media_type = media_type(content_type);
    if !is_audio_type(&media_type) {
        return Some(format!("the response was {media_type}"));
    }
    if status == 200 && body.is_empty() {
        return Some("the response had no body".to_string());
    }
    None
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::test_helpers::http_mocks::{DownloadBehavior, DownloadServer};

    fn auth(server: &DownloadServer) -> AuthConfig {
        AuthConfig {
            server_url: server.base_url(),
            username: "tester".into(),
            token: "token".into(),
            salt: "salt".into(),
        }
    }

    #[tokio::test]
    async fn a_whole_track_arrives_with_its_type() {
        let server = DownloadServer::start(DownloadBehavior {
            body: b"ID3audio-bytes".to_vec(),
            ..Default::default()
        });
        let bytes = fetch_track_bytes(&auth(&server), "tr-1", 0, false, None, 1024)
            .await
            .expect("fetch");

        assert_eq!(bytes.status, 200);
        assert_eq!(bytes.body, b"ID3audio-bytes");
        assert!(!bytes.content_type.is_empty());
    }

    #[tokio::test]
    async fn a_range_request_comes_back_partial() {
        let server = DownloadServer::start(DownloadBehavior {
            body: b"0123456789".to_vec(),
            honor_range: true,
            ..Default::default()
        });
        let bytes = fetch_track_bytes(&auth(&server), "tr-1", 0, false, Some("bytes=2-5"), 1024)
            .await
            .expect("fetch");

        assert_eq!(bytes.status, 206);
        // The stub serves from the offset to the end of its body, which is
        // what a server does for a range it does not truncate.
        assert_eq!(bytes.body, b"23456789");
        assert!(bytes.content_range.is_some());
        assert!(bytes.accept_ranges.is_some());
    }

    #[tokio::test]
    async fn a_body_over_the_cap_is_refused_rather_than_buffered() {
        let server = DownloadServer::start(DownloadBehavior {
            body: vec![0u8; 4096],
            ..Default::default()
        });
        let err = fetch_track_bytes(&auth(&server), "tr-1", 0, false, None, 128)
            .await
            .expect_err("too large");
        assert_eq!(err, ByteError::TooLarge);
    }

    #[tokio::test]
    async fn a_server_that_is_not_there_is_unavailable() {
        // Nothing is listening on this port.
        let auth = AuthConfig {
            server_url: "http://127.0.0.1:9".into(),
            username: "tester".into(),
            token: "token".into(),
            salt: "salt".into(),
        };
        let err = fetch_track_bytes(&auth, "tr-1", 0, false, None, 1024)
            .await
            .expect_err("unreachable");
        assert_eq!(err, ByteError::Unavailable);
    }

    /// A server's error document, in the shape Navidrome answered with when its
    /// file was gone — the response that used to reach symphonia and come back
    /// as `no suitable format reader found`.
    const SUBSONIC_FAILURE: &[u8] = br#"{"subsonic-response":{"status":"failed","version":"1.16.1","type":"navidrome","serverVersion":"0.63.2 (be10f89c)","openSubsonic":true,"error":{"code":0,"message":"Internal Server Error: open /music/_smoketest/test_song.flac: no such file or directory"}}}"#;

    /// The server's own message, carried through verbatim.
    const LOST_FILE: &str =
        "Internal Server Error: open /music/_smoketest/test_song.flac: no such file or directory";

    fn patterned(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i % 251) as u8).collect()
    }

    #[test]
    fn a_response_that_is_not_the_track_is_classified_by_what_it_is() {
        // The server's own words, when it published them — the one thing the
        // decoder could never say.
        assert_eq!(
            audio_response_problem(200, "application/json; charset=utf-8", SUBSONIC_FAILURE)
                .as_deref(),
            Some(LOST_FILE)
        );
        // Not audio with no explanation is still not audio.
        assert_eq!(
            audio_response_problem(200, "text/html", b"<html><body>404</body></html>").as_deref(),
            Some("the response was text/html")
        );
        assert_eq!(
            audio_response_problem(200, "application/json", br#"{"a":1}"#).as_deref(),
            Some("the response was application/json")
        );
        // An empty body is never a track — but it *is* a legal answer to a
        // range request past the end, so the status decides.
        assert_eq!(
            audio_response_problem(200, "", b"").as_deref(),
            Some("the response had no body")
        );
        assert_eq!(audio_response_problem(206, "", b""), None);
        // The track itself is never second-guessed, including the types that
        // are not `audio/*`: an audio-only MP4 is routinely served as
        // `video/mp4`, and a missing header means "unknown", not "not audio".
        for (status, content_type) in [
            (206u16, "audio/flac"),
            (206, "audio/mpeg"),
            (200, "audio/ogg; codecs=opus"),
            (200, "application/octet-stream"),
            (200, "video/mp4"),
            (206, ""),
        ] {
            assert_eq!(
                audio_response_problem(status, content_type, &patterned(64)),
                None,
                "{content_type} must pass through as audio"
            );
        }
    }

    #[test]
    fn an_error_envelope_is_not_audio() {
        // The exact shape the phone met: 200, JSON, and a sentence that
        // names the wrong owner.
        let body = br#"{"subsonic-response":{"status":"failed","error":{"code":0,"message":"Internal Server Error: open /music/x.flac: no such file or directory"}}}"#;
        let problem = audio_response_problem(200, "application/json", body);
        assert_eq!(
            problem.as_deref(),
            Some("Internal Server Error: open /music/x.flac: no such file or directory")
        );
    }

    #[test]
    fn audio_is_not_a_problem() {
        assert_eq!(audio_response_problem(200, "audio/flac", b"fLaC"), None);
        // An audio-only MP4 is routinely served as video/mp4.
        assert_eq!(audio_response_problem(200, "video/mp4", b"....ftyp"), None);
        // A range request that found nothing left is legal.
        assert_eq!(audio_response_problem(206, "audio/flac", b""), None);
        // But a whole-track request that found nothing is not.
        assert_eq!(
            audio_response_problem(200, "audio/flac", b"").as_deref(),
            Some("the response had no body")
        );
        // And a page where a track should be is not audio either.
        assert_eq!(
            audio_response_problem(200, "text/html", b"<html>").as_deref(),
            Some("the response was text/html")
        );
    }
}
