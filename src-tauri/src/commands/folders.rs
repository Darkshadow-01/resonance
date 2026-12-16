//! Folder browsing (Subsonic `getIndexes` / `getMusicDirectory`).
//!
//! Every other browse surface in this app is answered from the local mirror
//! (`queries::*`) and therefore works offline. Folder browsing cannot be: a
//! directory tree exists only on the server. So this is the one browse verb that
//! is inherently remote — and it says so, by failing loudly instead of dressing
//! a network error up as an empty folder.
//!
//! Two server responses feed one shape. The root is `getIndexes`: its
//! `index[].artist[]` entries (and any top-level `child[]` a folder-mode server
//! sends) are the folders to open. Each of those ids is then handed to
//! `getMusicDirectory`, whose `child[]` are sub-folders (`isDir`) and songs.
//! Subsonic has no "browse by path" verb, so the **ids are the only navigable
//! state** — which is why the route is keyed by them and the breadcrumb cannot
//! be reconstructed locally.

use crate::auth::AuthState;
use crate::commands::rate_limit::RateLimitState;
use crate::commands::search::map_remote_song;
use crate::commands::sync::read_music_folder;
use crate::db::DbState;
use crate::error::AppResult;
use crate::queries::TrackRow;
use crate::subsonic_client::{AuthConfig, Directory, Indexes, SubsonicClient, SyncApiClient};
use std::collections::HashSet;
use tauri::State;

/// One row of a folder listing: a folder to open, or a song to play.
///
/// Both carry a full `TrackRow` so a song row goes straight to the player with
/// no second mapping, and `is_dir` says which of the two it is — the folder
/// branch is the *only* row the UI may navigate into.
#[derive(serde::Serialize, Debug)]
pub struct DirectoryEntry {
    pub is_dir: bool,
    pub track: TrackRow,
}

#[derive(serde::Serialize, Debug)]
pub struct DirectoryPayload {
    /// `""` at the root, which is reached without an id.
    pub id: String,
    pub name: String,
    pub entries: Vec<DirectoryEntry>,
}

/// A folder row: an id and a name. Nothing else about it is known until it is
/// opened — a directory listing does not describe its children.
fn folder_entry(id: String, title: String, artist: Option<String>) -> DirectoryEntry {
    DirectoryEntry {
        is_dir: true,
        track: TrackRow {
            id,
            title,
            album: None,
            artist,
            track: None,
            year: None,
            genre: None,
            cover_art: None,
            size: None,
            duration: 0,
            bit_rate: None,
            path: None,
            album_id: None,
            artist_id: None,
            starred: None,
            track_gain: None,
            album_gain: None,
            track_peak: None,
            album_peak: None,
            rating: None,
            bit_depth: None,
            sampling_rate: None,
            channel_count: None,
            suffix: None,
        },
    }
}

/// The root listing: every artist from `getIndexes` as an openable folder, plus
/// any top-level `child` a folder-mode server sends.
///
/// Both id spaces are accepted by `getMusicDirectory` (Navidrome resolves an
/// artist, album *or* song id), so the two lists are **merged** rather than one
/// being preferred, and deduplicated because a server may describe the same
/// entry in both shapes.
fn root_payload(indexes: &Indexes) -> DirectoryPayload {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut entries = Vec::new();

    for child in &indexes.child {
        if seen.insert(child.id.as_str()) {
            entries.push(folder_entry(
                child.id.clone(),
                child.title.clone(),
                child.artist.clone(),
            ));
        }
    }
    for index in &indexes.index {
        for artist in &index.artist {
            if seen.insert(artist.id.as_str()) {
                entries.push(folder_entry(artist.id.clone(), artist.name.clone(), None));
            }
        }
    }

    // Servers make no ordering promise — `getIndexes` is already grouped by
    // initial letter, which is not a useful order once the letters are dropped.
    // Case-insensitive name order is stable, matches every other list in the
    // app, and is the difference between a usable tree and an arbitrary one.
    entries.sort_by_key(|entry| entry.track.title.to_lowercase());

    DirectoryPayload {
        id: String::new(),
        name: "Folders".to_string(),
        entries,
    }
}

/// One server directory, mapped. `is_dir` is read off the child *before*
/// `map_remote_song` folds its song half into a `TrackRow`, which has no folder
/// flag.
fn directory_payload(directory: Directory) -> DirectoryPayload {
    let entries = directory
        .child
        .iter()
        .map(|child| DirectoryEntry {
            is_dir: child.is_dir,
            track: map_remote_song(&child.song),
        })
        .collect();

    DirectoryPayload {
        id: directory.id.unwrap_or_default(),
        // A server that names its root badly (or not at all) must not leave the
        // heading blank; the id is the honest fallback.
        name: directory.name.unwrap_or_default(),
        entries,
    }
}

/// `id = None` (or `""`) is the root; any other id is a directory on the server.
///
/// Generic over the client for the same reason the sync verbs are: the two
/// branches are then unit-testable without a live server.
async fn get_music_directory_inner<C: SyncApiClient>(
    client: &C,
    auth: &AuthConfig,
    id: Option<String>,
    music_folder_id: Option<i32>,
) -> AppResult<DirectoryPayload> {
    match id.as_deref() {
        None | Some("") => Ok(root_payload(
            &client.get_indexes(auth, None, music_folder_id).await?,
        )),
        Some(dir_id) => Ok(directory_payload(
            client.get_music_directory(auth, dir_id).await?,
        )),
    }
}

/// Browse one server directory, or the root when `id` is absent.
///
/// Gated by the same per-server rate limiter as search and sync: this is a
/// remote call the user can fire in a loop by clicking folders, so it is subject
/// to the identical lockout. Nothing here is cached — a stale tree would be
/// worse than a slow one, because folder browsing is what a user reaches for
/// when the local mirror is wrong.
#[tauri::command]
pub async fn get_music_directory(
    id: Option<String>,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
    rate_limit: State<'_, RateLimitState>,
    db_state: State<'_, DbState>,
) -> AppResult<DirectoryPayload> {
    let auth = auth_state.get()?;
    rate_limit.check(&auth.server_id(), &auth.username)?;
    let music_folder_id = read_music_folder(&db_state);
    get_music_directory_inner(&*client, &auth, id, music_folder_id).await
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::subsonic_client::{AlbumSong, DirectoryChild, Index, IndexArtist, IndexChild};
    use crate::test_helpers::shared::test_auth;
    use crate::test_helpers::sync_mocks::SyncMockApi;

    fn artist(id: &str, name: &str) -> IndexArtist {
        IndexArtist {
            id: id.to_string(),
            name: name.to_string(),
            albumCount: None,
            album: vec![],
        }
    }

    /// A child as a server sends it: a `Child` map plus `isDir`.
    fn child(song: AlbumSong, is_dir: bool) -> DirectoryChild {
        DirectoryChild { song, is_dir }
    }

    #[tokio::test]
    async fn the_root_lists_artists_and_top_level_dirs_alphabetically() {
        let mock = SyncMockApi {
            indexes: Indexes {
                ignoredArticles: None,
                index: vec![Index {
                    name: "R".to_string(),
                    // Deliberately out of order: the server's letter grouping is
                    // not an order a tree can use.
                    artist: vec![artist("ar-2", "Radiohead"), artist("ar-1", "Bjork")],
                }],
                child: vec![IndexChild {
                    id: "dir-1".to_string(),
                    title: "Audiobooks".to_string(),
                    album: None,
                    artist: None,
                    cover_art: None,
                    duration: None,
                    created_at: None,
                    starred: None,
                }],
            },
            ..SyncMockApi::empty()
        };

        let payload = get_music_directory_inner(&mock, &test_auth(), None, Some(3))
            .await
            .unwrap();
        assert_eq!(payload.id, "", "the root has no navigable id of its own");
        assert_eq!(payload.name, "Folders");
        let titles: Vec<&str> = payload
            .entries
            .iter()
            .map(|e| e.track.title.as_str())
            .collect();
        assert_eq!(titles, vec!["Audiobooks", "Bjork", "Radiohead"]);
        assert!(
            payload.entries.iter().all(|e| e.is_dir),
            "every root entry is a folder: a root listing has no songs"
        );
        // The music-folder scope must ride the root call too, or a
        // multi-library server browses every library at once.
        assert_eq!(
            *mock.last_music_folder_id.lock().unwrap(),
            Some(Some(3)),
            "root listing must scope getIndexes to the selected library"
        );
    }

    #[tokio::test]
    async fn a_directory_id_is_passed_through_to_the_client() {
        let mock = SyncMockApi {
            music_directory: Directory {
                id: Some("ar-2".to_string()),
                name: Some("Radiohead".to_string()),
                child: vec![child(
                    AlbumSong {
                        id: "al-1".to_string(),
                        title: "OK Computer".to_string(),
                        ..AlbumSong::default()
                    },
                    true,
                )],
            },
            ..SyncMockApi::empty()
        };

        let payload = get_music_directory_inner(&mock, &test_auth(), Some("ar-2".into()), Some(3))
            .await
            .unwrap();

        assert_eq!(
            mock.last_music_directory_id.lock().unwrap().as_deref(),
            Some("ar-2"),
            "the requested id must reach the client unchanged"
        );
        assert_eq!(payload.id, "ar-2");
        assert_eq!(payload.name, "Radiohead");
        assert_eq!(payload.entries.len(), 1);
        assert!(payload.entries[0].is_dir);
        assert_eq!(payload.entries[0].track.id, "al-1");
    }

    #[tokio::test]
    async fn an_empty_id_is_the_root_not_a_directory_lookup() {
        let mock = SyncMockApi::empty();

        let payload = get_music_directory_inner(&mock, &test_auth(), Some(String::new()), None)
            .await
            .unwrap();

        assert_eq!(payload.name, "Folders");
        assert!(
            mock.last_music_directory_id.lock().unwrap().is_none(),
            "an empty id must not be sent to getMusicDirectory"
        );
    }

    #[tokio::test]
    async fn songs_are_not_folders_and_carry_their_playable_fields() {
        let mock = SyncMockApi {
            music_directory: Directory {
                id: Some("al-1".to_string()),
                name: Some("OK Computer".to_string()),
                child: vec![
                    child(
                        AlbumSong {
                            id: "tr-1".to_string(),
                            title: "Airbag".to_string(),
                            album: Some("OK Computer".to_string()),
                            artist: Some("Radiohead".to_string()),
                            album_id: Some("al-1".to_string()),
                            artist_id: Some("ar-2".to_string()),
                            duration: Some(284),
                            track: Some(1),
                            path: Some("Radiohead/OK Computer/01 Airbag.flac".to_string()),
                            ..AlbumSong::default()
                        },
                        // isDir absent on a song — the default must be false, and
                        // a defaulted `true` would make every song unplayable.
                        false,
                    ),
                    child(
                        AlbumSong {
                            id: "sub-1".to_string(),
                            title: "Live".to_string(),
                            ..AlbumSong::default()
                        },
                        true,
                    ),
                ],
            },
            ..SyncMockApi::empty()
        };

        let payload = get_music_directory_inner(&mock, &test_auth(), Some("al-1".into()), None)
            .await
            .unwrap();

        let song = &payload.entries[0];
        assert!(!song.is_dir);
        assert_eq!(song.track.duration, 284);
        assert_eq!(song.track.track, Some(1));
        assert_eq!(song.track.album_id.as_deref(), Some("al-1"));
        assert!(payload.entries[1].is_dir, "the sub-folder is navigable");
    }

    #[tokio::test]
    async fn a_network_failure_is_an_error_not_an_empty_folder() {
        let mock = SyncMockApi {
            fail_get_indexes: true,
            ..SyncMockApi::empty()
        };

        let err = get_music_directory_inner(&mock, &test_auth(), None, None)
            .await
            .expect_err("an unreachable server must not read as an empty folder");

        assert!(matches!(err, crate::error::AppError::Network(_)));
    }
}
