//! The core against a real Navidrome, not a mock.
//!
//! The unit tests and the hermetic integration tests use a fake server, so
//! they cannot catch a contract drift in the actual Subsonic implementation.
//! This test talks to the container in `docker-compose.navidrome.yml` and
//! walks the paths the app depends on: auth, scan, browse, stream, star,
//! scrobble, playlist writes, and rejection of a bad credential.
//!
//! It is `#[ignore]` so a plain `cargo test` never needs Docker; CI runs it
//! with `--ignored` after `docker compose up --wait`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use resonance_core::subsonic_client::{
    mint_stream_url, AlbumSong, AuthConfig, PlayQueueApiClient, PlaylistApiClient,
    ScrobbleApiClient, StarApiClient, SubsonicClient, SyncApiClient,
};
use resonance_core::token::derive_subsonic_token;

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}

fn auth() -> AuthConfig {
    let derived = derive_subsonic_token(
        env_or("NAVIDROME_PASSWORD", "resonance-test"),
        "c0ffee1234567890".into(),
    )
    .expect("derive token");
    AuthConfig {
        server_url: env_or("NAVIDROME_URL", "http://localhost:4533"),
        username: env_or("NAVIDROME_USER", "admin"),
        token: derived.token,
        salt: derived.salt,
    }
}

/// The first scan is asynchronous; poll until it has produced the fixtures.
async fn wait_for_scan(client: &SubsonicClient, auth: &AuthConfig) {
    for _ in 0..60 {
        let status = client.get_scan_status(auth).await.expect("scan status");
        if !status.scanning && status.count.unwrap_or(0) > 0 {
            return;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    panic!("Navidrome did not finish scanning the fixtures within 60s");
}

#[tokio::test]
#[ignore = "needs the Navidrome container: docker compose -f docker-compose.navidrome.yml up -d --wait"]
async fn live_navidrome_end_to_end() {
    let auth = auth();
    let client = SubsonicClient::new();

    client.ping(&auth).await.expect("ping");
    wait_for_scan(&client, &auth).await;

    let albums = client
        .get_album_list(&auth, "alphabeticalByName", 0, 50, None)
        .await
        .expect("album list");
    let album = albums.first().expect("the fixture library has an album");
    let detail = client
        .get_album(&auth, &album.id)
        .await
        .expect("album detail");
    let song: &AlbumSong = detail.song.first().expect("the album has a song");

    // The engine's own URL shape must return the stored bytes.
    let url = mint_stream_url(&auth, &song.id, 0);
    let response = reqwest::get(&url).await.expect("stream request");
    assert!(
        response.status().is_success(),
        "stream status {}",
        response.status()
    );
    let bytes = response.bytes().await.expect("stream body");
    assert!(!bytes.is_empty(), "stream returned no audio");

    // Star round-trips through the server, not just the local outbox.
    client.star(&auth, &song.id).await.expect("star");
    let starred = client.get_song(&auth, &song.id).await.expect("get song");
    assert!(starred.starred.is_some(), "star was not persisted");
    client.unstar(&auth, &song.id).await.expect("unstar");

    client
        .scrobble(&auth, &song.id, 0, true)
        .await
        .expect("scrobble");

    // Playlist create → add → read → delete.
    let name = "resonance-live-test";
    for existing in client.get_playlists(&auth).await.expect("playlists") {
        if existing.name == name {
            client
                .delete_playlist(&auth, &existing.id)
                .await
                .expect("cleanup playlist");
        }
    }
    let playlist = client
        .create_playlist(&auth, name)
        .await
        .expect("create playlist");
    client
        .add_track_to_playlist(&auth, &playlist.id, &song.id)
        .await
        .expect("add track");
    let songs = client
        .get_playlist(&auth, &playlist.id)
        .await
        .expect("read playlist");
    assert_eq!(
        songs.len(),
        1,
        "playlist should hold exactly the added song"
    );
    assert_eq!(songs[0].id, song.id);
    client
        .delete_playlist(&auth, &playlist.id)
        .await
        .expect("delete playlist");

    // Play queue: the cross-client session. Save two songs mid-second-song,
    // then read the queue back as another client would.
    let second = detail.song.get(1).unwrap_or(song);
    let ids = vec![song.id.clone(), second.id.clone()];
    client
        .save_play_queue(&auth, &ids, &second.id, 42_000)
        .await
        .expect("save play queue");
    let queue = client
        .get_play_queue(&auth)
        .await
        .expect("get play queue")
        .expect("a queue was saved");
    assert_eq!(
        queue.entries.iter().map(|e| &e.id).collect::<Vec<_>>(),
        ids.iter().collect::<Vec<_>>(),
        "queue order must round-trip"
    );
    assert_eq!(queue.current.as_ref(), Some(&second.id));
    assert_eq!(queue.position_ms, 42_000);

    // A wrong credential must fail, so every success above means auth worked.
    let mut bad = auth.clone();
    bad.token = "0".repeat(32);
    assert!(
        client.ping(&bad).await.is_err(),
        "bad credentials were accepted"
    );
}
