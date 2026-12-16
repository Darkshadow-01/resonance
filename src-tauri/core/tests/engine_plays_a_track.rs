//! The engine, end to end, with no audio device and no network beyond loopback.
//!
//! This is the test that answers the only question that matters about the
//! native shell: *does the sound actually come out?* Everything else in the
//! core is arithmetic on data; this one puts bytes on a wire, decodes them,
//! resamples them, mixes them and hands them to a device.
//!
//! It is hermetic, and it is the reason the claim can be made in CI:
//!
//!   * the "server" is a loopback HTTP server in this process, speaking the
//!     Subsonic stream endpoint with real `Range` semantics;
//!   * the "device" is a capturing output — an [`AudioOutput`] that pulls
//!     from the producer the way a card does, and keeps what it heard;
//!   * the "track" is a sine wave written as a WAV, so the assertion can be
//!     about the *audio itself* rather than about a frame count: the captured
//!     signal must be at the right frequency, not merely non-silent.
//!
//! A test that only checked "the position moved" would pass if the engine
//! produced a thousand hertz buzz. This one checks that 440 Hz in is 440 Hz
//! out, which is the whole claim.
//!
//! The player's own path — library, queue, engine, device — is proved in
//! `player_plays_an_album.rs`. This file is the engine underneath it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use resonance_core::audio::dsp::ReplayGainSettings;
use resonance_core::audio::engine::{Engine, EngineState};
use resonance_core::audio::output::AudioOutput;
use resonance_core::subsonic_client::AuthConfig;
use resonance_core::test_helpers::audio_mocks::{sine_wav, CapturingOutput, StreamServer};
use resonance_core::track::TrackHandle;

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

fn auth(server_url: String) -> AuthConfig {
    AuthConfig {
        server_url,
        username: "tester".into(),
        token: "token".into(),
        salt: "salt".into(),
    }
}

fn track_handle() -> TrackHandle {
    TrackHandle::new("tr-1", 0, false).expect("a valid track id")
}

// ------------------------------------------------------------------ the tests

/// The whole chain, on a real file over a real socket: fetch, decode,
/// resample, mix, and hand the samples to a device.
#[test]
fn the_engine_plays_a_track_fetched_over_http() {
    let wav = sine_wav(TRACK_SECONDS, TRACK_RATE, TONE_HZ, AMPLITUDE);
    let server = StreamServer::start(wav);
    let runtime = tokio::runtime::Runtime::new().expect("a tokio runtime");

    let output = CapturingOutput::new(DEVICE_RATE, 2);
    let captured = output.captured();
    let frames = output.frames();

    let engine = Engine::start_with(runtime.handle().clone(), move || {
        Ok(Box::new(output) as Box<dyn AudioOutput>)
    })
    .expect("the engine starts");

    let info = engine
        .load(
            auth(server.base_url()),
            track_handle(),
            ReplayGainSettings::NONE,
        )
        .expect("the track loads");

    assert_eq!(info.sample_rate, TRACK_RATE, "the file's own rate");
    assert_eq!(info.channels, 1, "the file is mono");
    assert_eq!(info.codec, "pcm_s16le", "the decoder names the real codec");
    assert_eq!(
        info.bits_per_sample,
        Some(16),
        "the WAV header declares 16-bit source samples"
    );
    assert_eq!(info.device.sample_rate, DEVICE_RATE, "the device's rate");
    assert_eq!(
        info.duration_seconds,
        Some(TRACK_SECONDS),
        "the container declares the track's length"
    );
    assert_eq!(engine.state(), EngineState::Ready, "loaded, not playing");

    engine.play();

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
    assert_eq!(
        engine.state(),
        EngineState::Playing,
        "the engine is playing"
    );

    // The audible position advances.
    let first = engine.position_seconds();
    std::thread::sleep(Duration::from_millis(400));
    let second = engine.position_seconds();
    assert!(
        second > first,
        "the position advances: {first} then {second}"
    );

    // Give the rest of the track time to be pulled through, then stop.
    std::thread::sleep(Duration::from_millis(600));
    engine.pause();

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
        peak > AMPLITUDE * 0.5,
        "the captured audio is not silence; peak was {peak}"
    );

    // The right audio: the captured tone is at the frequency that went in.
    let measured = guard.frequency(DEVICE_RATE);
    assert!(
        (measured - TONE_HZ).abs() < TONE_HZ * 0.05,
        "the captured tone is at {measured:.1} Hz, expected {TONE_HZ} Hz"
    );
}

/// A track the server refuses must fail loudly, not play nothing.
#[test]
fn a_track_the_server_will_not_serve_does_not_play() {
    let server = StreamServer::start(Vec::new());
    let runtime = tokio::runtime::Runtime::new().expect("a tokio runtime");

    let engine = Engine::start_with(runtime.handle().clone(), || {
        Ok(Box::new(CapturingOutput::new(DEVICE_RATE, 2)) as Box<dyn AudioOutput>)
    })
    .expect("the engine starts");

    let outcome = engine.load(
        auth(server.base_url()),
        track_handle(),
        ReplayGainSettings::NONE,
    );
    assert!(
        outcome.is_err(),
        "an empty body is not a track, and loading it must fail"
    );
}

/// The shell's own question: does the engine report a position that a
/// now-playing bar can render?
#[test]
fn the_engine_reports_a_position_and_a_duration() {
    let wav = sine_wav(TRACK_SECONDS, TRACK_RATE, TONE_HZ, AMPLITUDE);
    let server = StreamServer::start(wav);
    let runtime = tokio::runtime::Runtime::new().expect("a tokio runtime");

    let engine = Engine::start_with(runtime.handle().clone(), || {
        Ok(Box::new(CapturingOutput::new(DEVICE_RATE, 2)) as Box<dyn AudioOutput>)
    })
    .expect("the engine starts");

    engine
        .load(
            auth(server.base_url()),
            track_handle(),
            ReplayGainSettings::NONE,
        )
        .expect("the track loads");

    assert_eq!(
        engine.duration_seconds(),
        Some(TRACK_SECONDS),
        "the engine knows how long the track is"
    );
    assert_eq!(engine.position_seconds(), 0.0, "it starts at the beginning");

    engine.play();
    std::thread::sleep(Duration::from_millis(250));
    let position = engine.position_seconds();
    assert!(
        position > 0.0,
        "the position moved once the track was playing; it was {position}"
    );
}
