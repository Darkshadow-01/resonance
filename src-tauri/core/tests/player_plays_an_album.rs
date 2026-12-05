//! The player, end to end, with no audio device and no network beyond loopback.
//!
//! This is the test that answers the only question that matters about a
//! native shell: *does the sound actually come out?* It walks the same path
//! the shell's Play button walks — the library's tracks, the queue, the
//! engine, the device — and it checks the **audio**, not a frame count: the
//! tone that went in is the tone that came out, at the right frequency.
//!
//! A test that only checked "the position moved" would pass if the engine
//! produced a thousand hertz buzz. This one checks that 440 Hz in is 440 Hz
//! out, which is the whole claim.
//!
//! It is hermetic, and it is the reason the claim can be made in CI:
//!
//!   * the "server" is a loopback HTTP server in this process, speaking the
//!     Subsonic stream endpoint with real `Range` semantics;
//!   * the "device" is a capturing output — an [`AudioOutput`] that pulls
//!     from the producer the way a card does, and keeps what it heard;
//!   * the "library" is a real database in a temp directory, seeded with the
//!     rows a sync would have written.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use resonance_core::audio::engine::{Engine, EngineState};
use resonance_core::audio::output::AudioOutput;
use resonance_core::core::{Core, CorePaths};
use resonance_core::credentials::{CredentialStore, MemoryCredentialStore, StoredServer};
use resonance_core::player::Player;
use resonance_core::subsonic_client::AuthConfig;
use resonance_core::test_helpers::audio_mocks::{sine_wav, CapturingOutput, StreamServer};
use resonance_core::PlaybackCause;
use resonance_core::ReplayGainMode;

/// The rate of the track we serve.
const TRACK_RATE: u32 = 44_100;
/// The rate the fake device runs at — deliberately different, so the
/// resampler is on the path and the test would notice if it were not.
const DEVICE_RATE: u32 = 48_000;
/// The frequency of the tone, in hertz.
const TONE_HZ: f64 = 440.0;
/// How long the track is, in seconds.
const TRACK_SECONDS: f64 = 3.0;
/// The tone's amplitude.
const AMPLITUDE: f32 = 0.5;

// ------------------------------------------------------------------ the API

fn auth(server_url: &str) -> AuthConfig {
    AuthConfig {
        server_url: server_url.into(),
        username: "tester".into(),
        token: "token".into(),
        salt: "salt".into(),
    }
}

/// A core over a temporary database, with one album of two tracks.
///
/// The rows are written the way a sync writes them — scoped to the server,
/// with the artist row the album's foreign key needs.
fn core_with_an_album(server_url: &str, name: &str) -> (std::sync::Arc<Core>, PathBuf) {
    let dir = std::env::temp_dir().join(format!("resonance-player-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temp dir");
    let db_path = dir.join("resonance.db");
    let core = Core::open(CorePaths::new(db_path)).expect("the core opens");

    let auth = auth(server_url);
    let store = MemoryCredentialStore::new();
    let stored = StoredServer::from_auth(&auth, false);
    store.save(&stored).expect("the credentials are remembered");
    core.restore(&store, &stored.id)
        .expect("the credentials are restored");

    let server_id = auth.server_id();
    {
        let conn = core.db().conn.lock().expect("the write lock");
        conn.execute(
            "INSERT INTO artists (server_id, id, name) VALUES (?1, ?2, ?3)",
            rusqlite::params![server_id, "ar-1", "Pritam"],
        )
        .expect("the artist is written");
        conn.execute(
            "INSERT INTO albums (server_id, id, name, artist, artist_id, song_count, duration)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![
                server_id,
                "al-1",
                "Once Upon A Time In Mumbai",
                "Pritam",
                "ar-1",
                2,
                (TRACK_SECONDS * 2.0) as i64
            ],
        )
        .expect("the album is written");
        for (index, (id, title)) in [("tr-1", "Tum Jo Aaye"), ("tr-2", "Chala Chala")]
            .iter()
            .enumerate()
        {
            conn.execute(
                "INSERT INTO tracks (server_id, id, title, album, artist, track, duration, album_id, artist_id, track_gain)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                rusqlite::params![
                    server_id,
                    id,
                    title,
                    "Once Upon A Time In Mumbai",
                    "Pritam",
                    index as i64 + 1,
                    TRACK_SECONDS as i64,
                    "al-1",
                    "ar-1",
                    // The first track is 6 dB quieter than the album average:
                    // the player's normalisation has something to do.
                    if index == 0 { Some(-6.0206) } else { None },
                ],
            )
            .expect("the track is written");
        }
    }

    (core, dir)
}

/// Remove the directory a test made.
fn cleanup(dir: PathBuf) {
    let _ = std::fs::remove_dir_all(dir);
}

// ------------------------------------------------------------------ the tests

/// The whole chain, on a real file over a real socket: the library's tracks,
/// the queue, the engine, the device.
#[test]
fn the_player_plays_an_album_from_the_library() {
    let wav = sine_wav(TRACK_SECONDS, TRACK_RATE, TONE_HZ, AMPLITUDE);
    let server = StreamServer::start(wav);
    let (core, dir) = core_with_an_album(&server.base_url(), "album");
    let runtime = tokio::runtime::Runtime::new().expect("a tokio runtime");

    let output = CapturingOutput::new(DEVICE_RATE, 2);
    let captured = output.captured();
    let frames = output.frames();

    let engine = Engine::start_with(runtime.handle().clone(), move || {
        Ok(Box::new(output) as Box<dyn AudioOutput>)
    })
    .expect("the engine starts");
    let player = Player::new(core.clone(), std::sync::Arc::new(engine));

    player.play_album("al-1").expect("the album plays");

    let snapshot = player.snapshot();
    assert_eq!(
        snapshot.now_playing.as_ref().map(|t| t.id.as_str()),
        Some("tr-1"),
        "the album starts at its first track"
    );
    assert_eq!(
        snapshot.now_playing.as_ref().map(|t| t.title.as_str()),
        Some("Tum Jo Aaye"),
        "the queue carries the track's title"
    );
    assert_eq!(snapshot.queue.len(), 2, "the album is the queue");
    assert!(snapshot.playing, "the player is playing");
    assert_eq!(
        snapshot.duration,
        Some(TRACK_SECONDS),
        "the container declares the track's length"
    );
    // `Engine::play` is fire-and-forget — the state flips when the audio
    // thread picks the command up — so the test waits for it the way the
    // engine's own tests do.
    let deadline = Instant::now() + Duration::from_secs(5);
    while player.engine().state() != EngineState::Playing && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        player.engine().state(),
        EngineState::Playing,
        "the engine is playing"
    );

    // Wait for the device to have heard something.
    let deadline = Instant::now() + Duration::from_secs(20);
    while frames.load(std::sync::atomic::Ordering::Relaxed) < 4_800 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        frames.load(std::sync::atomic::Ordering::Relaxed) > 4_800,
        "the device heard at least 100 ms of audio; it heard {} frames",
        frames.load(std::sync::atomic::Ordering::Relaxed)
    );

    // The audible position advances.
    let first = player.snapshot().position;
    std::thread::sleep(Duration::from_millis(400));
    player.poll();
    let second = player.snapshot().position;
    assert!(
        second > first,
        "the position advances: {first} then {second}"
    );

    // Give the rest of the track time to be pulled through, then stop.
    std::thread::sleep(Duration::from_millis(600));
    player.engine().pause();

    let guard = captured.lock().expect("the capture lock");
    assert!(!guard.samples.is_empty(), "the device heard something");

    // No NaNs: a broken resampler shows up here first.
    assert!(
        guard.samples.iter().all(|s| s.is_finite()),
        "every sample is a real number"
    );

    // Not silence: the track was a tone, so the captured signal has energy.
    let peak = guard.peak();
    assert!(
        peak > AMPLITUDE * 0.2,
        "the captured audio is not silence; peak was {peak}"
    );
    // …and it is the tone **normalised**: the seeded track is 6.02 dB quieter
    // than the album, and the player applied the track's own tag, so what
    // came out is the source at half the amplitude.
    let expected_peak = AMPLITUDE * 10f32.powf(-6.0206 / 20.0);
    assert!(
        (peak - expected_peak).abs() < expected_peak * 0.02,
        "the captured audio is the tone normalised by the track's own tag; peak was {peak}, expected {expected_peak}"
    );

    // The right audio: the captured tone is at the frequency that went in.
    let measured = guard.frequency(DEVICE_RATE);
    assert!(
        (measured - TONE_HZ).abs() < TONE_HZ * 0.05,
        "the captured tone is at {measured:.1} Hz, expected {TONE_HZ} Hz"
    );
    cleanup(dir);
}

/// The queue advances, and the next track plays.
#[test]
fn the_player_advances_to_the_next_track() {
    let wav = sine_wav(TRACK_SECONDS, TRACK_RATE, TONE_HZ, AMPLITUDE);
    let server = StreamServer::start(wav);
    let (core, dir) = core_with_an_album(&server.base_url(), "next");
    let runtime = tokio::runtime::Runtime::new().expect("a tokio runtime");

    let output = CapturingOutput::new(DEVICE_RATE, 2);
    let engine = Engine::start_with(runtime.handle().clone(), move || {
        Ok(Box::new(output) as Box<dyn AudioOutput>)
    })
    .expect("the engine starts");
    let player = Player::new(core.clone(), std::sync::Arc::new(engine));

    player.play_album("al-1").expect("the album plays");
    assert_eq!(player.snapshot().queue.len(), 2, "both tracks are queued");

    player.play_next().expect("the next track plays");
    let snapshot = player.snapshot();
    assert_eq!(
        snapshot.now_playing.as_ref().map(|t| t.id.as_str()),
        Some("tr-2"),
        "the queue advanced to the second track"
    );
    assert!(
        snapshot.playing,
        "the second track is playing, not just queued"
    );
    cleanup(dir);
}

/// An outage **holds** the queue: a listener's tracks are not lost to a
/// server that is not there.
#[test]
fn an_outage_holds_the_queue() {
    // Nothing listens on port 1.
    let (core, dir) = core_with_an_album("http://127.0.0.1:1", "outage");
    let runtime = tokio::runtime::Runtime::new().expect("a tokio runtime");

    let output = CapturingOutput::new(DEVICE_RATE, 2);
    let engine = Engine::start_with(runtime.handle().clone(), move || {
        Ok(Box::new(output) as Box<dyn AudioOutput>)
    })
    .expect("the engine starts");
    let player = Player::new(core.clone(), std::sync::Arc::new(engine));

    player
        .play_album("al-1")
        .expect("the policy handles the outage");

    let snapshot = player.snapshot();
    assert_eq!(
        snapshot.cause,
        Some(PlaybackCause::Unreachable),
        "the server is gone — that is what the failure is"
    );
    assert_eq!(
        snapshot.error.as_deref(),
        Some(PlaybackCause::Unreachable.copy()),
        "the listener is told the fixed copy, never the raw failure"
    );
    assert_eq!(
        snapshot.queue.len(),
        2,
        "the queue is intact — an outage does not skip the listener's tracks"
    );
    assert_eq!(
        snapshot
            .queue
            .iter()
            .map(|t| t.id.as_str())
            .collect::<Vec<_>>(),
        vec!["tr-1", "tr-2"],
        "the listener's tracks are still queued, in order"
    );
    cleanup(dir);
}

/// The player normalises the track with its own ReplayGain tags.
#[test]
fn the_player_normalises_the_track_with_its_own_gain_tags() {
    let wav = sine_wav(TRACK_SECONDS, TRACK_RATE, TONE_HZ, AMPLITUDE);
    let server = StreamServer::start(wav);
    let (core, dir) = core_with_an_album(&server.base_url(), "gain");
    let runtime = tokio::runtime::Runtime::new().expect("a tokio runtime");

    let output = CapturingOutput::new(DEVICE_RATE, 2);
    let engine = Engine::start_with(runtime.handle().clone(), move || {
        Ok(Box::new(output) as Box<dyn AudioOutput>)
    })
    .expect("the engine starts");
    let player = Player::new(core.clone(), std::sync::Arc::new(engine));

    player.play_album("al-1").expect("the album plays");

    let snapshot = player.snapshot();
    let gain = snapshot.gain_db.expect("a gain was applied");
    assert!(
        (gain - -6.0206).abs() < 0.01,
        "the track was normalised by its own tag; the gain was {gain} dB"
    );

    // The mode is the listener's: turning it off plays the track as it is.
    player.set_replay_gain_mode(ReplayGainMode::Off);
    player.play_album("al-1").expect("the album plays again");
    assert!(
        player.snapshot().gain_db.is_none(),
        "with the mode off there is no gain to report"
    );

    cleanup(dir);
}

/// An album the library does not have fails loudly rather than playing
/// nothing.
#[test]
fn an_album_with_no_tracks_does_not_play() {
    let wav = sine_wav(TRACK_SECONDS, TRACK_RATE, TONE_HZ, AMPLITUDE);
    let server = StreamServer::start(wav);
    let (core, dir) = core_with_an_album(&server.base_url(), "empty-album");
    let runtime = tokio::runtime::Runtime::new().expect("a tokio runtime");

    let output = CapturingOutput::new(DEVICE_RATE, 2);
    let engine = Engine::start_with(runtime.handle().clone(), move || {
        Ok(Box::new(output) as Box<dyn AudioOutput>)
    })
    .expect("the engine starts");
    let player = Player::new(core.clone(), std::sync::Arc::new(engine));

    let outcome = player.play_album("al-does-not-exist");
    assert!(
        outcome.is_err(),
        "an album with no tracks must fail rather than play silence"
    );
    assert!(
        player.snapshot().now_playing.is_none(),
        "nothing is playing"
    );
    cleanup(dir);
}

/// A track the server will not serve is handled by the policy, not by
/// failing: the cause is reported, the copy is fixed, and the queue moves on.
#[test]
fn a_track_the_server_will_not_serve_is_skipped_not_fatal() {
    let server = StreamServer::start(Vec::new());
    let (core, dir) = core_with_an_album(&server.base_url(), "no-track");
    let runtime = tokio::runtime::Runtime::new().expect("a tokio runtime");

    let output = CapturingOutput::new(DEVICE_RATE, 2);
    let engine = Engine::start_with(runtime.handle().clone(), move || {
        Ok(Box::new(output) as Box<dyn AudioOutput>)
    })
    .expect("the engine starts");
    let player = Player::new(core.clone(), std::sync::Arc::new(engine));

    // The policy handles it: an empty body is not a track, so the player
    // tries again, tries a transcode, and then skips.
    player
        .play_album("al-1")
        .expect("the policy handles the failure");

    let snapshot = player.snapshot();
    assert!(
        snapshot.now_playing.is_none(),
        "nothing is playing — the track could not be opened"
    );
    let cause = snapshot.cause.expect("the cause is reported");
    assert_eq!(
        cause,
        PlaybackCause::Unsupported,
        "an empty body is a format this build cannot play"
    );
    assert_eq!(
        snapshot.error.as_deref(),
        Some(cause.copy()),
        "the listener is told the fixed copy, never the raw failure"
    );
    cleanup(dir);
}
