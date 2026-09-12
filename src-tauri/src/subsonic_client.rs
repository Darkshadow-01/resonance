use crate::error::{AppError, AppResult};
use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;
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

#[async_trait]
pub trait SyncApiClient {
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
}

#[async_trait]
pub trait StarApiClient {
    async fn star(&self, auth: &AuthConfig, id: &str) -> AppResult<()>;
    async fn unstar(&self, auth: &AuthConfig, id: &str) -> AppResult<()>;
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

#[async_trait]
impl SyncApiClient for SubsonicClient {
    async fn get_artists(&self, auth: &AuthConfig) -> AppResult<Vec<Artist>> {
        let url = build_url(auth, "getArtists");
        let res: SubsonicResponse<ArtistsData> = self.fetch_json(&url).await?;
        if res.subsonic_response.status == "failed" {
            let msg = res
                .subsonic_response
                .error
                .map(|e| e.message)
                .unwrap_or_default();
            return Err(AppError::Network(msg));
        }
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
        let url = format!("{}&id={}", base_url, album_id);
        let res: SubsonicResponse<AlbumDetailData> = self.fetch_json(&url).await?;
        if res.subsonic_response.status == "failed" {
            let msg = res
                .subsonic_response
                .error
                .map(|e| e.message)
                .unwrap_or_default();
            return Err(AppError::Network(msg));
        }
        Ok(res
            .subsonic_response
            .data
            .map(|d| d.album)
            .unwrap_or_default())
    }

    async fn get_playlists(&self, auth: &AuthConfig) -> AppResult<Vec<Playlist>> {
        let url = build_url(auth, "getPlaylists");
        let res: SubsonicResponse<PlaylistsData> = self.fetch_json(&url).await?;
        if res.subsonic_response.status == "failed" {
            let msg = res
                .subsonic_response
                .error
                .map(|e| e.message)
                .unwrap_or_default();
            return Err(AppError::Network(msg));
        }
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
        let url = format!("{}&id={}", base_url, playlist_id);
        let res: SubsonicResponse<PlaylistDetailData> = self.fetch_json(&url).await?;
        if res.subsonic_response.status == "failed" {
            let msg = res
                .subsonic_response
                .error
                .map(|e| e.message)
                .unwrap_or_default();
            return Err(AppError::Network(msg));
        }
        Ok(res
            .subsonic_response
            .data
            .map(|d| d.playlist.entry)
            .unwrap_or_default())
    }

    async fn get_scan_status(&self, auth: &AuthConfig) -> AppResult<ScanStatus> {
        let url = build_url(auth, "getScanStatus");
        let res: SubsonicResponse<ScanStatusData> = self.fetch_json(&url).await?;
        if res.subsonic_response.status == "failed" {
            let msg = res
                .subsonic_response
                .error
                .map(|e| e.message)
                .unwrap_or_default();
            return Err(AppError::Network(msg));
        }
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
        if res.subsonic_response.status == "failed" {
            let msg = res
                .subsonic_response
                .error
                .map(|e| e.message)
                .unwrap_or_default();
            return Err(AppError::Network(msg));
        }
        Ok(res
            .subsonic_response
            .data
            .map(|d| d.indexes)
            .unwrap_or_default())
    }
}

#[async_trait]
impl StarApiClient for SubsonicClient {
    async fn star(&self, auth: &AuthConfig, id: &str) -> AppResult<()> {
        let url = format!("{}&id={}", build_url(auth, "star"), id);
        let res: serde_json::Value = self.fetch_json(&url).await?;
        check_status(&res, "star")?;
        Ok(())
    }

    async fn unstar(&self, auth: &AuthConfig, id: &str) -> AppResult<()> {
        let url = format!("{}&id={}", build_url(auth, "unstar"), id);
        let res: serde_json::Value = self.fetch_json(&url).await?;
        check_status(&res, "unstar")?;
        Ok(())
    }
}

fn check_status(res: &serde_json::Value, action: &str) -> AppResult<()> {
    let status = res
        .pointer("/subsonic-response/status")
        .and_then(|v| v.as_str())
        .unwrap_or("failed");
    if status == "failed" {
        let msg = res
            .pointer("/subsonic-response/error/message")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown error");
        return Err(AppError::Network(format!("{} failed: {}", action, msg)));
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

#[derive(Deserialize, Debug)]
pub struct PlaylistDetailData {
    pub playlist: PlaylistEntries,
}

#[derive(Deserialize, Debug, Default)]
pub struct PlaylistEntries {
    #[serde(default)]
    pub entry: Vec<AlbumSong>,
}

pub fn chrono_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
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

    fn auth() -> AuthConfig {
        AuthConfig {
            server_url: "http://localhost:4533".into(),
            username: "test".into(),
            token: "abc".into(),
            salt: "def".into(),
        }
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
    fn max_metadata_bytes_is_20_mb() {
        assert_eq!(MAX_METADATA_BYTES, 20 * 1024 * 1024);
    }

    #[test]
    fn deserialize_valid_json_succeeds() {
        let json = r#"{"subsonic-response": {"status": "ok"}}"#;
        let res: serde_json::Value = serde_json::from_str(json).unwrap();
        assert_eq!(res.pointer("/subsonic-response/status").unwrap(), "ok");
    }

    #[test]
    fn deserialize_malformed_json_fails() {
        let result = serde_json::from_str::<serde_json::Value>("not valid json {{{");
        assert!(result.is_err());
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
