use md5::{Digest, Md5};
use reqwest::Client;
use resonance_domain::{
    AppError, AppResult, DetectedCapabilities, ErrorCode, SeekCapability, StreamQualityMode,
};
use serde_json::Value;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Semaphore;
use url::Url;

const STREAM_SLOTS_PER_HOST: usize = 2;
const MAX_REDIRECT_HOPS: usize = 3;
const MAX_TRACKED_HOSTS: usize = 64;

/// Credentials kept in memory only for the active session; persisted solely by
/// Apple Keychain / Android Keystore in the native shell.
#[derive(Clone)]
pub struct AuthCredentials {
    pub server_url: String,
    pub username: String,
    pub token_hex: String,
    pub salt: String,
    /// One-time per-server acknowledgement allowing cleartext HTTP on loopback/LAN only.
    pub allow_insecure: bool,
    /// Require HTTPS for public hosts (default true). Cleartext public HTTP is only
    /// allowed when this is off and `allow_insecure` is acknowledged.
    pub require_https: bool,
}

impl AuthCredentials {
    pub fn from_password(
        server_url: String,
        username: String,
        password: &str,
        salt: String,
    ) -> Self {
        Self::from_password_with_insecure_policy(server_url, username, password, salt, false)
    }

    pub fn from_password_with_insecure_policy(
        server_url: String,
        username: String,
        password: &str,
        salt: String,
        allow_insecure: bool,
    ) -> Self {
        Self::from_password_with_policy(server_url, username, password, salt, allow_insecure, true)
    }

    pub fn from_password_with_policy(
        server_url: String,
        username: String,
        password: &str,
        salt: String,
        allow_insecure: bool,
        require_https: bool,
    ) -> Self {
        let mut hasher = Md5::new();
        hasher.update(password.as_bytes());
        hasher.update(salt.as_bytes());
        let token_hex = hex::encode(hasher.finalize());
        Self {
            server_url,
            username,
            token_hex,
            salt,
            allow_insecure,
            require_https,
        }
    }

    /// Stable per-server identity used to scope all local DB rows.
    /// Matches the legacy reference: strip one trailing slash, join with `::`, lowercase.
    pub fn server_id(&self) -> String {
        let url = self
            .server_url
            .strip_suffix('/')
            .unwrap_or(&self.server_url);
        format!("{}::{}", url, self.username).to_lowercase()
    }
}

fn is_loopback_or_lan(host: &str) -> bool {
    let host = host.trim_matches(['[', ']']).to_ascii_lowercase();
    if host == "localhost"
        || host.ends_with(".localhost")
        || host == "::1"
        || host.ends_with(".local")
        || host.ends_with(".lan")
        || host.ends_with(".internal")
        || host.ends_with(".home.arpa")
    {
        return true;
    }
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(v4)) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        Ok(IpAddr::V6(v6)) => {
            v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local()
        }
        Err(_) => false,
    }
}

/// Validates the server base URL against the default strict HTTPS policy.
/// Public plain HTTP is always refused; loopback/LAN HTTP requires explicit per-server opt-in.
pub fn validate_server_url(server_url: &str, allow_insecure: bool) -> AppResult<Url> {
    validate_server_url_with_policy(server_url, allow_insecure, true)
}

/// Validates the server base URL against the persisted Require HTTPS setting.
/// Public plain HTTP is refused while `require_https` is on; turning it off still
/// requires an explicit per-server acknowledgement. Loopback/LAN HTTP always
/// requires that acknowledgement.
pub fn validate_server_url_with_policy(
    server_url: &str,
    allow_insecure: bool,
    require_https: bool,
) -> AppResult<Url> {
    let base = server_url.trim().trim_end_matches('/');
    let url = Url::parse(base)
        .map_err(|_| AppError::new(ErrorCode::InvalidState, "invalid server URL", false))?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(AppError::new(
            ErrorCode::InvalidState,
            "invalid server URL",
            false,
        ));
    }
    if url.scheme() == "http" {
        let host = url.host_str().unwrap_or_default();
        if !is_loopback_or_lan(host) && require_https {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                "HTTPS is required for public servers",
                false,
            ));
        }
        if !allow_insecure {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                "cleartext HTTP requires explicit permission for this server",
                false,
            ));
        }
    }
    Ok(url)
}

fn same_host_redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() > MAX_REDIRECT_HOPS {
            return attempt.error("too many redirects");
        }
        let Some(initial) = attempt.previous().first() else {
            return attempt.follow();
        };
        if attempt
            .previous()
            .iter()
            .any(|prev| prev.scheme() == "https")
            && attempt.url().scheme() == "http"
        {
            return attempt.error("HTTPS to HTTP redirect refused");
        }
        if initial.host_str() == attempt.url().host_str() {
            attempt.follow()
        } else {
            attempt.error("cross-host redirect refused")
        }
    })
}

/// OpenSubsonic HTTP client with strict per-host concurrency limits.
/// Prevents cover fetches or library sync from starving audio streams.
pub struct SubsonicClient {
    http: Client,
    metadata_slots: Arc<Semaphore>,
    stream_slots: Mutex<HashMap<String, Arc<Semaphore>>>,
    cover_slots: Arc<Semaphore>,
}

impl SubsonicClient {
    pub fn new() -> AppResult<Self> {
        let http = Client::builder()
            .use_rustls_tls()
            // Explicit HTTP/2 configuration with HTTP/1.1 fallback for deterministic fixtures.
            .http2_adaptive_window(true)
            .http2_keep_alive_interval(Duration::from_secs(30))
            .http2_keep_alive_timeout(Duration::from_secs(10))
            .http2_keep_alive_while_idle(true)
            .pool_max_idle_per_host(6)
            .connect_timeout(Duration::from_secs(10))
            .redirect(same_host_redirect_policy())
            .user_agent("Resonance/0.1")
            .build()
            .map_err(|e| {
                AppError::new(ErrorCode::Network, format!("http client init: {e}"), false)
            })?;

        Ok(Self {
            http,
            metadata_slots: Arc::new(Semaphore::new(4)),
            stream_slots: Mutex::new(HashMap::new()),
            cover_slots: Arc::new(Semaphore::new(4)),
        })
    }

    pub fn build_endpoint_url(
        &self,
        creds: &AuthCredentials,
        endpoint: &str,
        extra: &[(&str, &str)],
    ) -> AppResult<Url> {
        let base = validate_server_url_with_policy(
            &creds.server_url,
            creds.allow_insecure,
            creds.require_https,
        )?;
        let base = base.as_str().trim_end_matches('/');
        let mut url = Url::parse(&format!("{base}/rest/{endpoint}"))
            .map_err(|_| AppError::new(ErrorCode::InvalidState, "invalid server URL", false))?;
        {
            let mut q = url.query_pairs_mut();
            q.append_pair("u", &creds.username);
            q.append_pair("t", &creds.token_hex);
            q.append_pair("s", &creds.salt);
            q.append_pair("v", "1.16.1");
            q.append_pair("c", "resonance");
            q.append_pair("f", "json");
            for (k, v) in extra {
                q.append_pair(k, v);
            }
        }
        Ok(url)
    }

    /// Builds a stream URL respecting original-quality default vs. MP3 bandwidth-saver.
    pub fn build_stream_url(
        &self,
        creds: &AuthCredentials,
        track_id: &str,
        quality: StreamQualityMode,
        time_offset_sec: Option<u32>,
    ) -> AppResult<Url> {
        let mut params: Vec<(&str, String)> = vec![("id", track_id.to_string())];
        match quality {
            StreamQualityMode::Original => {
                params.push(("format", "raw".into()));
            }
            StreamQualityMode::Mp3Transcode { max_bitrate_kbps } => {
                params.push(("format", "mp3".into()));
                params.push(("maxBitRate", max_bitrate_kbps.to_string()));
                if let Some(offset) = time_offset_sec {
                    params.push(("timeOffset", offset.to_string()));
                }
            }
        }
        let borrowed: Vec<(&str, &str)> = params.iter().map(|(k, v)| (*k, v.as_str())).collect();
        self.build_endpoint_url(creds, "stream", &borrowed)
    }

    /// Detects OpenSubsonic extension support (notably `transcodeOffset`).
    /// Missing/failed extension discovery degrades to safe defaults instead of failing connect.
    pub async fn detect_capabilities(
        &self,
        creds: &AuthCredentials,
        open_subsonic: bool,
    ) -> DetectedCapabilities {
        let mut caps = DetectedCapabilities {
            open_subsonic,
            ..Default::default()
        };
        if !open_subsonic {
            return caps;
        }
        let Ok(response) = self.get_json(creds, "getOpenSubsonicExtensions", &[]).await else {
            return caps;
        };
        if let Some(extensions) = response
            .get("openSubsonicExtensions")
            .and_then(Value::as_array)
        {
            for extension in extensions {
                match extension.get("name").and_then(Value::as_str) {
                    Some("transcodeOffset") => caps.transcode_offset = true,
                    Some("songLyrics") => caps.song_lyrics = true,
                    Some("formPost") => caps.form_post = true,
                    Some("playQueueByIndex") => caps.play_queue_by_index = true,
                    _ => {}
                }
            }
        }
        caps
    }

    pub fn resolve_seek_capability(
        is_local: bool,
        quality: StreamQualityMode,
        caps: &DetectedCapabilities,
        buffered_frontier_ms: u64,
    ) -> SeekCapability {
        if is_local {
            return SeekCapability::ExactLocal;
        }
        match quality {
            StreamQualityMode::Original => SeekCapability::RangeHttp,
            StreamQualityMode::Mp3Transcode { .. } if caps.transcode_offset => {
                SeekCapability::TranscodeOffset
            }
            StreamQualityMode::Mp3Transcode { .. } => SeekCapability::BufferedOnly {
                max_seekable_ms: buffered_frontier_ms,
            },
        }
    }

    pub async fn get_json(
        &self,
        creds: &AuthCredentials,
        endpoint: &str,
        extra: &[(&str, &str)],
    ) -> AppResult<Value> {
        let _permit = self
            .metadata_slots
            .acquire()
            .await
            .map_err(|_| AppError::new(ErrorCode::Cancelled, "metadata gate closed", false))?;
        let url = self.build_endpoint_url(creds, endpoint, extra)?;
        let resp = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|_| AppError::new(ErrorCode::Network, "server unreachable", true))?;
        if !resp.status().is_success() {
            return Err(AppError::new(
                ErrorCode::Network,
                format!("HTTP {}", resp.status().as_u16()),
                resp.status().is_server_error(),
            ));
        }
        let json: Value = resp
            .json()
            .await
            .map_err(|_| AppError::new(ErrorCode::Network, "invalid JSON payload", true))?;
        let sr = json
            .get("subsonic-response")
            .ok_or_else(|| AppError::new(ErrorCode::Network, "missing subsonic-response", true))?;
        if sr.get("status").and_then(Value::as_str) != Some("ok") {
            let code = sr
                .get("error")
                .and_then(|e| e.get("code"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            if code == 40 || code == 41 {
                return Err(AppError::new(ErrorCode::Auth, "invalid credentials", false));
            }
            return Err(AppError::new(
                ErrorCode::Network,
                "server rejected request",
                false,
            ));
        }
        Ok(sr.clone())
    }

    /// Sends an idempotent user mutation and classifies server rejections distinctly
    /// from transient network/server errors so the outbox can decide retry vs. conflict.
    pub async fn mutate_json(
        &self,
        creds: &AuthCredentials,
        endpoint: &str,
        extra: &[(&str, &str)],
    ) -> AppResult<Value> {
        let _permit = self
            .metadata_slots
            .acquire()
            .await
            .map_err(|_| AppError::new(ErrorCode::Cancelled, "metadata gate closed", false))?;
        let url = self.build_endpoint_url(creds, endpoint, extra)?;
        let resp = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|_| AppError::new(ErrorCode::Network, "server unreachable", true))?;
        let status = resp.status();
        if !status.is_success() {
            if status.as_u16() == 409 {
                return Err(AppError::new(
                    ErrorCode::Conflict,
                    "server rejected mutation: conflict",
                    false,
                ));
            }
            return Err(AppError::new(
                ErrorCode::Network,
                format!("HTTP {}", status.as_u16()),
                status.is_server_error(),
            ));
        }
        let json: Value = resp
            .json()
            .await
            .map_err(|_| AppError::new(ErrorCode::Network, "invalid JSON payload", true))?;
        let sr = json
            .get("subsonic-response")
            .ok_or_else(|| AppError::new(ErrorCode::Network, "missing subsonic-response", true))?;
        if sr.get("status").and_then(Value::as_str) != Some("ok") {
            let code = sr
                .get("error")
                .and_then(|e| e.get("code"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            if code == 40 || code == 41 {
                return Err(AppError::new(ErrorCode::Auth, "invalid credentials", false));
            }
            if code == 50 || code == 70 {
                return Err(AppError::new(
                    ErrorCode::Conflict,
                    format!("server rejected mutation: conflict (code {code})"),
                    false,
                ));
            }
            return Err(AppError::new(
                ErrorCode::Network,
                format!("server rejected mutation (code {code})"),
                false,
            ));
        }
        Ok(sr.clone())
    }

    /// Verifies connectivity and credentials without leaking auth parameters.
    pub async fn ping(&self, creds: &AuthCredentials) -> AppResult<Value> {
        self.get_json(creds, "ping", &[]).await
    }

    pub fn http(&self) -> &Client {
        &self.http
    }

    pub fn stream_semaphore_for(&self, url: &Url) -> Arc<Semaphore> {
        let host = url.origin().ascii_serialization();
        let mut slots = self
            .stream_slots
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !slots.contains_key(&host) && slots.len() >= MAX_TRACKED_HOSTS {
            slots.retain(|_, semaphore| Arc::strong_count(semaphore) > 1);
            if slots.len() >= MAX_TRACKED_HOSTS {
                if let Some(key) = slots.keys().next().cloned() {
                    slots.remove(&key);
                }
            }
        }
        Arc::clone(
            slots
                .entry(host)
                .or_insert_with(|| Arc::new(Semaphore::new(STREAM_SLOTS_PER_HOST))),
        )
    }

    pub fn cover_semaphore(&self) -> Arc<Semaphore> {
        Arc::clone(&self.cover_slots)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::is_loopback_or_lan;

    #[test]
    fn lan_classification_matches_desktop_private_suffixes() {
        for host in [
            "localhost",
            "app.localhost",
            "127.0.0.1",
            "10.0.0.5",
            "192.168.1.8",
            "172.20.0.2",
            "music.local",
            "nas.lan",
            "jellyfin.internal",
            "home.home.arpa",
            "[::1]",
            "fd00::10",
        ] {
            assert!(is_loopback_or_lan(host), "{host} should be loopback/LAN");
        }
        for host in ["music.example.com", "8.8.8.8", "2001:db8::1"] {
            assert!(!is_loopback_or_lan(host), "{host} should be public");
        }
    }
}
