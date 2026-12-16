use crate::auth::AuthState;
use crate::error::AppResult;
use crate::queries::{AlbumRow, ArtistRow, EntityResults, TrackRow};
use crate::subsonic_client::{
    Album, AlbumSong, Artist, ArtistInfoApiClient, SearchApiClient, SubsonicClient, SyncApiClient,
};
use tauri::State;

const REMOTE_ARTIST_COUNT: u32 = 10;
const REMOTE_ALBUM_COUNT: u32 = 10;
const REMOTE_SONG_COUNT: u32 = 20;

fn map_remote_artist(a: &Artist) -> ArtistRow {
    ArtistRow {
        id: a.id.clone(),
        name: a.name.clone(),
        album_count: a.album_count,
        cover_art: a.cover_art.clone(),
        starred: a.starred.clone(),
    }
}

fn map_remote_album(a: &Album) -> AlbumRow {
    AlbumRow {
        id: a.id.clone(),
        name: a.name.clone(),
        artist: a.artist.clone(),
        artist_id: a.artist_id.clone(),
        song_count: a.song_count,
        duration: a.duration,
        created: a.created.clone(),
        cover_art: a.cover_art.clone(),
        year: a.year,
        genre: a.genre.clone(),
        starred: a.starred.clone(),
        // AlbumID3 `userRating: 0` means unrated (no omitempty) — store NULL.
        rating: a.user_rating.filter(|&r| r > 0),
    }
}

pub(crate) fn map_remote_song(s: &AlbumSong) -> TrackRow {
    let rg = s.replay_gain.as_ref();
    TrackRow {
        id: s.id.clone(),
        title: s.title.clone(),
        album: s.album.clone(),
        artist: s.artist.clone(),
        track: s.track,
        year: s.year,
        genre: s.genre.clone(),
        cover_art: s.cover_art.clone(),
        size: s.size,
        duration: s.duration.unwrap_or(0),
        bit_rate: s.bit_rate,
        path: s.path.clone(),
        album_id: s.album_id.clone(),
        artist_id: s.artist_id.clone(),
        starred: s.starred.clone(),
        track_gain: rg.and_then(|g| g.track_gain),
        album_gain: rg.and_then(|g| g.album_gain),
        track_peak: rg.and_then(|g| g.track_peak),
        album_peak: rg.and_then(|g| g.album_peak),
        rating: s.user_rating.filter(|&r| r > 0),
        bit_depth: s.bit_depth,
        sampling_rate: s.sampling_rate,
        channel_count: s.channel_count,
        suffix: s.suffix.clone(),
    }
}

/// Server-side search3 fallback (TRD: local FTS5 empty → search3).
///
/// Gated by the persistent rate limiter (ticket 09): remote search is an
/// unauthenticated-from-the-UI-path request the user can fire in a loop, so
/// it respects the same per-server lockout as ping/sync. No counters are
/// recorded here — a failed search is not a credential guess.
#[tauri::command]
pub async fn search_remote(
    query: String,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
    rate_limit: State<'_, crate::commands::rate_limit::RateLimitState>,
) -> AppResult<EntityResults> {
    let auth = auth_state.get()?;
    rate_limit.check(&auth.server_id(), &auth.username)?;
    let result = client
        .search3(
            &auth,
            &query,
            REMOTE_ARTIST_COUNT,
            REMOTE_ALBUM_COUNT,
            REMOTE_SONG_COUNT,
        )
        .await?;
    Ok(EntityResults {
        artists: result.artist.iter().map(map_remote_artist).collect(),
        albums: result.album.iter().map(map_remote_album).collect(),
        tracks: result.song.iter().map(map_remote_song).collect(),
    })
}

/// Server `getAlbumList2` for home shelves (`recent`, `frequent`, …).
/// Not written to local DB — shelf-only, non-fatal when offline. Scoped to
/// the selected library like every other library read (ticket 38).
#[tauri::command]
pub async fn get_album_list_remote(
    list_type: String,
    size: u32,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
    rate_limit: State<'_, crate::commands::rate_limit::RateLimitState>,
    db_state: State<'_, crate::db::DbState>,
) -> AppResult<Vec<AlbumRow>> {
    let auth = auth_state.get()?;
    rate_limit.check(&auth.server_id(), &auth.username)?;
    let music_folder = crate::commands::sync::read_music_folder(&db_state);
    let albums = client
        .get_album_list(&auth, &list_type, 0, size, music_folder)
        .await?;
    Ok(albums.iter().map(map_remote_album).collect())
}

#[derive(serde::Serialize, Debug)]
pub struct ArtistInfoPayload {
    pub bio: Option<String>,
    pub image_url: Option<String>,
}

/// Strip HTML tags from server bio text (displayed as plain text — never `{@html}`).
fn strip_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for c in input.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Artist bio/image via `getArtistInfo2`. Empty when server unsupported/offline.
#[tauri::command]
pub async fn get_artist_info(
    artist_id: String,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
    rate_limit: State<'_, crate::commands::rate_limit::RateLimitState>,
) -> AppResult<ArtistInfoPayload> {
    let auth = auth_state.get()?;
    rate_limit.check(&auth.server_id(), &auth.username)?;
    let info = client.get_artist_info2(&auth, &artist_id).await?;
    let bio = info
        .bio
        .as_deref()
        .map(strip_html)
        .filter(|s| !s.is_empty());
    let image_url = info
        .artist_image_url
        .or(info.medium_image_url)
        .or(info.large_image_url);
    Ok(ArtistInfoPayload { bio, image_url })
}

#[derive(serde::Serialize, Debug)]
pub struct AlbumFallbackPayload {
    pub album: AlbumRow,
    pub tracks: Vec<TrackRow>,
}

/// Server `getAlbum` when album is not in local DB (e.g. search3 result before sync).
#[tauri::command]
pub async fn get_album_fallback(
    album_id: String,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
    rate_limit: State<'_, crate::commands::rate_limit::RateLimitState>,
) -> AppResult<AlbumFallbackPayload> {
    let auth = auth_state.get()?;
    rate_limit.check(&auth.server_id(), &auth.username)?;
    let detail = client.get_album(&auth, &album_id).await?;
    let album = AlbumRow {
        id: detail.id.clone().unwrap_or_else(|| album_id.clone()),
        name: detail
            .name
            .clone()
            .unwrap_or_else(|| "Unknown album".into()),
        artist: detail.artist.clone().unwrap_or_default(),
        artist_id: detail.artist_id.clone().unwrap_or_default(),
        song_count: detail.song_count.or(Some(detail.song.len() as i32)),
        duration: detail.duration,
        created: detail.created.clone(),
        cover_art: detail.cover_art.clone().or_else(|| detail.id.clone()),
        year: detail.year,
        genre: detail.genre.clone(),
        starred: detail.starred.clone(),
        // Transient (never written to the DB) — rating comes from local rows.
        rating: None,
    };
    let tracks = detail.song.iter().map(map_remote_song).collect();
    Ok(AlbumFallbackPayload { album, tracks })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::subsonic_client::{Album, AlbumSong, Artist};

    fn sample_artist() -> Artist {
        Artist {
            id: "ar-1".into(),
            name: "Radiohead".into(),
            album_count: Some(9),
            cover_art: Some("ar-1".into()),
            artist_image_url: None,
            starred: Some("2024-01-01".into()),
        }
    }

    fn sample_album() -> Album {
        Album {
            id: "al-1".into(),
            name: "OK Computer".into(),
            artist: "Radiohead".into(),
            artist_id: "ar-1".into(),
            song_count: Some(12),
            duration: Some(3180),
            created: Some("2024-01-01".into()),
            cover_art: Some("al-1".into()),
            year: Some(1997),
            genre: Some("Alt Rock".into()),
            starred: Some("2024-01-01".into()),
            user_rating: None,
        }
    }

    fn sample_song() -> AlbumSong {
        AlbumSong {
            id: "tr-1".into(),
            title: "Paranoid Android".into(),
            album: Some("OK Computer".into()),
            artist: Some("Radiohead".into()),
            track: Some(2),
            year: Some(1997),
            genre: Some("Alt Rock".into()),
            cover_art: Some("al-1".into()),
            size: Some(10_000_000),
            duration: Some(382),
            bit_rate: Some(320),
            path: None,
            album_id: Some("al-1".into()),
            artist_id: Some("ar-1".into()),
            starred: None,
            replay_gain: None,
            user_rating: None,
            ..Default::default()
        }
    }

    #[test]
    fn maps_artist_fields() {
        let row = map_remote_artist(&sample_artist());
        assert_eq!(row.id, "ar-1");
        assert_eq!(row.name, "Radiohead");
        assert_eq!(row.album_count, Some(9));
        assert_eq!(row.cover_art.as_deref(), Some("ar-1"));
        assert_eq!(row.starred.as_deref(), Some("2024-01-01"));
    }

    #[test]
    fn maps_album_fields() {
        let row = map_remote_album(&sample_album());
        assert_eq!(row.id, "al-1");
        assert_eq!(row.artist_id, "ar-1");
        assert_eq!(row.year, Some(1997));
        assert_eq!(row.genre.as_deref(), Some("Alt Rock"));
        assert_eq!(row.song_count, Some(12));
    }

    #[test]
    fn maps_song_fields_with_duration_default() {
        let row = map_remote_song(&sample_song());
        assert_eq!(row.id, "tr-1");
        assert_eq!(row.title, "Paranoid Android");
        assert_eq!(row.duration, 382);
        assert_eq!(row.album_id.as_deref(), Some("al-1"));

        let mut no_duration = sample_song();
        no_duration.duration = None;
        assert_eq!(map_remote_song(&no_duration).duration, 0);
    }

    #[test]
    fn deserialize_search3_happy_path() {
        let json = r#"{
            "subsonic-response": {
                "status": "ok",
                "searchResult3": {
                    "artist": [{ "id": "ar-1", "name": "Radiohead", "albumCount": 9 }],
                    "album": [{
                        "id": "al-1", "name": "OK Computer", "artist": "Radiohead",
                        "artistId": "ar-1", "songCount": 12, "duration": 3180,
                        "created": "2024-01-01", "coverArt": "al-1",
                        "year": 1997, "genre": "Rock"
                    }],
                    "song": [{
                        "id": "tr-1", "title": "Paranoid Android", "album": "OK Computer",
                        "artist": "Radiohead", "track": 2, "year": 1997,
                        "genre": "Rock", "coverArt": "al-1", "size": 1,
                        "duration": 382, "bitRate": 320, "path": "/x.mp3",
                        "albumId": "al-1", "artistId": "ar-1"
                    }]
                }
            }
        }"#;
        let res: crate::subsonic_client::SubsonicResponse<
            crate::subsonic_client::SearchResult3Data,
        > = serde_json::from_str(json).unwrap();
        let data = res.subsonic_response.data.unwrap().search_result3;
        assert_eq!(data.artist.len(), 1);
        assert_eq!(data.album.len(), 1);
        assert_eq!(data.song.len(), 1);
        assert_eq!(data.song[0].title, "Paranoid Android");
    }

    #[test]
    fn deserialize_search3_empty() {
        let json = r#"{ "subsonic-response": { "status": "ok" } }"#;
        let res: crate::subsonic_client::SubsonicResponse<
            crate::subsonic_client::SearchResult3Data,
        > = serde_json::from_str(json).unwrap();
        let data = res
            .subsonic_response
            .data
            .map(|d| d.search_result3)
            .unwrap_or_default();
        assert!(data.artist.is_empty());
        assert!(data.album.is_empty());
        assert!(data.song.is_empty());
    }

    #[test]
    fn strip_html_removes_tags_and_collapses_whitespace() {
        assert_eq!(strip_html("<p>Hello <b>world</b></p>"), "Hello world");
        assert_eq!(strip_html("plain text"), "plain text");
        assert_eq!(strip_html("<a href='x'>link</a>"), "link");
        assert_eq!(strip_html("  spaced   out  "), "spaced out");
    }

    #[test]
    fn deserialize_artist_info2_happy_path() {
        let json = r#"{
            "subsonic-response": {
                "status": "ok",
                "artistInfo2": {
                    "bio": "<p>English rock band</p>",
                    "largeImageUrl": "https://img/large.jpg",
                    "mediumImageUrl": "https://img/med.jpg",
                    "artistImageUrl": "https://img/artist.jpg"
                }
            }
        }"#;
        let res: crate::subsonic_client::SubsonicResponse<crate::subsonic_client::ArtistInfo2Data> =
            serde_json::from_str(json).unwrap();
        let info = res.subsonic_response.data.unwrap().artist_info2.unwrap();
        assert_eq!(info.bio.as_deref(), Some("<p>English rock band</p>"));
        assert_eq!(
            info.artist_image_url.as_deref(),
            Some("https://img/artist.jpg")
        );
    }

    #[test]
    fn deserialize_artist_info2_empty() {
        let json = r#"{ "subsonic-response": { "status": "ok" } }"#;
        let res: crate::subsonic_client::SubsonicResponse<crate::subsonic_client::ArtistInfo2Data> =
            serde_json::from_str(json).unwrap();
        assert!(res
            .subsonic_response
            .data
            .and_then(|d| d.artist_info2)
            .is_none());
    }

    #[test]
    fn deserialize_album_detail_includes_metadata_and_songs() {
        let json = r#"{
            "id": "al-1",
            "name": "OK Computer",
            "artist": "Radiohead",
            "artistId": "ar-1",
            "songCount": 12,
            "coverArt": "al-1",
            "year": 1997,
            "song": [{
                "id": "tr-1", "title": "Paranoid Android", "duration": 382
            }]
        }"#;
        let detail: crate::subsonic_client::AlbumDetail = serde_json::from_str(json).unwrap();
        assert_eq!(detail.name.as_deref(), Some("OK Computer"));
        assert_eq!(detail.artist_id.as_deref(), Some("ar-1"));
        assert_eq!(detail.song.len(), 1);
        assert_eq!(detail.song[0].title, "Paranoid Android");
    }
}
