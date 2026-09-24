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

/// Subsonic error code → fixed client-side string. Never echo `server_msg` into UI.
/// Raw server messages may be attacker-controlled when the connection is HTTP/MITM.
pub fn user_facing_auth_message(code: u64) -> &'static str {
    match code {
        0 => "Authentication failed.",
        10 => "Required parameter missing — server may be incompatible.",
        20 => "User not found.",
        21 => "Wrong username or password.",
        22 => "Unsupported Subsonic API version.",
        23 => "Server is in trial mode.",
        24 => "License required.",
        30 => "Server not compatible with Resonance.",
        40 => "Session expired — sign in again.",
        41 => "Wrong username or password for this server.",
        42 => "Account temporarily locked.",
        50 => "Track or album not found.",
        51 => "Album not found.",
        52 => "Artist not found.",
        60 => "User is not authorized.",
        70 => "Insufficient permissions.",
        _ => "Authentication failed.",
    }
}

/// Generic non-auth failure surface (still no raw server_msg).
pub fn user_facing_api_message(code: u64) -> &'static str {
    match code {
        0 | 50 => "Request failed on server.",
        10 => "Required parameter missing — server may be incompatible.",
        21 => "Wrong username or password.",
        22 => "Unsupported Subsonic API version.",
        30 => "Server not compatible with Resonance.",
        40 => "Session expired — sign in again.",
        60 => "User is not authorized.",
        70 => "Insufficient permissions.",
        _ => "Server rejected the request.",
    }
}

#[allow(async_fn_in_trait)]
pub trait SyncApiClient: Send + Sync {
    async fn ping(&self, auth: &AuthConfig) -> AppResult<()>;
    async fn get_artists(&self, auth: &AuthConfig) -> AppResult<Vec<Artist>>;
    async fn get_album_list(
        &self,
        auth: &AuthConfig,
        offset: u32,
        size: u32,
    ) -> AppResult<Vec<Album>>;
    async fn get_album(&self, auth: &AuthConfig, album_id: &str) -> AppResult<AlbumDetail>;
    async fn get_playlists(&self, auth: &AuthConfig) -> AppResult<Vec<Playlist>>;
    async fn get_playlist(&self, auth: &AuthConfig, playlist_id: &str)
        -> AppResult<Vec<AlbumSong>>;
    async fn get_scan_status(&self, auth: &AuthConfig) -> AppResult<ScanStatus>;
    async fn get_indexes(
        &self,
        auth: &AuthConfig,
        if_modified_since: Option<i64>,
    ) -> AppResult<Indexes>;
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
}

#[allow(async_fn_in_trait)]
pub trait StarApiClient: Send + Sync {
    async fn star(&self, auth: &AuthConfig, id: &str) -> AppResult<()>;
    async fn unstar(&self, auth: &AuthConfig, id: &str) -> AppResult<()>;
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

#[derive(Deserialize, Serialize, Debug, Clone, Default)]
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

#[allow(async_fn_in_trait)]
pub trait LyricsApiClient: Send + Sync {
    async fn get_lyrics(
        &self,
        auth: &AuthConfig,
        song_id: &str,
    ) -> AppResult<Vec<StructuredLyrics>>;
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
            return Err(AppError::Authentication(
                user_facing_auth_message(code).into(),
            ));
        }

        Ok(())
    }

    async fn get_artists(&self, auth: &AuthConfig) -> AppResult<Vec<Artist>> {
        let url = build_url(auth, "getArtists");
        let res: SubsonicResponse<ArtistsData> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "getArtists",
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
        offset: u32,
        size: u32,
    ) -> AppResult<Vec<Album>> {
        let base_url = build_url(auth, "getAlbumList2");
        let url = format!("{}&type=newest&size={}&offset={}", base_url, size, offset);
        let res: SubsonicResponse<AlbumListData> = self.fetch_json(&url).await?;
        if let Some(data) = res.subsonic_response.data {
            Ok(data.album_list2.album)
        } else {
            Ok(Vec::new())
        }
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
    ) -> AppResult<Indexes> {
        let base_url = build_url(auth, "getIndexes");
        let url = match if_modified_since {
            Some(ts) => format!("{}&ifModifiedSince={}", base_url, ts),
            None => base_url,
        };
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
            "{}&playlistId={}",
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
            "{}&playlistId={}&songId={}",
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

impl LyricsApiClient for SubsonicClient {
    async fn get_lyrics(
        &self,
        auth: &AuthConfig,
        song_id: &str,
    ) -> AppResult<Vec<StructuredLyrics>> {
        let url = format!(
            "{}&id={}",
            build_url(auth, "getLyricsBySongId"),
            urlencoding::encode(song_id)
        );
        let res: SubsonicResponse<LyricsData> = self.fetch_json(&url).await?;
        check_status(
            &res.subsonic_response.status,
            res.subsonic_response.error.as_ref(),
            "getLyricsBySongId",
        )?;
        Ok(res
            .subsonic_response
            .data
            .and_then(|d| d.lyrics_list)
            .map(|l| l.structured_lyrics)
            .unwrap_or_default())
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

fn check_status(status: &str, error: Option<&SubsonicError>, action: &str) -> AppResult<()> {
    if status == "failed" {
        let code = error.and_then(|e| e.code).unwrap_or(0);
        let server_msg = error.map(|e| e.message.as_str()).unwrap_or("unknown");
        // Raw server_msg only for debug logs — UI receives fixed client string.
        tracing::debug!(target: "subsonic", action = action, server_msg = %server_msg, code = code, "api failed");
        return Err(AppError::Network(format!(
            "{} failed: {}",
            action,
            user_facing_api_message(code)
        )));
    }
    Ok(())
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
}

#[derive(Deserialize, Debug, Clone, Default)]
pub struct AlbumDetail {
    #[serde(default)]
    pub song: Vec<AlbumSong>,
}

#[derive(Deserialize, Debug, Clone)]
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
    #[serde(rename = "replayGain")]
    pub replay_gain: Option<ReplayGainData>,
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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::test_helpers::shared::test_auth as auth;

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
        let vectors_path = manifest.join("../test-vectors/subsonic-url.json");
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
    fn check_status_ok_returns_ok() {
        let result = check_status("ok", None, "getArtists");
        assert!(result.is_ok());
    }

    #[test]
    fn check_status_failed_maps_code_to_client_string() {
        let err = SubsonicError {
            message: "Token mismatch".into(),
            code: Some(21),
        };
        let result = check_status("failed", Some(&err), "getArtists");
        assert!(result.is_err());
        match result.unwrap_err() {
            AppError::Network(msg) => {
                assert_eq!(msg, "getArtists failed: Wrong username or password.");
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
        let result = check_status("failed", None, "ping");
        assert!(result.is_err());
        match result.unwrap_err() {
            AppError::Network(msg) => assert_eq!(msg, "ping failed: Request failed on server."),
            other => panic!("Expected Network error, got {:?}", other),
        }
    }

    #[test]
    fn auth_message_does_not_echo_server_msg() {
        assert_eq!(user_facing_auth_message(21), "Wrong username or password.");
        assert_eq!(user_facing_auth_message(999), "Authentication failed.");
        // Codes are fixed strings — never contain dynamic content
        for code in 0..100u64 {
            let s = user_facing_auth_message(code);
            assert!(!s.contains('\n'), "code {code}");
        }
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
}
