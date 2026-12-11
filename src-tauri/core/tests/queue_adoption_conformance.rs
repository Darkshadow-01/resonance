//! The cross-language adoption contract, read from `test-vectors/queue-adoption.json`.
//!
//! The same fixture runs against the browser shim's port in
//! `src/lib/services/queueAdoption.ts`. The Rust rule is authoritative: a
//! change updates the fixture first, then both implementations and their
//! runners.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashMap;
use std::path::Path;

use resonance_core::db::QueuedTrackDto;
use resonance_core::player::{
    adopt_queue_state, AdoptedQueue, PersistedQueue, QueueSource, ServerQueue,
};
use resonance_core::queue::RepeatMode;
use serde::Deserialize;

#[derive(Deserialize)]
struct Fixture {
    tracks: HashMap<String, QueuedTrackDto>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    description: String,
    local: Option<LocalCase>,
    server: Option<ServerCase>,
    expected: Option<ExpectedCase>,
}

#[derive(Deserialize)]
struct LocalCase {
    tracks: Vec<String>,
    index: i64,
    shuffle: bool,
    repeat: RepeatMode,
}

#[derive(Deserialize)]
struct ServerCase {
    tracks: Vec<String>,
    index: Option<i64>,
    position_ms: i64,
}

#[derive(Deserialize)]
struct ExpectedCase {
    source: QueueSource,
    tracks: Vec<String>,
    index: i64,
    shuffle: bool,
    repeat: RepeatMode,
    resume_seconds: Option<f64>,
    resume_track_id: Option<String>,
}

fn fixture() -> Fixture {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-vectors/queue-adoption.json");
    let raw = std::fs::read_to_string(&path).expect("read test-vectors/queue-adoption.json");
    serde_json::from_str(&raw).expect("parse test-vectors/queue-adoption.json")
}

fn tracks(catalog: &HashMap<String, QueuedTrackDto>, ids: &[String]) -> Vec<QueuedTrackDto> {
    ids.iter()
        .map(|id| {
            catalog
                .get(id)
                .unwrap_or_else(|| panic!("fixture names unknown track {id}"))
                .clone()
        })
        .collect()
}

fn check(
    description: &str,
    actual: Option<AdoptedQueue>,
    expected: Option<&ExpectedCase>,
    catalog: &HashMap<String, QueuedTrackDto>,
) {
    match (actual, expected) {
        (None, None) => {}
        (Some(actual), Some(expected)) => {
            assert_eq!(actual.source, expected.source, "{description}: source");
            assert_eq!(
                actual.tracks,
                tracks(catalog, &expected.tracks),
                "{description}: tracks"
            );
            assert_eq!(actual.index, expected.index, "{description}: index");
            assert_eq!(actual.shuffle, expected.shuffle, "{description}: shuffle");
            assert_eq!(actual.repeat, expected.repeat, "{description}: repeat");
            assert_eq!(
                actual.resume_seconds, expected.resume_seconds,
                "{description}: resume_seconds"
            );
            assert_eq!(
                actual.resume_track_id, expected.resume_track_id,
                "{description}: resume_track_id"
            );
        }
        (actual, expected) => panic!(
            "{description}: expected queue presence {:?}, got {:?}",
            expected.is_some(),
            actual.is_some()
        ),
    }
}

#[test]
fn adoption_conformance_fixture() {
    let fixture = fixture();

    for case in &fixture.cases {
        let local = case.local.as_ref().map(|local| PersistedQueue {
            tracks: tracks(&fixture.tracks, &local.tracks),
            index: local.index,
            shuffle: local.shuffle,
            repeat: local.repeat,
        });
        let server = case.server.as_ref().map(|server| ServerQueue {
            tracks: tracks(&fixture.tracks, &server.tracks),
            index: server.index,
            position_ms: server.position_ms,
        });

        let actual = adopt_queue_state(local, server);
        check(
            &case.description,
            actual,
            case.expected.as_ref(),
            &fixture.tracks,
        );
    }
}
