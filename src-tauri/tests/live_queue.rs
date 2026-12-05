#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The live queue, through the shell's own commands.
//!
//! The rules live in the core; the shell holds the value and the commands
//! that change it. This test drives the **shell's** path — the same methods
//! the `#[tauri::command]`s call — so the webview's client is proved against
//! the thing it will actually talk to, and not against a re-implementation.
//!
//! What it proves is the *contract*: every command answers with the queue's
//! snapshot, and it says separately whether the cursor moved. The rules
//! themselves are proved in the core (`core/src/queue.rs`).

use resonance_lib::commands::queue::{
    LiveQueue, QueueOutcome, QueueSnapshot, QueuedTrack, RepeatMode,
};

fn track(id: &str) -> QueuedTrack {
    QueuedTrack {
        title: format!("Track {id}"),
        artist: "Artist".into(),
        duration: 180.0,
        ..QueuedTrack::new(id, format!("Track {id}"))
    }
}

fn ids(outcome: &QueueOutcome) -> Vec<&str> {
    outcome
        .snapshot
        .queue
        .iter()
        .map(|t| t.id.as_str())
        .collect()
}

/// The track the cursor moved to, if it moved.
fn moved(outcome: &QueueOutcome) -> Option<&str> {
    outcome.moved_to.as_ref().map(|t| t.id.as_str())
}

/// The track under the cursor.
fn current(outcome: &QueueOutcome) -> Option<&str> {
    outcome
        .snapshot
        .current_track
        .as_ref()
        .map(|t| t.id.as_str())
}

#[test]
fn an_empty_queue_answers_with_an_empty_snapshot() {
    let queue = LiveQueue::default();
    let snapshot: QueueSnapshot = queue.snapshot();
    assert!(snapshot.queue.is_empty());
    assert_eq!(snapshot.current_index, None);
    assert!(snapshot.current_track.is_none());
    assert_eq!(snapshot.repeat, RepeatMode::Off);
}

#[test]
fn playing_a_track_sets_the_queue_and_answers_with_it() {
    let queue = LiveQueue::default();
    let tracks = vec![track("1"), track("2"), track("3")];
    let outcome = queue.play_track(&track("2"), &tracks);
    assert_eq!(ids(&outcome), vec!["1", "2", "3"]);
    assert_eq!(outcome.snapshot.current_index, Some(1));
    assert_eq!(current(&outcome), Some("2"));
    // Setting the queue is not a move: the cursor is where it was put.
    assert_eq!(moved(&outcome), None);
}

#[test]
fn next_advances_the_cursor_and_says_so() {
    let queue = LiveQueue::default();
    let tracks = vec![track("1"), track("2")];
    queue.play_track(&track("1"), &tracks);

    let outcome = queue.next();
    assert_eq!(moved(&outcome), Some("2"));
    assert_eq!(current(&outcome), Some("2"));

    // At the end of the queue the cursor stays where it is, and the answer
    // says the cursor did **not** move: the end is not an error, and the
    // queue does not wrap unless repeat says so.
    let outcome = queue.next();
    assert_eq!(moved(&outcome), None);
    assert_eq!(current(&outcome), Some("2"));
}

#[test]
fn repeat_all_wraps_the_cursor() {
    let queue = LiveQueue::default();
    let tracks = vec![track("1"), track("2")];
    queue.play_track(&track("2"), &tracks);
    let outcome = queue.toggle_repeat();
    assert_eq!(outcome.snapshot.repeat, RepeatMode::All);

    let outcome = queue.next();
    assert_eq!(moved(&outcome), Some("1"));
}

#[test]
fn previous_stays_at_the_first_track() {
    let queue = LiveQueue::default();
    let tracks = vec![track("1"), track("2")];
    queue.play_track(&track("2"), &tracks);

    let outcome = queue.previous();
    assert_eq!(moved(&outcome), Some("1"));

    // At the start there is no previous one, so the current track answers.
    let outcome = queue.previous();
    assert_eq!(moved(&outcome), Some("1"));
    assert_eq!(current(&outcome), Some("1"));
}

#[test]
fn removing_the_playing_track_moves_the_cursor_with_the_queue() {
    let queue = LiveQueue::default();
    let tracks = vec![track("1"), track("2"), track("3")];
    queue.play_track(&track("1"), &tracks);

    let outcome = queue.remove(0);
    assert_eq!(ids(&outcome), vec!["2", "3"]);
    assert_eq!(current(&outcome), Some("2"));
}

#[test]
fn shuffling_keeps_the_playing_track_first() {
    let queue = LiveQueue::default();
    let tracks = vec![track("1"), track("2"), track("3"), track("4")];
    queue.play_track(&track("2"), &tracks);

    let outcome = queue.toggle_shuffle();
    assert!(outcome.snapshot.shuffle);
    assert_eq!(outcome.snapshot.queue[0].id, "2");
    assert_eq!(outcome.snapshot.current_index, Some(0));
}

#[test]
fn adding_and_moving_and_clearing_answer_with_the_new_order() {
    let queue = LiveQueue::default();
    let tracks = vec![track("1"), track("2")];
    queue.play_track(&track("1"), &tracks);

    let outcome = queue.add(track("3"));
    assert_eq!(ids(&outcome), vec!["1", "2", "3"]);

    let outcome = queue.move_track(0, 2);
    assert_eq!(ids(&outcome), vec!["2", "3", "1"]);

    let outcome = queue.jump_to(1);
    assert_eq!(outcome.snapshot.current_index, Some(1));
    assert_eq!(moved(&outcome), Some("3"));

    let outcome = queue.clear();
    assert!(outcome.snapshot.queue.is_empty());
    assert!(outcome.snapshot.current_track.is_none());
}

#[test]
fn a_restored_queue_answers_with_what_was_restored() {
    let queue = LiveQueue::default();
    let tracks = vec![track("1"), track("2"), track("3")];
    let outcome = queue.restore(tracks, 1, false, RepeatMode::All);
    assert_eq!(ids(&outcome), vec!["1", "2", "3"]);
    assert_eq!(outcome.snapshot.current_index, Some(1));
    assert_eq!(outcome.snapshot.repeat, RepeatMode::All);
}

/// The snapshot crosses a wire to the webview; the shape must survive it.
#[test]
fn the_outcome_survives_the_wire() {
    let queue = LiveQueue::default();
    let tracks = vec![track("1"), track("2")];
    queue.play_track(&track("1"), &tracks);
    queue.toggle_repeat();

    let outcome = queue.next();
    let json = serde_json::to_string(&outcome).expect("the outcome serialises");
    let back: QueueOutcome = serde_json::from_str(&json).expect("the outcome parses");
    assert_eq!(back, outcome);
    assert_eq!(back.snapshot.repeat, RepeatMode::All);
    assert_eq!(back.moved_to.as_ref().map(|t| t.id.as_str()), Some("2"));
}
