use crate::error::{AppError, AppResult};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;

// Maximum response body size for metadata endpoints (20 MB).
// Prevents a malicious or misconfigured server from exhausting memory.
const MAX_METADATA_BYTES: usize = 20 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct AuthConfig {
    pub server_url: String,
    pub username: String,
    pub token: String,
    pub salt: String,
}

impl AuthConfig {
    /// Stable per-server identity used to scope all local DB rows.
    /// Must stay byte-identical to frontend `makeServerId` in
    /// `src/lib/services/auth.ts`: strip ONE trailing slash, join with `::`,
    /// lowercase the whole string.
    pub fn server_id(&self) -> String {
        let url = self
            .server_url
            .strip_suffix('/')
            .unwrap_or(&self.server_url);
        format!("{}::{}", url, self.username).to_lowercase()
    }
}

pub fn build_url(auth: &AuthConfig, endpoint: &str) -> String {
    let base = auth.server_url.trim_end_matches('/');
    let path = if endpoint.starts_with("/rest/") {
        endpoint.to_string()
    } else {
        format!("/rest/{}", endpoint)
    };
    let params = [
        ("u", auth.username.as_str()),
        ("t", auth.token.as_str()),
        ("s", auth.salt.as_str()),
        ("v", "1.16.1"),
        ("c", "resonance"),
        ("f", "json"),
    ];
    let query: String = params
        .iter()
        .map(|(k, v)| format!("{}={}", k, urlencoding::encode(v)))
        .collect::<Vec<_>>()
        .join("&");
    format!("{}{}?{}", base, path, query)
}

/// Append `musicFolderId` (int per Subsonic spec) to a built URL when a
/// library is selected. `None` omits it — the spec default is "all
/// libraries", and legacy servers ignore the parameter either way.
fn append_music_folder(url: String, music_folder_id: Option<i32>) -> String {
    match music_folder_id {
        Some(id) => format!("{}&musicFolderId={}", url, id),
        None => url,
    }
}

/// Mint an authenticated Subsonic `stream` URL **server-side only**.
///
/// The returned string carries `u`/`t`/`s` (the Subsonic bearer credential) and
/// must never reach the webview: it is used by the `stream://` protocol proxy
/// (upstream request only) and by the `mint_stream_url` command, whose only
/// caller is the native audio path (see `stream_protocol.rs`).
/// The target host comes exclusively from `auth.server_url` — a caller-supplied
/// id can never redirect the request to another host.
///
/// # Format/bitrate policy (Subsonic spec)
///
/// `format=raw` means "original data, no transcoding", and a server that gets
/// `format=raw` **ignores** `maxBitRate`. The two are therefore mutually
/// exclusive, and `max_bit_rate` wins when both would apply:
///
/// * `transcode` → `format=mp3&maxBitRate=<TRANSCODE_FALLBACK_BITRATE>`.
/// * `max_bit_rate > 0` → `maxBitRate=N&format=mp3` (transcoding on, format named).
/// * `max_bit_rate == 0` → `format=raw`, no `maxBitRate` (original quality).
///
/// Whenever a transcode is requested the format is **named** (`mp3`): a server
/// asked for `maxBitRate` alone uses its own configured default codec, which can
/// be one this build cannot decode (a Navidrome configured to transcode to Opus,
/// which symphonia has no decoder for). Naming the format makes the response
/// decodable by construction instead of server-dependent.
///
/// `transcode` is the playback *fallback*: the engine could not decode the stored
/// file, so the same track is re-requested as a decodable transcode rather than
/// being skipped. It outranks `max_bit_rate` (a fallback must produce audio, not
/// respect a quality preference).
///
/// This function is the single enforcement point; the webview only ever passes a
/// numeric `maxBitRate` through `stream://…?maxBitRate=N` and the flag
/// `stream://…?transcode=1`.
pub fn mint_stream_url(auth: &AuthConfig, track_id: &str, max_bit_rate: u32) -> String {
    mint_stream_url_with(auth, track_id, max_bit_rate, false)
}

/// Bitrate the transcode fallback asks the server for (kbps). High enough that
/// the fallback is not an audible downgrade for the common case.
pub const TRANSCODE_FALLBACK_BITRATE: u32 = 320;

/// [`mint_stream_url`] with the transcode-fallback flag — see its docs.
pub fn mint_stream_url_with(
    auth: &AuthConfig,
    track_id: &str,
    max_bit_rate: u32,
    transcode: bool,
) -> String {
    mint_stream_url_with_format(auth, track_id, max_bit_rate, transcode, "mp3")
}

/// [`mint_stream_url_with`] with explicit transcode target format (`"mp3"` or `"opus"`).
pub fn mint_stream_url_with_format(
    auth: &AuthConfig,
    track_id: &str,
    max_bit_rate: u32,
    transcode: bool,
    transcode_format: &str,
) -> String {
    let format = match transcode_format {
        "opus" => "opus",
        _ => "mp3",
    };
    let mut url = build_url(auth, "stream");
    url.push_str("&id=");
    url.push_str(&urlencoding::encode(track_id));
    if transcode {
        url.push_str("&format=");
        url.push_str(format);
        url.push_str("&maxBitRate=");
        url.push_str(&TRANSCODE_FALLBACK_BITRATE.to_string());
    } else if max_bit_rate > 0 {
        url.push_str("&maxBitRate=");
        url.push_str(&max_bit_rate.to_string());
        url.push_str("&format=");
        url.push_str(format);
    } else {
        url.push_str("&format=raw");
    }
    url
}

/// Machine-readable branch class for a Subsonic error code, so the frontend
/// (and any caller) can react to *what kind* of failure it is instead of
/// pattern-matching display strings.
///
/// - `Reauth`: credentials rejected — the user must sign in again (40, 41).
/// - `Permission`: authenticated but not allowed to do this (50).
/// - `NotFound`: the requested entity does not exist (70).
/// - `Transient`: retry may succeed later. No code in the official spec is
///   transient today (30 is "server must upgrade" — a permanent protocol
///   incompatibility, not a flake), so nothing maps here yet; the variant
///   exists so callers can branch if a server/extension ever sends one.
/// - `Generic`: everything else, including out-of-spec codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SubsonicErrorKind {
    Reauth,
    Permission,
    NotFound,
    Transient,
    Generic,
}

/// Fixed UI message + branch kind for one Subsonic error code.
///
/// `message` is always a client-authored `&'static str` — never the server's
/// `error/message`, which is attacker-controllable over plain HTTP/MITM and
/// only ever logged at debug level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SubsonicErrorInfo {
    pub code: u64,
    pub kind: SubsonicErrorKind,
    pub message: &'static str,
}

/// Subsonic error code → fixed client-side string + branch kind.
///
/// Source: the official Subsonic REST API spec, "Error handling" section —
/// https://docs.subsonic.org/pages/api.jsp (fetched and verified 2026-10-03).
/// The spec defines EXACTLY nine codes: 0, 10, 20, 30, 40, 41, 50, 60, 70.
/// Any other code (including invented ones like 21/22/23/24/42/51/52) is not
/// in the spec and maps to `Generic` with the generic fallback message — a
/// code we do not recognise must never produce a confident, specific claim.
/// Never echo `server_msg` into UI: raw server messages may be
/// attacker-controlled when the connection is HTTP/MITM.
pub fn subsonic_error_info(code: u64) -> SubsonicErrorInfo {
    use SubsonicErrorKind::*;
    let (kind, message) = match code {
        0 => (Generic, "A generic error occurred on the server."),
        10 => (
            Generic,
            "Required parameter missing — server may be incompatible.",
        ),
        20 => (
            Generic,
            "Incompatible Subsonic API version — client must upgrade.",
        ),
        30 => (
            Generic,
            "Incompatible Subsonic API version — server must upgrade.",
        ),
        40 => (Reauth, "Wrong username or password."),
        41 => (
            Reauth,
            "Token authentication is not supported for LDAP users.",
        ),
        50 => (Permission, "User is not authorized for this operation."),
        60 => (
            Generic,
            "Subsonic server trial period is over — please upgrade.",
        ),
        70 => (NotFound, "The requested data was not found."),
        _ => (Generic, "Server rejected the request."),
    };
    SubsonicErrorInfo {
        code,
        kind,
        message,
    }
}

#[allow(async_fn_in_trait)]
pub trait SyncApiClient: Send + Sync {
    async fn ping(&self, auth: &AuthConfig) -> AppResult<()>;
    /// `music_folder_id` scopes the result to one library (Subsonic
    /// `musicFolderId`); `None` = all libraries (the spec default).
    async fn get_artists(
        &self,
        auth: &AuthConfig,
        music_folder_id: Option<i32>,
    ) -> AppResult<Vec<Artist>>;
    async fn get_album_list(
        &self,
        auth: &AuthConfig,
        list_type: &str,
        offset: u32,
        size: u32,
        music_folder_id: Option<i32>,
    ) -> AppResult<Vec<Album>>;
    async fn get_album(&self, auth: &AuthConfig, album_id: &str) -> AppResult<AlbumDetail>;
    async fn get_song(&self, auth: &AuthConfig, song_id: &str) -> AppResult<AlbumSong>;
    async fn get_music_folders(&self, auth: &AuthConfig) -> AppResult<Vec<MusicFolder>>;
    async fn get_playlists(&self, auth: &AuthConfig) -> AppResult<Vec<Playlist>>;
    async fn get_playlist(&self, auth: &AuthConfig, playlist_id: &str)
        -> AppResult<Vec<AlbumSong>>;
    async fn get_scan_status(&self, auth: &AuthConfig) -> AppResult<ScanStatus>;
    async fn get_indexes(
        &self,
        auth: &AuthConfig,
        if_modified_since: Option<i64>,
        music_folder_id: Option<i32>,
    ) -> AppResult<Indexes>;
    /// Folder browsing (`getMusicDirectory`): the children of one directory —
    /// sub-folders in `is_dir`, songs otherwise. The one browse verb with no
    /// local mirror behind it (a directory tree only exists on the server).
    async fn get_music_directory(&self, auth: &AuthConfig, id: &str) -> AppResult<Directory>;
    async fn get_starred2(&self, auth: &AuthConfig) -> AppResult<Starred2>;
}

#[allow(async_fn_in_trait)]
pub trait PlaylistApiClient: Send + Sync {
    async fn create_playlist(&self, auth: &AuthConfig, name: &str) -> AppResult<Playlist>;
    async fn rename_playlist(
        &self,
        auth: &AuthConfig,
        playlist_id: &str,
        name: &str,
    ) -> AppResult<()>;
    async fn delete_playlist(&self, auth: &AuthConfig, playlist_id: &str) -> AppResult<()>;
    async fn add_track_to_playlist(
        &self,
        auth: &AuthConfig,
        playlist_id: &str,
        track_id: &str,
    ) -> AppResult<()>;
    async fn remove_track_from_playlist(
        &self,
        auth: &AuthConfig,
        playlist_id: &str,
        index: u32,
    ) -> AppResult<()>;
    /// Replace playlist track order: remove all current indices, then append `track_ids` in order.
    async fn reorder_playlist(
        &self,
        auth: &AuthConfig,
        playlist_id: &str,
        current_count: u32,
        track_ids: &[String],
    ) -> AppResult<()>;
}

#[allow(async_fn_in_trait)]
pub trait StarApiClient: Send + Sync {
    async fn star(&self, auth: &AuthConfig, id: &str) -> AppResult<()>;
    async fn unstar(&self, auth: &AuthConfig, id: &str) -> AppResult<()>;
}

/// `setRating` (Subsonic ≥ 1.14): `rating` in `0..=5`, where `0` clears the
/// rating. Degrades to `Remote::Unsupported` when the server does not
/// implement the endpoint (HTTP 404/501 or failure code 0/30) — the caller
/// must never fake a local write in that case. Auth/transport/parse failures
/// stay `Err` (so the outbox can classify permanent vs transient).
#[allow(async_fn_in_trait)]
pub trait RatingApiClient: Send + Sync {
    async fn set_rating(&self, auth: &AuthConfig, id: &str, rating: i32) -> AppResult<Remote<()>>;
}

#[allow(async_fn_in_trait)]
pub trait ScrobbleApiClient: Send + Sync {
    async fn scrobble(
        &self,
        auth: &AuthConfig,
        id: &str,
        time_ms: i64,
        submission: bool,
    ) -> AppResult<()>;
}

/// The server's play queue (`getPlayQueue`/`savePlayQueue`) — the Subsonic
/// session the user can pick up from any client. Code 70 means "no queue was
/// ever saved", not a failure: that is `Ok(None)`.
#[allow(async_fn_in_trait)]
pub trait PlayQueueApiClient: Send + Sync {
    async fn get_play_queue(&self, auth: &AuthConfig) -> AppResult<Option<PlayQueue>>;
    /// Persist the queue in play order. `current` is the id playback is at and
    /// `position_ms` how far into it the user is.
    async fn save_play_queue(
        &self,
        auth: &AuthConfig,
        song_ids: &[String],
        current: &str,
        position_ms: i64,
    ) -> AppResult<()>;
}

/// A server play queue: the entries, the cursor, and the position at save time.
#[derive(Debug, Clone, Default)]
pub struct PlayQueue {
    pub entries: Vec<AlbumSong>,
    pub current: Option<String>,
    pub position_ms: i64,
}

/// Typed action for the Subsonic `jukeboxControl` endpoint (Subsonic >= 1.2).
#[derive(Debug, Clone, PartialEq)]
pub enum JukeboxAction {
    Get,
    Status,
    Start,
    Stop,
    Clear,
    Shuffle,
    SetGain { gain: f64 },
    Skip { index: usize, offset: Option<u32> },
    Remove { index: usize },
    Add { song_ids: Vec<String> },
    Set { song_ids: Vec<String> },
}

/// Server-reported jukebox status (`status`/`start`/etc.) or full playlist (`get`).
#[derive(Debug, Clone, Default)]
pub struct JukeboxStatus {
    pub current_index: Option<i32>,
    pub playing: bool,
    pub gain: f64,
    pub position_secs: Option<i32>,
    pub has_entries: bool,
    pub entries: Vec<AlbumSong>,
}

/// Control server-side audio output (`jukeboxControl`).
#[allow(async_fn_in_trait)]
pub trait JukeboxApiClient: Send + Sync {
    async fn jukebox_control(
        &self,
        auth: &AuthConfig,
        action: &JukeboxAction,
    ) -> AppResult<JukeboxStatus>;
}

#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub struct StructuredLyrics {
    #[serde(rename = "displayArtist", default)]
    pub display_artist: Option<String>,
    #[serde(rename = "displayTitle", default)]
    pub display_title: Option<String>,
    #[serde(default)]
    pub lang: Option<String>,
    #[serde(default)]
    pub offset: Option<i64>,
    #[serde(default)]
    pub synced: Option<bool>,
    #[serde(default)]
    pub line: Vec<LyricsLine>,
}

#[derive(Deserialize, Serialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct LyricsLine {
    #[serde(default)]
    pub start: Option<i64>,
    #[serde(default)]
    pub value: String,
}

#[derive(Deserialize, Debug, Clone, Default)]
pub struct LyricsList {
    #[serde(rename = "structuredLyrics", default)]
    pub structured_lyrics: Vec<StructuredLyrics>,
}

#[derive(Deserialize, Debug, Clone, Default)]
pub struct LyricsData {
    #[serde(rename = "lyricsList", default)]
    pub lyrics_list: Option<LyricsList>,
}

/// Legacy Subsonic `getLyrics` payload (API ≥ 1.2, ticket 37). The server
/// returns an empty `lyrics` element when it finds no match — that is "no
/// lyrics", never an error.
#[derive(Deserialize, Debug, Clone, Default)]
pub struct LegacyLyricsData {
    #[serde(default)]
    pub lyrics: Option<LegacyLyrics>,
}

/// The legacy `getLyrics` element: optional attribution plus raw multiline
/// plain text.
#[derive(Deserialize, Debug, Clone, Default)]
pub struct LegacyLyrics {
    #[serde(default)]
    pub artist: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub value: Option<String>,
}

/// Convert a legacy `getLyrics` blob into one unsynced OpenSubsonic-style
/// entry. Missing or blank `value` means the server has no lyrics → `[]`.
fn legacy_lyrics_to_entries(lyrics: Option<LegacyLyrics>) -> Vec<StructuredLyrics> {
    let Some(lyrics) = lyrics else {
        return Vec::new();
    };
    let Some(value) = lyrics.value else {
        return Vec::new();
    };
    if value.trim().is_empty() {
        return Vec::new();
    }
    vec![StructuredLyrics {
        display_artist: lyrics.artist,
        display_title: lyrics.title,
        // Plain text only: never time-synced, language unknown.
        synced: Some(false),
        // `str::lines` splits on \n, strips \r\n, and drops a trailing
        // newline — exactly the line shape the OpenSubsonic path produces.
        line: value
            .lines()
            .map(|l| LyricsLine {
                start: None,
                value: l.to_string(),
            })
            .collect(),
        ..Default::default()
    }]
}

#[allow(async_fn_in_trait)]
pub trait LyricsApiClient: Send + Sync {
    /// OpenSubsonic `getLyricsBySongId`. Degrades to `Remote::Unsupported`
    /// (HTTP 404/501 or Subsonic code 0/30) instead of erroring, matching the
    /// other optional endpoints.
    async fn get_lyrics(
        &self,
        auth: &AuthConfig,
        song_id: &str,
    ) -> AppResult<Remote<Vec<StructuredLyrics>>>;

    /// Legacy Subsonic `getLyrics` (artist + title). Unsupported servers and
    /// "no match" both yield `[]` — the legacy API has no per-song lookup, so
    /// an empty answer is a normal outcome, not a failure.
    async fn get_lyrics_legacy(
        &self,
        auth: &AuthConfig,
        artist: &str,
        title: &str,
    ) -> AppResult<Vec<StructuredLyrics>>;

    /// `getLyricsBySongId` with a legacy `getLyrics` fallback (ticket 37).
    /// Only an `Unsupported` primary falls through, and only when both hints
    /// are present; a primary that answers (even with zero entries) is final.
    async fn get_lyrics_with_fallback(
        &self,
        auth: &AuthConfig,
        song_id: &str,
        artist_hint: Option<&str>,
        title_hint: Option<&str>,
    ) -> AppResult<Vec<StructuredLyrics>> {
        match self.get_lyrics(auth, song_id).await? {
            Remote::Server(entries) => Ok(entries),
            Remote::Unsupported => match (artist_hint, title_hint) {
                (Some(artist), Some(title)) => self.get_lyrics_legacy(auth, artist, title).await,
                // No hints → no fallback possible; caller shows "no lyrics".
                _ => Ok(Vec::new()),
            },
        }
    }
}

#[derive(Deserialize, Debug, Default)]
pub struct SearchResult3Data {
    #[serde(rename = "searchResult3", default)]
    pub search_result3: SearchResult3,
}

#[derive(Deserialize, Debug, Default)]
pub struct SearchResult3 {
    #[serde(default)]
    pub artist: Vec<Artist>,
    #[serde(default)]
    pub album: Vec<Album>,
    #[serde(default)]
    pub song: Vec<AlbumSong>,
}

#[derive(Deserialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ArtistInfo2 {
    pub bio: Option<String>,
    pub large_image_url: Option<String>,
    pub medium_image_url: Option<String>,
    pub small_image_url: Option<String>,
    pub artist_image_url: Option<String>,
}

#[derive(Deserialize, Debug, Default)]
pub struct ArtistInfo2Data {
    #[serde(rename = "artistInfo2", default)]
    pub artist_info2: Option<ArtistInfo2>,
}

#[allow(async_fn_in_trait)]
pub trait SearchApiClient: Send + Sync {
    async fn search3(
        &self,
        auth: &AuthConfig,
        query: &str,
        artist_count: u32,
        album_count: u32,
        song_count: u32,
    ) -> AppResult<SearchResult3>;
}

/// `getArtistInfo2` — artist bio/image enrichment (optional; empty when unsupported).
#[allow(async_fn_in_trait)]
pub trait ArtistInfoApiClient: Send + Sync {
    async fn get_artist_info2(&self, auth: &AuthConfig, artist_id: &str) -> AppResult<ArtistInfo2>;
}

pub struct SubsonicClient {
    pub(crate) http: Client,
}

#[allow(clippy::new_without_default)]
impl SubsonicClient {
    #[allow(clippy::expect_used)]
    pub fn new() -> Self {
        Self {
            http: Client::builder()
                .timeout(Duration::from_secs(30))
                .connect_timeout(Duration::from_secs(10))
                // SSRF hardening: follow at most 3 redirects, same host only.
                // Malicious/misconfigured servers must not 302 us into internal networks.
                .redirect(reqwest::redirect::Policy::custom(|attempt| {
                    if attempt.previous().len() > 3 {
                        return attempt.error("too many redirects");
                    }
                    // previous()[0] is the original request URL (origin host).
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
                .expect("Failed to create HTTP client"),
        }
    }

    /// Fetch a URL and deserialize JSON, enforcing a response-size limit.
    async fn fetch_json<T: serde::de::DeserializeOwned>(&self, url: &str) -> AppResult<T> {
        let res = self.http.get(url).send().await?;
        if let Some(len) = res.content_length() {
            if len > MAX_METADATA_BYTES as u64 {
                return Err(AppError::Network(format!(
                    "Response too large ({} MB limit)",
                    MAX_METADATA_BYTES / (1024 * 1024)
                )));
            }
        }
        let bytes = res.bytes().await?;
        if bytes.len() > MAX_METADATA_BYTES {
            return Err(AppError::Network(format!(
                "Response too large ({} MB limit)",
                MAX_METADATA_BYTES / (1024 * 1024)
            )));
        }
        serde_json::from_slice(&bytes).map_err(|e| AppError::Network(e.to_string()))
    }

    /// Like `fetch_json`, but degrades optional discovery endpoints instead of
    /// failing: HTTP 404/501 and Subsonic failure codes 0/30 become
    /// `Remote::Unsupported`. Auth/transport/parse errors stay `Err`.
    async fn fetch_optional_json<T: serde::de::DeserializeOwned + Default>(
        &self,
        url: &str,
        action: &str,
    ) -> AppResult<Remote<T>> {
        let res = self.http.get(url).send().await?;
        let status = res.status().as_u16();
        if let Some(len) = res.content_length() {
            if len > MAX_METADATA_BYTES as u64 {
                return Err(AppError::Network(format!(
                    "Response too large ({} MB limit)",
                    MAX_METADATA_BYTES / (1024 * 1024)
                )));
            }
        }
        // For 404/501 skip reading the body entirely — nothing to parse.
        if matches!(status, 404 | 501) {
            return classify_discovery_body::<T>(status, action, b"");
        }
        let bytes = res.bytes().await?;
        if bytes.len() > MAX_METADATA_BYTES {
            return Err(AppError::Network(format!(
                "Response too large ({} MB limit)",
                MAX_METADATA_BYTES / (1024 * 1024)
            )));
        }
        classify_discovery_body(status, action, &bytes)
    }
}

impl SyncApiClient for SubsonicClient {
    async fn ping(&self, auth: &AuthConfig) -> AppResult<()> {
        let url = build_url(auth, "ping");

        let response = self.http.get(&url).send().await?;

        if !response.status().is_success() {
            return Err(AppError::Network(format!("HTTP {}", response.status())));
        }

        let data: serde_json::Value = response
            .json()
            .await
            .map_err(|_| AppError::Network("Invalid server response".into()))?;

        let status = data
            .pointer("/subsonic-response/status")
            .and_then(|v| v.as_str())
            .unwrap_or("failed");

        if status == "failed" {
            let code = data
                .pointer("/subsonic-response/error/code")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let server_msg = data
                .pointer("/subsonic-response/error/message")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown");
            // Log raw message server-side only; UI gets a fixed string.
            tracing::debug!(target: "auth", server_msg = %server_msg, code = code, "ping failed");
            let info = subsonic_error_info(code);
            // Credential-class rejections (40/41) serialize as
            // AppError::Authentication so the webview can branch on the
            // structured `type` field and prompt a re-auth; anything else the
            // server refused is a Network-class failure with its own fixed
            // message (permission, not-found, incompatible server, …).
            return Err(match info.kind {
                SubsonicErrorKind::Reauth => AppError::Authentication(info.message.into()),
                _ => AppError::Network(info.message.into()),
            });
        }

        Ok(())
    }

    async fn get_artists(
        &self,
        auth: &AuthConfig,
        music_folder_id: Option<i32>,
    ) -> AppResult<Vec<Artist>> {
        let url = append_music_folder(build_url(auth, "getArtists"), music_folder_id);
        let res: SubsonicResponse<ArtistsData> = self.fetch_json(&url).await?;
        check_artists_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
        )?;
        let mut artists = Vec::new();
        if let Some(data) = res.subsonic_response.data {
            for index in data.artists.index {
                for artist in index.artist {
                    artists.push(artist);
                }
            }
        }
        Ok(artists)
    }

    async fn get_album_list(
        &self,
        auth: &AuthConfig,
        list_type: &str,
        offset: u32,
        size: u32,
        music_folder_id: Option<i32>,
    ) -> AppResult<Vec<Album>> {
        let base_url = build_url(auth, "getAlbumList2");
        let url = append_music_folder(
            format!(
                "{}&type={}&size={}&offset={}",
                base_url,
                album_list_type(list_type),
                size,
                offset
            ),
            music_folder_id,
        );
        let res: SubsonicResponse<AlbumListData> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "getAlbumList2",
        )?;
        Ok(res
            .subsonic_response
            .data
            .map(|d| d.album_list2.album)
            .unwrap_or_default())
    }

    async fn get_album(&self, auth: &AuthConfig, album_id: &str) -> AppResult<AlbumDetail> {
        let base_url = build_url(auth, "getAlbum");
        let url = format!("{}&id={}", base_url, urlencoding::encode(album_id));
        let res: SubsonicResponse<AlbumDetailData> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "getAlbum",
        )?;
        Ok(res
            .subsonic_response
            .data
            .map(|d| d.album)
            .unwrap_or_default())
    }

    async fn get_song(&self, auth: &AuthConfig, song_id: &str) -> AppResult<AlbumSong> {
        let url = format!(
            "{}&id={}",
            build_url(auth, "getSong"),
            urlencoding::encode(song_id)
        );
        let res: SubsonicResponse<SongData> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "getSong",
        )?;
        Ok(res
            .subsonic_response
            .data
            .map(|d| d.song)
            .unwrap_or_default())
    }

    async fn get_music_folders(&self, auth: &AuthConfig) -> AppResult<Vec<MusicFolder>> {
        let url = build_url(auth, "getMusicFolders");
        let res: SubsonicResponse<MusicFoldersData> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "getMusicFolders",
        )?;
        Ok(res
            .subsonic_response
            .data
            .map(|d| d.music_folders.music_folder)
            .unwrap_or_default())
    }

    async fn get_playlists(&self, auth: &AuthConfig) -> AppResult<Vec<Playlist>> {
        let url = build_url(auth, "getPlaylists");
        let res: SubsonicResponse<PlaylistsData> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "getPlaylists",
        )?;
        Ok(res
            .subsonic_response
            .data
            .map(|d| d.playlists.playlist)
            .unwrap_or_default())
    }

    async fn get_playlist(
        &self,
        auth: &AuthConfig,
        playlist_id: &str,
    ) -> AppResult<Vec<AlbumSong>> {
        let base_url = build_url(auth, "getPlaylist");
        let url = format!("{}&id={}", base_url, urlencoding::encode(playlist_id));
        let res: SubsonicResponse<PlaylistDetailData> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "getPlaylist",
        )?;
        Ok(res
            .subsonic_response
            .data
            .map(|d| d.playlist.entry)
            .unwrap_or_default())
    }

    async fn get_scan_status(&self, auth: &AuthConfig) -> AppResult<ScanStatus> {
        let url = build_url(auth, "getScanStatus");
        let res: SubsonicResponse<ScanStatusData> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "getScanStatus",
        )?;
        Ok(res
            .subsonic_response
            .data
            .map(|d| d.scan_status)
            .unwrap_or_default())
    }

    async fn get_indexes(
        &self,
        auth: &AuthConfig,
        if_modified_since: Option<i64>,
        music_folder_id: Option<i32>,
    ) -> AppResult<Indexes> {
        let base_url = build_url(auth, "getIndexes");
        let url = append_music_folder(
            match if_modified_since {
                Some(ts) => format!("{}&ifModifiedSince={}", base_url, ts),
                None => base_url,
            },
            music_folder_id,
        );
        let res: SubsonicResponse<IndexesData> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "getIndexes",
        )?;
        Ok(res
            .subsonic_response
            .data
            .map(|d| d.indexes)
            .unwrap_or_default())
    }

    async fn get_music_directory(&self, auth: &AuthConfig, id: &str) -> AppResult<Directory> {
        let url = format!(
            "{}&id={}",
            build_url(auth, "getMusicDirectory"),
            urlencoding::encode(id)
        );
        let res: SubsonicResponse<DirectoryData> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "getMusicDirectory",
        )?;
        Ok(res
            .subsonic_response
            .data
            .map(|d| d.directory)
            .unwrap_or_default())
    }

    async fn get_starred2(&self, auth: &AuthConfig) -> AppResult<Starred2> {
        let url = build_url(auth, "getStarred2");
        let res: SubsonicResponse<Starred2Data> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "getStarred2",
        )?;
        Ok(res
            .subsonic_response
            .data
            .map(|d| d.starred2)
            .unwrap_or_default())
    }
}

impl PlaylistApiClient for SubsonicClient {
    async fn create_playlist(&self, auth: &AuthConfig, name: &str) -> AppResult<Playlist> {
        let url = format!(
            "{}&name={}",
            build_url(auth, "createPlaylist"),
            urlencoding::encode(name)
        );
        let res: SubsonicResponse<CreatePlaylistData> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "createPlaylist",
        )?;
        Ok(res
            .subsonic_response
            .data
            .map(|d| d.playlist)
            .unwrap_or_else(|| Playlist {
                id: String::new(),
                name: name.to_string(),
                comment: None,
                owner: None,
                song_count: Some(0),
                duration: None,
                created: None,
                cover_art: None,
                readonly: None,
                valid_until: None,
            }))
    }

    async fn rename_playlist(
        &self,
        auth: &AuthConfig,
        playlist_id: &str,
        name: &str,
    ) -> AppResult<()> {
        let url = format!(
            "{}&playlistId={}&name={}",
            build_url(auth, "updatePlaylist"),
            urlencoding::encode(playlist_id),
            urlencoding::encode(name)
        );
        let res: SubsonicResponse<serde_json::Value> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "updatePlaylist",
        )?;
        Ok(())
    }

    async fn delete_playlist(&self, auth: &AuthConfig, playlist_id: &str) -> AppResult<()> {
        let url = format!(
            "{}&id={}",
            build_url(auth, "deletePlaylist"),
            urlencoding::encode(playlist_id)
        );
        let res: SubsonicResponse<serde_json::Value> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "deletePlaylist",
        )?;
        Ok(())
    }

    async fn add_track_to_playlist(
        &self,
        auth: &AuthConfig,
        playlist_id: &str,
        track_id: &str,
    ) -> AppResult<()> {
        let url = format!(
            "{}&playlistId={}&songIdToAdd={}",
            build_url(auth, "updatePlaylist"),
            urlencoding::encode(playlist_id),
            urlencoding::encode(track_id)
        );
        let res: SubsonicResponse<serde_json::Value> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "updatePlaylist",
        )?;
        Ok(())
    }

    async fn remove_track_from_playlist(
        &self,
        auth: &AuthConfig,
        playlist_id: &str,
        index: u32,
    ) -> AppResult<()> {
        let url = format!(
            "{}&playlistId={}&songIndexToRemove={}",
            build_url(auth, "updatePlaylist"),
            urlencoding::encode(playlist_id),
            index
        );
        let res: SubsonicResponse<serde_json::Value> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "updatePlaylist",
        )?;
        Ok(())
    }

    async fn reorder_playlist(
        &self,
        auth: &AuthConfig,
        playlist_id: &str,
        current_count: u32,
        track_ids: &[String],
    ) -> AppResult<()> {
        // Subsonic updatePlaylist has no set-order op: clear existing indices, then append in order.
        let mut url = format!(
            "{}&playlistId={}",
            build_url(auth, "updatePlaylist"),
            urlencoding::encode(playlist_id)
        );
        for i in 0..current_count {
            url.push_str(&format!("&songIndexToRemove={i}"));
        }
        for id in track_ids {
            url.push_str(&format!("&songIdToAdd={}", urlencoding::encode(id)));
        }
        let res: SubsonicResponse<serde_json::Value> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "updatePlaylist",
        )?;
        Ok(())
    }
}

impl StarApiClient for SubsonicClient {
    async fn star(&self, auth: &AuthConfig, id: &str) -> AppResult<()> {
        let url = format!("{}&id={}", build_url(auth, "star"), urlencoding::encode(id));
        let res: SubsonicResponse<serde_json::Value> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "star",
        )?;
        Ok(())
    }

    async fn unstar(&self, auth: &AuthConfig, id: &str) -> AppResult<()> {
        let url = format!(
            "{}&id={}",
            build_url(auth, "unstar"),
            urlencoding::encode(id)
        );
        let res: SubsonicResponse<serde_json::Value> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "unstar",
        )?;
        Ok(())
    }
}

impl RatingApiClient for SubsonicClient {
    async fn set_rating(&self, auth: &AuthConfig, id: &str, rating: i32) -> AppResult<Remote<()>> {
        let url = format!(
            "{}&id={}&rating={}",
            build_url(auth, "setRating"),
            urlencoding::encode(id),
            rating
        );
        // Optional-endpoint rules: 404/501 and codes 0/30 → Unsupported (the
        // "server can't rate" signal — the caller must not write locally);
        // auth/transport failures stay Err for the outbox classifier. A 200
        // body carries no payload, so the value is discarded.
        self.fetch_optional_json::<serde_json::Value>(&url, "setRating")
            .await
            .map(|remote| remote.map(|_| ()))
    }
}

impl ScrobbleApiClient for SubsonicClient {
    async fn scrobble(
        &self,
        auth: &AuthConfig,
        id: &str,
        time_ms: i64,
        submission: bool,
    ) -> AppResult<()> {
        let url = format!(
            "{}&id={}&time={}&submission={}",
            build_url(auth, "scrobble"),
            urlencoding::encode(id),
            time_ms,
            submission
        );
        let res: SubsonicResponse<serde_json::Value> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "scrobble",
        )?;
        Ok(())
    }
}

/// `savePlayQueue` URL. `id` repeats once per track, in play order; `current`
/// is the cursor and `position` its millisecond offset. Empty queue → `None`:
/// the spec requires at least one `id`, and there is nothing to save.
fn save_play_queue_url(
    auth: &AuthConfig,
    song_ids: &[String],
    current: &str,
    position_ms: i64,
) -> Option<String> {
    if song_ids.is_empty() {
        return None;
    }
    let mut url = build_url(auth, "savePlayQueue");
    for id in song_ids {
        url.push_str("&id=");
        url.push_str(&urlencoding::encode(id));
    }
    url.push_str("&current=");
    url.push_str(&urlencoding::encode(current));
    url.push_str(&format!("&position={}", position_ms.max(0)));
    Some(url)
}

impl PlayQueueApiClient for SubsonicClient {
    async fn get_play_queue(&self, auth: &AuthConfig) -> AppResult<Option<PlayQueue>> {
        let url = build_url(auth, "getPlayQueue");
        let res: SubsonicResponse<PlayQueueData> = self.fetch_json(&url).await?;
        if res.subsonic_response.status == "failed" {
            // 70 = "the requested data was not found": no queue has ever been
            // saved for this user. That is an empty queue, not an error.
            if res.subsonic_response.error.as_ref().and_then(|e| e.code) == Some(70) {
                return Ok(None);
            }
            check_status(
                &res.subsonic_response.status,
                res.subsonic_response.error.as_ref(),
                "getPlayQueue",
            )?;
        }
        Ok(res.subsonic_response.data.map(|d| PlayQueue {
            entries: d.play_queue.entry,
            current: d.play_queue.current,
            position_ms: d.play_queue.position.unwrap_or(0),
        }))
    }

    async fn save_play_queue(
        &self,
        auth: &AuthConfig,
        song_ids: &[String],
        current: &str,
        position_ms: i64,
    ) -> AppResult<()> {
        let Some(url) = save_play_queue_url(auth, song_ids, current, position_ms) else {
            return Ok(());
        };
        let res: SubsonicResponse<serde_json::Value> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "savePlayQueue",
        )?;
        Ok(())
    }
}

impl LyricsApiClient for SubsonicClient {
    async fn get_lyrics(
        &self,
        auth: &AuthConfig,
        song_id: &str,
    ) -> AppResult<Remote<Vec<StructuredLyrics>>> {
        let url = format!(
            "{}&id={}",
            build_url(auth, "getLyricsBySongId"),
            urlencoding::encode(song_id)
        );
        // Optional-endpoint rules: 404/501 and codes 0/30 → Unsupported (the
        // fallback trigger); auth failures stay Err; a body without a
        // lyricsList is an empty server answer.
        self.fetch_optional_json::<LyricsData>(&url, "getLyricsBySongId")
            .await
            .map(|remote| {
                remote.map(|d| {
                    d.lyrics_list
                        .map(|l| l.structured_lyrics)
                        .unwrap_or_default()
                })
            })
    }

    async fn get_lyrics_legacy(
        &self,
        auth: &AuthConfig,
        artist: &str,
        title: &str,
    ) -> AppResult<Vec<StructuredLyrics>> {
        let url = format!(
            "{}&artist={}&title={}",
            build_url(auth, "getLyrics"),
            urlencoding::encode(artist),
            urlencoding::encode(title)
        );
        let remote = self
            .fetch_optional_json::<LegacyLyricsData>(&url, "getLyrics")
            .await?;
        Ok(match remote {
            Remote::Server(data) => legacy_lyrics_to_entries(data.lyrics),
            Remote::Unsupported => Vec::new(),
        })
    }
}

impl SearchApiClient for SubsonicClient {
    async fn search3(
        &self,
        auth: &AuthConfig,
        query: &str,
        artist_count: u32,
        album_count: u32,
        song_count: u32,
    ) -> AppResult<SearchResult3> {
        let url = format!(
            "{}&query={}&artistCount={}&albumCount={}&songCount={}",
            build_url(auth, "search3"),
            urlencoding::encode(query),
            artist_count,
            album_count,
            song_count
        );
        let res: SubsonicResponse<SearchResult3Data> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "search3",
        )?;
        Ok(res
            .subsonic_response
            .data
            .map(|d| d.search_result3)
            .unwrap_or_default())
    }
}

impl ArtistInfoApiClient for SubsonicClient {
    async fn get_artist_info2(&self, auth: &AuthConfig, artist_id: &str) -> AppResult<ArtistInfo2> {
        let url = format!(
            "{}&id={}",
            build_url(auth, "getArtistInfo2"),
            urlencoding::encode(artist_id)
        );
        let res: SubsonicResponse<ArtistInfo2Data> = self.fetch_json(&url).await?;
        // Older servers may not support getArtistInfo2 — empty enrichment, not fatal.
        if res.subsonic_response.status != "ok" {
            tracing::debug!(
                target: "subsonic",
                "getArtistInfo2 not available"
            );
            return Ok(ArtistInfo2::default());
        }
        Ok(res
            .subsonic_response
            .data
            .and_then(|d| d.artist_info2)
            .unwrap_or_default())
    }
}

impl DiscoveryApiClient for SubsonicClient {
    async fn get_similar_songs2(
        &self,
        auth: &AuthConfig,
        track_id: &str,
        count: u32,
    ) -> AppResult<Remote<Vec<AlbumSong>>> {
        let url = format!(
            "{}&id={}&count={}",
            build_url(auth, "getSimilarSongs2"),
            urlencoding::encode(track_id),
            count
        );
        Ok(self
            .fetch_optional_json::<SimilarSongs2Data>(&url, "getSimilarSongs2")
            .await?
            .map(|d| d.similar_songs2.song))
    }

    async fn get_similar_songs(
        &self,
        auth: &AuthConfig,
        track_id: &str,
        count: u32,
    ) -> AppResult<Remote<Vec<AlbumSong>>> {
        let url = format!(
            "{}&id={}&count={}",
            build_url(auth, "getSimilarSongs"),
            urlencoding::encode(track_id),
            count
        );
        Ok(self
            .fetch_optional_json::<SimilarSongsData>(&url, "getSimilarSongs")
            .await?
            .map(|d| d.similar_songs.song))
    }

    async fn get_random_songs(
        &self,
        auth: &AuthConfig,
        size: u32,
    ) -> AppResult<Remote<Vec<AlbumSong>>> {
        let url = format!("{}&size={}", build_url(auth, "getRandomSongs"), size);
        Ok(self
            .fetch_optional_json::<RandomSongsData>(&url, "getRandomSongs")
            .await?
            .map(|d| d.random_songs.song))
    }

    async fn get_top_songs(
        &self,
        auth: &AuthConfig,
        artist_name: &str,
        count: u32,
    ) -> AppResult<Remote<Vec<AlbumSong>>> {
        let url = format!(
            "{}&artist={}&count={}",
            build_url(auth, "getTopSongs"),
            urlencoding::encode(artist_name),
            count
        );
        Ok(self
            .fetch_optional_json::<TopSongsData>(&url, "getTopSongs")
            .await?
            .map(|d| d.top_songs.song))
    }

    async fn get_now_playing(&self, auth: &AuthConfig) -> AppResult<Remote<Vec<NowPlayingEntry>>> {
        let url = build_url(auth, "getNowPlaying");
        Ok(self
            .fetch_optional_json::<NowPlayingData>(&url, "getNowPlaying")
            .await?
            .map(|d| d.now_playing))
    }
}

impl SubsonicClient {
    /// Discover OpenSubsonic extensions supported by the server (best-effort).
    pub async fn get_open_subsonic_extensions(&self, auth: &AuthConfig) -> AppResult<Vec<String>> {
        let url = build_url(auth, "getOpenSubsonicExtensions");
        let res: SubsonicResponse<OpenSubsonicExtensionsData> = self.fetch_json(&url).await?;
        // Older servers may fail this endpoint — treat as empty capability list.
        if res.subsonic_response.status != "ok" {
            tracing::debug!(
                target: "subsonic",
                "getOpenSubsonicExtensions not available"
            );
            return Ok(Vec::new());
        }
        Ok(res
            .subsonic_response
            .data
            .map(|d| d.extensions)
            .unwrap_or_default())
    }
}

/// Build an authenticated `/rest/jukeboxControl` URL for the given typed action.
pub fn jukebox_control_url(auth: &AuthConfig, action: &JukeboxAction) -> String {
    let mut url = build_url(auth, "jukeboxControl");
    match action {
        JukeboxAction::Get => url.push_str("&action=get"),
        JukeboxAction::Status => url.push_str("&action=status"),
        JukeboxAction::Start => url.push_str("&action=start"),
        JukeboxAction::Stop => url.push_str("&action=stop"),
        JukeboxAction::Clear => url.push_str("&action=clear"),
        JukeboxAction::Shuffle => url.push_str("&action=shuffle"),
        JukeboxAction::SetGain { gain } => {
            let clamped = if gain.is_finite() {
                gain.clamp(0.0, 1.0)
            } else {
                1.0
            };
            url.push_str(&format!("&action=setGain&gain={clamped:.3}"));
        }
        JukeboxAction::Skip { index, offset } => {
            url.push_str(&format!("&action=skip&index={index}"));
            if let Some(secs) = offset {
                url.push_str(&format!("&offset={secs}"));
            }
        }
        JukeboxAction::Remove { index } => {
            url.push_str(&format!("&action=remove&index={index}"));
        }
        JukeboxAction::Add { song_ids } => {
            url.push_str("&action=add");
            for id in song_ids {
                url.push_str("&id=");
                url.push_str(&urlencoding::encode(id));
            }
        }
        JukeboxAction::Set { song_ids } => {
            url.push_str("&action=set");
            for id in song_ids {
                url.push_str("&id=");
                url.push_str(&urlencoding::encode(id));
            }
        }
    }
    url
}

impl JukeboxApiClient for SubsonicClient {
    async fn jukebox_control(
        &self,
        auth: &AuthConfig,
        action: &JukeboxAction,
    ) -> AppResult<JukeboxStatus> {
        let url = jukebox_control_url(auth, action);
        let res: SubsonicResponse<JukeboxData> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "jukeboxControl",
        )?;
        let data = res.subsonic_response.data.unwrap_or_default();
        let (has_entries, payload) = if let Some(playlist) = data.jukebox_playlist {
            (true, playlist)
        } else {
            (false, data.jukebox_status.unwrap_or_default())
        };
        let gain = payload
            .gain
            .filter(|g| g.is_finite())
            .map(|g| g.clamp(0.0, 1.0))
            .unwrap_or(1.0);
        Ok(JukeboxStatus {
            current_index: payload.current_index,
            playing: payload.playing,
            gain,
            position_secs: payload.position,
            has_entries,
            entries: payload.entry,
        })
    }
}

// ── Discovery endpoints (similar / random / top / now playing) ─────────────
//
// Optional enrichment endpoints: not every Subsonic server implements them
// (`getSimilarSongs2` is API 1.8+, `getTopSongs` is OpenSubsonic-era). They
// degrade to `Remote::Unsupported` instead of erroring, so the UI can hide a
// shelf rather than show an error toast.

/// Outcome of a discovery fetch: real server data, or a typed marker that the
/// server cannot answer this endpoint (HTTP 404/501 or Subsonic failure
/// code 0/30). Auth/transport/parse failures remain `Err`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Remote<T> {
    Server(T),
    Unsupported,
}

impl<T> Remote<T> {
    /// Transform the inner value when present; `Unsupported` passes through.
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Remote<U> {
        match self {
            Remote::Server(v) => Remote::Server(f(v)),
            Remote::Unsupported => Remote::Unsupported,
        }
    }
}

#[derive(Deserialize, Debug, Default)]
pub struct SongsList {
    #[serde(default)]
    pub song: Vec<AlbumSong>,
}

#[derive(Deserialize, Debug, Default)]
pub struct SimilarSongs2Data {
    #[serde(rename = "similarSongs2", default)]
    pub similar_songs2: SongsList,
}

#[derive(Deserialize, Debug, Default)]
pub struct SimilarSongsData {
    #[serde(rename = "similarSongs", default)]
    pub similar_songs: SongsList,
}

#[derive(Deserialize, Debug, Default)]
pub struct RandomSongsData {
    #[serde(rename = "randomSongs", default)]
    pub random_songs: SongsList,
}

#[derive(Deserialize, Debug, Default)]
pub struct TopSongsData {
    #[serde(rename = "topSongs", default)]
    pub top_songs: SongsList,
}

#[derive(Deserialize, Debug, Default)]
pub struct NowPlayingData {
    #[serde(rename = "nowPlaying", default)]
    pub now_playing: Vec<NowPlayingEntry>,
}

#[derive(Deserialize, Debug, Default)]
pub struct PlayQueueData {
    #[serde(rename = "playQueue", default)]
    pub play_queue: PlayQueueResponse,
}

#[derive(Deserialize, Debug, Default)]
pub struct PlayQueueResponse {
    #[serde(default)]
    pub entry: Vec<AlbumSong>,
    #[serde(default)]
    pub current: Option<String>,
    #[serde(default)]
    pub position: Option<i64>,
}

#[derive(Deserialize, Debug, Default, Clone)]
#[serde(rename_all = "camelCase")]
pub struct JukeboxPlaylistPayload {
    #[serde(default)]
    pub current_index: Option<i32>,
    #[serde(default)]
    pub playing: bool,
    #[serde(default)]
    pub gain: Option<f64>,
    #[serde(default)]
    pub position: Option<i32>,
    #[serde(default)]
    pub entry: Vec<AlbumSong>,
}

#[derive(Deserialize, Debug, Default)]
pub struct JukeboxData {
    #[serde(rename = "jukeboxStatus", default)]
    pub jukebox_status: Option<JukeboxPlaylistPayload>,
    #[serde(rename = "jukeboxPlaylist", default)]
    pub jukebox_playlist: Option<JukeboxPlaylistPayload>,
}

/// `getNowPlaying` entry: a Subsonic `child` plus the viewer/player fields.
#[derive(Deserialize, Debug, Default, Clone)]
#[serde(rename_all = "camelCase")]
pub struct NowPlayingEntry {
    pub id: String,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub cover_art: Option<String>,
    pub duration: Option<i32>,
    pub username: Option<String>,
    pub player_name: Option<String>,
}

/// Classify a discovery-endpoint HTTP response into data / `Unsupported` /
/// error. Split from `fetch_optional_json` so the degradation rules are unit
/// testable without a live server.
fn classify_discovery_body<T: serde::de::DeserializeOwned + Default>(
    http_status: u16,
    action: &str,
    bytes: &[u8],
) -> AppResult<Remote<T>> {
    match http_status {
        404 | 501 => {
            tracing::debug!(
                target: "subsonic",
                action = action,
                http_status = http_status,
                "discovery endpoint not implemented"
            );
            return Ok(Remote::Unsupported);
        }
        200..=299 => {}
        _ => return Err(AppError::Network(format!("HTTP {}", http_status))),
    }
    let res: SubsonicResponse<T> =
        serde_json::from_slice(bytes).map_err(|e| AppError::Network(e.to_string()))?;
    if res.subsonic_response.status == "failed" {
        let code = res
            .subsonic_response
            .error
            .as_ref()
            .and_then(|e| e.code)
            .unwrap_or(0);
        // Code 0 (generic) and 30 (server not compatible) on an OPTIONAL
        // endpoint mean "this server can't answer this" — degrade to
        // Unsupported rather than fail the whole shelf. Auth failures
        // (40/41/…) stay errors via check_status below.
        if matches!(code, 0 | 30) {
            tracing::debug!(
                target: "subsonic",
                action = action,
                code = code,
                "discovery endpoint unsupported"
            );
            return Ok(Remote::Unsupported);
        }
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            action,
        )?;
    }
    Ok(Remote::Server(
        res.subsonic_response.data.unwrap_or_default(),
    ))
}

/// Optional discovery endpoints. Every method degrades to
/// `Remote::Unsupported` (never `Err`) when the server does not implement the
/// endpoint; `Err` is reserved for auth, transport, and parse failures.
#[allow(async_fn_in_trait)]
pub trait DiscoveryApiClient: Send + Sync {
    async fn get_similar_songs2(
        &self,
        auth: &AuthConfig,
        track_id: &str,
        count: u32,
    ) -> AppResult<Remote<Vec<AlbumSong>>>;

    async fn get_similar_songs(
        &self,
        auth: &AuthConfig,
        track_id: &str,
        count: u32,
    ) -> AppResult<Remote<Vec<AlbumSong>>>;

    /// `getSimilarSongs2` (Subsonic ≥ 1.8) with a `getSimilarSongs` fallback
    /// for older servers; only an `Unsupported` answer falls through.
    async fn get_similar_songs_with_fallback(
        &self,
        auth: &AuthConfig,
        track_id: &str,
        count: u32,
    ) -> AppResult<Remote<Vec<AlbumSong>>> {
        match self.get_similar_songs2(auth, track_id, count).await? {
            Remote::Unsupported => self.get_similar_songs(auth, track_id, count).await,
            server => Ok(server),
        }
    }

    async fn get_random_songs(
        &self,
        auth: &AuthConfig,
        size: u32,
    ) -> AppResult<Remote<Vec<AlbumSong>>>;

    async fn get_top_songs(
        &self,
        auth: &AuthConfig,
        artist_name: &str,
        count: u32,
    ) -> AppResult<Remote<Vec<AlbumSong>>>;

    async fn get_now_playing(&self, auth: &AuthConfig) -> AppResult<Remote<Vec<NowPlayingEntry>>>;
}

/// Allowlist Subsonic `getAlbumList2` types; unknown values fall back to `newest`.
fn album_list_type(list_type: &str) -> &str {
    match list_type {
        "random"
        | "newest"
        | "frequent"
        | "recent"
        | "starred"
        | "alphabeticalByName"
        | "alphabeticalByArtist"
        | "byYear"
        | "byGenre"
        | "played" => list_type,
        _ => "newest",
    }
}

fn check_status(status: &str, error: Option<&SubsonicError>, action: &str) -> AppResult<()> {
    if status == "failed" {
        let code = error.and_then(|e| e.code).unwrap_or(0);
        let server_msg = error.map(|e| e.message.as_str()).unwrap_or("unknown");
        // Raw server_msg only for debug logs — UI receives fixed client string.
        tracing::debug!(target: "subsonic", action = action, server_msg = %server_msg, code = code, "api failed");
        // Keep the `"<action> failed: <fixed msg>"` shape: offline_outbox's
        // permanent-vs-transient classifier keys off it.
        return Err(AppError::Network(format!(
            "{} failed: {}",
            action,
            subsonic_error_info(code).message
        )));
    }
    Ok(())
}

/// The sentence for a library the server cannot list (ticket 61).
///
/// Subsonic code 70 is "the requested data was not found", which is the right
/// sentence when one entity was asked for. `getArtists` asks for a *collection*:
/// there is no entity to miss, so a server refusing it with 70 has no artists to
/// give — on a real library that means the library is empty (or the requested
/// music folder is gone). Navidrome says exactly that in its own words
/// ("Library not found or empty"), and those words never reach the UI (ticket
/// 04: `server_msg` is attacker-controllable), which is why this branch carries
/// its own client-authored sentence instead of the generic not-found one. The
/// second half matters as much as the first: the cached library is deliberately
/// kept when the server reports nothing (ticket 10), so a reader looking at last
/// month's albums needs to be told the device was not touched.
const EMPTY_LIBRARY_MESSAGE: &str =
    "the server reports an empty library. Nothing on this device was changed.";

/// `check_status` for the artist index, with code 70 read as an empty library.
fn check_artists_status(status: &str, error: Option<&SubsonicError>) -> AppResult<()> {
    if status == "failed" && error.and_then(|e| e.code) == Some(70) {
        let server_msg = error.map(|e| e.message.as_str()).unwrap_or("unknown");
        // Raw server_msg only for debug logs — UI receives fixed client string.
        tracing::debug!(target: "subsonic", action = "getArtists", server_msg = %server_msg, code = 70u64, "api failed");
        // Keep the `"<action> failed: <fixed msg>"` shape: offline_outbox's
        // permanent-vs-transient classifier keys off it.
        return Err(AppError::Network(format!(
            "getArtists failed: {EMPTY_LIBRARY_MESSAGE}"
        )));
    }
    check_status(status, error, "getArtists")
}

#[derive(Deserialize, Debug)]
pub struct SubsonicResponse<T> {
    #[serde(rename = "subsonic-response")]
    pub subsonic_response: SubsonicEnvelope<T>,
}

#[derive(Deserialize, Debug)]
pub struct SubsonicEnvelope<T> {
    pub status: String,
    pub error: Option<SubsonicError>,
    #[serde(flatten)]
    pub data: Option<T>,
}

#[derive(Deserialize, Debug)]
pub struct SubsonicError {
    pub message: String,
    #[serde(default)]
    pub code: Option<u64>,
}

#[derive(Deserialize, Debug)]
pub struct ArtistsData {
    pub artists: ArtistsIndexList,
}

#[derive(Deserialize, Debug)]
pub struct ArtistsIndexList {
    pub index: Vec<ArtistIndex>,
}

#[derive(Deserialize, Debug)]
pub struct ArtistIndex {
    pub artist: Vec<Artist>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub album_count: Option<i32>,
    pub cover_art: Option<String>,
    pub artist_image_url: Option<String>,
    pub starred: Option<String>,
}

#[derive(Deserialize, Debug)]
pub struct AlbumListData {
    #[serde(rename = "albumList2")]
    pub album_list2: AlbumList,
}

#[derive(Deserialize, Debug)]
pub struct AlbumList {
    pub album: Vec<Album>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub artist_id: String,
    pub song_count: Option<i32>,
    pub duration: Option<i32>,
    pub created: Option<String>,
    pub cover_art: Option<String>,
    pub year: Option<i32>,
    pub genre: Option<String>,
    pub starred: Option<String>,
    /// OpenSubsonic `userRating` on AlbumID3: `Some(0)` means unrated (the
    /// album extension has no omitempty), `None` = server didn't say.
    pub user_rating: Option<i32>,
}

#[derive(Deserialize, Debug, Clone, Default)]
pub struct AlbumDetail {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub artist: Option<String>,
    #[serde(default, rename = "artistId")]
    pub artist_id: Option<String>,
    #[serde(default, rename = "songCount")]
    pub song_count: Option<i32>,
    #[serde(default)]
    pub duration: Option<i32>,
    #[serde(default)]
    pub created: Option<String>,
    #[serde(default, rename = "coverArt")]
    pub cover_art: Option<String>,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub genre: Option<String>,
    #[serde(default)]
    pub starred: Option<String>,
    #[serde(default)]
    pub song: Vec<AlbumSong>,
}

#[derive(Deserialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct AlbumSong {
    pub id: String,
    pub title: String,
    pub album: Option<String>,
    pub artist: Option<String>,
    pub track: Option<i32>,
    pub year: Option<i32>,
    pub genre: Option<String>,
    #[serde(rename = "coverArt")]
    pub cover_art: Option<String>,
    pub size: Option<i32>,
    pub duration: Option<i32>,
    pub bit_rate: Option<i32>,
    pub path: Option<String>,
    pub album_id: Option<String>,
    pub artist_id: Option<String>,
    pub starred: Option<String>,
    /// Subsonic `userRating` on Child: has omitempty, so unrated is absent
    /// (`None`) and rated is `Some(1..5)`.
    pub user_rating: Option<i32>,
    #[serde(rename = "replayGain")]
    pub replay_gain: Option<ReplayGainData>,
    /// OpenSubsonic Child audio fidelity fields (`bitDepth`, `samplingRate`, `channelCount`, `suffix`, `contentType`).
    pub bit_depth: Option<i32>,
    pub sampling_rate: Option<i32>,
    pub channel_count: Option<i32>,
    pub suffix: Option<String>,
    pub content_type: Option<String>,
}

/// OpenSubsonic ReplayGain object on Child responses.
#[derive(Deserialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReplayGainData {
    pub track_gain: Option<f64>,
    pub album_gain: Option<f64>,
    pub track_peak: Option<f64>,
    pub album_peak: Option<f64>,
    pub base_gain: Option<f64>,
    pub fallback_gain: Option<f64>,
}

#[derive(Deserialize, Debug)]
pub struct AlbumDetailData {
    pub album: AlbumDetail,
}

#[derive(Deserialize, Debug, Default)]
pub struct PlaylistsData {
    pub playlists: PlaylistsContainer,
}

#[derive(Deserialize, Debug, Default)]
pub struct PlaylistsContainer {
    #[serde(default)]
    pub playlist: Vec<Playlist>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub comment: Option<String>,
    pub owner: Option<String>,
    #[serde(rename = "songCount")]
    pub song_count: Option<i32>,
    pub duration: Option<i32>,
    pub created: Option<String>,
    #[serde(rename = "coverArt")]
    pub cover_art: Option<String>,
    /// OpenSubsonic playlist extension: `true` when the current user may not
    /// edit this playlist (server-generated lists, other users' shared lists).
    #[serde(default)]
    pub readonly: Option<bool>,
    /// OpenSubsonic playlist extension: when the server considers the
    /// contents fresh until — only ever set on smart playlists (Navidrome
    /// sets it from the last rule evaluation + refresh delay).
    #[serde(rename = "validUntil", default)]
    pub valid_until: Option<String>,
}

impl Playlist {
    /// Server-declared smart playlist. Requires BOTH extension signals:
    /// `readonly` alone also matches other users' shared playlists (which
    /// have no `validUntil`), and `validUntil` alone never appears outside
    /// the smart branch. Missing entirely (server without the extension,
    /// pre-0.60 Navidrome) → never smart, so the feature stays hidden rather
    /// than faked — Resonance never evaluates playlist rules locally.
    pub fn is_smart(&self) -> bool {
        self.readonly == Some(true) && self.valid_until.is_some()
    }
}

#[derive(Deserialize, Debug, Default)]
pub struct PlaylistDetailData {
    pub playlist: PlaylistEntries,
}

#[derive(Deserialize, Debug, Default)]
pub struct PlaylistEntries {
    #[serde(default)]
    pub entry: Vec<AlbumSong>,
}

#[derive(Deserialize, Debug)]
pub struct CreatePlaylistData {
    pub playlist: Playlist,
}

/// OpenSubsonic / Subsonic getStarred2 payload.
#[derive(Deserialize, Debug, Default, Clone)]
pub struct Starred2Data {
    #[serde(rename = "starred2", default)]
    pub starred2: Starred2,
}

#[derive(Deserialize, Debug, Default, Clone)]
pub struct Starred2 {
    #[serde(default)]
    pub artist: Vec<Artist>,
    #[serde(default)]
    pub album: Vec<Album>,
    #[serde(default)]
    pub song: Vec<AlbumSong>,
}

/// OpenSubsonic getOpenSubsonicExtensions payload.
#[derive(Deserialize, Debug, Default)]
pub struct OpenSubsonicExtensionsData {
    #[serde(rename = "openSubsonicExtensions", default)]
    pub extensions: Vec<String>,
}

#[derive(Deserialize, Debug, Default)]
pub struct ScanStatus {
    pub scanning: bool,
    pub count: Option<i32>,
}

/// `getSong` payload: a single Subsonic `child`.
#[derive(Deserialize, Debug, Default)]
pub struct SongData {
    pub song: AlbumSong,
}

/// One installed music library (`getMusicFolders`); `id` is an int per the
/// Subsonic spec and is passed back as `musicFolderId`.
#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub struct MusicFolder {
    pub id: i32,
    pub name: String,
}

#[derive(Deserialize, Debug, Default)]
pub struct MusicFoldersData {
    #[serde(rename = "musicFolders", default)]
    pub music_folders: MusicFolders,
}

#[derive(Deserialize, Debug, Default)]
pub struct MusicFolders {
    #[serde(rename = "musicFolder", default)]
    pub music_folder: Vec<MusicFolder>,
}

#[derive(Deserialize, Debug)]
struct ScanStatusData {
    #[serde(rename = "scanStatus")]
    pub scan_status: ScanStatus,
}

#[derive(Deserialize, Debug, Default, Clone)]
#[allow(non_snake_case)]
pub struct Indexes {
    pub ignoredArticles: Option<String>,
    #[serde(default)]
    pub index: Vec<Index>,
    #[serde(default)]
    pub child: Vec<IndexChild>,
}

#[derive(Deserialize, Debug)]
struct IndexesData {
    pub indexes: Indexes,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Index {
    pub name: String,
    #[serde(default)]
    pub artist: Vec<IndexArtist>,
}

#[derive(Deserialize, Debug, Clone)]
#[allow(non_snake_case)]
pub struct IndexArtist {
    pub id: String,
    pub name: String,
    pub albumCount: Option<i32>,
    #[serde(default)]
    pub album: Vec<IndexChild>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct IndexChild {
    pub id: String,
    pub title: String,
    pub album: Option<String>,
    pub artist: Option<String>,
    #[serde(rename = "coverArt")]
    pub cover_art: Option<String>,
    pub duration: Option<i32>,
    #[serde(rename = "createdAt")]
    pub created_at: Option<String>,
    pub starred: Option<String>,
}

/// One folder listing (`getMusicDirectory`). `child` uses the same `Child`
/// shape as `song`/`album.song`, which is why a song inside a folder listing
/// deserialises into the existing [`AlbumSong`] rather than a parallel type —
/// and the one attribute only folder listings carry (`isDir`) sits alongside it
/// in [`DirectoryChild`].
#[derive(Deserialize, Debug, Default, Clone)]
pub struct Directory {
    pub id: Option<String>,
    pub name: Option<String>,
    #[serde(default)]
    pub child: Vec<DirectoryChild>,
}

/// A `Child` in a folder listing. The Song fields are flattened from
/// [`AlbumSong`] so there is exactly one definition of what a Subsonic child
/// looks like; `is_dir` is the addition a folder listing makes, kept here
/// rather than on `AlbumSong` so a plain `song` response can never carry a
/// folder flag it has no meaning for.
#[derive(Deserialize, Debug, Clone)]
pub struct DirectoryChild {
    #[serde(flatten)]
    pub song: AlbumSong,
    #[serde(rename = "isDir", default)]
    pub is_dir: bool,
}

#[derive(Deserialize, Debug)]
struct DirectoryData {
    pub directory: Directory,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::test_helpers::shared::test_auth as auth;

    #[test]
    fn mint_stream_url_original_quality_uses_format_raw_exclusively() {
        let url = mint_stream_url(&auth(), "tr-1", 0);
        assert!(
            url.contains("/rest/stream?")
                || url.ends_with("/rest/stream?")
                || url.contains("/rest/stream?")
        );
        assert!(url.contains("format=raw"));
        // Ticket 20: maxBitRate must never ride along with format=raw — the
        // spec says format=raw makes the server ignore maxBitRate anyway.
        assert!(!url.contains("maxBitRate"));
        assert!(url.contains("id=tr-1"));
    }

    #[test]
    fn mint_stream_url_bitrate_caps_omit_format_raw() {
        for rate in [1u32, 128, 320, 3200] {
            let url = mint_stream_url(&auth(), "tr-1", rate);
            assert!(url.contains(&format!("maxBitRate={rate}")), "url: {url}");
            assert!(!url.contains("format=raw"), "url: {url}");
            // The transcode format is named so the response is decodable by
            // construction, not whatever default codec the server happens to
            // have configured (which can be Opus, which this build cannot decode).
            assert!(url.contains("format=mp3"), "url: {url}");
        }
    }

    #[test]
    fn mint_stream_url_transcode_fallback_names_mp3_and_outranks_the_cap() {
        // `transcode` is the "this build cannot decode the file" fallback: it must
        // name a decodable format and must win over the user's quality cap, or a
        // capped-but-undecodable track would retry into the same dead end.
        let url = mint_stream_url_with(&auth(), "tr-1", 128, true);
        assert!(url.contains("format=mp3"), "url: {url}");
        assert!(
            url.contains(&format!("maxBitRate={TRANSCODE_FALLBACK_BITRATE}")),
            "url: {url}"
        );
        assert!(!url.contains("maxBitRate=128"), "url: {url}");
        assert!(!url.contains("format=raw"), "url: {url}");
    }

    #[test]
    fn mint_stream_url_transcode_fallback_also_covers_original_quality() {
        // max_bit_rate == 0 would normally mean `format=raw`; the fallback must
        // still ask for a transcode, because the raw file is exactly what failed.
        let url = mint_stream_url_with(&auth(), "tr-1", 0, true);
        assert!(url.contains("format=mp3"), "url: {url}");
        assert!(!url.contains("format=raw"), "url: {url}");
    }

    #[test]
    fn mint_stream_url_carries_auth_credentials_for_the_upstream_request_only() {
        let url = mint_stream_url(&auth(), "tr-1", 320);
        assert!(url.contains("u=test"), "url: {url}"); // test_auth username
        assert!(url.contains("t=abc"), "url: {url}"); // test_auth token
        assert!(url.contains("s=def"), "url: {url}"); // test_auth salt
        assert!(url.contains("v=1.16.1"));
        assert!(url.contains("c=resonance"));
    }

    #[test]
    fn mint_stream_url_encodes_hostile_track_ids() {
        // An id can never break out of its query parameter (and the caller of
        // the protocol validates shape too — this asserts defence in depth).
        let url = mint_stream_url(&auth(), "tr-1&format=mp3&host=evil", 0);
        assert!(
            url.contains("id=tr-1%26format%3Dmp3%26host%3Devil"),
            "url: {url}"
        );
        assert_eq!(url.matches("format=raw").count(), 1, "url: {url}");
    }

    const ARTISTS_JSON: &str = r#"{
        "subsonic-response": {
            "status": "ok",
            "artists": {
                "index": [
                    {
                        "name": "R",
                        "artist": [
                            {
                                "id": "ar-1",
                                "name": "Radiohead",
                                "albumCount": 9,
                                "coverArt": "ar-1",
                                "artistImageUrl": "http://img",
                                "starred": "2024-01-01"
                            }
                        ]
                    }
                ]
            }
        }
    }"#;

    #[test]
    fn deserialize_artists_happy_path() {
        let res: SubsonicResponse<ArtistsData> = serde_json::from_str(ARTISTS_JSON).unwrap();
        let env = res.subsonic_response;
        assert_eq!(env.status, "ok");
        let data = env.data.unwrap();
        let artists = &data.artists.index[0].artist;
        assert_eq!(artists.len(), 1);
        assert_eq!(artists[0].id, "ar-1");
        assert_eq!(artists[0].name, "Radiohead");
        assert_eq!(artists[0].album_count, Some(9));
        assert!(artists[0].starred.is_some());
    }

    #[test]
    fn deserialize_artists_empty_index() {
        let json = r#"{
            "subsonic-response": {
                "status": "ok",
                "artists": { "index": [] }
            }
        }"#;
        let res: SubsonicResponse<ArtistsData> = serde_json::from_str(json).unwrap();
        let data = res.subsonic_response.data.unwrap();
        assert!(data.artists.index.is_empty());
    }

    const ALBUM_LIST_JSON: &str = r#"{
        "subsonic-response": {
            "status": "ok",
            "albumList2": {
                "album": [
                    {
                        "id": "al-1",
                        "name": "OK Computer",
                        "artist": "Radiohead",
                        "artistId": "ar-1",
                        "songCount": 12,
                        "duration": 2520,
                        "created": "2024-01-01",
                        "coverArt": "al-1",
                        "year": 1997,
                        "genre": "Rock"
                    }
                ]
            }
        }
    }"#;

    #[test]
    fn deserialize_album_list_happy_path() {
        let res: SubsonicResponse<AlbumListData> = serde_json::from_str(ALBUM_LIST_JSON).unwrap();
        let data = res.subsonic_response.data.unwrap();
        let albums = data.album_list2.album;
        assert_eq!(albums.len(), 1);
        assert_eq!(albums[0].id, "al-1");
        assert_eq!(albums[0].name, "OK Computer");
        assert_eq!(albums[0].artist_id, "ar-1");
        assert_eq!(albums[0].year, Some(1997));
    }

    #[test]
    fn deserialize_album_list_empty() {
        let json = r#"{
            "subsonic-response": {
                "status": "ok",
                "albumList2": { "album": [] }
            }
        }"#;
        let res: SubsonicResponse<AlbumListData> = serde_json::from_str(json).unwrap();
        let data = res.subsonic_response.data.unwrap();
        assert!(data.album_list2.album.is_empty());
    }

    #[test]
    fn deserialize_error_response() {
        let json = r#"{
            "subsonic-response": {
                "status": "failed",
                "error": { "message": "Token mismatch" }
            }
        }"#;
        let res: SubsonicResponse<ArtistsData> = serde_json::from_str(json).unwrap();
        assert_eq!(res.subsonic_response.status, "failed");
        assert_eq!(
            res.subsonic_response.error.unwrap().message,
            "Token mismatch"
        );
        assert!(res.subsonic_response.data.is_none());
    }

    #[test]
    fn deserialize_playlists_empty() {
        let json = r#"{
            "subsonic-response": {
                "status": "ok",
                "playlists": { "playlist": [] }
            }
        }"#;
        let res: SubsonicResponse<PlaylistsData> = serde_json::from_str(json).unwrap();
        let data = res.subsonic_response.data.unwrap();
        assert!(data.playlists.playlist.is_empty());
    }

    #[test]
    fn deserialize_create_playlist_response() {
        let json = r#"{
            "subsonic-response": {
                "status": "ok",
                "playlist": {
                    "id": "pl-9",
                    "name": "Road Trip",
                    "songCount": 0,
                    "owner": "admin"
                }
            }
        }"#;
        let res: SubsonicResponse<CreatePlaylistData> = serde_json::from_str(json).unwrap();
        let data = res.subsonic_response.data.unwrap();
        assert_eq!(data.playlist.id, "pl-9");
        assert_eq!(data.playlist.name, "Road Trip");
    }

    #[test]
    fn deserialize_starred2_happy_path() {
        let json = r#"{
            "subsonic-response": {
                "status": "ok",
                "starred2": {
                    "artist": [{ "id": "ar-1", "name": "Radiohead", "starred": "2024-01-01" }],
                    "album": [{ "id": "al-1", "name": "OK Computer", "artist": "Radiohead", "artistId": "ar-1", "starred": "2024-01-02" }],
                    "song": [{ "id": "tr-1", "title": "Karma Police", "duration": 200, "starred": "2024-01-03" }]
                }
            }
        }"#;
        let res: SubsonicResponse<Starred2Data> = serde_json::from_str(json).unwrap();
        let data = res.subsonic_response.data.unwrap();
        assert_eq!(data.starred2.artist.len(), 1);
        assert_eq!(data.starred2.album.len(), 1);
        assert_eq!(data.starred2.song.len(), 1);
        assert_eq!(data.starred2.song[0].id, "tr-1");
        assert_eq!(
            data.starred2.artist[0].starred.as_deref(),
            Some("2024-01-01")
        );
    }

    #[test]
    fn deserialize_starred2_empty_defaults() {
        let json = r#"{
            "subsonic-response": {
                "status": "ok",
                "starred2": {}
            }
        }"#;
        let res: SubsonicResponse<Starred2Data> = serde_json::from_str(json).unwrap();
        let data = res.subsonic_response.data.unwrap();
        assert!(data.starred2.artist.is_empty());
        assert!(data.starred2.album.is_empty());
        assert!(data.starred2.song.is_empty());
    }

    #[test]
    fn deserialize_open_subsonic_extensions() {
        let json = r#"{
            "subsonic-response": {
                "status": "ok",
                "openSubsonicExtensions": ["comments", "replayGain", "tags"]
            }
        }"#;
        let res: SubsonicResponse<OpenSubsonicExtensionsData> = serde_json::from_str(json).unwrap();
        let data = res.subsonic_response.data.unwrap();
        assert_eq!(data.extensions, vec!["comments", "replayGain", "tags"]);
    }

    #[test]
    fn deserialize_open_subsonic_extensions_missing_field() {
        let json = r#"{
            "subsonic-response": {
                "status": "ok"
            }
        }"#;
        let res: SubsonicResponse<OpenSubsonicExtensionsData> = serde_json::from_str(json).unwrap();
        // flatten Option: missing field → data None or default extensions
        if let Some(data) = res.subsonic_response.data {
            assert!(data.extensions.is_empty());
        }
    }

    #[test]
    fn build_url_encodes_params() {
        let url = build_url(&auth(), "getArtists");
        assert!(url.contains("u=test"));
        assert!(url.contains("t=abc"));
        assert!(url.contains("s=def"));
        assert!(url.contains("/rest/getArtists"));
        assert!(url.contains("f=json"));
    }

    #[test]
    fn build_url_strips_trailing_slash() {
        let mut a = auth();
        a.server_url = "http://localhost:4533/".into();
        let url = build_url(&a, "ping");
        assert!(!url.contains("//rest"));
    }

    #[test]
    fn build_url_matches_contract_vectors() {
        fn after_scheme_start(url: &str) -> usize {
            url.find("://").map_or(0, |i| i + 3)
        }

        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let vectors_path = manifest.join("../../test-vectors/subsonic-url.json");
        let raw = std::fs::read_to_string(&vectors_path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", vectors_path.display()));
        let vectors: Vec<serde_json::Value> = serde_json::from_str(&raw).unwrap();

        for (i, v) in vectors.iter().enumerate() {
            let auth = AuthConfig {
                server_url: v["serverUrl"].as_str().unwrap().into(),
                username: v["username"].as_str().unwrap().into(),
                token: v["token"].as_str().unwrap().into(),
                salt: v["salt"].as_str().unwrap().into(),
            };
            let endpoint = v["endpoint"].as_str().unwrap();
            let expected_path = v["expectedPath"].as_str().unwrap();
            let url = build_url(&auth, endpoint);

            let without_query = url.split('?').next().unwrap();
            // Extract path from full URL: skip scheme (https://) + host
            let after_scheme = &without_query[after_scheme_start(without_query)..];
            let path = &after_scheme[after_scheme.find('/').unwrap()..];
            assert_eq!(
                path, expected_path,
                "vector {i} ({}): path mismatch",
                v["description"]
            );

            let query = url.split('?').nth(1).unwrap_or("");
            let params: std::collections::HashMap<String, String> = query
                .split('&')
                .filter_map(|pair| {
                    let mut parts = pair.splitn(2, '=');
                    let k = parts.next()?.to_string();
                    let v = parts.next()?.to_string();
                    Some((k, v))
                })
                .collect();

            let expected_params = v["expectedParams"].as_object().unwrap();
            for (key, expected_val) in expected_params {
                let expected = expected_val.as_str().unwrap();
                let actual_encoded = params.get(key).map(|s| s.as_str()).unwrap_or("");
                let actual = urlencoding::decode(actual_encoded)
                    .unwrap_or_else(|_| actual_encoded.into())
                    .into_owned();
                assert_eq!(
                    actual, expected,
                    "vector {i} ({}): param {key} mismatch",
                    v["description"]
                );
            }
        }
    }

    #[test]
    fn build_url_encodes_credentials() {
        let auth = AuthConfig {
            server_url: "https://example.test".into(),
            username: "user name".into(),
            token: "abc+def/==".into(),
            salt: "salt&x=1".into(),
        };
        let url = build_url(&auth, "ping");
        assert!(url.contains("u=user+name") || url.contains("u=user%20name"));
        // Raw `&` in salt must not break out into a new query parameter.
        assert!(!url.contains("s=salt&"));
        assert!(
            url.contains("salt%26x%3D1")
                || url.contains("salt%26x%3D1".to_lowercase().as_str())
                || url.contains("salt%26")
        );
    }

    #[test]
    fn album_and_star_ids_are_percent_encoded() {
        // Server-controlled ids with `&`/`=` must not inject extra query params.
        // Mirror the format strings used by get_album / star / download.
        let base = "https://example.test/rest/getAlbum?u=u&t=t&s=s";
        let album_id = "al&f=xml";
        let url = format!("{}&id={}", base, urlencoding::encode(album_id));
        assert!(url.contains("id=al%26f%3Dxml"));
        assert!(!url.contains("&f=xml"));

        let base = "https://example.test/rest/download?u=u&t=t&s=s";
        let track_id = "tr&u=evil";
        let url = format!("{}&id={}", base, urlencoding::encode(track_id));
        assert!(url.contains("id=tr%26u%3Devil"));
        assert!(!url.contains("&u=evil"));
    }

    #[test]
    fn album_list_type_allows_known_modes() {
        for t in [
            "random",
            "newest",
            "frequent",
            "recent",
            "starred",
            "alphabeticalByName",
            "alphabeticalByArtist",
            "byYear",
            "byGenre",
            "played",
        ] {
            assert_eq!(album_list_type(t), t);
        }
    }

    #[test]
    fn album_list_type_falls_back_to_newest() {
        assert_eq!(album_list_type("evil&type=starred"), "newest");
        assert_eq!(album_list_type(""), "newest");
        assert_eq!(album_list_type("NEWEST"), "newest");
    }

    #[test]
    fn check_status_ok_returns_ok() {
        let result = check_status("ok", None, "getArtists");
        assert!(result.is_ok());
    }

    #[test]
    fn check_status_failed_maps_code_to_client_string() {
        // Code 21 is NOT in the Subsonic spec — it must fall back to the
        // generic message, never a confident invented one.
        let err = SubsonicError {
            message: "Token mismatch".into(),
            code: Some(21),
        };
        let result = check_status("failed", Some(&err), "getArtists");
        assert!(result.is_err());
        match result.unwrap_err() {
            AppError::Network(msg) => {
                assert_eq!(msg, "getArtists failed: Server rejected the request.");
                assert!(
                    !msg.contains("Token mismatch"),
                    "must not echo server_msg: {msg}"
                );
            }
            other => panic!("Expected Network error, got {:?}", other),
        }
    }

    #[test]
    fn check_status_failed_no_error_uses_generic() {
        // Missing <error> element ⇒ code 0 ⇒ generic spec message.
        let result = check_status("failed", None, "ping");
        assert!(result.is_err());
        match result.unwrap_err() {
            AppError::Network(msg) => {
                assert_eq!(msg, "ping failed: A generic error occurred on the server.")
            }
            other => panic!("Expected Network error, got {:?}", other),
        }
    }

    #[test]
    fn get_artists_code_70_reads_as_an_empty_library_not_a_missing_entity() {
        // Navidrome answers getArtists with code 70 "Library not found or empty"
        // when there is no playable file. Ticket 04's generic code-70 copy ("The
        // requested data was not found.") sent a reader after a broken request
        // when the server was saying its library is empty (ticket 61).
        let err = SubsonicError {
            message: "Library not found or empty".into(),
            code: Some(70),
        };
        let result = check_artists_status("failed", Some(&err));
        let AppError::Network(msg) = result.unwrap_err() else {
            panic!("Expected Network error");
        };
        assert_eq!(
            msg,
            "getArtists failed: the server reports an empty library. \
             Nothing on this device was changed."
        );
        // The server's words stay out of the UI (ticket 04), and so does the
        // generic not-found sentence this branch replaces.
        assert!(
            !msg.contains("Library not found or empty"),
            "must not echo server_msg: {msg}"
        );
        assert!(!msg.contains("The requested data was not found"), "{msg}");
        // offline_outbox's permanent-vs-transient classifier reads this shape.
        assert!(msg.contains(" failed: "), "{msg}");
        // The cache kept on this device (ticket 10) is why the second sentence
        // is load-bearing: it is what tells a reader the albums are not current.
        assert!(msg.contains("Nothing on this device was changed"), "{msg}");
    }

    #[test]
    fn get_artists_other_failures_keep_the_generic_mapping() {
        // Only 70 gets the empty-library reading: a refusal the server can name
        // must still carry its own sentence and kind's branch.
        let err = SubsonicError {
            message: "Wrong password".into(),
            code: Some(40),
        };
        let result = check_artists_status("failed", Some(&err));
        let AppError::Network(msg) = result.unwrap_err() else {
            panic!("Expected Network error");
        };
        assert_eq!(msg, "getArtists failed: Wrong username or password.");
        assert!(!msg.contains("Wrong password"), "must not echo server_msg");
    }

    #[test]
    fn get_artists_ok_still_passes() {
        assert!(check_artists_status("ok", None).is_ok());
    }

    #[test]
    fn get_artists_over_http_reads_a_navidrome_empty_library_as_an_empty_library() {
        // The classification above is only worth something if the real client
        // reaches it, so this drives `SubsonicClient::get_artists` against a
        // stub answering exactly what Navidrome answered on 2026-10-16, when the
        // owner's phone reported "sync is not working" (ticket 61).
        use crate::test_helpers::http_mocks::{DownloadBehavior, DownloadServer};
        use crate::test_helpers::shared::audio_test_runtime;
        let server = DownloadServer::start(DownloadBehavior {
            body: br#"{"subsonic-response":{"status":"failed","version":"1.16.1",
                "type":"navidrome","serverVersion":"0.63.2","openSubsonic":true,
                "error":{"code":70,"message":"Library not found or empty"}}}"#
                .to_vec(),
            content_type: Some("application/json".into()),
            ..Default::default()
        });
        let auth = AuthConfig {
            server_url: server.base_url(),
            ..auth()
        };
        let err = audio_test_runtime()
            .block_on(SubsonicClient::new().get_artists(&auth, None))
            .expect_err("a failed status must not come back as an empty artist list");
        let AppError::Network(msg) = err else {
            panic!("Expected Network error, got {err:?}");
        };
        assert_eq!(
            msg,
            "getArtists failed: the server reports an empty library. \
             Nothing on this device was changed."
        );
        assert!(!msg.contains("Library not found or empty"), "{msg}");
        // The one call it took, and it is the artist index.
        assert_eq!(server.hit_count(), 1);
        assert!(
            server.hits()[0].contains("/rest/getArtists"),
            "{}",
            server.hits()[0]
        );
    }

    #[test]
    fn auth_message_does_not_echo_server_msg() {
        // Fixed strings only — no server text, no dynamic content, no '\n'
        // (a newline would allow message-forging in multi-line UI surfaces).
        for code in 0..100u64 {
            let info = subsonic_error_info(code);
            assert!(!info.message.contains('\n'), "code {code}");
            assert!(!info.message.contains("Token mismatch"), "code {code}");
        }
        // Out-of-spec code ⇒ generic fallback, never a specific claim.
        assert_eq!(subsonic_error_info(999).kind, SubsonicErrorKind::Generic);
        assert_eq!(
            subsonic_error_info(999).message,
            "Server rejected the request."
        );
    }

    #[test]
    fn spec_error_codes_map_to_expected_kind_and_message() {
        // Verified against https://docs.subsonic.org/pages/api.jsp — the nine
        // officially defined codes, their branch kinds, and fixed messages.
        let cases: &[(u64, SubsonicErrorKind, &str)] = &[
            (
                0,
                SubsonicErrorKind::Generic,
                "A generic error occurred on the server.",
            ),
            (
                10,
                SubsonicErrorKind::Generic,
                "Required parameter missing — server may be incompatible.",
            ),
            (
                20,
                SubsonicErrorKind::Generic,
                "Incompatible Subsonic API version — client must upgrade.",
            ),
            (
                30,
                SubsonicErrorKind::Generic,
                "Incompatible Subsonic API version — server must upgrade.",
            ),
            (40, SubsonicErrorKind::Reauth, "Wrong username or password."),
            (
                41,
                SubsonicErrorKind::Reauth,
                "Token authentication is not supported for LDAP users.",
            ),
            (
                50,
                SubsonicErrorKind::Permission,
                "User is not authorized for this operation.",
            ),
            (
                60,
                SubsonicErrorKind::Generic,
                "Subsonic server trial period is over — please upgrade.",
            ),
            (
                70,
                SubsonicErrorKind::NotFound,
                "The requested data was not found.",
            ),
        ];
        for &(code, kind, message) in cases {
            let info = subsonic_error_info(code);
            assert_eq!(info.code, code, "code {code}");
            assert_eq!(info.kind, kind, "code {code}");
            assert_eq!(info.message, message, "code {code}");
        }
    }

    #[test]
    fn code_40_is_reauth_wrong_password_not_session_expired() {
        // Regression: 40 used to be mapped to a session-expiry wording —
        // wrong; the spec says 40 = wrong username or password, and it must
        // branch as Reauth so the frontend can trigger a re-auth prompt.
        let info = subsonic_error_info(40);
        assert_eq!(info.kind, SubsonicErrorKind::Reauth);
        assert_eq!(info.message, "Wrong username or password.");
        // Canaries for the old wrong wording (built by concatenation so the
        // source itself never contains it):
        let canary = concat!("Session", " expired");
        assert!(!info.message.contains(canary));
        assert!(!info.message.contains(concat!("sign in", " again")));
    }

    #[test]
    fn out_of_spec_codes_are_not_in_the_table() {
        // Codes 21/22/23/24/42/51/52 were previously invented here; the
        // official spec does not define them (nor 2/11/16), so they must all
        // map to Generic with the generic message.
        for code in [2u64, 11, 16, 21, 22, 23, 24, 42, 51, 52] {
            let info = subsonic_error_info(code);
            assert_eq!(info.kind, SubsonicErrorKind::Generic, "code {code}");
            assert_eq!(info.message, "Server rejected the request.", "code {code}");
        }
    }

    #[test]
    fn error_kind_serializes_for_frontend_branching() {
        // The branch enum carries a machine-readable name the webview can
        // switch on (camelCase: "reauth" / "permission" / "notFound" / …).
        let json = serde_json::to_value(subsonic_error_info(40)).unwrap();
        assert_eq!(json["kind"], "reauth");
        assert_eq!(json["code"], 40);
        assert_eq!(json["message"], "Wrong username or password.");
        assert_eq!(
            serde_json::to_value(SubsonicErrorKind::Permission).unwrap(),
            "permission"
        );
        assert_eq!(
            serde_json::to_value(SubsonicErrorKind::NotFound).unwrap(),
            "notFound"
        );
    }

    #[test]
    fn code_30_is_generic_not_transient() {
        // Spec: 30 = "server must upgrade" — a permanent incompatibility,
        // not something a retry fixes. Nothing in the spec is transient.
        let info = subsonic_error_info(30);
        assert_eq!(info.kind, SubsonicErrorKind::Generic);
    }

    #[test]
    fn max_metadata_bytes_is_20_mb() {
        assert_eq!(MAX_METADATA_BYTES, 20 * 1024 * 1024);
    }

    #[test]
    fn error_from_reqwest_strips_url() {
        // Verify that reqwest errors don't leak URLs with credentials
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(1))
            .build()
            .unwrap();
        // The error conversion should produce a generic message, not the URL
        // We test the AppError::From<reqwest::Error> implementation
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let result = runtime.block_on(async {
            client
                .get("http://localhost:99999/nonexistent")
                .send()
                .await
        });
        assert!(result.is_err());
        let app_err: AppError = result.unwrap_err().into();
        let msg = app_err.to_string();
        // Should not contain the full URL with potential credentials
        assert!(!msg.contains("localhost:99999"));
        // Should contain a generic error category
        assert!(
            msg.contains("Network error")
                || msg.contains("Connection failed")
                || msg.contains("timed out")
        );
    }

    // ── Discovery endpoints ────────────────────────────────────────────────

    #[test]
    fn deserialize_similar_songs2_happy_path() {
        let json = r#"{
            "subsonic-response": {
                "status": "ok",
                "similarSongs2": {
                    "song": [
                        { "id": "tr-1", "title": "Paranoid Android", "duration": 382 },
                        { "id": "tr-2", "title": "Karma Police" }
                    ]
                }
            }
        }"#;
        let res: SubsonicResponse<SimilarSongs2Data> = serde_json::from_str(json).unwrap();
        assert_eq!(res.subsonic_response.status, "ok");
        let songs = res.subsonic_response.data.unwrap().similar_songs2.song;
        assert_eq!(songs.len(), 2);
        assert_eq!(songs[0].id, "tr-1");
        assert_eq!(songs[0].duration, Some(382));
        assert_eq!(songs[1].duration, None);
    }

    #[test]
    fn deserialize_random_and_top_songs_empty_when_absent() {
        // A server that answers ok but omits the payload (some proxies do this).
        let json = r#"{ "subsonic-response": { "status": "ok" } }"#;
        let res: SubsonicResponse<RandomSongsData> = serde_json::from_str(json).unwrap();
        assert!(res
            .subsonic_response
            .data
            .unwrap()
            .random_songs
            .song
            .is_empty());

        let res: SubsonicResponse<TopSongsData> = serde_json::from_str(json).unwrap();
        assert!(res
            .subsonic_response
            .data
            .unwrap()
            .top_songs
            .song
            .is_empty());
    }

    #[test]
    fn deserialize_now_playing_entry_maps_camel_case_fields() {
        let json = r#"{
            "subsonic-response": {
                "status": "ok",
                "nowPlaying": [
                    {
                        "id": "tr-9",
                        "title": "Karma Police",
                        "artist": "Radiohead",
                        "album": "OK Computer",
                        "duration": 260,
                        "coverArt": "al-1",
                        "username": "alice",
                        "playerName": "Phone"
                    }
                ]
            }
        }"#;
        let res: SubsonicResponse<NowPlayingData> = serde_json::from_str(json).unwrap();
        let entries = res.subsonic_response.data.unwrap().now_playing;
        assert_eq!(entries.len(), 1);
        let e = &entries[0];
        assert_eq!(e.id, "tr-9");
        assert_eq!(e.cover_art.as_deref(), Some("al-1"));
        assert_eq!(e.username.as_deref(), Some("alice"));
        assert_eq!(e.player_name.as_deref(), Some("Phone"));
    }

    // --- ticket 38: music folder plumbing + getSong parse -----------------

    #[test]
    fn append_music_folder_appends_int_id() {
        assert_eq!(
            append_music_folder("http://x/rest/ping?u=a".into(), Some(3)),
            "http://x/rest/ping?u=a&musicFolderId=3"
        );
    }

    #[test]
    fn append_music_folder_omits_when_none() {
        let url = "http://x/rest/ping?u=a".to_string();
        assert_eq!(append_music_folder(url.clone(), None), url);
    }

    #[test]
    fn get_song_payload_parses_child_with_user_rating() {
        let json = r#"{"subsonic-response": {"status":"ok","version":"1.16.1",
            "song": {"id":"tr-1","title":"Karma Police","duration":262,"userRating":4}}}"#;
        let res: SubsonicResponse<SongData> = serde_json::from_str(json).unwrap();
        let song = res.subsonic_response.data.unwrap().song;
        assert_eq!(song.id, "tr-1");
        assert_eq!(song.duration, Some(262));
        assert_eq!(song.user_rating, Some(4));
    }

    #[test]
    fn music_folders_payload_parses_int_ids() {
        let json = r#"{"subsonic-response": {"status":"ok","version":"1.16.1",
            "musicFolders": {"musicFolder": [{"id":1,"name":"Music"},{"id":2,"name":"Audiobooks"}]}}}"#;
        let res: SubsonicResponse<MusicFoldersData> = serde_json::from_str(json).unwrap();
        let folders = res
            .subsonic_response
            .data
            .unwrap()
            .music_folders
            .music_folder;
        assert_eq!(folders.len(), 2);
        assert_eq!(folders[0].id, 1);
        assert_eq!(folders[1].name, "Audiobooks");
    }

    #[test]
    fn music_directory_payload_separates_folders_from_songs() {
        // A `getMusicDirectory` listing mixes both: `isDir` children are
        // folders to open, the rest are songs. They share the `Child` shape,
        // which is why the same `AlbumSong` parses both — and why the folder
        // flag has to be read off the child before `map_remote_song` drops it.
        let json = r#"{"subsonic-response": {"status":"ok","version":"1.16.1",
            "directory": {"id":"ar-1","name":"Radiohead","child":[
                {"id":"al-1","title":"OK Computer","isDir":true,"artist":"Radiohead"},
                {"id":"tr-1","title":"Airbag","artist":"Radiohead","album":"OK Computer",
                 "albumId":"al-1","artistId":"ar-1","duration":284,"suffix":"flac","track":1}
            ]}}}"#;
        let res: SubsonicResponse<DirectoryData> = serde_json::from_str(json).unwrap();
        let dir = res.subsonic_response.data.unwrap().directory;
        assert_eq!(dir.id.as_deref(), Some("ar-1"));
        assert_eq!(dir.name.as_deref(), Some("Radiohead"));
        assert_eq!(dir.child.len(), 2);
        assert!(dir.child[0].is_dir, "isDir child must read as a folder");
        assert!(!dir.child[1].is_dir, "a song must never read as a folder");
        assert_eq!(dir.child[1].song.album_id.as_deref(), Some("al-1"));
        assert_eq!(dir.child[1].song.artist_id.as_deref(), Some("ar-1"));
        assert_eq!(dir.child[1].song.duration, Some(284));
    }

    #[test]
    fn a_directory_with_no_children_is_empty_not_an_error() {
        let json = r#"{"subsonic-response": {"status":"ok","version":"1.16.1",
            "directory": {"id":"al-9","name":"Empty"}}}"#;
        let res: SubsonicResponse<DirectoryData> = serde_json::from_str(json).unwrap();
        let dir = res.subsonic_response.data.unwrap().directory;
        assert!(dir.child.is_empty());
    }

    // --- ticket 36: smart playlist detection (Navidrome's emission) --------

    #[test]
    fn playlist_smart_requires_readonly_and_valid_until() {
        let parse = |json: &str| -> Playlist { serde_json::from_str(json).unwrap() };
        // Navidrome smart playlist: readonly=true + validUntil present.
        let smart = parse(
            r#"{"id":"p1","name":"Smart","owner":"a","songCount":0,
                "readonly":true,"validUntil":"2026-01-01T00:00:00Z"}"#,
        );
        assert!(smart.is_smart());
        // Shared/non-owned playlist: readonly=true but NO validUntil.
        let shared =
            parse(r#"{"id":"p2","name":"Shared","owner":"b","songCount":0,"readonly":true}"#);
        assert!(!shared.is_smart());
        // Server without the OpenSubsonic extension (pre-0.60 Navidrome):
        // both fields absent → hidden, never faked.
        let legacy = parse(r#"{"id":"p3","name":"Legacy","owner":"c","songCount":0}"#);
        assert!(!legacy.is_smart());
        // Writable playlist with a stray validUntil → not smart (rule is an
        // AND of both signals).
        let writable = parse(
            r#"{"id":"p4","name":"W","owner":"d","songCount":0,
                "readonly":false,"validUntil":"2026-01-01T00:00:00Z"}"#,
        );
        assert!(!writable.is_smart());
    }

    #[test]
    fn discovery_http_404_and_501_are_unsupported() {
        for status in [404u16, 501u16] {
            let r: AppResult<Remote<RandomSongsData>> =
                classify_discovery_body(status, "getRandomSongs", b"");
            assert!(matches!(r, Ok(Remote::Unsupported)), "status {}", status);
        }
    }

    #[test]
    fn discovery_http_error_stays_err() {
        let r: AppResult<Remote<RandomSongsData>> =
            classify_discovery_body(500, "getRandomSongs", b"oops");
        assert!(r.is_err());
    }

    #[test]
    fn discovery_subsonic_code_0_and_30_are_unsupported() {
        for code in [0u64, 30u64] {
            let json = format!(
                r#"{{ "subsonic-response": {{ "status": "failed",
                    "error": {{ "code": {}, "message": "nope" }} }} }}"#,
                code
            );
            let r: AppResult<Remote<RandomSongsData>> =
                classify_discovery_body(200, "getRandomSongs", json.as_bytes());
            assert!(matches!(r, Ok(Remote::Unsupported)), "code {}", code);
        }
    }

    #[test]
    fn discovery_auth_failure_stays_err() {
        // Code 40 must NOT be swallowed as "unsupported", and the raw server
        // message (a session-expiry claim planted here as a canary) must not
        // reach the UI — the fixed spec-accurate string is used instead.
        let json = format!(
            r#"{{ "subsonic-response": {{ "status": "failed",
            "error": {{ "code": 40, "message": "{}" }} }} }}"#,
            concat!("Session", " expired"),
        );
        let r: AppResult<Remote<RandomSongsData>> =
            classify_discovery_body(200, "getRandomSongs", json.as_bytes());
        match r {
            Err(AppError::Network(msg)) => {
                assert_eq!(msg, "getRandomSongs failed: Wrong username or password.");
                assert!(
                    !msg.contains(concat!("Session", " expired")),
                    "must not echo: {msg}"
                );
            }
            other => panic!("expected auth error, got {:?}", other),
        }
    }

    #[test]
    fn discovery_ok_response_is_server_data() {
        let json = r#"{
            "subsonic-response": {
                "status": "ok",
                "randomSongs": { "song": [ { "id": "tr-1", "title": "A" } ] }
            }
        }"#;
        let r: AppResult<Remote<RandomSongsData>> =
            classify_discovery_body(200, "getRandomSongs", json.as_bytes());
        match r {
            Ok(Remote::Server(d)) => assert_eq!(d.random_songs.song.len(), 1),
            other => panic!("expected server data, got {:?}", other),
        }
    }

    #[test]
    fn remote_map_preserves_unsupported() {
        let r: Remote<usize> = Remote::<Vec<String>>::Unsupported.map(|v| v.len());
        assert_eq!(r, Remote::Unsupported);
        let r = Remote::Server(vec!["a".to_string()]).map(|v| v.len());
        assert_eq!(r, Remote::Server(1));
    }

    /// Mock that answers v2 as unsupported and v1 with data — drives the
    /// `getSimilarSongs2` → `getSimilarSongs` fallback in the trait default.
    struct FallbackMock;

    #[allow(async_fn_in_trait)]
    impl DiscoveryApiClient for FallbackMock {
        async fn get_similar_songs2(
            &self,
            _auth: &AuthConfig,
            _track_id: &str,
            _count: u32,
        ) -> AppResult<Remote<Vec<AlbumSong>>> {
            Ok(Remote::Unsupported)
        }
        async fn get_similar_songs(
            &self,
            _auth: &AuthConfig,
            _track_id: &str,
            _count: u32,
        ) -> AppResult<Remote<Vec<AlbumSong>>> {
            Ok(Remote::Server(vec![AlbumSong {
                id: "tr-1".into(),
                title: "A".into(),
                ..Default::default()
            }]))
        }
        async fn get_random_songs(
            &self,
            _auth: &AuthConfig,
            _size: u32,
        ) -> AppResult<Remote<Vec<AlbumSong>>> {
            Ok(Remote::Unsupported)
        }
        async fn get_top_songs(
            &self,
            _auth: &AuthConfig,
            _artist_name: &str,
            _count: u32,
        ) -> AppResult<Remote<Vec<AlbumSong>>> {
            Ok(Remote::Unsupported)
        }
        async fn get_now_playing(
            &self,
            _auth: &AuthConfig,
        ) -> AppResult<Remote<Vec<NowPlayingEntry>>> {
            Ok(Remote::Unsupported)
        }
    }

    /// Mock whose v2 succeeds — the v1 fallback must NOT be consulted.
    struct NoFallbackMock;

    #[allow(async_fn_in_trait)]
    impl DiscoveryApiClient for NoFallbackMock {
        async fn get_similar_songs2(
            &self,
            _auth: &AuthConfig,
            _track_id: &str,
            _count: u32,
        ) -> AppResult<Remote<Vec<AlbumSong>>> {
            Ok(Remote::Server(vec![AlbumSong {
                id: "tr-2".into(),
                title: "B".into(),
                ..Default::default()
            }]))
        }
        async fn get_similar_songs(
            &self,
            _auth: &AuthConfig,
            _track_id: &str,
            _count: u32,
        ) -> AppResult<Remote<Vec<AlbumSong>>> {
            panic!("v1 fallback must not run when v2 succeeds");
        }
        async fn get_random_songs(
            &self,
            _auth: &AuthConfig,
            _size: u32,
        ) -> AppResult<Remote<Vec<AlbumSong>>> {
            Ok(Remote::Unsupported)
        }
        async fn get_top_songs(
            &self,
            _auth: &AuthConfig,
            _artist_name: &str,
            _count: u32,
        ) -> AppResult<Remote<Vec<AlbumSong>>> {
            Ok(Remote::Unsupported)
        }
        async fn get_now_playing(
            &self,
            _auth: &AuthConfig,
        ) -> AppResult<Remote<Vec<NowPlayingEntry>>> {
            Ok(Remote::Unsupported)
        }
    }

    #[tokio::test]
    async fn similar_songs_falls_back_to_v1_when_v2_unsupported() {
        let r = FallbackMock
            .get_similar_songs_with_fallback(&auth(), "tr-x", 10)
            .await
            .unwrap();
        match r {
            Remote::Server(songs) => assert_eq!(songs[0].id, "tr-1"),
            Remote::Unsupported => panic!("expected fallback data"),
        }
    }

    #[tokio::test]
    async fn similar_songs_skips_fallback_when_v2_supported() {
        let r = NoFallbackMock
            .get_similar_songs_with_fallback(&auth(), "tr-x", 10)
            .await
            .unwrap();
        match r {
            Remote::Server(songs) => assert_eq!(songs[0].id, "tr-2"),
            Remote::Unsupported => panic!("expected v2 data"),
        }
    }

    // ── Ticket 37: lyrics fallback (OpenSubsonic primary → legacy getLyrics) ──

    #[test]
    fn legacy_lyrics_parses_into_structured_entry() {
        // \r\n must be stripped by the line split, attribution carried over.
        let json = r#"{
            "subsonic-response": {
                "status": "ok",
                "lyrics": {
                    "artist": "Some Artist",
                    "title": "Some Title",
                    "value": "first line\r\nsecond line"
                }
            }
        }"#;
        let r: AppResult<Remote<LegacyLyricsData>> =
            classify_discovery_body(200, "getLyrics", json.as_bytes());
        match r {
            Ok(Remote::Server(data)) => {
                let entries = legacy_lyrics_to_entries(data.lyrics);
                assert_eq!(entries.len(), 1);
                let e = &entries[0];
                assert_eq!(e.display_artist.as_deref(), Some("Some Artist"));
                assert_eq!(e.display_title.as_deref(), Some("Some Title"));
                assert_eq!(e.synced, Some(false));
                assert_eq!(e.line.len(), 2);
                assert_eq!(e.line[0].value, "first line");
                assert_eq!(e.line[1].value, "second line");
                assert!(e.line.iter().all(|l| l.start.is_none()));
            }
            other => panic!("expected legacy server data, got {:?}", other),
        }
    }

    #[test]
    fn legacy_missing_or_blank_lyrics_is_no_lyrics() {
        // The legacy API answers "no match" with an empty/absent element —
        // that is a normal empty result, never an error.
        let bodies = [
            r#"{"subsonic-response": {"status": "ok"}}"#,
            r#"{"subsonic-response": {"status": "ok", "lyrics": {}}}"#,
            r#"{"subsonic-response": {"status": "ok", "lyrics": {"value": "  \n "}}}"#,
        ];
        for body in bodies {
            let r: AppResult<Remote<LegacyLyricsData>> =
                classify_discovery_body(200, "getLyrics", body.as_bytes());
            match r {
                Ok(Remote::Server(data)) => {
                    assert!(
                        legacy_lyrics_to_entries(data.lyrics).is_empty(),
                        "no match must be empty, body: {body}"
                    );
                }
                other => panic!("expected server data, got {:?}", other),
            }
        }
        assert!(legacy_lyrics_to_entries(None).is_empty());
    }

    #[test]
    fn lyrics_primary_unsupported_classify() {
        // HTTP 404 (endpoint absent) and Subsonic code 30 (server not
        // compatible) both mean "primary unavailable" → fallback trigger.
        let r: AppResult<Remote<LyricsData>> =
            classify_discovery_body(404, "getLyricsBySongId", b"");
        assert!(matches!(r, Ok(Remote::Unsupported)));
        let json = r#"{
            "subsonic-response": {
                "status": "failed",
                "error": { "code": 30, "message": "nope" }
            }
        }"#;
        let r: AppResult<Remote<LyricsData>> =
            classify_discovery_body(200, "getLyricsBySongId", json.as_bytes());
        assert!(matches!(r, Ok(Remote::Unsupported)));
    }

    #[test]
    fn lyrics_primary_ok_classify() {
        let json = r#"{
            "subsonic-response": {
                "status": "ok",
                "lyricsList": {
                    "structuredLyrics": [
                        { "lang": "eng", "line": [ { "value": "hello" } ] }
                    ]
                }
            }
        }"#;
        let r: AppResult<Remote<LyricsData>> =
            classify_discovery_body(200, "getLyricsBySongId", json.as_bytes());
        match r {
            Ok(Remote::Server(d)) => {
                let entries = d
                    .lyrics_list
                    .map(|l| l.structured_lyrics)
                    .unwrap_or_default();
                assert_eq!(entries.len(), 1);
                assert_eq!(entries[0].line[0].value, "hello");
            }
            other => panic!("expected server data, got {:?}", other),
        }
    }

    #[test]
    fn legacy_auth_failure_stays_err() {
        // Auth errors must NOT degrade to "no lyrics" — and the raw server
        // message (planted canary) must not leak; the fixed spec string wins.
        let json = r#"{
            "subsonic-response": {
                "status": "failed",
                "error": { "code": 40, "message": "SuperSecretBackendText" }
            }
        }"#;
        let r: AppResult<Remote<LegacyLyricsData>> =
            classify_discovery_body(200, "getLyrics", json.as_bytes());
        match r {
            Err(AppError::Network(msg)) => {
                assert_eq!(msg, "getLyrics failed: Wrong username or password.");
                assert!(
                    !msg.contains("SuperSecretBackendText"),
                    "must not echo: {msg}"
                );
            }
            other => panic!("expected auth error, got {:?}", other),
        }
    }

    /// Primary unsupported, legacy answers — the ticket-37 fallback path.
    struct LegacyFallbackMock;

    #[allow(async_fn_in_trait)]
    impl LyricsApiClient for LegacyFallbackMock {
        async fn get_lyrics(
            &self,
            _auth: &AuthConfig,
            _song_id: &str,
        ) -> AppResult<Remote<Vec<StructuredLyrics>>> {
            Ok(Remote::Unsupported)
        }
        async fn get_lyrics_legacy(
            &self,
            _auth: &AuthConfig,
            _artist: &str,
            _title: &str,
        ) -> AppResult<Vec<StructuredLyrics>> {
            Ok(vec![StructuredLyrics {
                synced: Some(false),
                line: vec![LyricsLine {
                    start: None,
                    value: "legacy lyrics".into(),
                }],
                ..Default::default()
            }])
        }
    }

    /// Primary answers — the legacy fallback must NOT be consulted.
    struct PrimaryOnlyMock;

    #[allow(async_fn_in_trait)]
    impl LyricsApiClient for PrimaryOnlyMock {
        async fn get_lyrics(
            &self,
            _auth: &AuthConfig,
            _song_id: &str,
        ) -> AppResult<Remote<Vec<StructuredLyrics>>> {
            Ok(Remote::Server(vec![StructuredLyrics {
                line: vec![LyricsLine {
                    start: None,
                    value: "primary".into(),
                }],
                ..Default::default()
            }]))
        }
        async fn get_lyrics_legacy(
            &self,
            _auth: &AuthConfig,
            _artist: &str,
            _title: &str,
        ) -> AppResult<Vec<StructuredLyrics>> {
            panic!("legacy fallback must not run when primary answers");
        }
    }

    /// Both paths exhausted: primary unavailable, legacy has no match.
    struct LegacyEmptyMock;

    #[allow(async_fn_in_trait)]
    impl LyricsApiClient for LegacyEmptyMock {
        async fn get_lyrics(
            &self,
            _auth: &AuthConfig,
            _song_id: &str,
        ) -> AppResult<Remote<Vec<StructuredLyrics>>> {
            Ok(Remote::Unsupported)
        }
        async fn get_lyrics_legacy(
            &self,
            _auth: &AuthConfig,
            _artist: &str,
            _title: &str,
        ) -> AppResult<Vec<StructuredLyrics>> {
            Ok(Vec::new())
        }
    }

    #[tokio::test]
    async fn lyrics_falls_back_to_legacy_when_primary_unsupported() {
        let entries = LegacyFallbackMock
            .get_lyrics_with_fallback(&auth(), "tr-x", Some("Artist"), Some("Title"))
            .await
            .unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].line[0].value, "legacy lyrics");
    }

    #[tokio::test]
    async fn lyrics_skips_legacy_when_primary_supported() {
        let entries = PrimaryOnlyMock
            .get_lyrics_with_fallback(&auth(), "tr-x", Some("Artist"), Some("Title"))
            .await
            .unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].line[0].value, "primary");
    }

    #[tokio::test]
    async fn lyrics_without_hint_returns_empty() {
        // No local artist/title → no fallback possible (and legacy must not
        // be attempted with empty params); unavailability is `[]`.
        let entries = LegacyFallbackMock
            .get_lyrics_with_fallback(&auth(), "tr-x", None, None)
            .await
            .unwrap();
        assert!(entries.is_empty());
    }

    #[tokio::test]
    async fn lyrics_both_paths_empty_is_unavailable() {
        // Neither endpoint has lyrics → same empty result the frontend
        // already renders as "No lyrics available for this track."
        let entries = LegacyEmptyMock
            .get_lyrics_with_fallback(&auth(), "tr-x", Some("Artist"), Some("Title"))
            .await
            .unwrap();
        assert!(entries.is_empty());
    }

    /// The frontend's `makeServerId` must produce exactly these strings: the
    /// id is the scope key for every local row, so a divergence mixes two
    /// servers' libraries. One fixture, asserted from both languages
    /// (`src/lib/services/__tests__/auth.test.ts`), so they can only drift
    /// together.
    #[test]
    fn server_id_matches_the_cross_language_fixture() {
        #[derive(serde::Deserialize)]
        struct Case {
            url: String,
            user: String,
            id: String,
        }
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../tests/fixtures/server_id.json")).unwrap();
        assert!(!cases.is_empty(), "fixture must not be empty");
        for c in cases {
            let auth = AuthConfig {
                server_url: c.url.clone(),
                username: c.user.clone(),
                token: String::new(),
                salt: String::new(),
            };
            assert_eq!(auth.server_id(), c.id, "url={} user={}", c.url, c.user);
        }
    }

    #[test]
    fn save_play_queue_url_repeats_id_in_play_order() {
        let ids = vec!["a/1".to_string(), "b 2".to_string()];
        let url = save_play_queue_url(&auth(), &ids, "b 2", 1234).expect("url");
        assert!(url.contains("/rest/savePlayQueue?"), "url: {url}");
        assert!(url.contains("&id=a%2F1&id=b%202"), "url: {url}");
        assert!(url.contains("&current=b%202"), "url: {url}");
        assert!(url.contains("&position=1234"), "url: {url}");
    }

    #[test]
    fn save_play_queue_url_skips_an_empty_queue() {
        assert!(save_play_queue_url(&auth(), &[], "a", 0).is_none());
    }

    #[test]
    fn save_play_queue_url_clamps_a_negative_position() {
        let url = save_play_queue_url(&auth(), &["a".to_string()], "a", -5).expect("url");
        assert!(url.contains("&position=0"), "url: {url}");
    }

    #[test]
    fn play_queue_response_parses_current_and_position() {
        let json = r#"{
            "subsonic-response": {
                "status": "ok", "version": "1.16.1",
                "playQueue": {
                    "current": "b", "position": 42000,
                    "entry": [
                        {"id": "a", "title": "A", "duration": 10},
                        {"id": "b", "title": "B", "duration": 20}
                    ]
                }
            }
        }"#;
        let res: SubsonicResponse<PlayQueueData> = serde_json::from_str(json).unwrap();
        let queue = res.subsonic_response.data.unwrap().play_queue;
        assert_eq!(queue.entry.len(), 2);
        assert_eq!(queue.current.as_deref(), Some("b"));
        assert_eq!(queue.position, Some(42000));
    }

    #[test]
    fn jukebox_control_url_formats_actions_and_clamps_gain() {
        let url_get = jukebox_control_url(&auth(), &JukeboxAction::Get);
        assert!(url_get.contains("/rest/jukeboxControl?"));
        assert!(url_get.contains("&action=get"));

        let url_gain = jukebox_control_url(&auth(), &JukeboxAction::SetGain { gain: 1.8 });
        assert!(url_gain.contains("&action=setGain&gain=1.000"));

        let url_skip = jukebox_control_url(
            &auth(),
            &JukeboxAction::Skip {
                index: 2,
                offset: Some(45),
            },
        );
        assert!(url_skip.contains("&action=skip&index=2&offset=45"));

        let url_set = jukebox_control_url(
            &auth(),
            &JukeboxAction::Set {
                song_ids: vec!["s/1".into(), "s 2".into()],
            },
        );
        assert!(url_set.contains("&action=set&id=s%2F1&id=s%202"));
    }

    #[test]
    fn jukebox_response_parses_status_and_playlist() {
        let status_json = r#"{
            "subsonic-response": {
                "status": "ok",
                "version": "1.16.1",
                "jukeboxStatus": {
                    "currentIndex": 1,
                    "playing": true,
                    "gain": 0.75,
                    "position": 34
                }
            }
        }"#;
        let res: SubsonicResponse<JukeboxData> = serde_json::from_str(status_json).unwrap();
        let st = res.subsonic_response.data.unwrap().jukebox_status.unwrap();
        assert_eq!(st.current_index, Some(1));
        assert!(st.playing);
        assert_eq!(st.gain, Some(0.75));
        assert_eq!(st.position, Some(34));
        assert!(st.entry.is_empty());

        let playlist_json = r#"{
            "subsonic-response": {
                "status": "ok",
                "version": "1.16.1",
                "jukeboxPlaylist": {
                    "currentIndex": 0,
                    "playing": false,
                    "gain": 0.5,
                    "position": 0,
                    "entry": [
                        { "id": "tr-1", "title": "Track One", "artist": "Artist", "duration": 210 }
                    ]
                }
            }
        }"#;
        let res: SubsonicResponse<JukeboxData> = serde_json::from_str(playlist_json).unwrap();
        let pl = res
            .subsonic_response
            .data
            .unwrap()
            .jukebox_playlist
            .unwrap();
        assert_eq!(pl.entry.len(), 1);
        assert_eq!(pl.entry[0].id, "tr-1");
        assert!(!pl.playing);
    }

    #[test]
    fn jukebox_over_http_handles_permission_denied_safely() {
        use crate::test_helpers::http_mocks::{DownloadBehavior, DownloadServer};
        use crate::test_helpers::shared::audio_test_runtime;
        let server = DownloadServer::start(DownloadBehavior {
            body: br#"{"subsonic-response":{"status":"failed","version":"1.16.1",
                "error":{"code":50,"message":"Secret server internal reason"}}}"#
                .to_vec(),
            content_type: Some("application/json".into()),
            ..Default::default()
        });
        let auth = AuthConfig {
            server_url: server.base_url(),
            ..auth()
        };
        let err = audio_test_runtime()
            .block_on(SubsonicClient::new().jukebox_control(&auth, &JukeboxAction::Status))
            .expect_err("code 50 should fail");
        let AppError::Network(msg) = err else {
            panic!("Expected Network error");
        };
        assert_eq!(
            msg,
            "jukeboxControl failed: User is not authorized for this operation."
        );
        assert!(!msg.contains("Secret server internal reason"));
    }
}
