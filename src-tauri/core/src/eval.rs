//! Evaluation harness — the measured baselines the 60-day plan must not regress.
//!
//! Andrej discipline: build the eval before the feature. These are ordinary
//! `cargo test` cases (so they cannot rot), and each prints one machine-readable
//! `EVAL {json}` line.
//!
//! **Implemented here:** library scale (the hot read paths over a 50,000-track
//! library) and the two device-free audio numbers — stream start and the
//! ten-band equaliser's realtime CPU cost. Launch, first paint, scroll frame
//! rate and resident memory are environment-bound and measured in-app through
//! `Diagnostics → Export` (`src/lib/services/metrics.ts`); `docs/eval.md` holds
//! the full registry.
//!
//! Run from `src-tauri/`:
//! `cargo test --release --workspace eval_ -- --nocapture`; compare against the
//! baseline in `docs/eval.md`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Instant;

use rusqlite::{params, Connection};

use crate::queries::{get_all_albums_inner, get_all_artists_inner, search_local_inner};
use crate::test_helpers::eval_support::{emit, median_ms, RUNS};

const SERVER: &str = "http://eval.local::tester";
const ARTISTS: usize = 300;
const ALBUMS: usize = 2_000;
const TRACKS: usize = 50_000;

/// Seed a synthetic library in one transaction. Realistic shape: many tracks per
/// album, many albums per artist, varied genre/year, unique path.
fn seed(conn: &mut Connection) -> f64 {
    let start = Instant::now();
    let tx = conn.transaction().unwrap();
    {
        let mut artist = tx
            .prepare("INSERT INTO artists (server_id, id, name, album_count) VALUES (?1,?2,?3,?4)")
            .unwrap();
        for i in 0..ARTISTS {
            artist
                .execute(params![
                    SERVER,
                    format!("ar-{i}"),
                    format!("Eval Artist {i:04}"),
                    (ALBUMS / ARTISTS) as i64
                ])
                .unwrap();
        }

        let mut album = tx
            .prepare(
                "INSERT INTO albums (server_id, id, name, artist, artist_id, song_count,
                    duration, created, year, genre)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            )
            .unwrap();
        for i in 0..ALBUMS {
            album
                .execute(params![
                    SERVER,
                    format!("al-{i:05}"),
                    format!("Eval Album {i:05}"),
                    format!("Eval Artist {:04}", i % ARTISTS),
                    format!("ar-{}", i % ARTISTS),
                    (TRACKS / ALBUMS) as i64,
                    2400i64,
                    "2026-01-02T03:04:05Z",
                    1990 + (i % 35) as i64,
                    format!("Eval Genre {}", i % 12)
                ])
                .unwrap();
        }

        let mut track = tx
            .prepare(
                "INSERT INTO tracks (server_id, id, title, album, artist, track, year, genre,
                    cover_art, size, duration, bit_rate, path, album_id, artist_id)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
            )
            .unwrap();
        for i in 0..TRACKS {
            let album_i = i % ALBUMS;
            track
                .execute(params![
                    SERVER,
                    format!("tr-{i:06}"),
                    format!("Eval Track {i:06}"),
                    format!("Eval Album {album_i:05}"),
                    format!("Eval Artist {:04}", album_i % ARTISTS),
                    (i % 20) as i64 + 1,
                    1990 + (i % 35) as i64,
                    format!("Eval Genre {}", i % 12),
                    format!("ca-{album_i}"),
                    30_000_000i64 + i as i64,
                    180 + (i % 120) as i64,
                    1000i64,
                    format!(
                        "Eval Artist/Eval Album {album_i:05}/{:02} - track.flac",
                        i % 20 + 1
                    ),
                    format!("al-{album_i:05}"),
                    format!("ar-{}", album_i % ARTISTS)
                ])
                .unwrap();
        }
    }
    tx.commit().unwrap();
    start.elapsed().as_secs_f64() * 1000.0
}

/// Library scale: seed cost, on-disk shape, and the hot read paths.
#[test]
fn eval_library_scale() {
    let mut conn = crate::db::in_memory_db();

    let seed_ms = seed(&mut conn);

    let page_size: i64 = conn
        .query_row("PRAGMA page_size", [], |r| r.get(0))
        .unwrap();
    let page_count: i64 = conn
        .query_row("PRAGMA page_count", [], |r| r.get(0))
        .unwrap();

    // The paths themselves, so a silent "returns nothing" cannot hide as speed.
    assert_eq!(
        get_all_albums_inner(&conn, SERVER, Some(50), Some(0), Some("title"), Some("asc"))
            .unwrap()
            .len(),
        50
    );
    assert_eq!(
        get_all_artists_inner(&conn, SERVER, Some(50), Some(0), Some("name"), Some("asc"))
            .unwrap()
            .len(),
        50
    );
    let page = search_local_inner(&conn, SERVER, "Eval Track 000123").unwrap();
    let json = serde_json::to_string(&page).unwrap();
    assert!(json.contains("tr-000123"), "search lost its own seeded row");

    let albums_ms = median_ms(
        || {
            get_all_albums_inner(&conn, SERVER, Some(50), Some(0), Some("title"), Some("asc"))
                .unwrap();
        },
        RUNS,
    );
    let artists_ms = median_ms(
        || {
            get_all_artists_inner(&conn, SERVER, Some(50), Some(0), Some("name"), Some("asc"))
                .unwrap();
        },
        RUNS,
    );
    let search_ms = median_ms(
        || {
            search_local_inner(&conn, SERVER, "Eval Track 000123").unwrap();
        },
        RUNS,
    );

    emit("library.seed_50k_ms", "ms", seed_ms);
    emit("library.db_bytes", "bytes", (page_size * page_count) as f64);
    emit("library.albums_page_ms", "ms", albums_ms);
    emit("library.artists_page_ms", "ms", artists_ms);
    emit("library.search_top_ms", "ms", search_ms);

    // Loose ceilings: catch a hang or a catastrophic regression, never a blip.
    // Fine-grained regression detection is the runner's job (threshold vs baseline).
    assert!(albums_ms < 1_000.0, "albums page: {albums_ms:.1}ms");
    assert!(artists_ms < 1_000.0, "artists page: {artists_ms:.1}ms");
    assert!(search_ms < 1_000.0, "search: {search_ms:.1}ms");
}

/// Audio: how long the engine takes to go from "play this URL" to the first
/// decoded sample reaching the device ring.
///
/// This is the one audio number the harness can measure **deterministically**,
/// which is why it is the one that is gated: the server is a local
/// `DownloadServer` (no network) and the output is the same `NullOutput` every
/// engine test uses (no sound card, so CI can run it), leaving the engine's own
/// fetch → probe → decode → ring latency as the measured quantity. The other
/// audio numbers the Diagnostics page reports — `eq_cpu_pct` above all — are
/// host-dependent by nature and stay reported, not asserted; see `docs/eval.md`.
///
/// A gapless seam is deliberately **not** a metric here: this engine's seam
/// inserts zero samples (it is bit-identical to one continuous stream, asserted
/// in `audio::engine`), so expressing it in milliseconds would measure the
/// fixture, not the engine. The property is carried by that test, not a number.
#[test]
fn eval_audio_stream_start() {
    use std::thread;
    use std::time::Duration;

    use crate::audio::dsp::ReplayGainSettings;
    use crate::audio::engine::tests::{eval_fake_engine, fixture_bytes};
    use crate::test_helpers::http_mocks::{DownloadBehavior, DownloadServer};
    use crate::test_helpers::shared::test_auth;

    let server = DownloadServer::start(DownloadBehavior {
        body: fixture_bytes("tone.wav"),
        ..Default::default()
    });

    let mut auth = test_auth();
    auth.server_url = server.base_url();

    let mut samples = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        // A fresh engine per run: engine start is the setup cost, not the
        // measurement, so it sits outside the clock.
        let (engine, ring) = eval_fake_engine();

        let start = Instant::now();
        engine
            .load(
                auth.clone(),
                crate::track::TrackHandle::new("tr-1", 0, false).expect("a track"),
                ReplayGainSettings::NONE,
            )
            .unwrap();
        engine.play();
        while ring.available() == 0 {
            thread::sleep(Duration::from_micros(200));
        }
        samples.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let stream_start_ms = samples[samples.len() / 2];

    emit("audio.stream_start_ms", "ms", stream_start_ms);

    // Loose ceiling — a hang or a dead order of magnitude, never a blip.
    assert!(
        stream_start_ms < 2_000.0,
        "stream start: {stream_start_ms:.1}ms"
    );
}

/// Audio: the ten-band equaliser's CPU cost at realtime, as a percentage of
/// one core — the "CPU with the 10-band EQ engaged" metric.
///
/// This is pure arithmetic over a fixed stereo 48 kHz buffer through the same
/// [`crate::audio::dsp::Eq`] the audio thread owns (no device, no thread, no
/// I/O), so the median of 21 runs is stable enough to gate with a generous
/// band; a slower host reads slightly higher, which is why the threshold is
/// wider than the library metrics'. The in-app Diagnostics panel reports the
/// same core probe on the user's own machine (`get_eq_cpu_pct`).
#[test]
fn eval_audio_eq_cpu() {
    let mut samples = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        samples.push(crate::perf::eq_cpu_pct(48_000, 2));
    }
    samples.sort_by(|a, b| a.total_cmp(b));
    let cpu_pct = samples[samples.len() / 2];

    emit("audio.eq_cpu_pct", "%", cpu_pct);

    assert!(
        cpu_pct.is_finite() && cpu_pct > 0.0 && cpu_pct < 1_000.0,
        "eq cpu: {cpu_pct:.3}%"
    );
}
