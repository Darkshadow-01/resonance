//! The cross-language facet contract, read from `test-vectors/facet-conformance.json`.
//!
//! The same fixture runs against the TypeScript demo predicate in
//! `src/lib/services/libraryFacets.ts`. The SQL path is authoritative: rule
//! edits update the fixture first, this test and the TS module follow.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use resonance_core::db::in_memory_db;
use resonance_core::queries::{browse_library_facets_inner, BrowseFacetsQueryDto};
use serde::Deserialize;

#[derive(Deserialize)]
struct Fixture {
    seed: Seed,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Seed {
    artists: Vec<SeedArtist>,
    albums: Vec<SeedAlbum>,
    tracks: Vec<SeedTrack>,
    downloads: Vec<SeedDownload>,
}

#[derive(Deserialize)]
struct SeedArtist {
    id: String,
    name: String,
    album_count: Option<u32>,
    cover_art: Option<String>,
    starred: Option<String>,
}

#[derive(Deserialize)]
struct SeedAlbum {
    id: String,
    name: String,
    artist: String,
    artist_id: String,
    song_count: Option<u32>,
    duration: Option<u32>,
    created: Option<String>,
    cover_art: Option<String>,
    year: Option<i32>,
    genre: Option<String>,
    starred: Option<String>,
}

#[derive(Deserialize)]
struct SeedTrack {
    id: String,
    title: String,
    album: Option<String>,
    artist: Option<String>,
    track: Option<u32>,
    year: Option<i32>,
    genre: Option<String>,
    cover_art: Option<String>,
    size: Option<i64>,
    duration: u32,
    bit_rate: Option<u32>,
    path: Option<String>,
    album_id: Option<String>,
    artist_id: Option<String>,
    starred: Option<String>,
}

#[derive(Deserialize)]
struct SeedDownload {
    track_id: String,
    file_path: String,
    status: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    description: String,
    params: Params,
    #[serde(default)]
    unordered: bool,
    expected: Expected,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Params {
    query: Option<String>,
    section: Option<String>,
    genre: Option<String>,
    decade: Option<i32>,
    #[serde(default)]
    lossless_only: bool,
    #[serde(default)]
    downloaded_only: bool,
    limit: Option<u64>,
    offset: Option<u64>,
}

#[derive(Deserialize)]
struct Expected {
    artists: Vec<String>,
    albums: Vec<String>,
    tracks: Vec<String>,
    has_more: HasMore,
}

#[derive(Deserialize)]
struct HasMore {
    artists: bool,
    albums: bool,
    tracks: bool,
}

fn fixture() -> Fixture {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-vectors/facet-conformance.json");
    let raw = std::fs::read_to_string(&path).expect("read test-vectors/facet-conformance.json");
    serde_json::from_str(&raw).expect("parse test-vectors/facet-conformance.json")
}

fn seed_database(seed: &Seed) -> rusqlite::Connection {
    let conn = in_memory_db();
    for artist in &seed.artists {
        conn.execute(
            "INSERT INTO artists (server_id, id, name, album_count, cover_art, starred)
             VALUES ('srv', ?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                artist.id,
                artist.name,
                artist.album_count,
                artist.cover_art,
                artist.starred
            ],
        )
        .unwrap();
    }
    for album in &seed.albums {
        conn.execute(
            "INSERT INTO albums (server_id, id, name, artist, artist_id, song_count, duration,
                                 created, cover_art, year, genre, starred)
             VALUES ('srv', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            rusqlite::params![
                album.id,
                album.name,
                album.artist,
                album.artist_id,
                album.song_count,
                album.duration,
                album.created,
                album.cover_art,
                album.year,
                album.genre,
                album.starred
            ],
        )
        .unwrap();
    }
    for track in &seed.tracks {
        conn.execute(
            "INSERT INTO tracks (server_id, id, title, album, artist, track, year, genre,
                                 cover_art, size, duration, bit_rate, path, album_id,
                                 artist_id, starred)
             VALUES ('srv', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            rusqlite::params![
                track.id,
                track.title,
                track.album,
                track.artist,
                track.track,
                track.year,
                track.genre,
                track.cover_art,
                track.size,
                track.duration,
                track.bit_rate,
                track.path,
                track.album_id,
                track.artist_id,
                track.starred
            ],
        )
        .unwrap();
    }
    for download in &seed.downloads {
        conn.execute(
            "INSERT INTO track_downloads (server_id, track_id, file_path, file_size,
                                          downloaded_at, status)
             VALUES ('srv', ?1, ?2, 1024, '2026-01-01', ?3)",
            rusqlite::params![download.track_id, download.file_path, download.status],
        )
        .unwrap();
    }
    conn
}

fn sorted(ids: &[String]) -> Vec<String> {
    let mut sorted = ids.to_vec();
    sorted.sort();
    sorted
}

#[test]
fn facet_conformance_fixture() {
    let fixture = fixture();
    let conn = seed_database(&fixture.seed);

    for case in &fixture.cases {
        let page = browse_library_facets_inner(
            &conn,
            "srv",
            &BrowseFacetsQueryDto {
                query: case.params.query.clone(),
                section: case.params.section.clone(),
                genre: case.params.genre.clone(),
                decade: case.params.decade,
                lossless_only: case.params.lossless_only,
                downloaded_only: case.params.downloaded_only,
                limit: case.params.limit,
                offset: case.params.offset,
            },
        )
        .unwrap_or_else(|error| panic!("{}: {error}", case.description));

        let actual = [
            page.artists
                .iter()
                .map(|row| row.id.clone())
                .collect::<Vec<_>>(),
            page.albums
                .iter()
                .map(|row| row.id.clone())
                .collect::<Vec<_>>(),
            page.tracks
                .iter()
                .map(|row| row.id.clone())
                .collect::<Vec<_>>(),
        ];
        let expected = [
            &case.expected.artists,
            &case.expected.albums,
            &case.expected.tracks,
        ];

        for (label, (actual, expected)) in ["artists", "albums", "tracks"]
            .into_iter()
            .zip(actual.iter().zip(expected))
        {
            if case.unordered {
                assert_eq!(
                    sorted(actual),
                    sorted(expected),
                    "{}: {label} (membership)",
                    case.description
                );
            } else {
                assert_eq!(actual, expected, "{}: {label}", case.description);
            }
        }

        assert_eq!(
            page.has_more.artists, case.expected.has_more.artists,
            "{}: has_more.artists",
            case.description
        );
        assert_eq!(
            page.has_more.albums, case.expected.has_more.albums,
            "{}: has_more.albums",
            case.description
        );
        assert_eq!(
            page.has_more.tracks, case.expected.has_more.tracks,
            "{}: has_more.tracks",
            case.description
        );
    }
}
