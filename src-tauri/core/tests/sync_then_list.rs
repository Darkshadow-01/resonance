//! The core answers one question without Tauri.
//!
//! This is the test that *proves* the extraction rather than asserting it: it
//! opens a core, syncs a library into it from the mock server, and reads the
//! result back — in a process that has never heard of Tauri.
//!
//! It is hermetic. The mock is the double the core's own unit tests use, the
//! database is a real file in a temp directory, and nothing leaves the
//! machine. The live counterpart is the `probe` binary, which does the same
//! thing against a real server.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use resonance_core::core::{ConnectionState, Core, CorePaths, SyncState};
use resonance_core::db::init_db_at;
use resonance_core::subsonic_client::{
    Album, AlbumDetail, AlbumSong, Artist, AuthConfig, Playlist,
};
use resonance_core::test_helpers::sync_mocks::SyncMockApi;

const SERVER: &str = "http://mock.local";
const USERNAME: &str = "tester";

fn auth() -> AuthConfig {
    AuthConfig {
        server_url: SERVER.into(),
        username: USERNAME.into(),
        token: "token".into(),
        salt: "salt".into(),
    }
}

/// One artist, one album, one track — the smallest library a sync can write.
fn mock_with_one_album() -> SyncMockApi {
    let mut mock = SyncMockApi::empty();
    mock.artists = vec![Artist {
        id: "ar-1".into(),
        name: "Blue Note".into(),
        album_count: Some(1),
        cover_art: None,
        artist_image_url: None,
        starred: None,
    }];
    mock.albums = vec![Album {
        id: "al-1".into(),
        name: "Blue in Green".into(),
        artist: "Blue Note".into(),
        artist_id: "ar-1".into(),
        song_count: Some(1),
        duration: Some(337),
        created: None,
        cover_art: None,
        year: Some(1959),
        genre: Some("Jazz".into()),
        starred: None,
        user_rating: None,
    }];
    mock.album_details.insert(
        "al-1".into(),
        AlbumDetail {
            id: Some("al-1".into()),
            name: Some("Blue in Green".into()),
            artist: Some("Blue Note".into()),
            artist_id: Some("ar-1".into()),
            song_count: Some(1),
            duration: Some(337),
            created: None,
            cover_art: None,
            year: Some(1959),
            genre: Some("Jazz".into()),
            starred: None,
            song: vec![AlbumSong {
                id: "tr-1".into(),
                title: "Blue in Green".into(),
                album: Some("Blue in Green".into()),
                artist: Some("Blue Note".into()),
                track: Some(1),
                year: Some(1959),
                genre: Some("Jazz".into()),
                cover_art: None,
                size: None,
                duration: Some(337),
                bit_rate: None,
                path: None,
                album_id: Some("al-1".into()),
                artist_id: Some("ar-1".into()),
                starred: None,
                user_rating: None,
                replay_gain: None,
                ..Default::default()
            }],
        },
    );
    mock.playlists = vec![Playlist {
        id: "pl-1".into(),
        name: "Late night".into(),
        comment: None,
        owner: None,
        song_count: Some(0),
        duration: Some(0),
        created: None,
        cover_art: None,
        readonly: None,
        valid_until: None,
    }];
    mock
}

/// A core over a real database in a temp directory, scoped to the mock's
/// server — the same scoping the login command applies.
fn core_with_mock(name: &str) -> std::sync::Arc<Core<SyncMockApi>> {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("resonance-core-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let db = init_db_at(dir.join("resonance.sqlite")).expect("database");
    let auth = auth();
    db.set_active_server_id(auth.server_id()).expect("scope");
    Core::with_client(db, mock_with_one_album(), Some(auth))
}

#[tokio::test]
async fn a_core_syncs_and_answers_a_query_with_no_tauri_in_the_process() {
    let core = core_with_mock("sync");

    // Before: nothing is connected, nothing has synced.
    let before = core.snapshot();
    assert_eq!(before.connection, ConnectionState::Disconnected);
    assert_eq!(before.sync, SyncState::Idle);
    assert_eq!(before.library.albums, 0);

    core.sync_all().await.expect("sync");

    // After: the sync is done and the library holds the mock's album.
    let after = core.snapshot();
    assert_eq!(after.sync, SyncState::Done);
    assert!(
        after.version > before.version,
        "the version must advance when something changes"
    );
    assert_eq!(after.library.albums, 1);
    assert_eq!(after.library.artists, 1);
    assert_eq!(after.library.tracks, 1);

    let albums = core.albums(Some(50), Some(0)).await.expect("albums");
    assert_eq!(albums.len(), 1);
    assert_eq!(albums[0].name, "Blue in Green");
    assert_eq!(albums[0].artist, "Blue Note");

    let artists = core.artists(Some(50), Some(0)).await.expect("artists");
    assert_eq!(artists.len(), 1);
    assert_eq!(artists[0].name, "Blue Note");
}

/// The page bound the queries module already owns must survive the move: a
/// caller cannot ask for the whole library in one call.
#[tokio::test]
async fn the_page_bound_survives_the_move() {
    let core = core_with_mock("page");
    core.sync_all().await.expect("sync");

    let page = core.albums(Some(10_000), Some(0)).await.expect("albums");
    assert!(
        page.len() <= 500,
        "the page bound was lost: {} rows",
        page.len()
    );
}

/// The core must not be able to hand out a credential it was never given.
#[test]
fn a_core_without_credentials_says_so() {
    let dir = std::env::temp_dir().join(format!("resonance-core-noauth-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let core = Core::open(CorePaths::new(dir.join("resonance.sqlite"))).expect("core");
    assert!(core.auth().is_err());
    assert_eq!(core.snapshot().connection, ConnectionState::Disconnected);
}
