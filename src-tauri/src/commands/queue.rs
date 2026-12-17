use crate::db::DbState;
use crate::error::{AppError, AppResult};
use resonance_core::queue;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::State;

pub use resonance_core::db::QueuedTrackDto;
pub use resonance_core::queue::QueueStateDto;
/// Persist queue state. Write → writer connection. Async (ticket 13): queue
/// autosave runs on every track change and used to block the main thread
/// behind the writer mutex.
#[tauri::command]
pub async fn save_queue_state(
    db: State<'_, DbState>,
    track_json: String,
    queue_index: i32,
    shuffle: bool,
    repeat_mode: String,
) -> AppResult<()> {
    save_queue_state_async(db.inner(), &track_json, queue_index, shuffle, &repeat_mode).await
}

/// Async core of [`save_queue_state`] — same body, `&DbState` instead of
/// `State` so tokio tests can drive the real command path.
pub async fn save_queue_state_async(
    db: &DbState,
    track_json: &str,
    queue_index: i32,
    shuffle: bool,
    repeat_mode: &str,
) -> AppResult<()> {
    let conn = db
        .conn
        .lock()
        .map_err(|e| AppError::System(e.to_string()))?;
    let sid = db.active_server_id()?;
    queue::save_queue_state(&conn, &sid, track_json, queue_index, shuffle, repeat_mode)
}

/// Restore queue state. Read → the read-only reader connection (WAL), so a
/// restore never waits behind an open write transaction (sync, wipe,
/// autosave) on the writer connection — ticket 13's core guarantee.
#[tauri::command]
pub async fn load_queue_state(db: State<'_, DbState>) -> AppResult<Option<QueueStateDto>> {
    load_queue_state_async(db.inner()).await
}

/// Async core of [`load_queue_state`] (see module note on the reader path).
pub async fn load_queue_state_async(db: &DbState) -> AppResult<Option<QueueStateDto>> {
    let conn = db
        .reader
        .lock()
        .map_err(|e| AppError::System(e.to_string()))?;
    let sid = db.active_server_id()?;
    queue::load_queue_state(&conn, &sid)
}

/// Prune queue JSON of track ids no longer in the library. Reads only →
/// reader connection (WAL).
#[tauri::command]
pub async fn prune_stale_queue_state(
    db: State<'_, DbState>,
    track_json: String,
) -> AppResult<String> {
    prune_stale_queue_state_async(db.inner(), &track_json).await
}

/// Async core of [`prune_stale_queue_state`].
pub async fn prune_stale_queue_state_async(db: &DbState, track_json: &str) -> AppResult<String> {
    let conn = db
        .reader
        .lock()
        .map_err(|e| AppError::System(e.to_string()))?;
    let sid = db.active_server_id()?;
    queue::prune_stale_tracks(&conn, &sid, track_json)
}

/// Returns the raw track_json string from queue_state, or None if no queue is saved.
#[tauri::command]
pub async fn load_queue_track_json(db: State<'_, DbState>) -> AppResult<Option<String>> {
    load_queue_track_json_async(db.inner()).await
}

/// Async core of [`load_queue_track_json`].
pub async fn load_queue_track_json_async(db: &DbState) -> AppResult<Option<String>> {
    let conn = db
        .reader
        .lock()
        .map_err(|e| AppError::System(e.to_string()))?;
    let sid = db.active_server_id()?;
    queue::load_queue_track_json(&conn, &sid)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db;

    /// Ticket 13 AC at the DbState level: the async restore command path
    /// completes while an open write transaction sits on the writer AND the
    /// writer mutex is held — restore rides the reader and never queues
    /// behind the writer (this test would time out if it did).
    #[tokio::test]
    // The point of this test IS holding the writer guard across the restore's
    // await — that's the contention scenario; the restore must not need it.
    #[allow(clippy::await_holding_lock)]
    async fn restore_never_waits_behind_open_write_transaction() {
        let dir = std::env::temp_dir().join(format!("resonance_q13_db_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("q.sqlite");
        let db = db::init_db_at(path).unwrap();
        db.set_active_server_id("srv-a").unwrap();

        let tracks = vec![QueuedTrackDto {
            id: "t1".into(),
            title: "Song A".into(),
            artist: "Artist A".into(),
            duration: 180.0,
            cover_art: None,
            starred: None,
        }];
        let json = serde_json::to_string(&tracks).unwrap();
        save_queue_state_async(&db, &json, 2, true, "all")
            .await
            .unwrap();

        // Writer mutex held with an OPEN (uncommitted) write transaction.
        let guard = db.conn.lock().unwrap();
        guard.execute_batch("BEGIN IMMEDIATE").unwrap();
        guard
            .execute(
                "INSERT INTO sync_state (server_id, key, value)
                 VALUES ('srv-a', 'last_sync_ts', '1')",
                [],
            )
            .unwrap();

        let restored = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            load_queue_state_async(&db),
        )
        .await
        .expect("queue restore blocked behind open write transaction")
        .unwrap()
        .unwrap();
        assert_eq!(restored.index, 2);
        assert!(restored.shuffle);
        assert_eq!(restored.repeat_mode, "all");
        assert_eq!(restored.tracks[0].id, "t1");

        guard.execute_batch("COMMIT").unwrap();
        drop(guard);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Ticket 13: async command cores round-trip save → track_json → restore
    /// → prune against a real file-backed DbState, in tokio tests.
    #[tokio::test]
    async fn queue_command_async_cores_roundtrip() {
        let dir = std::env::temp_dir().join(format!("resonance_q13_smoke_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("q.sqlite");
        let db = db::init_db_at(path).unwrap();
        db.set_active_server_id("srv-a").unwrap();

        // Seed one surviving + one stale track so prune has work to do.
        db.conn
            .lock()
            .unwrap()
            .execute(
                "INSERT INTO tracks (id, server_id, title, artist, duration)
                 VALUES ('t1', 'srv-a', 'A', 'X', 180.0)",
                [],
            )
            .unwrap();

        let tracks = vec![
            QueuedTrackDto {
                id: "t1".into(),
                title: "A".into(),
                artist: "X".into(),
                duration: 180.0,
                cover_art: None,
                starred: None,
            },
            QueuedTrackDto {
                id: "gone".into(),
                title: "G".into(),
                artist: "X".into(),
                duration: 100.0,
                cover_art: None,
                starred: None,
            },
        ];
        let json = serde_json::to_string(&tracks).unwrap();

        save_queue_state_async(&db, &json, 1, false, "one")
            .await
            .unwrap();

        let raw = load_queue_track_json_async(&db).await.unwrap().unwrap();
        assert!(raw.contains("\"t1\""));

        let restored = load_queue_state_async(&db).await.unwrap().unwrap();
        assert_eq!(restored.index, 1);
        assert_eq!(restored.repeat_mode, "one");
        assert_eq!(restored.tracks.len(), 2);

        let pruned = prune_stale_queue_state_async(&db, &json).await.unwrap();
        assert!(pruned.contains("t1"), "surviving track must stay: {pruned}");
        assert!(
            !pruned.contains("gone"),
            "stale track must be pruned: {pruned}"
        );

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// ---------------------------------------------------------------------------
// The live queue
// ---------------------------------------------------------------------------
//
// The rules live in the core (`resonance_core::queue::Queue`); this holds the
// value and the commands that change it. The webview asks the shell, the shell
// asks the core, and the core answers — so the webview keeps no second copy
// of the rules (ADR-0011).
//
// Every command answers with the queue's **snapshot**: what a shell renders.
// The core never pushes, so the answer is the only way the webview learns
// what changed.

/// The queue that is live in this process.
#[derive(Default)]
pub struct LiveQueue {
    queue: Mutex<resonance_core::queue::Queue>,
}

impl LiveQueue {
    /// The queue, as it is right now.
    pub fn snapshot(&self) -> QueueSnapshot {
        self.lock().snapshot()
    }

    /// Play a track, with `tracks` as the playing order.
    pub fn play_track(&self, track: &QueuedTrack, tracks: &[QueuedTrack]) -> QueueOutcome {
        let mut guard = self.lock();
        guard.play_track(track, tracks);
        QueueOutcome::stayed(guard.snapshot())
    }

    /// The next track, advancing the cursor.
    pub fn next(&self) -> QueueOutcome {
        let mut guard = self.lock();
        guard.advance()
    }

    /// The previous track, moving the cursor back.
    pub fn previous(&self) -> QueueOutcome {
        let mut guard = self.lock();
        guard.retreat()
    }

    /// Turn shuffle on or off.
    pub fn toggle_shuffle(&self) -> QueueOutcome {
        let mut guard = self.lock();
        guard.toggle_shuffle();
        QueueOutcome::stayed(guard.snapshot())
    }

    /// Cycle repeat: off → all → one → off.
    pub fn toggle_repeat(&self) -> QueueOutcome {
        let mut guard = self.lock();
        guard.toggle_repeat();
        QueueOutcome::stayed(guard.snapshot())
    }

    /// Remove the track at `index`.
    pub fn remove(&self, index: usize) -> QueueOutcome {
        let mut guard = self.lock();
        guard.remove(index);
        QueueOutcome::stayed(guard.snapshot())
    }

    /// Add a track to the end.
    pub fn add(&self, track: QueuedTrack) -> QueueOutcome {
        let mut guard = self.lock();
        guard.add(track);
        QueueOutcome::stayed(guard.snapshot())
    }

    /// Move the cursor to `index`.
    pub fn jump_to(&self, index: usize) -> QueueOutcome {
        let mut guard = self.lock();
        guard.jump(index)
    }

    /// Move a track from one place in the queue to another.
    pub fn move_track(&self, from: usize, to: usize) -> QueueOutcome {
        let mut guard = self.lock();
        guard.move_track(from, to);
        QueueOutcome::stayed(guard.snapshot())
    }

    /// Empty the queue.
    pub fn clear(&self) -> QueueOutcome {
        let mut guard = self.lock();
        guard.clear();
        QueueOutcome::stayed(guard.snapshot())
    }

    /// Adopt a persisted queue.
    pub fn restore(
        &self,
        tracks: Vec<QueuedTrack>,
        index: usize,
        shuffle: bool,
        repeat: RepeatMode,
    ) -> QueueOutcome {
        let mut guard = self.lock();
        guard.restore(tracks, index, shuffle, repeat);
        QueueOutcome::stayed(guard.snapshot())
    }

    /// The lock, without the poisoning panic: a queue that lost its lock is
    /// still readable, and a player that has crashed is worse than a player
    /// that has lost its queue.
    fn lock(&self) -> std::sync::MutexGuard<'_, resonance_core::queue::Queue> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The queue's snapshot — what a shell renders.
pub use resonance_core::queue::QueueSnapshot;

/// What a queue operation did.
pub use resonance_core::queue::QueueOutcome;

/// One track in the queue.
pub use resonance_core::queue::QueuedTrack;

/// What happens at the end of the queue.
pub use resonance_core::queue::RepeatMode;

/// The queue as it is right now.
#[tauri::command]
pub fn queue_state(queue: State<'_, LiveQueue>) -> QueueSnapshot {
    queue.snapshot()
}

/// Play a track, with `tracks` as the playing order.
#[tauri::command]
pub fn queue_play_track(
    queue: State<'_, LiveQueue>,
    track: QueuedTrack,
    tracks: Vec<QueuedTrack>,
) -> QueueOutcome {
    queue.play_track(&track, &tracks)
}

/// The next track, advancing the cursor.
#[tauri::command]
pub fn queue_next(queue: State<'_, LiveQueue>) -> QueueOutcome {
    queue.next()
}

/// The previous track, moving the cursor back.
#[tauri::command]
pub fn queue_previous(queue: State<'_, LiveQueue>) -> QueueOutcome {
    queue.previous()
}

/// Turn shuffle on or off.
#[tauri::command]
pub fn queue_toggle_shuffle(queue: State<'_, LiveQueue>) -> QueueOutcome {
    queue.toggle_shuffle()
}

/// Cycle repeat: off → all → one → off.
#[tauri::command]
pub fn queue_toggle_repeat(queue: State<'_, LiveQueue>) -> QueueOutcome {
    queue.toggle_repeat()
}

/// Remove the track at `index`.
#[tauri::command]
pub fn queue_remove(queue: State<'_, LiveQueue>, index: usize) -> QueueOutcome {
    queue.remove(index)
}

/// Add a track to the end.
#[tauri::command]
pub fn queue_add(queue: State<'_, LiveQueue>, track: QueuedTrack) -> QueueOutcome {
    queue.add(track)
}

/// Move the cursor to `index`.
#[tauri::command]
pub fn queue_jump_to(queue: State<'_, LiveQueue>, index: usize) -> QueueOutcome {
    queue.jump_to(index)
}

/// Move a track from one place in the queue to another.
#[tauri::command]
pub fn queue_move(queue: State<'_, LiveQueue>, from: usize, to: usize) -> QueueOutcome {
    queue.move_track(from, to)
}

/// Empty the queue.
#[tauri::command]
pub fn queue_clear(queue: State<'_, LiveQueue>) -> QueueOutcome {
    queue.clear()
}

/// Adopt a persisted queue.
#[tauri::command]
pub fn queue_restore(
    queue: State<'_, LiveQueue>,
    tracks: Vec<QueuedTrack>,
    index: usize,
    shuffle: bool,
    repeat: RepeatMode,
) -> QueueOutcome {
    queue.restore(tracks, index, shuffle, repeat)
}

/// Decide which saved queue the player restores.
///
/// Pure: the webview still loads the local row and the server queue itself,
/// so this is one IPC after those two loads and adds no I/O or failure mode
/// of its own.
#[tauri::command]
pub fn queue_adopt(
    local: Option<resonance_core::player::PersistedQueue>,
    server: Option<resonance_core::player::ServerQueue>,
) -> Option<resonance_core::player::AdoptedQueue> {
    resonance_core::player::adopt_queue_state(local, server)
}

// ---------------------------------------------------------------------------
// The ReplayGain decision
// ---------------------------------------------------------------------------
//
// The *rule* — which tag the mode picks, and what a missing tag means — is
// the core's (`resonance_core::audio::dsp::select_gain`). The mode is the
// listener's preference, so it travels with the question.
//
// This is the webview's side of that: it asks the core, and the core answers.
// A rule that lives in two places is a rule that drifts, and the webview's
// copy of this one was about to become the third.

/// The ReplayGain decision for a track's tags.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct ReplayGainDecisionDto {
    pub gain_db: f32,
    pub preamp_db: f32,
    pub peak: Option<f32>,
    pub prevent_clip: bool,
    pub linear_gain: f64,
}

/// Which ReplayGain tags to normalise with.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ReplayGainModeDto {
    Off,
    Track,
    Album,
}

impl From<ReplayGainModeDto> for resonance_core::ReplayGainMode {
    fn from(mode: ReplayGainModeDto) -> Self {
        match mode {
            ReplayGainModeDto::Off => resonance_core::ReplayGainMode::Off,
            ReplayGainModeDto::Track => resonance_core::ReplayGainMode::Track,
            ReplayGainModeDto::Album => resonance_core::ReplayGainMode::Album,
        }
    }
}

/// The ReplayGain decision for a track, in the given mode.
///
/// The **id** travels with the question, not the tags: the core reads the
/// track's own row, so the answer is the core's own — a caller cannot ask
/// about a track with tags that are not the server's.
///
/// A track the local store does not know has no tags, and no tags means no
/// gain: the identity, and the track plays as it is.
#[tauri::command]
pub async fn replay_gain_decision(
    db: State<'_, DbState>,
    track_id: String,
    mode: ReplayGainModeDto,
) -> AppResult<ReplayGainDecisionDto> {
    let tags = crate::queries::get_track_replay_gain_tags(track_id, db.inner())
        .await?
        .unwrap_or_default();
    let decision = resonance_core::ReplayGainDecision::for_tags(mode.into(), &tags);
    Ok(ReplayGainDecisionDto {
        gain_db: decision.gain_db,
        preamp_db: decision.preamp_db,
        peak: decision.peak,
        prevent_clip: decision.prevent_clip,
        linear_gain: decision.linear_gain,
    })
}

// ---------------------------------------------------------------------------
// The playback failure decision
// ---------------------------------------------------------------------------
//
// The *rule* — which cause a failure is, and what the player does about it —
// is the core's (`resonance_core::playback_error`). The mode-like inputs
// travel with the question: whether the machine is offline, and what has
// already been tried for this track.
//
// The answer is the whole decision, so a shell cannot pick a different
// policy: the cause, the action to take, and the fixed copy to show.

/// What the player should do about a failure, and what to tell the listener.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PlaybackDecision {
    /// Why the playback failed.
    pub cause: resonance_core::PlaybackCause,
    /// What the player does about it.
    pub action: resonance_core::PlaybackAction,
    /// The fixed copy for the cause — never the failure's own text.
    pub copy: String,
}

/// Decide what to do about a playback failure.
///
/// `offline` is the machine's view of the network, which only the caller
/// knows. `retried` and `transcoded` say what has already been tried for
/// this track, so a retryable cause retries **once**.
#[tauri::command]
pub fn classify_playback_failure(
    failure: resonance_core::PlaybackFailure,
    offline: bool,
    retried: bool,
    transcoded: bool,
) -> PlaybackDecision {
    let cause = resonance_core::classify(&failure, offline);
    let context = resonance_core::PlaybackContext {
        retried,
        transcoded,
        offline,
    };
    PlaybackDecision {
        cause,
        action: cause.action(context),
        copy: cause.copy().to_string(),
    }
}
