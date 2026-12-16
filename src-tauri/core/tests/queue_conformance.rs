//! The cross-language queue contract, read from `test-vectors/queue-conformance.json`.
//!
//! The same fixture runs against the TypeScript shim queue. Rule edits update
//! the fixture first; this test and `queue.rs`'s unit tests follow.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashMap;
use std::path::Path;

use resonance_core::queue::{Queue, QueuedTrack, RepeatMode};
use serde::Deserialize;

#[derive(Deserialize)]
struct Fixture {
    tracks: HashMap<String, QueuedTrack>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    description: String,
    initial: Initial,
    ops: Vec<Op>,
    expected: Option<Expected>,
    expected_invariants: Option<Invariants>,
}

#[derive(Deserialize)]
struct Initial {
    tracks: Vec<String>,
    index: Option<usize>,
    shuffle: bool,
    repeat: RepeatMode,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Op {
    PlayTrack {
        track: String,
        queue: Vec<String>,
    },
    Next,
    Previous,
    ToggleShuffle,
    ToggleRepeat,
    Remove {
        index: usize,
    },
    Add {
        track: String,
    },
    JumpTo {
        index: usize,
    },
    Move {
        from: usize,
        to: usize,
    },
    Clear,
    Restore {
        tracks: Vec<String>,
        index: usize,
        shuffle: bool,
        repeat: RepeatMode,
    },
}

#[derive(Deserialize)]
struct Expected {
    ids: Vec<String>,
    current_index: Option<usize>,
    current_id: Option<String>,
    peek_id: Option<String>,
    shuffle: bool,
    repeat: RepeatMode,
}

#[derive(Deserialize)]
struct Invariants {
    ids_sorted: Vec<String>,
    current_id: Option<String>,
    shuffle: bool,
    repeat: RepeatMode,
}

fn fixture() -> Fixture {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-vectors/queue-conformance.json");
    let raw = std::fs::read_to_string(&path).expect("read test-vectors/queue-conformance.json");
    serde_json::from_str(&raw).expect("parse test-vectors/queue-conformance.json")
}

fn track(fixture: &Fixture, id: &str) -> QueuedTrack {
    fixture
        .tracks
        .get(id)
        .expect("unknown fixture track")
        .clone()
}

fn tracks(fixture: &Fixture, ids: &[String]) -> Vec<QueuedTrack> {
    ids.iter().map(|id| track(fixture, id)).collect()
}

fn apply(queue: &mut Queue, fixture: &Fixture, op: &Op) {
    match op {
        Op::PlayTrack {
            track: id,
            queue: ids,
        } => {
            let playing = track(fixture, id);
            queue.play_track(&playing, &tracks(fixture, ids));
        }
        Op::Next => {
            queue.advance();
        }
        Op::Previous => {
            queue.retreat();
        }
        Op::ToggleShuffle => queue.toggle_shuffle(),
        Op::ToggleRepeat => queue.toggle_repeat(),
        Op::Remove { index } => queue.remove(*index),
        Op::Add { track: id } => queue.add(track(fixture, id)),
        Op::JumpTo { index } => {
            queue.jump(*index);
        }
        Op::Move { from, to } => queue.move_track(*from, *to),
        Op::Clear => queue.clear(),
        Op::Restore {
            tracks: ids,
            index,
            shuffle,
            repeat,
        } => queue.restore(tracks(fixture, ids), *index, *shuffle, *repeat),
    }
}

#[test]
fn queue_conformance_fixture() {
    let fixture = fixture();
    for case in &fixture.cases {
        let mut queue = Queue::with_seed(7);
        queue.restore(
            tracks(&fixture, &case.initial.tracks),
            case.initial.index.unwrap_or(0),
            case.initial.shuffle,
            case.initial.repeat,
        );
        for op in &case.ops {
            apply(&mut queue, &fixture, op);
        }

        let snapshot = queue.snapshot();
        let ids: Vec<String> = snapshot.queue.iter().map(|t| t.id.clone()).collect();
        let current_id = snapshot.current_track.as_ref().map(|t| t.id.clone());
        let peek_id = snapshot.peek_next.as_ref().map(|t| t.id.clone());

        if let Some(expected) = &case.expected {
            assert!(
                case.expected_invariants.is_none(),
                "{}: a case has both expected and expected_invariants",
                case.description
            );
            assert_eq!(ids, expected.ids, "{}: ids", case.description);
            assert_eq!(
                snapshot.current_index, expected.current_index,
                "{}: current_index",
                case.description
            );
            assert_eq!(
                current_id, expected.current_id,
                "{}: current_id",
                case.description
            );
            assert_eq!(peek_id, expected.peek_id, "{}: peek_id", case.description);
            assert_eq!(
                snapshot.shuffle, expected.shuffle,
                "{}: shuffle",
                case.description
            );
            assert_eq!(
                snapshot.repeat, expected.repeat,
                "{}: repeat",
                case.description
            );
        } else if let Some(expected) = &case.expected_invariants {
            let mut sorted = ids;
            sorted.sort();
            assert_eq!(
                sorted, expected.ids_sorted,
                "{}: ids_sorted",
                case.description
            );
            assert_eq!(
                current_id, expected.current_id,
                "{}: current_id",
                case.description
            );
            assert_eq!(
                snapshot.shuffle, expected.shuffle,
                "{}: shuffle",
                case.description
            );
            assert_eq!(
                snapshot.repeat, expected.repeat,
                "{}: repeat",
                case.description
            );
        } else {
            unreachable!("{}: no expectation", case.description);
        }
    }
}
