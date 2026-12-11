//! SSRF-hardened proxy for remote artist images.
//!
//! `cover://localhost/remote?url=…` proxies `artistImageUrl` values that point
//! at third-party hosts (Last.fm etc.). Because the URL is attacker-influenceable
//! server data, every hop passes SSRF validation: http/https only, host either
//! the Navidrome host (trusted, LAN deployments) or resolving exclusively to
//! public IPs ([`is_public_ip`]), re-validated after each redirect.
//!
//! The `stream://` adapter lives next door in [`crate::stream_protocol`].

use crate::error::AppResult;
use crate::stream_protocol::error_response;
use crate::subsonic_client::AuthConfig;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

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
            None => resonance_core::cover_cache::sniff_image_mime(&body)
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
    use crate::error::AppError;
    use crate::test_helpers::shared::test_auth;
    use crate::test_support::{auth_to, stub};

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
