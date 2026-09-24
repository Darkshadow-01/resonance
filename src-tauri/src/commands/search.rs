use crate::auth::AuthState;
use crate::error::AppResult;
use crate::queries::{AlbumRow, ArtistRow, EntityResults, TrackRow};
use crate::subsonic_client::{Album, AlbumSong, Artist, SearchApiClient, SubsonicClient};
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
    }
}

fn map_remote_song(s: &AlbumSong) -> TrackRow {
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
    }
}

/// Server-side search3 fallback (TRD: local FTS5 empty → search3).
#[tauri::command]
pub async fn search_remote(
    query: String,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<EntityResults> {
    let auth = auth_state.get()?;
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
}
