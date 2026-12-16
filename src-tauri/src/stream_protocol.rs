//! Credential-free `stream://` playback protocol.
//!
//! ## What this file is, now
//!
//! An **adapter**. The fetching — minting the credentialed URL, the SSRF
//! redirect policy, the range request, the buffered body — lives in the
//! core (`resonance_core::bytes`), because a shell that is not a webview
//! needs the bytes and must not have to speak `stream://` to get them.
//! What stays here is the webview's half: the URI's own shape, and the HTTP
//! response this turns into.
//!
//! ## Why a proxy (not a redirect)
//!
//! The webview is not allowed to see Subsonic credentials (`u`/`t`/`s`), so
//! player URLs are `stream://localhost/<id>?maxBitRate=N`. Tauri answers a
//! custom-scheme request through `UriSchemeResponder`, which takes a **complete
//! buffered body** (`http::Response<Cow<'static, [u8]>>`, tauri `app.rs`) — it
//! can neither stream bytes nor hand the webview a `302 Location: …`. So Rust
//! mints the credentialed URL, fetches upstream itself, and relays the bytes.
//!
//! Consequences (all deliberate):
//!
//! * The whole body is buffered, capped at [`MAX_STREAM_BUFFER_BYTES`]. Over the
//!   cap the proxy answers `502` instead of eating unbounded memory; the upgrade
//!   path is a loopback HTTP server (not needed for audio at this cap).
//! * The response is credential-free: headers and body never contain `u`/`t`/`s`.
//! * `Range` from the webview is validated (single `bytes=a-b` range only) and
//!   passed upstream; `206`/`200`, `Content-Range`, `Accept-Ranges` and
//!   `Content-Type` are relayed so seeking keeps working.
//!
//! ## Native playback path
//!
//! `tauri-plugin-native-audio` resolves `http(s)/file/asset` only — never
//! `stream://` — so the native controller needs a direct URL. `mint_stream_url`
//! (the Tauri command) is that bridge: it re-parses the credential-free URL and
//! mints a credentialed one from [`AuthState`]. It is the *only* place a live
//! credential leaves Rust, and only the native path calls it (see
//! `player.svelte.ts::setAudioSrc`). Residual exposure is documented in
//! SECURITY.md.

use crate::auth::AuthState;
use crate::error::{AppError, AppResult};
use crate::subsonic_client::AuthConfig;
use resonance_core::track::{TrackError, TrackHandle, TranscodeFormat};
use tauri::State;

/// Hard cap on one buffered stream response (bytes). Over-cap → 502.
/// 64 MB comfortably exceeds any single track while bounding memory abuse.
///
/// `pub(crate)` because the native engine's range fetcher
/// ([`crate::subsonic_source`], 19f-b) shares it: the same cap bounds the same
/// body, and a server that ignores `Range` hands that fetcher a whole track too.
pub(crate) use resonance_core::bytes::MAX_STREAM_BUFFER_BYTES;
/// Track ids mirror `cover_cache::safe_cover_path` rules (CWE-22 defence).
/// Whole-request timeout for the proxied fetch (large files on slow links).
/// `maxBitRate` is kbps; anything above this is garbage-in (400).
const MAX_BIT_RATE_LIMIT: u32 = 1_000_000;

/// Parsed, validated player request out of a `stream://` URI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamRequest {
    pub id: String,
    pub max_bit_rate: u32,
    /// The playback fallback: the engine could not decode the stored file, so the
    /// same track is re-requested as a decodable transcode (`format=mp3`). Parsed
    /// from `stream://…?transcode=1`; mutually usable with `max_bit_rate` (the
    /// fallback wins at mint time — see `mint_stream_url_with`).
    pub transcode: bool,
}

/// Failure modes of the stream proxy, each mapping to an HTTP status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamError {
    /// No track id in the URI (400).
    MissingId,
    /// Bad scheme/host/path or an id that fails shape validation (400).
    InvalidTarget,
    /// Malformed or out-of-range `maxBitRate` (400).
    InvalidBitrate,
    /// No credentials in `AuthState` (401).
    Unauthenticated,
    /// Upstream rejected our minted credentials (401).
    UpstreamUnauthorized,
    /// Upstream refused the request (403) — authenticated, but not allowed.
    UpstreamForbidden,
    /// The track is not there (404).
    NotFound,
    /// Upstream could not be reached (503).
    Unreachable,
    /// Buffered body exceeded [`MAX_STREAM_BUFFER_BYTES`] (502).
    TooLarge,
}

impl From<resonance_core::bytes::ByteError> for StreamError {
    fn from(error: resonance_core::bytes::ByteError) -> Self {
        match error {
            resonance_core::bytes::ByteError::Unauthorized => StreamError::UpstreamUnauthorized,
            resonance_core::bytes::ByteError::Forbidden => StreamError::UpstreamForbidden,
            resonance_core::bytes::ByteError::NotFound => StreamError::NotFound,
            resonance_core::bytes::ByteError::Unavailable => StreamError::Unreachable,
            resonance_core::bytes::ByteError::TooLarge => StreamError::TooLarge,
        }
    }
}

impl StreamError {
    pub fn status(&self) -> u16 {
        match self {
            StreamError::MissingId | StreamError::InvalidTarget | StreamError::InvalidBitrate => {
                400
            }
            StreamError::Unauthenticated | StreamError::UpstreamUnauthorized => 401,
            StreamError::UpstreamForbidden => 403,
            StreamError::NotFound => 404,
            StreamError::Unreachable => 503,
            StreamError::TooLarge => 502,
        }
    }

    pub fn message(&self) -> &'static str {
        match self {
            StreamError::MissingId => "missing track id",
            StreamError::InvalidTarget => "invalid stream target",
            StreamError::InvalidBitrate => "invalid maxBitRate",
            StreamError::Unauthenticated => "not authenticated",
            StreamError::UpstreamUnauthorized => "stream unauthorized",
            StreamError::UpstreamForbidden => "stream forbidden",
            StreamError::NotFound => "track not found",
            StreamError::Unreachable => "server unreachable",
            StreamError::TooLarge => "stream exceeds proxy buffer cap",
        }
    }
}

/// Parse and validate a `stream://` URI.
///
/// Accepted shapes (both map to the same handler on every platform):
/// * `stream://localhost/<id>?maxBitRate=N` — Linux/macOS form.
/// * `http(s)://stream.localhost/<id>?maxBitRate=N` — Windows/Android form.
///
/// Anything else — other hosts, other schemes, multi-segment paths, traversal
/// ids, non-numeric `maxBitRate` — is rejected before any network I/O.
pub fn parse_stream_target(uri: &str) -> Result<TrackHandle, StreamError> {
    let parsed: tauri::http::Uri = uri.parse().map_err(|_| StreamError::InvalidTarget)?;
    let scheme = parsed.scheme_str().unwrap_or("");
    let host = parsed.host().unwrap_or("");
    let localhostish = host.is_empty() || host == "localhost" || host.ends_with(".localhost");
    match scheme {
        "stream" if localhostish => {}
        "http" | "https" if host == "stream.localhost" => {}
        _ => return Err(StreamError::InvalidTarget),
    }

    // Percent-decode once here so validation sees the real id (and `mint`'s
    // later encoding is exactly one level, never doubled).
    let raw_path = parsed.path().trim_matches('/');
    if raw_path.is_empty() {
        return Err(StreamError::MissingId);
    }
    let id = urlencoding::decode(raw_path)
        .map_err(|_| StreamError::InvalidTarget)?
        .into_owned();

    // The id's shape and the bitrate's range are the core's rules — they are
    // about the server, not about HTTP — so the handle is built and checked
    // there.
    TrackHandle::with_format(
        id,
        parse_max_bit_rate(parsed.query())?,
        parse_transcode_flag(parsed.query()),
        parse_transcode_format(parsed.query()),
    )
    .map_err(|error| match error {
        TrackError::InvalidId => StreamError::InvalidTarget,
        TrackError::InvalidBitrate => StreamError::InvalidBitrate,
    })
}

/// `format` is optional (`mp3` | `opus`); anything unrecognized falls back to `mp3`.
fn parse_transcode_format(query: Option<&str>) -> TranscodeFormat {
    let Some(query) = query else {
        return TranscodeFormat::Mp3;
    };
    let raw = query
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| *k == "format")
        .map(|(_, v)| v);
    TranscodeFormat::from_param(raw)
}

/// `transcode` is optional; only `1`/`true` enable it, anything else is false
/// (a malformed value must not be a 400 — the flag is an optimisation, and
/// `maxBitRate` validation already guards the query shape).
fn parse_transcode_flag(query: Option<&str>) -> bool {
    let Some(query) = query else {
        return false;
    };
    query
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .any(|(k, v)| k == "transcode" && (v == "1" || v == "true"))
}

/// `maxBitRate` is optional; absent/`0` means original quality. Present values
/// must be digits only and within [`MAX_BIT_RATE_LIMIT`].
fn parse_max_bit_rate(query: Option<&str>) -> Result<u32, StreamError> {
    let Some(query) = query else {
        return Ok(0);
    };
    let mut value: Option<&str> = None;
    for kv in query.split('&') {
        match kv.split_once('=') {
            Some(("maxBitRate", v)) => value = Some(v),
            None if kv == "maxBitRate" => value = Some(""),
            _ => {}
        }
    }
    match value {
        None => Ok(0),
        Some(v) if !v.is_empty() && v.len() <= 7 && v.bytes().all(|b| b.is_ascii_digit()) => v
            .parse::<u32>()
            .map_err(|_| StreamError::InvalidBitrate)
            .and_then(|n| {
                if n <= MAX_BIT_RATE_LIMIT {
                    Ok(n)
                } else {
                    Err(StreamError::InvalidBitrate)
                }
            }),
        Some(_) => Err(StreamError::InvalidBitrate),
    }
}

/// Validate the webview's `Range` header: exactly one `bytes=` range with
/// numeric bounds (no multi-range lists, no header-injection characters).
/// Returns the normalized value to forward, or `None` to serve the full body.
pub fn extract_range(range: Option<&str>) -> Option<String> {
    let value = range?.trim();
    let rest = value.strip_prefix("bytes=")?;
    if rest.contains(',') || rest.contains(' ') || rest.contains('\r') || rest.contains('\n') {
        return None;
    }
    let (start, end) = rest.split_once('-')?;
    let ok = match (start.is_empty(), end.is_empty()) {
        (true, true) => false, // "bytes=-"
        (false, false) => {
            start.bytes().all(|b| b.is_ascii_digit()) && end.bytes().all(|b| b.is_ascii_digit())
        }
        (true, false) => end.bytes().all(|b| b.is_ascii_digit()),
        (false, true) => start.bytes().all(|b| b.is_ascii_digit()),
    };
    if !ok {
        return None;
    }
    if !start.is_empty() && !end.is_empty() && start.len() > end.len() {
        return None; // cheap ordering check ("bytes=100-99" style garbage)
    }
    Some(format!("bytes={start}-{end}"))
}

/// Shared client for proxied streams: same-host redirects only (≤3 hops),
/// long enough timeout to buffer a full track.
/// A fully buffered upstream response, ready to relay.
///
/// The core fetches the bytes; this is its type. The alias keeps the
/// webview proxy's vocabulary without a second definition of the same shape.
pub type ProxiedStream = resonance_core::bytes::TrackBytes;

/// Fetch the track upstream and buffer it (capped). `range` must already have
/// passed [`extract_range`].
pub async fn fetch_stream(
    auth: &AuthConfig,
    req: &TrackHandle,
    range: Option<&str>,
) -> Result<ProxiedStream, StreamError> {
    fetch_stream_with_cap(auth, req, range, MAX_STREAM_BUFFER_BYTES).await
}

/// [`fetch_stream`] with an explicit cap, for the two callers whose bodies are
/// not one whole track: the webview proxy's own tests, and the native engine's
/// range fetcher ([`crate::subsonic_source`]), which asks for a byte window and
/// must not inherit "the whole response" as its memory bound.
pub(crate) async fn fetch_stream_with_cap(
    auth: &AuthConfig,
    req: &TrackHandle,
    range: Option<&str>,
    cap: usize,
) -> Result<ProxiedStream, StreamError> {
    // The core owns the fetching: it mints the credentialed URL, applies the
    // SSRF redirect policy, does the range request and buffers the body.
    // What stays here is the webview protocol around it — the `stream://`
    // URI's shape and the HTTP response this turns into.
    let bytes = resonance_core::bytes::fetch_track_bytes_with_format(
        auth,
        &req.id,
        req.max_bit_rate,
        req.transcode,
        req.transcode_format.as_str(),
        range,
        cap,
    )
    .await
    .map_err(StreamError::from)?;

    Ok(ProxiedStream {
        status: bytes.status,
        content_type: bytes.content_type,
        content_range: bytes.content_range,
        accept_ranges: bytes.accept_ranges,
        body: bytes.body,
    })
}

pub(crate) fn error_response(status: u16, message: &str) -> tauri::http::Response<Vec<u8>> {
    tauri::http::Response::builder()
        .status(status)
        .header("Content-Type", "text/plain")
        .body(message.as_bytes().to_vec())
        .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
}

/// Handle one `stream://` request: authenticate → parse → proxy → relay.
///
/// This is the whole protocol surface; it takes the auth result rather than an
/// `AppHandle` so it is unit-testable without a running Tauri app.
pub async fn handle_stream_request(
    auth: AppResult<AuthConfig>,
    uri: &str,
    range: Option<&str>,
) -> tauri::http::Response<Vec<u8>> {
    let auth = match auth {
        Ok(auth) => auth,
        Err(_) => return error_response(401, StreamError::Unauthenticated.message()),
    };
    let req = match parse_stream_target(uri) {
        Ok(req) => req,
        Err(e) => return error_response(e.status(), e.message()),
    };
    let range = extract_range(range);
    match fetch_stream(&auth, &req, range.as_deref()).await {
        Ok(stream) => relay_response(stream),
        Err(e) => error_response(e.status(), e.message()),
    }
}

fn relay_response(stream: ProxiedStream) -> tauri::http::Response<Vec<u8>> {
    let mut builder = tauri::http::Response::builder()
        .status(stream.status)
        .header("Content-Type", &stream.content_type)
        .header("Content-Length", stream.body.len().to_string())
        // Re-fetch on every seek rather than risk a webview caching a partial
        // (206) body as if it were whole.
        .header("Cache-Control", "no-store");
    if let Some(content_range) = &stream.content_range {
        builder = builder.header("Content-Range", content_range);
    }
    match &stream.accept_ranges {
        Some(v) => builder = builder.header("Accept-Ranges", v),
        None => builder = builder.header("Accept-Ranges", "bytes"),
    }
    builder
        .body(stream.body)
        .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
}

/// Native-path bridge body (kept free of `State` so it is unit-testable):
/// validate the credential-free URL, then mint a direct credentialed one from
/// `auth`. The host always comes from `AuthState`, never from the input.
pub fn mint_for(auth: &AuthConfig, stream_url: &str) -> AppResult<String> {
    let req =
        parse_stream_target(stream_url).map_err(|e| AppError::System(e.message().to_string()))?;
    Ok(crate::subsonic_client::mint_stream_url_with_format(
        auth,
        &req.id,
        req.max_bit_rate,
        req.transcode,
        req.transcode_format.as_str(),
    ))
}

/// Native-path bridge: re-mint a direct, credentialed URL for a `stream://`
/// URL. Only caller of a live credential outside the proxy itself — see module
/// docs. Ids and bitrate are re-validated, and the host comes from `AuthState`.
#[tauri::command]
pub fn mint_stream_url(stream_url: String, auth_state: State<'_, AuthState>) -> AppResult<String> {
    let auth = auth_state.get()?;
    mint_for(&auth, &stream_url)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::test_helpers::shared::test_auth;
    use crate::test_support::{auth_to, stub};

    // ------------------------------------------------------------------
    // stream:// parsing
    // ------------------------------------------------------------------

    #[test]
    fn parses_linux_and_windows_shapes() {
        assert_eq!(
            parse_stream_target("stream://localhost/tr-1?maxBitRate=320").unwrap(),
            TrackHandle {
                id: "tr-1".into(),
                max_bit_rate: 320,
                transcode: false,
                transcode_format: TranscodeFormat::Mp3,
            }
        );
        // Windows/Android form: Tauri maps stream:// onto http://stream.localhost/.
        assert_eq!(
            parse_stream_target("http://stream.localhost/tr-1?maxBitRate=320").unwrap(),
            TrackHandle {
                id: "tr-1".into(),
                max_bit_rate: 320,
                transcode: false,
                transcode_format: TranscodeFormat::Mp3,
            }
        );
        // Absent maxBitRate means original quality (0 → format=raw at mint time).
        assert_eq!(
            parse_stream_target("stream://localhost/tr-1").unwrap(),
            TrackHandle {
                id: "tr-1".into(),
                max_bit_rate: 0,
                transcode: false,
                transcode_format: TranscodeFormat::Mp3,
            }
        );
        // The playback fallback rides as a separate flag, with or without a cap.
        assert_eq!(
            parse_stream_target("stream://localhost/tr-1?transcode=1").unwrap(),
            TrackHandle {
                id: "tr-1".into(),
                max_bit_rate: 0,
                transcode: true,
                transcode_format: TranscodeFormat::Mp3,
            }
        );
        assert_eq!(
            parse_stream_target("stream://localhost/tr-1?maxBitRate=192&format=opus")
                .unwrap()
                .transcode_format,
            TranscodeFormat::Opus
        );
        assert!(
            parse_stream_target("stream://localhost/tr-1?maxBitRate=320&transcode=1")
                .unwrap()
                .transcode
        );
        // A malformed flag is false, not a rejection — it is an optimisation.
        assert!(
            !parse_stream_target("stream://localhost/tr-1?transcode=0")
                .unwrap()
                .transcode
        );
        // Percent-encoded id survives decoding (and is re-encoded once by mint).
        assert_eq!(
            parse_stream_target("stream://localhost/tr%2D1").unwrap().id,
            "tr-1"
        );
    }

    #[test]
    fn rejects_hostile_targets_without_touching_the_network() {
        let cases = [
            ("stream://localhost", StreamError::MissingId),
            ("stream://localhost/", StreamError::MissingId),
            ("stream://localhost/a/b", StreamError::InvalidTarget),
            ("stream://localhost/..%2Fx", StreamError::InvalidTarget),
            ("stream://localhost/tr-1/../x", StreamError::InvalidTarget),
            ("stream://localhost/a\\b", StreamError::InvalidTarget),
            ("stream://evil.example/tr-1", StreamError::InvalidTarget),
            ("file:///etc/passwd", StreamError::InvalidTarget),
            ("http://otherhost/tr-1", StreamError::InvalidTarget),
            (
                "stream://localhost/tr-1?maxBitRate=abc",
                StreamError::InvalidBitrate,
            ),
            (
                "stream://localhost/tr-1?maxBitRate=",
                StreamError::InvalidBitrate,
            ),
            (
                "stream://localhost/tr-1?maxBitRate=1e9",
                StreamError::InvalidBitrate,
            ),
            (
                "stream://localhost/tr-1?maxBitRate=999999999",
                StreamError::InvalidBitrate,
            ),
        ];
        for (uri, expected) in cases {
            assert_eq!(parse_stream_target(uri), Err(expected.clone()), "{uri}");
            assert_eq!(expected.status(), 400, "{uri}");
        }
    }

    #[tokio::test]
    async fn hostile_targets_answer_400() {
        for uri in [
            "stream://localhost",
            "stream://localhost/a/b",
            "stream://localhost/..%2Fx",
            "stream://evil.example/tr-1",
            "file:///etc/passwd",
            "stream://localhost/tr-1?maxBitRate=abc",
        ] {
            let resp = handle_stream_request(Ok(test_auth()), uri, None).await;
            assert_eq!(resp.status().as_u16(), 400, "{uri}");
            assert!(resp.body().is_empty() || resp.body().len() < 100, "{uri}");
        }
    }

    #[tokio::test]
    async fn unauthenticated_is_401_before_any_target_parsing() {
        let auth: AppResult<AuthConfig> = Err(AppError::Authentication("Not authenticated".into()));
        let resp = handle_stream_request(auth, "stream://localhost/tr-1", None).await;
        assert_eq!(resp.status().as_u16(), 401);

        let auth: AppResult<AuthConfig> = Err(AppError::Authentication("Not authenticated".into()));
        let resp = handle_stream_request(auth, "stream://evil.example/tr-1", None).await;
        assert_eq!(resp.status().as_u16(), 401);
    }

    // ------------------------------------------------------------------
    // Range header handling
    // ------------------------------------------------------------------

    #[test]
    fn accepts_single_byte_ranges() {
        assert_eq!(extract_range(Some("bytes=0-99")), Some("bytes=0-99".into()));
        assert_eq!(extract_range(Some("bytes=100-")), Some("bytes=100-".into()));
        assert_eq!(extract_range(Some("bytes=-500")), Some("bytes=-500".into()));
        assert_eq!(
            extract_range(Some("  bytes=0-1  ")),
            Some("bytes=0-1".into())
        );
    }

    #[test]
    fn rejects_malformed_and_multi_ranges() {
        for case in [
            None,
            Some("bytes=abc-def"),
            Some("bytes=1-2,3-4"),
            Some("bytes=1-2 3-4"),
            Some("bytes=-"),
            Some("junk"),
            Some("items=1-2"),
            Some("bytes=100-99"),
        ] {
            assert_eq!(extract_range(case), None, "{case:?}");
        }
    }

    // ------------------------------------------------------------------
    // Proxy behaviour (local stub server)
    // ------------------------------------------------------------------

    #[tokio::test]
    async fn relays_body_while_credentials_stay_upstream() {
        let srv = stub(
            "200 OK",
            &[("Content-Type", "audio/mpeg"), ("Accept-Ranges", "bytes")],
            b"SONGBYTES".to_vec(),
        )
        .await;

        let resp = handle_stream_request(
            Ok(auth_to(srv.addr)),
            "stream://localhost/tr-1?maxBitRate=320",
            None,
        )
        .await;

        assert_eq!(resp.status().as_u16(), 200);
        assert_eq!(resp.body().as_slice(), b"SONGBYTES");
        assert_eq!(resp.headers().get("Content-Type").unwrap(), "audio/mpeg");
        assert_eq!(resp.headers().get("Content-Length").unwrap(), "9");

        let head = srv.hits()[0].to_lowercase();
        assert!(head.starts_with("get /rest/stream?"), "head: {head}");
        assert!(head.contains("id=tr-1"), "head: {head}");
        assert!(head.contains("maxbitrate=320"), "head: {head}");
        assert!(!head.contains("format=raw"), "head: {head}");
        assert!(head.contains("u=test"), "head: {head}");
        assert!(head.contains("t=abc"), "head: {head}");
        assert!(head.contains("s=def"), "head: {head}");

        // The response back to the webview must be credential-free.
        let dump = format!("{:?}", resp.headers()) + &String::from_utf8_lossy(resp.body());
        for secret in ["u=test", "t=abc", "s=def"] {
            assert!(!dump.contains(secret), "leaked {secret} in response");
        }
    }

    #[tokio::test]
    async fn original_quality_mints_format_raw_upstream() {
        let srv = stub("200 OK", &[("Content-Type", "audio/mpeg")], vec![b'a'; 8]).await;
        let resp =
            handle_stream_request(Ok(auth_to(srv.addr)), "stream://localhost/tr-1", None).await;
        assert_eq!(resp.status().as_u16(), 200);

        let head = srv.hits()[0].to_lowercase();
        assert!(head.contains("format=raw"), "head: {head}");
        assert!(!head.contains("maxbitrate"), "head: {head}");
    }

    #[tokio::test]
    async fn forwards_range_and_relays_206() {
        let srv = stub(
            "206 Partial Content",
            &[
                ("Content-Type", "audio/mpeg"),
                ("Content-Range", "bytes 100-199/1000"),
                ("Accept-Ranges", "bytes"),
            ],
            vec![b'x'; 100],
        )
        .await;

        let resp = handle_stream_request(
            Ok(auth_to(srv.addr)),
            "stream://localhost/tr-1",
            Some("bytes=100-199"),
        )
        .await;

        assert_eq!(resp.status().as_u16(), 206);
        assert_eq!(
            resp.headers().get("Content-Range").unwrap(),
            "bytes 100-199/1000"
        );
        assert_eq!(resp.headers().get("Content-Length").unwrap(), "100");
        assert_eq!(resp.body().len(), 100);
        assert!(
            srv.hits()[0]
                .to_lowercase()
                .contains("range: bytes=100-199"),
            "head: {}",
            srv.hits()[0]
        );
    }

    #[tokio::test]
    async fn malformed_range_is_dropped_not_forwarded() {
        let srv = stub("200 OK", &[("Content-Type", "audio/mpeg")], vec![b'x'; 10]).await;
        let resp = handle_stream_request(
            Ok(auth_to(srv.addr)),
            "stream://localhost/tr-1",
            Some("bytes=abc-xyz"),
        )
        .await;
        assert_eq!(resp.status().as_u16(), 200);
        assert!(
            !srv.hits()[0].to_lowercase().contains("\r\nrange:"),
            "head: {}",
            srv.hits()[0]
        );
    }

    #[tokio::test]
    async fn upstream_statuses_are_relayed() {
        let missing = stub(
            "404 Not Found",
            &[("Content-Type", "text/plain")],
            b"nope".to_vec(),
        )
        .await;
        let resp =
            handle_stream_request(Ok(auth_to(missing.addr)), "stream://localhost/nope", None).await;
        assert_eq!(resp.status().as_u16(), 404);

        let denied = stub(
            "401 Unauthorized",
            &[("Content-Type", "text/plain")],
            b"denied".to_vec(),
        )
        .await;
        let resp =
            handle_stream_request(Ok(auth_to(denied.addr)), "stream://localhost/tr-1", None).await;
        assert_eq!(resp.status().as_u16(), 401);
    }

    #[tokio::test]
    async fn unreachable_server_maps_to_503_not_404() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener); // nothing listens here now

        let resp = handle_stream_request(Ok(auth_to(addr)), "stream://localhost/tr-1", None).await;
        // **Not 404.** A server that is gone and a track that is gone are
        // different failures: the first should hold the listener's queue, the
        // second should skip the track. Answering 404 for both made an outage
        // lose the queue.
        assert_eq!(resp.status().as_u16(), 503);
    }

    #[tokio::test]
    async fn body_over_the_buffer_cap_is_refused() {
        let srv = stub(
            "200 OK",
            &[("Content-Type", "audio/mpeg")],
            vec![b'x'; 4096],
        )
        .await;
        let auth = auth_to(srv.addr);
        let req = TrackHandle::new("tr-1", 0, false).expect("a track");
        let err = fetch_stream_with_cap(&auth, &req, None, 1024)
            .await
            .unwrap_err();
        assert_eq!(err, StreamError::TooLarge);
        assert_eq!(err.status(), 502);
    }

    // ------------------------------------------------------------------
    // Native mint (the one credentialed hand-off)
    // ------------------------------------------------------------------

    #[test]
    fn native_mint_revalidates_and_applies_the_format_policy() {
        let capped = mint_for(&test_auth(), "stream://localhost/tr-1?maxBitRate=320").unwrap();
        assert!(capped.contains("/rest/stream?"), "{capped}");
        assert!(capped.contains("id=tr-1"), "{capped}");
        assert!(capped.contains("maxBitRate=320"), "{capped}");
        assert!(!capped.contains("format=raw"), "{capped}");
        assert!(
            capped.contains("u=test") && capped.contains("t=abc"),
            "{capped}"
        );

        let original = mint_for(&test_auth(), "stream://localhost/tr-1").unwrap();
        assert!(original.contains("format=raw"), "{original}");
        assert!(!original.contains("maxBitRate"), "{original}");

        assert!(mint_for(&test_auth(), "stream://evil.example/tr-1").is_err());
        assert!(mint_for(&test_auth(), "stream://localhost/../../etc").is_err());
        assert!(mint_for(&test_auth(), "stream://localhost/tr-1?maxBitRate=x").is_err());
    }
}
