use crate::auth::AuthState;
use crate::commands::search::map_remote_song;
use crate::error::AppResult;
use crate::queries::TrackRow;
use crate::subsonic_client::{DiscoveryApiClient, NowPlayingEntry, Remote, SubsonicClient};
use tauri::State;

/// Where a discovery payload came from:
/// `"server"` — the server answered; `tracks`/`entries` are real data.
/// `"unsupported"` — the server does not implement this optional endpoint;
/// the UI should hide/degrade the shelf instead of showing an error.
#[derive(serde::Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DiscoverySource {
    Server,
    Unsupported,
}

impl DiscoverySource {
    pub fn as_str(self) -> &'static str {
        match self {
            DiscoverySource::Server => "server",
            DiscoverySource::Unsupported => "unsupported",
        }
    }
}

#[derive(serde::Serialize, Debug)]
pub struct RemoteSongsPayload {
    pub source: &'static str,
    pub tracks: Vec<TrackRow>,
}

#[derive(serde::Serialize, Debug)]
pub struct NowPlayingEntryRow {
    pub id: String,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration: i32,
    pub cover_art: Option<String>,
    pub username: Option<String>,
    pub player_name: Option<String>,
}

#[derive(serde::Serialize, Debug)]
pub struct NowPlayingPayload {
    pub source: &'static str,
    pub entries: Vec<NowPlayingEntryRow>,
}

/// Map a discovery result to the wire payload. `Unsupported` becomes an empty
/// list flagged with `source: "unsupported"` — never an error.
pub(crate) fn songs_payload(
    remote: Remote<Vec<crate::subsonic_client::AlbumSong>>,
) -> RemoteSongsPayload {
    match remote {
        Remote::Server(songs) => RemoteSongsPayload {
            source: DiscoverySource::Server.as_str(),
            tracks: songs.iter().map(map_remote_song).collect(),
        },
        Remote::Unsupported => RemoteSongsPayload {
            source: DiscoverySource::Unsupported.as_str(),
            tracks: Vec::new(),
        },
    }
}

fn map_now_playing_entry(e: &NowPlayingEntry) -> NowPlayingEntryRow {
    NowPlayingEntryRow {
        id: e.id.clone(),
        title: e.title.clone(),
        artist: e.artist.clone(),
        album: e.album.clone(),
        duration: e.duration.unwrap_or(0),
        cover_art: e.cover_art.clone(),
        username: e.username.clone(),
        player_name: e.player_name.clone(),
    }
}

pub(crate) fn now_playing_payload(remote: Remote<Vec<NowPlayingEntry>>) -> NowPlayingPayload {
    match remote {
        Remote::Server(entries) => NowPlayingPayload {
            source: DiscoverySource::Server.as_str(),
            entries: entries.iter().map(map_now_playing_entry).collect(),
        },
        Remote::Unsupported => NowPlayingPayload {
            source: DiscoverySource::Unsupported.as_str(),
            entries: Vec::new(),
        },
    }
}

/// "More like this" for a track. Tries `getSimilarSongs2`, falls back to the
/// older `getSimilarSongs`; degrades to `source: "unsupported"`.
#[tauri::command]
pub async fn get_similar_songs_remote(
    track_id: String,
    count: u32,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<RemoteSongsPayload> {
    let auth = auth_state.get()?;
    let remote = client
        .get_similar_songs_with_fallback(&auth, &track_id, count)
        .await?;
    Ok(songs_payload(remote))
}

/// Random songs for a discovery shelf (`getRandomSongs`).
#[tauri::command]
pub async fn get_random_songs_remote(
    size: u32,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<RemoteSongsPayload> {
    let auth = auth_state.get()?;
    let remote = client.get_random_songs(&auth, size).await?;
    Ok(songs_payload(remote))
}

/// Artist "top songs" for artist pages (`getTopSongs`).
#[tauri::command]
pub async fn get_top_songs_remote(
    artist_name: String,
    count: u32,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<RemoteSongsPayload> {
    let auth = auth_state.get()?;
    let remote = client.get_top_songs(&auth, &artist_name, count).await?;
    Ok(songs_payload(remote))
}

/// Server-wide "now playing" list (`getNowPlaying`).
#[tauri::command]
pub async fn get_now_playing_remote(
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<NowPlayingPayload> {
    let auth = auth_state.get()?;
    let remote = client.get_now_playing(&auth).await?;
    Ok(now_playing_payload(remote))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::subsonic_client::{AlbumSong, Remote};

    fn sample_song(id: &str, title: &str) -> AlbumSong {
        AlbumSong {
            id: id.into(),
            title: title.into(),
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
            bit_depth: None,
            sampling_rate: None,
            channel_count: None,
            suffix: None,
            content_type: None,
        }
    }

    fn sample_entry(id: &str) -> NowPlayingEntry {
        NowPlayingEntry {
            id: id.into(),
            title: "Karma Police".into(),
            artist: Some("Radiohead".into()),
            album: Some("OK Computer".into()),
            cover_art: Some("al-1".into()),
            duration: Some(260),
            username: Some("alice".into()),
            player_name: Some("Phone".into()),
        }
    }

    #[test]
    fn songs_payload_server_carries_tracks_and_flag() {
        let payload = songs_payload(Remote::Server(vec![
            sample_song("tr-1", "Paranoid Android"),
            sample_song("tr-2", "Karma Police"),
        ]));
        assert_eq!(payload.source, "server");
        assert_eq!(payload.tracks.len(), 2);
        assert_eq!(payload.tracks[0].id, "tr-1");
        assert_eq!(payload.tracks[0].duration, 382);
        assert_eq!(payload.tracks[1].title, "Karma Police");
    }

    #[test]
    fn songs_payload_unsupported_is_empty_not_an_error() {
        let payload = songs_payload(Remote::Unsupported);
        assert_eq!(payload.source, "unsupported");
        assert!(payload.tracks.is_empty());
    }

    #[test]
    fn now_playing_payload_server_maps_entries() {
        let payload = now_playing_payload(Remote::Server(vec![sample_entry("tr-9")]));
        assert_eq!(payload.source, "server");
        assert_eq!(payload.entries.len(), 1);
        let e = &payload.entries[0];
        assert_eq!(e.id, "tr-9");
        assert_eq!(e.duration, 260);
        assert_eq!(e.username.as_deref(), Some("alice"));
        assert_eq!(e.player_name.as_deref(), Some("Phone"));
    }

    #[test]
    fn now_playing_payload_unsupported_is_empty_not_an_error() {
        let payload = now_playing_payload(Remote::Unsupported);
        assert_eq!(payload.source, "unsupported");
        assert!(payload.entries.is_empty());
    }

    #[test]
    fn source_flags_serialize_lowercase() {
        let server = serde_json::to_value(songs_payload(Remote::Server(vec![]))).unwrap();
        let unsupported = serde_json::to_value(songs_payload(Remote::Unsupported)).unwrap();
        assert_eq!(server["source"], "server");
        assert_eq!(unsupported["source"], "unsupported");
    }

    #[test]
    fn now_playing_entry_duration_defaults_to_zero() {
        let entry = NowPlayingEntry {
            duration: None,
            ..sample_entry("tr-1")
        };
        let payload = now_playing_payload(Remote::Server(vec![entry]));
        assert_eq!(payload.entries[0].duration, 0);
    }
}
