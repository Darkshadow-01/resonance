use crate::error::{AppError, AppResult};
use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;
use std::time::Duration;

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
pub trait SubsonicApi {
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
    async fn star(&self, auth: &AuthConfig, id: &str) -> AppResult<()>;
    async fn unstar(&self, auth: &AuthConfig, id: &str) -> AppResult<()>;
    async fn get_scan_status(&self, auth: &AuthConfig) -> AppResult<ScanStatus>;
    async fn get_indexes(
        &self,
        auth: &AuthConfig,
        if_modified_since: Option<i64>,
    ) -> AppResult<Indexes>;
}

pub struct SubsonicClient {
    http: Client,
}

impl Default for SubsonicClient {
    fn default() -> Self {
        Self::new()
    }
}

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
}

#[async_trait]
impl SubsonicApi for SubsonicClient {
    async fn get_artists(&self, auth: &AuthConfig) -> AppResult<Vec<Artist>> {
        let url = build_url(auth, "getArtists");
        let res: SubsonicResponse<ArtistsData> = self.http.get(&url).send().await?.json().await?;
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
        let res: SubsonicResponse<AlbumListData> = self.http.get(&url).send().await?.json().await?;
        if let Some(data) = res.subsonic_response.data {
            Ok(data.album_list2.album)
        } else {
            Ok(Vec::new())
        }
    }

    async fn get_album(&self, auth: &AuthConfig, album_id: &str) -> AppResult<AlbumDetail> {
        let base_url = build_url(auth, "getAlbum");
        let url = format!("{}&id={}", base_url, album_id);
        let res: SubsonicResponse<AlbumDetailData> =
            self.http.get(&url).send().await?.json().await?;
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
        let res: SubsonicResponse<PlaylistsData> = self.http.get(&url).send().await?.json().await?;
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
        let res: SubsonicResponse<PlaylistDetailData> =
            self.http.get(&url).send().await?.json().await?;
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

    async fn star(&self, auth: &AuthConfig, id: &str) -> AppResult<()> {
        let url = format!("{}&id={}", build_url(auth, "star"), id);
        let res: serde_json::Value = self.http.get(&url).send().await?.json().await?;
        check_status(&res, "star")?;
        Ok(())
    }

    async fn unstar(&self, auth: &AuthConfig, id: &str) -> AppResult<()> {
        let url = format!("{}&id={}", build_url(auth, "unstar"), id);
        let res: serde_json::Value = self.http.get(&url).send().await?.json().await?;
        check_status(&res, "unstar")?;
        Ok(())
    }

    async fn get_scan_status(&self, auth: &AuthConfig) -> AppResult<ScanStatus> {
        let url = build_url(auth, "getScanStatus");
        let res: SubsonicResponse<ScanStatusData> =
            self.http.get(&url).send().await?.json().await?;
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
        let res: SubsonicResponse<IndexesData> = self.http.get(&url).send().await?.json().await?;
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

pub fn chrono_now() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .to_string()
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
