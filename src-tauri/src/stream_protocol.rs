//! Credential-free `stream://` playback protocol + SSRF-hardened remote images.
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
//!
//! ## Remote artist images
//!
//! `cover://localhost/remote?url=…` proxies `artistImageUrl` values that point
//! at third-party hosts (Last.fm etc.). Because the URL is attacker-influenceable
//! server data, every hop passes SSRF validation: http/https only, host either
//! the Navidrome host (trusted, LAN deployments) or resolving exclusively to
//! public IPs ([`is_public_ip`]), re-validated after each redirect.

use crate::auth::AuthState;
use crate::error::{AppError, AppResult};
use crate::subsonic_client::AuthConfig;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::State;

/// Hard cap on one buffered stream response (bytes). Over-cap → 502.
/// 64 MB comfortably exceeds any single track while bounding memory abuse.
///
/// `pub(crate)` because the native engine's range fetcher
/// ([`crate::subsonic_source`], 19f-b) shares it: the same cap bounds the same
/// body, and a server that ignores `Range` hands that fetcher a whole track too.
pub(crate) const MAX_STREAM_BUFFER_BYTES: usize = 64 * 1024 * 1024;
/// Track ids mirror `cover_cache::safe_cover_path` rules (CWE-22 defence).
const MAX_STREAM_ID_LEN: usize = 128;
/// Whole-request timeout for the proxied fetch (large files on slow links).
const STREAM_FETCH_TIMEOUT: Duration = Duration::from_secs(120);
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
    /// Upstream fetch failed or answered non-success (404).
    NotFound,
    /// Buffered body exceeded [`MAX_STREAM_BUFFER_BYTES`] (502).
    TooLarge,
}

impl StreamError {
    pub fn status(&self) -> u16 {
        match self {
            StreamError::MissingId | StreamError::InvalidTarget | StreamError::InvalidBitrate => {
                400
            }
            StreamError::Unauthenticated | StreamError::UpstreamUnauthorized => 401,
            StreamError::NotFound => 404,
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
            StreamError::NotFound => "track not available",
            StreamError::TooLarge => "stream exceeds proxy buffer cap",
        }
    }
}

/// Same shape rules as `cover_cache::safe_cover_path`, applied to the decoded id.
fn valid_track_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_STREAM_ID_LEN
        && !id.contains('/')
        && !id.contains('\\')
        && !id.contains("..")
        && !id.contains('\0')
}

/// Parse and validate a `stream://` URI.
///
/// Accepted shapes (both map to the same handler on every platform):
/// * `stream://localhost/<id>?maxBitRate=N` — Linux/macOS form.
/// * `http(s)://stream.localhost/<id>?maxBitRate=N` — Windows/Android form.
///
/// Anything else — other hosts, other schemes, multi-segment paths, traversal
/// ids, non-numeric `maxBitRate` — is rejected before any network I/O.
pub fn parse_stream_target(uri: &str) -> Result<StreamRequest, StreamError> {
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
    if !valid_track_id(&id) {
        return Err(StreamError::InvalidTarget);
    }

    Ok(StreamRequest {
        id,
        max_bit_rate: parse_max_bit_rate(parsed.query())?,
        transcode: parse_transcode_flag(parsed.query()),
    })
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
fn stream_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        #[allow(clippy::expect_used)]
        let client = reqwest::Client::builder()
            .timeout(STREAM_FETCH_TIMEOUT)
            .connect_timeout(Duration::from_secs(10))
            // SSRF hardening: a malicious/misconfigured server must not 302 us
            // into an internal network — same host only, max 3 hops.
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

/// A fully buffered upstream response, ready to relay.
#[derive(Debug)]
pub struct ProxiedStream {
    pub status: u16,
    pub content_type: String,
    pub content_range: Option<String>,
    pub accept_ranges: Option<String>,
    pub body: Vec<u8>,
}

/// Fetch the track upstream and buffer it (capped). `range` must already have
/// passed [`extract_range`].
pub async fn fetch_stream(
    auth: &AuthConfig,
    req: &StreamRequest,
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
    req: &StreamRequest,
    range: Option<&str>,
    cap: usize,
) -> Result<ProxiedStream, StreamError> {
    // Credentialed URL exists only as a local binding — never logged, never
    // returned to the webview.
    let url = crate::subsonic_client::mint_stream_url_with(
        auth,
        &req.id,
        req.max_bit_rate,
        req.transcode,
    );
    let mut upstream = stream_client().get(&url);
    if let Some(range) = range {
        upstream = upstream.header(reqwest::header::RANGE, range);
    }
    let mut res = upstream.send().await.map_err(|_| StreamError::NotFound)?;
    let status = res.status().as_u16();
    if status == 401 || status == 403 {
        return Err(StreamError::UpstreamUnauthorized);
    }
    if !(200..300).contains(&status) {
        return Err(StreamError::NotFound);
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

    // shortcut: whole body buffered because Tauri's custom-scheme responder
    // takes a complete body (module header). Accepted for the fallback path;
    // the product path is the native engine's range fetcher. Upgrade = a
    // loopback HTTP server.
    let mut body: Vec<u8> = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| StreamError::NotFound)? {
        if body.len().saturating_add(chunk.len()) > cap {
            return Err(StreamError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }

    Ok(ProxiedStream {
        status,
        content_type,
        content_range,
        accept_ranges,
        body,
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

fn error_response(status: u16, message: &str) -> tauri::http::Response<Vec<u8>> {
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
    Ok(crate::subsonic_client::mint_stream_url_with(
        auth,
        &req.id,
        req.max_bit_rate,
        req.transcode,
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

// ---------------------------------------------------------------------------
// Remote artist images (SSRF-hardened)
// ---------------------------------------------------------------------------

/// Cap on one remote artist image (bytes).
const MAX_REMOTE_IMAGE_BYTES: usize = 4 * 1024 * 1024;
/// How long a fetched artist image stays hot in memory.
const REMOTE_IMAGE_TTL: Duration = Duration::from_secs(15 * 60);
/// Max resident cache entries (each ≤ [`MAX_REMOTE_IMAGE_BYTES`]).
const MAX_REMOTE_IMAGE_ENTRIES: usize = 16;
/// Max redirects followed, each hop re-validated.
const MAX_REMOTE_IMAGE_REDIRECTS: usize = 3;

/// Why a remote image fetch was refused. All map to 404 (frontend falls back
/// to letter/cover art) except [`RemoteImageError::InvalidUrl`] → 400.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteImageError {
    MissingUrl,
    InvalidUrl,
    Blocked,
    Dns,
    Fetch,
    NotImage,
    TooLarge,
}

impl RemoteImageError {
    pub fn status(&self) -> u16 {
        match self {
            RemoteImageError::MissingUrl => 400,
            _ => 404,
        }
    }

    pub fn message(&self) -> &'static str {
        match self {
            RemoteImageError::MissingUrl => "missing url",
            RemoteImageError::InvalidUrl => "invalid image url",
            RemoteImageError::Blocked => "image host blocked",
            RemoteImageError::Dns => "image host not resolvable",
            RemoteImageError::Fetch => "image fetch failed",
            RemoteImageError::NotImage => "not an image",
            RemoteImageError::TooLarge => "image too large",
        }
    }
}

/// Is this IP safe to fetch a third-party image from?
///
/// Hand-rolled (std's `is_*global` is still unstable) over the RFC special
/// ranges: loopback, private/ULA, link-local, CGNAT, documentation/benchmark,
/// unspecified, multicast, broadcast and reserved space.
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _d] = v4.octets();
            // 0.0.0.0/8, 10/8, 100.64/10, 127/8, 169.254/16, 172.16/12,
            // 192.0.0/24, 192.0.2/24, 192.168/16, 198.18/15, 198.51.100/24,
            // 203.0.113/24, 224/4 (multicast), 240/4 (reserved) + broadcast.
            let special = a == 0
                || a == 10
                || (a == 100 && (64..128).contains(&b))
                || a == 127
                || (a == 169 && b == 254)
                || (a == 172 && (16..32).contains(&b))
                || (a == 192 && b == 0 && (c == 0 || c == 2))
                || (a == 192 && b == 168)
                || (a == 198 && (b == 18 || b == 19))
                || (a == 198 && b == 51 && c == 100)
                || (a == 203 && b == 0 && c == 113)
                || a >= 224;
            !special
        }
        IpAddr::V6(v6) => {
            let seg = v6.segments();
            // IPv4-mapped ::ffff:a.b.c.d — judge the embedded v4 address.
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_ip(IpAddr::V4(v4));
            }
            // ::/96 (IPv4-compatible, deprecated) and ::1/128 — never public.
            if seg[0] == 0 && seg[1] == 0 && seg[2] == 0 && seg[3] == 0 && seg[4] == 0 {
                return false;
            }
            let special = v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (seg[0] & 0xffc0) == 0xfe80 // fe80::/10 link-local
                || (seg[0] & 0xfe00) == 0xfc00 // fc00::/7 unique-local
                || (seg[0] & 0xffc0) == 0xfec0 // fec0::/10 deprecated site-local
                || (seg[0] == 0x2001 && seg[1] == 0xdb8) // 2001:db8::/32 documentation
                || (seg[0] == 0x3fff && (seg[1] & 0xf000) == 0); // 3fff::/20 documentation
            !special
        }
    }
}

/// Validate one remote image URL. Returns the URL unchanged when safe.
///
/// `trusted_host` is the Navidrome server's host: LAN deployments legitimately
/// serve `artistImageUrl` from it, and the user already sends credentials
/// there, so it bypasses the public-IP rule (everything else must resolve
/// exclusively to public IPs).
async fn validate_remote_image_url(
    url: &str,
    trusted_host: Option<&str>,
) -> Result<String, RemoteImageError> {
    let uri: tauri::http::Uri = url.parse().map_err(|_| RemoteImageError::InvalidUrl)?;
    let scheme = uri.scheme_str().unwrap_or("");
    if scheme != "http" && scheme != "https" {
        return Err(RemoteImageError::InvalidUrl);
    }
    let raw_host = uri.host().ok_or(RemoteImageError::InvalidUrl)?;
    // Uri keeps IPv6 literals bracketed ("[::1]").
    let host = raw_host.trim_start_matches('[').trim_end_matches(']');
    if host.is_empty() {
        return Err(RemoteImageError::InvalidUrl);
    }

    if trusted_host.is_some_and(|t| t.eq_ignore_ascii_case(host)) {
        return Ok(url.to_string());
    }

    let port = uri
        .port_u16()
        .unwrap_or(if scheme == "https" { 443 } else { 80 });

    if let Ok(ip) = host.parse::<IpAddr>() {
        return if is_public_ip(ip) {
            Ok(url.to_string())
        } else {
            Err(RemoteImageError::Blocked)
        };
    }

    // Hostname: resolve first, require every answer to be public. No IP
    // pinning afterwards — a rebinding window between this check and the
    // connect remains (documented residual risk in SECURITY.md).
    let addrs = tokio::net::lookup_host((host, port))
        .await
        .map_err(|_| RemoteImageError::Dns)?;
    let mut any = false;
    for addr in addrs {
        any = true;
        if !is_public_ip(addr.ip()) {
            return Err(RemoteImageError::Blocked);
        }
    }
    if !any {
        return Err(RemoteImageError::Dns);
    }
    Ok(url.to_string())
}

/// Resolve a `Location` header against the current URL. Absolute http(s) and
/// root-relative targets are supported; anything else is refused (the fetch
/// then fails closed).
fn resolve_location(current: &str, location: &str) -> Result<String, RemoteImageError> {
    let location = location.trim();
    if location.starts_with("http://") || location.starts_with("https://") {
        return Ok(location.to_string());
    }
    let base: tauri::http::Uri = current.parse().map_err(|_| RemoteImageError::InvalidUrl)?;
    if let Some(rest) = location.strip_prefix('/') {
        let scheme = base.scheme_str().unwrap_or("http");
        let host = base.host().ok_or(RemoteImageError::InvalidUrl)?;
        let port = match base.port_u16() {
            Some(p) => format!(":{p}"),
            None => String::new(),
        };
        return Ok(format!("{scheme}://{host}{port}/{rest}"));
    }
    Err(RemoteImageError::InvalidUrl)
}

/// Client that never follows redirects — this module follows them manually so
/// every hop is re-validated (a redirector must not smuggle us to 169.254.0.0/16).
fn remote_image_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        #[allow(clippy::expect_used)]
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .connect_timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("failed to build remote image HTTP client");
        client
    })
}

/// Strict magic-byte sniff — unlike `cover_cache::sniff_image_mime` it returns
/// `None` for unknown bytes instead of defaulting to JPEG (which would let a
/// lying server cache HTML as an image).
fn sniff_image_strict(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("image/png")
    } else if bytes.starts_with(b"RIFF") && bytes.len() >= 12 && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else {
        None
    }
}

/// Fetch a remote image, validating every hop, with a byte cap.
async fn fetch_remote_image(
    start_url: &str,
    trusted_host: Option<&str>,
    cap: usize,
) -> Result<(Vec<u8>, String), RemoteImageError> {
    let mut current = validate_remote_image_url(start_url, trusted_host).await?;
    for _ in 0..=MAX_REMOTE_IMAGE_REDIRECTS {
        let res = remote_image_client()
            .get(&current)
            .send()
            .await
            .map_err(|_| RemoteImageError::Fetch)?;
        let status = res.status();
        if status.is_redirection() {
            let location = res
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or(RemoteImageError::Fetch)?;
            current = resolve_location(&current, location)?;
            current = validate_remote_image_url(&current, trusted_host).await?;
            continue;
        }
        if !status.is_success() {
            return Err(RemoteImageError::Fetch);
        }
        let header_mime = res
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(';').next())
            .map(|v| v.trim().to_string())
            .filter(|v| v.starts_with("image/"));

        let mut res = res;
        let mut body: Vec<u8> = Vec::new();
        while let Some(chunk) = res.chunk().await.map_err(|_| RemoteImageError::Fetch)? {
            if body.len().saturating_add(chunk.len()) > cap {
                return Err(RemoteImageError::TooLarge);
            }
            body.extend_from_slice(&chunk);
        }
        if body.is_empty() {
            return Err(RemoteImageError::Fetch);
        }
        let mime = match header_mime {
            Some(m) => m,
            None => sniff_image_strict(&body)
                .ok_or(RemoteImageError::NotImage)?
                .to_string(),
        };
        return Ok((body, mime));
    }
    Err(RemoteImageError::Fetch)
}

struct RemoteEntry {
    bytes: Vec<u8>,
    mime: String,
    stored: Instant,
}

/// Small in-memory TTL cache for proxied remote artist images.
pub struct RemoteImageCache {
    entries: Mutex<HashMap<String, RemoteEntry>>,
}

#[allow(clippy::new_without_default)]
impl RemoteImageCache {
    pub fn new() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
        }
    }

    /// Hit test with an injectable clock (TTL is asserted in tests without
    /// sleeping 15 minutes).
    fn get_at(&self, url: &str, now: Instant) -> Option<(Vec<u8>, String)> {
        let mut map = self.entries.lock().ok()?;
        match map.get(url) {
            Some(entry) if now.duration_since(entry.stored) < REMOTE_IMAGE_TTL => {
                Some((entry.bytes.clone(), entry.mime.clone()))
            }
            Some(_) => {
                map.remove(url);
                None
            }
            None => None,
        }
    }

    fn insert_at(&self, url: &str, bytes: Vec<u8>, mime: String, now: Instant) {
        let Ok(mut map) = self.entries.lock() else {
            return;
        };
        if map.len() >= MAX_REMOTE_IMAGE_ENTRIES && !map.contains_key(url) {
            map.retain(|_, e| now.duration_since(e.stored) < REMOTE_IMAGE_TTL);
            if map.len() >= MAX_REMOTE_IMAGE_ENTRIES {
                // No clock granularity worth computing: drop everything rather
                // than grow past the cap.
                map.clear();
            }
        }
        map.insert(
            url.to_string(),
            RemoteEntry {
                bytes,
                mime,
                stored: now,
            },
        );
    }

    /// Validate → cache → fetch. `trusted_host` is the Navidrome host (see
    /// [`validate_remote_image_url`]).
    pub async fn get_or_fetch(
        &self,
        url: &str,
        trusted_host: Option<&str>,
    ) -> Result<(Vec<u8>, String), RemoteImageError> {
        if let Some(hit) = self.get_at(url, Instant::now()) {
            return Ok(hit);
        }
        let (bytes, mime) = fetch_remote_image(url, trusted_host, MAX_REMOTE_IMAGE_BYTES).await?;
        self.insert_at(url, bytes.clone(), mime.clone(), Instant::now());
        Ok((bytes, mime))
    }
}

/// Answer the `cover://localhost/remote?url=…` branch of the cover protocol.
///
/// Failures answer 404/400 so the frontend can fall back to letter art — the
/// artist page is never blocked on a third-party image host.
pub async fn remote_image_response(
    cache: &RemoteImageCache,
    auth: AppResult<AuthConfig>,
    raw_url: Option<&str>,
) -> tauri::http::Response<Vec<u8>> {
    let Some(raw_url) = raw_url.filter(|u| !u.is_empty()) else {
        return error_response(400, RemoteImageError::MissingUrl.message());
    };
    let auth = match auth {
        Ok(auth) => auth,
        Err(_) => return error_response(401, "not authenticated"),
    };
    let trusted_host = auth
        .server_url
        .parse::<tauri::http::Uri>()
        .ok()
        .and_then(|u| u.host().map(|h| h.to_string()));

    match cache.get_or_fetch(raw_url, trusted_host.as_deref()).await {
        Ok((bytes, mime)) => tauri::http::Response::builder()
            .status(200)
            .header("Content-Type", mime)
            .header("Cache-Control", "private, max-age=86400")
            .body(bytes)
            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new())),
        Err(e) => error_response(e.status(), e.message()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::test_helpers::shared::test_auth;
    use std::net::SocketAddr;
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    // ------------------------------------------------------------------
    // Minimal local HTTP stub: records raw request heads, sends one canned
    // response per connection. No external test deps in this crate.
    // ------------------------------------------------------------------

    struct StubServer {
        addr: SocketAddr,
        hits: Arc<Mutex<Vec<String>>>,
    }

    impl StubServer {
        fn url(&self, path: &str) -> String {
            format!("http://{}{}", self.addr, path)
        }

        fn hits(&self) -> Vec<String> {
            self.hits.lock().unwrap().clone()
        }
    }

    async fn stub(status_line: &str, headers: &[(&str, &str)], body: Vec<u8>) -> StubServer {
        let status_line = status_line.to_string();
        let headers: Vec<(String, String)> = headers
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(Mutex::new(Vec::new()));
        let hits_task = hits.clone();

        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let hits = hits_task.clone();
                let headers = headers.clone();
                let body = body.clone();
                let status_line = status_line.clone();
                tokio::spawn(async move {
                    let mut head = Vec::new();
                    let mut tmp = [0u8; 1024];
                    while head.len() < 64 * 1024 {
                        match sock.read(&mut tmp).await {
                            Ok(0) => break,
                            Ok(n) => {
                                head.extend_from_slice(&tmp[..n]);
                                if head.windows(4).any(|w| w == b"\r\n\r\n") {
                                    break;
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    hits.lock()
                        .unwrap()
                        .push(String::from_utf8_lossy(&head).to_string());

                    let mut resp = format!("HTTP/1.1 {status_line}\r\n");
                    for (k, v) in &headers {
                        resp.push_str(&format!("{k}: {v}\r\n"));
                    }
                    resp.push_str(&format!(
                        "Content-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    ));
                    let _ = sock.write_all(resp.as_bytes()).await;
                    let _ = sock.write_all(&body).await;
                });
            }
        });

        StubServer { addr, hits }
    }

    fn auth_to(addr: SocketAddr) -> AuthConfig {
        let mut auth = test_auth();
        auth.server_url = format!("http://{addr}");
        auth
    }

    // ------------------------------------------------------------------
    // stream:// parsing
    // ------------------------------------------------------------------

    #[test]
    fn parses_linux_and_windows_shapes() {
        assert_eq!(
            parse_stream_target("stream://localhost/tr-1?maxBitRate=320").unwrap(),
            StreamRequest {
                id: "tr-1".into(),
                max_bit_rate: 320,
                transcode: false
            }
        );
        // Windows/Android form: Tauri maps stream:// onto http://stream.localhost/.
        assert_eq!(
            parse_stream_target("http://stream.localhost/tr-1?maxBitRate=320").unwrap(),
            StreamRequest {
                id: "tr-1".into(),
                max_bit_rate: 320,
                transcode: false
            }
        );
        // Absent maxBitRate means original quality (0 → format=raw at mint time).
        assert_eq!(
            parse_stream_target("stream://localhost/tr-1").unwrap(),
            StreamRequest {
                id: "tr-1".into(),
                max_bit_rate: 0,
                transcode: false
            }
        );
        // The playback fallback rides as a separate flag, with or without a cap.
        assert_eq!(
            parse_stream_target("stream://localhost/tr-1?transcode=1").unwrap(),
            StreamRequest {
                id: "tr-1".into(),
                max_bit_rate: 0,
                transcode: true
            }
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
    async fn unreachable_server_maps_to_404() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener); // nothing listens here now

        let resp = handle_stream_request(Ok(auth_to(addr)), "stream://localhost/tr-1", None).await;
        assert_eq!(resp.status().as_u16(), 404);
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
        let req = StreamRequest {
            id: "tr-1".into(),
            max_bit_rate: 0,
            transcode: false,
        };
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

    // ------------------------------------------------------------------
    // SSRF validation + remote image cache
    // ------------------------------------------------------------------

    #[test]
    fn public_ip_matrix() {
        for ip in [
            "8.8.8.8",
            "1.1.1.1",
            "93.184.216.34",
            "172.32.0.1",
            "100.128.0.1",
            "2606:4700:4700::1111",
            "2a00:1450:4001:80f::200e",
        ] {
            assert!(is_public_ip(ip.parse().unwrap()), "{ip} should be public");
        }
        for ip in [
            "127.0.0.1",
            "0.0.0.0",
            "10.0.0.1",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "100.127.255.255",
            "192.0.2.1",
            "198.51.100.1",
            "203.0.113.1",
            "224.0.0.1",
            "255.255.255.255",
            "::1",
            "::",
            "fe80::1",
            "fc00::1",
            "fd12:3456::1",
            "fec0::1",
            "2001:db8::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::ffff:192.168.0.1",
        ] {
            assert!(!is_public_ip(ip.parse().unwrap()), "{ip} should be blocked");
        }
    }

    #[tokio::test]
    async fn rejects_non_http_schemes() {
        for url in [
            "file:///etc/passwd",
            "ftp://example.com/x.png",
            "javascript:alert(1)",
            "data:image/png;base64,AAAA",
        ] {
            assert_eq!(
                validate_remote_image_url(url, None).await,
                Err(RemoteImageError::InvalidUrl),
                "{url}"
            );
        }
        assert_eq!(
            validate_remote_image_url("http:///nohost.png", None).await,
            Err(RemoteImageError::InvalidUrl)
        );
    }

    #[tokio::test]
    async fn rejects_loopback_private_and_link_local_targets() {
        for url in [
            "http://127.0.0.1/a.png",
            "http://10.0.0.5/a.png",
            "http://192.168.1.10/a.png",
            "http://169.254.169.254/latest/meta-data/",
            "http://100.64.0.1/a.png",
            "http://[::1]/a.png",
            "http://[fe80::1]/a.png",
            "http://localhost/a.png",
        ] {
            let err = validate_remote_image_url(url, None).await.unwrap_err();
            assert!(
                matches!(err, RemoteImageError::Blocked | RemoteImageError::Dns),
                "{url} → {err:?}"
            );
        }
    }

    #[tokio::test]
    async fn trusted_host_bypasses_the_public_ip_rule() {
        // LAN Navidrome legitimately serves artistImageUrl off its own host.
        assert!(
            validate_remote_image_url("http://navidrome.lan/art.jpg", Some("navidrome.lan"))
                .await
                .is_ok()
        );
        assert!(
            validate_remote_image_url("http://127.0.0.1/art.jpg", Some("127.0.0.1"))
                .await
                .is_ok()
        );
        // …but the bypass is exact-host: other hosts still get checked.
        assert!(
            validate_remote_image_url("http://10.0.0.5/art.jpg", Some("navidrome.lan"))
                .await
                .is_err()
        );
    }

    #[test]
    fn remote_image_cache_hits_expires_and_caps() {
        let cache = RemoteImageCache::new();
        let now = Instant::now();
        cache.insert_at("http://x/a.png", vec![1, 2, 3], "image/png".into(), now);

        assert_eq!(
            cache.get_at("http://x/a.png", now),
            Some((vec![1, 2, 3], "image/png".to_string()))
        );
        // Entry dies after the TTL (clock injected — no sleeping in tests).
        assert_eq!(
            cache.get_at(
                "http://x/a.png",
                now + REMOTE_IMAGE_TTL + Duration::from_secs(1)
            ),
            None
        );

        for i in 0..(MAX_REMOTE_IMAGE_ENTRIES + 5) {
            cache.insert_at(&format!("http://x/{i}"), vec![0], "image/png".into(), now);
        }
        assert!(
            cache.entries.lock().unwrap().len() <= MAX_REMOTE_IMAGE_ENTRIES,
            "cache must stay capped"
        );
    }

    #[tokio::test]
    async fn fetches_via_trusted_host_then_serves_from_cache() {
        let png = [0x89u8, b'P', b'N', b'G', 1, 2, 3];
        let srv = stub("200 OK", &[("Content-Type", "image/png")], png.to_vec()).await;
        let cache = RemoteImageCache::new();
        let url = srv.url("/art.png");

        let (bytes, mime) = cache.get_or_fetch(&url, Some("127.0.0.1")).await.unwrap();
        assert_eq!(bytes, png.to_vec());
        assert_eq!(mime, "image/png");

        let again = cache.get_or_fetch(&url, Some("127.0.0.1")).await.unwrap();
        assert_eq!(again.0, png.to_vec());
        assert_eq!(srv.hits().len(), 1, "second call must be a cache hit");
    }

    #[tokio::test]
    async fn sniffed_png_is_accepted_when_server_sends_no_image_content_type() {
        let png = [0x89u8, b'P', b'N', b'G'];
        let srv = stub("200 OK", &[], png.to_vec()).await;
        let cache = RemoteImageCache::new();
        let (bytes, mime) = cache
            .get_or_fetch(&srv.url("/art.png"), Some("127.0.0.1"))
            .await
            .unwrap();
        assert_eq!(bytes, png.to_vec());
        assert_eq!(mime, "image/png");
    }

    #[tokio::test]
    async fn html_disguised_as_an_image_is_refused() {
        let srv = stub(
            "200 OK",
            &[("Content-Type", "text/html")],
            b"<html>login page</html>".to_vec(),
        )
        .await;
        let cache = RemoteImageCache::new();
        let err = cache
            .get_or_fetch(&srv.url("/art.png"), Some("127.0.0.1"))
            .await
            .unwrap_err();
        assert_eq!(err, RemoteImageError::NotImage);
    }

    #[tokio::test]
    async fn redirect_to_an_internal_host_is_blocked_after_revalidation() {
        let srv = stub(
            "302 Found",
            &[("Location", "http://169.254.169.254/latest/meta-data/")],
            Vec::new(),
        )
        .await;
        let cache = RemoteImageCache::new();

        let err = cache
            .get_or_fetch(&srv.url("/art.png"), Some("127.0.0.1"))
            .await
            .unwrap_err();

        assert_eq!(err, RemoteImageError::Blocked);
        assert_eq!(srv.hits().len(), 1, "must not fetch the redirect target");
    }

    #[tokio::test]
    async fn same_host_redirect_is_followed() {
        let final_srv = stub(
            "200 OK",
            &[("Content-Type", "image/gif")],
            b"GIF89aAB".to_vec(),
        )
        .await;
        let location = final_srv.url("/real.gif");
        let start = stub("302 Found", &[("Location", location.as_str())], Vec::new()).await;
        let cache = RemoteImageCache::new();

        let (bytes, mime) = cache
            .get_or_fetch(&start.url("/art.gif"), Some("127.0.0.1"))
            .await
            .unwrap();

        assert_eq!(mime, "image/gif");
        assert_eq!(bytes, b"GIF89aAB".to_vec());
        assert_eq!(start.hits().len(), 1);
        assert_eq!(final_srv.hits().len(), 1);
    }

    #[tokio::test]
    async fn remote_image_response_statuses() {
        let cache = RemoteImageCache::new();

        // Missing url → 400.
        let resp = remote_image_response(&cache, Ok(test_auth()), None).await;
        assert_eq!(resp.status().as_u16(), 400);

        // Unauthenticated → 401 (before any fetch).
        let auth: AppResult<AuthConfig> = Err(AppError::Authentication("x".into()));
        let resp = remote_image_response(&cache, auth, Some("http://example.com/a.png")).await;
        assert_eq!(resp.status().as_u16(), 401);

        // Success → 200 with the image bytes (trusted host derived from auth).
        let png = [0x89u8, b'P', b'N', b'G'];
        let srv = stub("200 OK", &[("Content-Type", "image/png")], png.to_vec()).await;
        let auth = auth_to(srv.addr);
        let resp = remote_image_response(&cache, Ok(auth), Some(&srv.url("/a.png"))).await;
        assert_eq!(resp.status().as_u16(), 200);
        assert_eq!(resp.headers().get("Content-Type").unwrap(), "image/png");
        assert_eq!(resp.body().as_slice(), &png);

        // Blocked host → 404 so the page falls back to letter art.
        let resp =
            remote_image_response(&cache, Ok(test_auth()), Some("http://127.0.0.1:1/x.png")).await;
        assert_eq!(resp.status().as_u16(), 404);
    }
}
