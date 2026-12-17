//! The queue: what plays, and what plays next.
//!
//! This is a **value**, not a service. The rules live here; the state lives
//! in whichever shell is running — the webview keeps one, a native shell
//! keeps one, and both get the same answers. That is the whole point: the
//! queue's behaviour was TypeScript, in the view layer, in the file a rewrite
//! would have deleted, and a rule that lives in two places is a rule that
//! drifts.
//!
//! The rules were ported from `src/lib/stores/queue_manager.ts` and its
//! tests; the behaviour is unchanged, case for case.
//!
//! The cross-language contract is `test-vectors/queue-conformance.json`,
//! run by `tests/queue_conformance.rs` and by the TypeScript demo queue.
//! When a rule changes, update the fixture first; the unit tests follow.
//!
//! # What a queue does not hold
//!
//! **A stream URL.** A track is an id and some text; the URL is minted at
//! play time (`build_url`), because a persisted queue must never carry a
//! credential. **ReplayGain tags** either: the player reads them from the
//! track row when it plays.

use crate::db::QueuedTrackDto;
use crate::error::{AppError, AppResult};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

/// The persisted queue row as the shell exchanges it with the webview.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct QueueStateDto {
    pub tracks: Vec<QueuedTrackDto>,
    pub index: i32,
    pub shuffle: bool,
    pub repeat_mode: String,
}

/// Persist queue state for one server. `server_id` is the isolation key
/// (PK of `queue_state`): saving one server's queue can never touch another's.
pub fn save_queue_state(
    conn: &Connection,
    server_id: &str,
    track_json: &str,
    queue_index: i32,
    shuffle: bool,
    repeat_mode: &str,
) -> AppResult<()> {
    let shuffle_int: i32 = if shuffle { 1 } else { 0 };

    conn.execute(
        "INSERT INTO queue_state (server_id, track_json, queue_index, shuffle, repeat_mode, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, datetime('now'))
         ON CONFLICT(server_id) DO UPDATE SET
            track_json = excluded.track_json,
            queue_index = excluded.queue_index,
            shuffle = excluded.shuffle,
            repeat_mode = excluded.repeat_mode,
            updated_at = excluded.updated_at",
        params![server_id, track_json, queue_index, shuffle_int, repeat_mode],
    )?;

    Ok(())
}

/// Restore queue state for one server.
///
/// Reads are keyed purely by `server_id` (the PK). A server with no row of
/// its own may fall back to the legacy un-scoped row (`server_id = ''`)
/// left by pre-multi-server databases — but only for its own read, never
/// for another server's row. `backfill_legacy_server_id` adopts `''` rows
/// for the first authenticated server, so the fallback normally only
/// matters before that first auth.
pub fn load_queue_state(conn: &Connection, server_id: &str) -> AppResult<Option<QueueStateDto>> {
    let (track_json_opt, queue_index, shuffle_int, repeat_mode) =
        match select_queue_row(conn, server_id)? {
            Some(tuple) => tuple,
            None => return Ok(None),
        };

    let tracks = track_json_opt
        .map(|json| {
            serde_json::from_str::<Vec<QueuedTrackDto>>(&json)
                .map_err(|e| AppError::Database(format!("Malformed queue JSON: {}", e)))
        })
        .transpose()?
        .unwrap_or_default();

    Ok(Some(QueueStateDto {
        tracks,
        index: queue_index,
        shuffle: shuffle_int != 0,
        repeat_mode,
    }))
}

/// One queue_state row: (track_json, queue_index, shuffle, repeat_mode).
type QueueRow = (Option<String>, i32, i32, String);

fn select_queue_row(conn: &Connection, server_id: &str) -> AppResult<Option<QueueRow>> {
    const SQL: &str = "SELECT track_json, queue_index, shuffle, repeat_mode FROM queue_state WHERE server_id = ?1";
    let map = |row: &rusqlite::Row| {
        Ok((
            row.get::<_, Option<String>>(0)?,
            row.get::<_, i32>(1)?,
            row.get::<_, i32>(2)?,
            row.get::<_, String>(3)?,
        ))
    };
    match conn.query_row(SQL, [server_id], map) {
        Ok(tuple) => Ok(Some(tuple)),
        Err(rusqlite::Error::QueryReturnedNoRows) if !server_id.is_empty() => {
            match conn.query_row(SQL, [""], map) {
                Ok(tuple) => Ok(Some(tuple)),
                Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
                Err(e) => Err(AppError::Database(e.to_string())),
            }
        }
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(AppError::Database(e.to_string())),
    }
}

/// Raw persisted track JSON for one server (same fallback as [`load_queue_state`]).
pub fn load_queue_track_json(conn: &Connection, server_id: &str) -> AppResult<Option<String>> {
    Ok(select_queue_row(conn, server_id)?.and_then(|(track_json, ..)| track_json))
}

/// Removes tracks from queue JSON whose IDs no longer exist in the tracks table.
/// Returns the pruned JSON. Returns an error if the input is not valid JSON.
pub fn prune_stale_tracks(
    conn: &Connection,
    server_id: &str,
    track_json: &str,
) -> AppResult<String> {
    let tracks: Vec<QueuedTrackDto> = serde_json::from_str(track_json)
        .map_err(|e| AppError::Database(format!("Malformed queue JSON: {}", e)))?;

    if tracks.is_empty() {
        return Ok("[]".into());
    }

    let mut stmt = conn.prepare("SELECT id FROM tracks WHERE server_id = ?1 AND id = ?2")?;

    let pruned: Vec<QueuedTrackDto> = tracks
        .into_iter()
        .filter(|t| {
            stmt.query_row(params![server_id, t.id], |row| {
                let _: String = row.get(0)?;
                Ok(())
            })
            .is_ok()
        })
        .collect();

    Ok(serde_json::to_string(&pruned).unwrap_or_else(|_| "[]".into()))
}

/// One track in the queue.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct QueuedTrack {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub duration: f64,
    pub cover_art: Option<String>,
    pub starred: Option<String>,
    /// The track's ReplayGain gain, in dB.
    ///
    /// The queue carries the tags so that a shell can decide what to play
    /// without a second lookup — but the **player** does not need them: it
    /// reads the fresh tags from the track row when it opens the track. The
    /// persisted queue leaves them out (see `QueuedTrackDto`), because a
    /// persisted row is a snapshot and a snapshot of a gain is a lie waiting
    /// to be told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_gain: Option<f64>,
    /// The album's ReplayGain gain, in dB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_gain: Option<f64>,
    /// The track's ReplayGain peak.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_peak: Option<f64>,
    /// The album's ReplayGain peak.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_peak: Option<f64>,
}

impl QueuedTrack {
    /// The track's ReplayGain tags.
    ///
    /// The queue carries them so the player can normalise a track without a
    /// second lookup; the *rule* that turns them into a gain is the core's
    /// (`dsp::select_gain`).
    pub fn tags(&self) -> crate::audio::dsp::ReplayGainTags {
        crate::audio::dsp::ReplayGainTags {
            track_gain: self.track_gain,
            album_gain: self.album_gain,
            track_peak: self.track_peak,
            album_peak: self.album_peak,
        }
    }

    /// A track with nothing but its identity — the shape a caller builds when
    /// it has no row to hand.
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            artist: String::new(),
            duration: 0.0,
            cover_art: None,
            starred: None,
            track_gain: None,
            album_gain: None,
            track_peak: None,
            album_peak: None,
        }
    }
}

/// What happens at the end of the queue.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum RepeatMode {
    /// Stop at the end.
    #[default]
    Off,
    /// Start again from the top.
    All,
    /// Play the current track again.
    One,
}

/// What the queue looks like from the outside.
///
/// A shell renders this; it never asks the queue what its rules are.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct QueueSnapshot {
    /// The playing order — shuffled when shuffle is on.
    pub queue: Vec<QueuedTrack>,
    /// Where the cursor is; `None` means nothing is playing.
    pub current_index: Option<usize>,
    /// The track under the cursor.
    pub current_track: Option<QueuedTrack>,
    /// The track that would play next, without moving the cursor.
    ///
    /// A caller that looks ahead — to prefetch, or to crossfade — needs the
    /// same answer the cursor would give, and asking for it must not change
    /// anything. So the queue answers it rather than the shell working it
    /// out from the snapshot, which is how a rule ends up in two places.
    pub peek_next: Option<QueuedTrack>,
    /// Whether the queue plays in a shuffled order.
    pub shuffle: bool,
    /// What happens at the end of the queue.
    pub repeat: RepeatMode,
}

/// What a queue operation did.
///
/// The snapshot is what a shell renders. `moved_to` is the separate answer
/// that a snapshot cannot carry: *did the cursor move, and to what?* A queue
/// at its last track with repeat off has a current track — it is simply that
/// nothing follows it, and a caller asking "what plays next?" needs to be
/// able to tell those apart.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct QueueOutcome {
    /// The queue as it is now.
    pub snapshot: QueueSnapshot,
    /// The track the cursor moved to, when it moved.
    pub moved_to: Option<QueuedTrack>,
}

impl QueueOutcome {
    /// An operation that did not move the cursor.
    pub fn stayed(snapshot: QueueSnapshot) -> Self {
        Self {
            snapshot,
            moved_to: None,
        }
    }
}

/// The queue and the rules over it.
#[derive(Debug, Clone)]
pub struct Queue {
    /// The playing order — shuffled when `shuffle` is on.
    tracks: Vec<QueuedTrack>,
    /// The order the user chose, kept so that turning shuffle off restores it.
    original: Vec<QueuedTrack>,
    /// Where in `tracks` the cursor is; `-1` means "nothing is playing".
    index: usize,
    shuffle: bool,
    repeat: RepeatMode,
    /// The shuffle's randomness. A shell does not need to seed it; a test does.
    rng: u64,
}

impl Default for Queue {
    fn default() -> Self {
        Self::new()
    }
}

impl Queue {
    /// An empty queue.
    pub fn new() -> Self {
        Self::with_seed(seed_from_clock())
    }

    /// An empty queue with a fixed shuffle seed, so a test can be exact.
    pub fn with_seed(seed: u64) -> Self {
        Self {
            tracks: Vec::new(),
            original: Vec::new(),
            index: usize::MAX, // -1, as an index
            shuffle: false,
            repeat: RepeatMode::Off,
            rng: seed | 1,
        }
    }

    /// The playing order.
    pub fn tracks(&self) -> &[QueuedTrack] {
        &self.tracks
    }

    /// What the queue looks like from the outside.
    pub fn snapshot(&self) -> QueueSnapshot {
        QueueSnapshot {
            queue: self.tracks.clone(),
            current_index: self.current_index(),
            current_track: self.current_track().cloned(),
            peek_next: self.peek_next().cloned(),
            shuffle: self.shuffle,
            repeat: self.repeat,
        }
    }

    /// The order the user chose.
    pub fn original(&self) -> &[QueuedTrack] {
        &self.original
    }

    /// The cursor as stored, without the bounds check.
    fn raw_index(&self) -> Option<usize> {
        if self.index == usize::MAX {
            None
        } else {
            Some(self.index)
        }
    }

    /// Where the cursor is; `None` means nothing is playing.
    pub fn current_index(&self) -> Option<usize> {
        if self.index == usize::MAX || self.index >= self.tracks.len() {
            return None;
        }
        Some(self.index)
    }

    /// The track under the cursor.
    pub fn current_track(&self) -> Option<&QueuedTrack> {
        self.current_index().and_then(|i| self.tracks.get(i))
    }

    /// The track that would play next, without moving the cursor.
    ///
    /// The same answer [`Queue::next_track`] would give — repeat-one repeats
    /// the current track, repeat-all wraps — but the cursor does not move, so
    /// a caller can look ahead without changing anything.
    pub fn peek_next(&self) -> Option<&QueuedTrack> {
        if self.tracks.is_empty() {
            return None;
        }
        if self.repeat == RepeatMode::One {
            return self.current_track();
        }
        if let Some(index) = self.current_index() {
            if index < self.tracks.len() - 1 {
                return self.tracks.get(index + 1);
            }
        }
        if self.repeat == RepeatMode::All {
            return self.tracks.first();
        }
        None
    }

    /// Whether the queue plays in a shuffled order.
    pub fn is_shuffled(&self) -> bool {
        self.shuffle
    }

    /// What happens at the end of the queue.
    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    /// Play `track`, with `queue` as the playing order.
    ///
    /// The track that is not in the queue falls back to the first one.
    pub fn play_track(&mut self, track: &QueuedTrack, queue: &[QueuedTrack]) {
        self.original = queue.to_vec();
        self.tracks = if self.shuffle {
            self.shuffled(queue)
        } else {
            queue.to_vec()
        };
        self.index = self
            .tracks
            .iter()
            .position(|candidate| candidate.id == track.id)
            .unwrap_or(0);
        if self.tracks.is_empty() {
            self.index = usize::MAX;
        }
    }

    /// The next track, advancing the cursor, and what the queue looks like
    /// afterwards.
    pub fn advance(&mut self) -> QueueOutcome {
        let moved_to = self.next_track().cloned();
        QueueOutcome {
            snapshot: self.snapshot(),
            moved_to,
        }
    }

    /// The previous track, moving the cursor back, and what the queue looks
    /// like afterwards.
    pub fn retreat(&mut self) -> QueueOutcome {
        let moved_to = self.previous_track().cloned();
        QueueOutcome {
            snapshot: self.snapshot(),
            moved_to,
        }
    }

    /// The next track, advancing the cursor.
    ///
    /// `None` means the queue has ended — unless repeat is on, in which case
    /// the cursor moves and the answer is a track.
    ///
    /// Named `next_track` rather than `next` because the queue is not an
    /// iterator: it has a cursor, a shuffle order and a repeat mode, and
    /// calling `next` on it would promise an iterator it is not.
    pub fn next_track(&mut self) -> Option<&QueuedTrack> {
        if self.tracks.is_empty() {
            return None;
        }
        if self.repeat == RepeatMode::One {
            return self.current_track();
        }
        if let Some(index) = self.current_index() {
            if index < self.tracks.len() - 1 {
                self.index = index + 1;
                return self.current_track();
            }
        }
        if self.repeat == RepeatMode::All {
            self.index = 0;
            return self.current_track();
        }
        None
    }

    /// The previous track, moving the cursor back.
    ///
    /// At the first track there is no previous one, so the current track
    /// answers — which is what a player does when the user reaches back past
    /// the beginning.
    pub fn previous_track(&mut self) -> Option<&QueuedTrack> {
        if self.tracks.is_empty() {
            return None;
        }
        if let Some(index) = self.current_index() {
            if index > 0 {
                self.index = index - 1;
            }
        }
        self.current_track()
    }

    /// Turn shuffle on or off.
    ///
    /// Turning it on keeps the playing track first and shuffles the rest;
    /// turning it off restores the order the user chose.
    pub fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        if self.shuffle {
            let current = self.current_track().cloned();
            let rest: Vec<QueuedTrack> = self
                .original
                .iter()
                .filter(|track| Some(&track.id) != current.as_ref().map(|c| &c.id))
                .cloned()
                .collect();
            let mut shuffled = self.shuffled(&rest);
            self.index = if current.is_some() { 0 } else { usize::MAX };
            if let Some(current) = current {
                shuffled.insert(0, current);
            }
            self.tracks = shuffled;
        } else {
            // The playing track is read *before* the order is restored: it
            // is the track under the cursor in the shuffled queue, and that
            // is the one the cursor must follow back to.
            let current = self.current_track().cloned();
            self.tracks = self.original.clone();
            if let Some(current) = current {
                self.index = self
                    .tracks
                    .iter()
                    .position(|candidate| candidate.id == current.id)
                    .unwrap_or(usize::MAX);
            }
        }
    }

    /// Cycle repeat: off → all → one → off.
    pub fn toggle_repeat(&mut self) {
        self.repeat = match self.repeat {
            RepeatMode::Off => RepeatMode::All,
            RepeatMode::All => RepeatMode::One,
            RepeatMode::One => RepeatMode::Off,
        };
    }

    /// Remove the track at `index`.
    pub fn remove(&mut self, index: usize) {
        if index >= self.tracks.len() {
            return;
        }
        // The cursor is read *before* the removal: taking out the track
        // before the cursor can leave the raw index past the end of a
        // shorter queue, and a bounds-checked read would then report "nothing
        // playing" and skip the adjustment.
        let current = self.raw_index();
        let removed = self.tracks.remove(index);
        self.original.retain(|track| track.id != removed.id);
        if let Some(current) = current {
            if index < current {
                self.index = current - 1;
            } else if index == current && self.index >= self.tracks.len() {
                self.index = self.tracks.len().saturating_sub(1);
            }
        }
    }

    /// Add a track to the end.
    pub fn add(&mut self, track: QueuedTrack) {
        self.tracks.push(track.clone());
        self.original.push(track);
    }

    /// Move the cursor to `index`, and report what the queue looks like
    /// afterwards.
    pub fn jump(&mut self, index: usize) -> QueueOutcome {
        let moved_to = self.jump_to(index).cloned();
        QueueOutcome {
            snapshot: self.snapshot(),
            moved_to,
        }
    }

    /// Move the cursor to `index`.
    pub fn jump_to(&mut self, index: usize) -> Option<&QueuedTrack> {
        if index >= self.tracks.len() {
            return None;
        }
        self.index = index;
        self.current_track()
    }

    /// Empty the queue.
    pub fn clear(&mut self) {
        self.tracks.clear();
        self.original.clear();
        self.index = usize::MAX;
    }

    /// Adopt a persisted queue.
    ///
    /// The unshuffled order is seeded from the same tracks, so turning
    /// shuffle off cannot wipe it.
    pub fn restore(
        &mut self,
        tracks: Vec<QueuedTrack>,
        index: usize,
        shuffle: bool,
        repeat: RepeatMode,
    ) {
        self.tracks = tracks.clone();
        self.original = tracks;
        self.index = if self.tracks.is_empty() {
            usize::MAX
        } else {
            index.min(self.tracks.len() - 1)
        };
        self.shuffle = shuffle;
        self.repeat = repeat;
    }

    /// Move a track from one place in the queue to another.
    ///
    /// A manual move *is* the order the user chose, so the unshuffled order
    /// follows it.
    pub fn move_track(&mut self, from: usize, to: usize) {
        if from == to || from >= self.tracks.len() || to >= self.tracks.len() {
            return;
        }
        let track = self.tracks.remove(from);
        self.tracks.insert(to, track);
        if let Some(current) = self.current_index() {
            if current == from {
                self.index = to;
            } else if from < current && to >= current {
                self.index = current - 1;
            } else if from > current && to <= current {
                self.index = current + 1;
            }
        }
        self.original = self.tracks.clone();
    }

    /// A shuffled copy — Fisher-Yates, walking backwards.
    fn shuffled(&mut self, tracks: &[QueuedTrack]) -> Vec<QueuedTrack> {
        let mut shuffled = tracks.to_vec();
        for i in (1..shuffled.len()).rev() {
            let j = (self.next_random() % (i as u64 + 1)) as usize;
            shuffled.swap(i, j);
        }
        shuffled
    }

    /// xorshift64 — the shuffle does not need a cryptographic source, and a
    /// dependency would cost more than the entropy is worth.
    fn next_random(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }
}

fn seed_from_clock() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9e37_79b9_7f4a_7c15)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db::{in_memory_db, migrate_strip_queue_urls, SCHEMA};

    fn track(id: &str) -> QueuedTrack {
        QueuedTrack {
            title: format!("Track {id}"),
            artist: "Artist".into(),
            duration: 180.0,
            ..QueuedTrack::new(id, format!("Track {id}"))
        }
    }

    fn ids(tracks: &[QueuedTrack]) -> Vec<&str> {
        tracks.iter().map(|t| t.id.as_str()).collect()
    }

    /// The TypeScript suite, case for case.
    #[test]
    fn play_track_sets_the_queue_and_finds_the_track() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2"), track("3")];
        queue.play_track(&track("2"), &tracks);
        assert_eq!(queue.tracks().len(), 3);
        assert_eq!(queue.current_track().unwrap().id, "2");
    }

    #[test]
    fn play_track_falls_back_to_the_first_track_when_the_track_is_not_in_the_queue() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2")];
        queue.play_track(&track("99"), &tracks);
        assert_eq!(queue.current_index(), Some(0));
    }

    #[test]
    fn play_track_handles_an_empty_queue() {
        let mut queue = Queue::with_seed(7);
        queue.play_track(&track("1"), &[]);
        assert_eq!(queue.current_index(), None);
        assert!(queue.current_track().is_none());
    }

    #[test]
    fn next_returns_the_next_track() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2"), track("3")];
        queue.play_track(&track("1"), &tracks);
        assert_eq!(queue.next_track().unwrap().id, "2");
    }

    #[test]
    fn next_returns_nothing_at_the_end_of_the_queue() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2")];
        queue.play_track(&track("2"), &tracks);
        assert!(queue.next_track().is_none());
    }

    #[test]
    fn next_returns_nothing_on_an_empty_queue() {
        let mut queue = Queue::with_seed(7);
        assert!(queue.next_track().is_none());
    }

    #[test]
    fn next_wraps_around_with_repeat_all() {
        let mut queue = Queue::with_seed(7);
        queue.toggle_repeat();
        let tracks = vec![track("1"), track("2")];
        queue.play_track(&track("2"), &tracks);
        assert_eq!(queue.next_track().unwrap().id, "1");
    }

    #[test]
    fn next_returns_the_same_track_with_repeat_one() {
        let mut queue = Queue::with_seed(7);
        queue.toggle_repeat();
        queue.toggle_repeat();
        let tracks = vec![track("1"), track("2")];
        queue.play_track(&track("1"), &tracks);
        assert_eq!(queue.next_track().unwrap().id, "1");
    }

    #[test]
    fn previous_returns_the_previous_track() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2"), track("3")];
        queue.play_track(&track("2"), &tracks);
        assert_eq!(queue.previous_track().unwrap().id, "1");
    }

    #[test]
    fn previous_returns_the_current_track_at_the_start() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2")];
        queue.play_track(&track("1"), &tracks);
        assert_eq!(queue.previous_track().unwrap().id, "1");
    }

    #[test]
    fn previous_returns_nothing_on_an_empty_queue() {
        let mut queue = Queue::with_seed(7);
        assert!(queue.previous_track().is_none());
    }

    #[test]
    fn shuffle_keeps_the_playing_track_first() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2"), track("3"), track("4")];
        queue.play_track(&track("2"), &tracks);
        queue.toggle_shuffle();
        assert!(queue.is_shuffled());
        assert_eq!(queue.tracks()[0].id, "2");
        assert_eq!(queue.current_index(), Some(0));
    }

    #[test]
    fn shuffle_off_restores_the_original_order() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2"), track("3")];
        queue.play_track(&track("1"), &tracks);
        queue.toggle_shuffle();
        queue.toggle_shuffle();
        assert!(!queue.is_shuffled());
        assert_eq!(ids(queue.tracks()), vec!["1", "2", "3"]);
    }

    #[test]
    fn the_playing_track_survives_a_shuffle_toggle_cycle() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2"), track("3")];
        queue.play_track(&track("2"), &tracks);
        queue.toggle_shuffle();
        queue.toggle_shuffle();
        assert_eq!(queue.current_track().unwrap().id, "2");
    }

    #[test]
    fn repeat_cycles_off_all_one_off() {
        let mut queue = Queue::with_seed(7);
        assert_eq!(queue.repeat(), RepeatMode::Off);
        queue.toggle_repeat();
        assert_eq!(queue.repeat(), RepeatMode::All);
        queue.toggle_repeat();
        assert_eq!(queue.repeat(), RepeatMode::One);
        queue.toggle_repeat();
        assert_eq!(queue.repeat(), RepeatMode::Off);
    }

    #[test]
    fn remove_takes_a_track_out_by_index() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2"), track("3")];
        queue.play_track(&track("1"), &tracks);
        queue.remove(1);
        assert_eq!(queue.tracks().len(), 2);
        assert_eq!(ids(queue.tracks()), vec!["1", "3"]);
    }

    #[test]
    fn remove_before_the_playing_track_moves_the_cursor_back() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2"), track("3")];
        queue.play_track(&track("3"), &tracks);
        queue.remove(0);
        assert_eq!(queue.current_index(), Some(1));
    }

    #[test]
    fn remove_out_of_bounds_does_nothing() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1")];
        queue.play_track(&track("1"), &tracks);
        queue.remove(5);
        assert_eq!(queue.tracks().len(), 1);
    }

    #[test]
    fn move_takes_a_track_forward() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2"), track("3")];
        queue.play_track(&track("1"), &tracks);
        queue.move_track(0, 2);
        assert_eq!(ids(queue.tracks()), vec!["2", "3", "1"]);
    }

    #[test]
    fn move_takes_a_track_backward() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2"), track("3")];
        queue.play_track(&track("1"), &tracks);
        queue.move_track(2, 0);
        assert_eq!(ids(queue.tracks()), vec!["3", "1", "2"]);
    }

    #[test]
    fn moving_a_track_onto_itself_does_nothing() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2"), track("3")];
        queue.play_track(&track("1"), &tracks);
        queue.move_track(1, 1);
        assert_eq!(ids(queue.tracks()), vec!["1", "2", "3"]);
    }

    #[test]
    fn moving_out_of_bounds_does_nothing() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2")];
        queue.play_track(&track("1"), &tracks);
        queue.move_track(0, 5);
        queue.move_track(5, 0);
        assert_eq!(ids(queue.tracks()), vec!["1", "2"]);
    }

    #[test]
    fn moving_the_playing_track_moves_the_cursor_with_it() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2"), track("3")];
        queue.play_track(&track("2"), &tracks);
        queue.move_track(1, 0);
        assert_eq!(queue.current_index(), Some(0));
        assert_eq!(queue.current_track().unwrap().id, "2");
    }

    #[test]
    fn moving_a_track_from_before_the_cursor_to_after_it_moves_the_cursor_back() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2"), track("3"), track("4")];
        queue.play_track(&track("3"), &tracks);
        queue.move_track(0, 2);
        assert_eq!(queue.current_index(), Some(1));
        assert_eq!(queue.current_track().unwrap().id, "3");
    }

    #[test]
    fn moving_a_track_from_after_the_cursor_to_before_it_moves_the_cursor_forward() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2"), track("3"), track("4")];
        queue.play_track(&track("1"), &tracks);
        queue.move_track(3, 0);
        assert_eq!(queue.current_index(), Some(1));
        assert_eq!(queue.current_track().unwrap().id, "1");
    }

    #[test]
    fn the_current_track_is_nothing_when_the_queue_is_empty() {
        let queue = Queue::with_seed(7);
        assert!(queue.current_track().is_none());
    }

    #[test]
    fn add_puts_a_track_at_the_end() {
        let mut queue = Queue::with_seed(7);
        queue.add(track("1"));
        queue.add(track("2"));
        assert_eq!(ids(queue.tracks()), vec!["1", "2"]);
        assert_eq!(ids(queue.original()), vec!["1", "2"]);
    }

    #[test]
    fn clear_empties_the_queue() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2")];
        queue.play_track(&track("1"), &tracks);
        queue.clear();
        assert!(queue.tracks().is_empty());
        assert!(queue.current_track().is_none());
    }

    #[test]
    fn restore_adopts_a_persisted_queue_and_clamps_the_cursor() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2"), track("3")];
        queue.restore(tracks.clone(), 99, false, RepeatMode::All);
        assert_eq!(queue.tracks().len(), 3);
        assert_eq!(queue.current_index(), Some(2));
        assert_eq!(queue.repeat(), RepeatMode::All);
        // The unshuffled order is seeded too, so turning shuffle off cannot
        // wipe the queue.
        assert_eq!(ids(queue.original()), vec!["1", "2", "3"]);
    }

    #[test]
    fn restore_into_an_empty_queue_leaves_nothing_playing() {
        let mut queue = Queue::with_seed(7);
        queue.restore(Vec::new(), 3, false, RepeatMode::Off);
        assert!(queue.current_track().is_none());
    }

    #[test]
    fn the_snapshot_reports_the_cursor_and_the_track() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2"), track("3")];
        queue.play_track(&track("2"), &tracks);
        let snapshot = queue.snapshot();
        assert_eq!(snapshot.queue.len(), 3);
        assert_eq!(snapshot.current_index, Some(1));
        assert_eq!(
            snapshot.current_track.as_ref().map(|t| t.id.as_str()),
            Some("2")
        );
        assert!(!snapshot.shuffle);
        assert_eq!(snapshot.repeat, RepeatMode::Off);
    }

    #[test]
    fn the_peek_answers_what_would_play_next_without_moving() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2"), track("3")];
        queue.play_track(&track("1"), &tracks);

        assert_eq!(queue.peek_next().map(|t| t.id.as_str()), Some("2"));
        // Looking ahead does not move the cursor.
        assert_eq!(queue.current_index(), Some(0));

        // At the end of the queue, nothing follows unless repeat says so.
        queue.play_track(&track("3"), &tracks);
        assert!(queue.peek_next().is_none());
        queue.toggle_repeat();
        assert_eq!(queue.peek_next().map(|t| t.id.as_str()), Some("1"));
    }

    #[test]
    fn the_peek_repeats_the_current_track_when_repeat_is_one() {
        let mut queue = Queue::with_seed(7);
        let tracks = vec![track("1"), track("2")];
        queue.play_track(&track("1"), &tracks);
        queue.toggle_repeat();
        queue.toggle_repeat();
        assert_eq!(queue.repeat(), RepeatMode::One);
        assert_eq!(queue.peek_next().map(|t| t.id.as_str()), Some("1"));
    }

    #[test]
    fn the_snapshot_of_an_empty_queue_has_no_cursor() {
        let queue = Queue::with_seed(7);
        let snapshot = queue.snapshot();
        assert!(snapshot.queue.is_empty());
        assert_eq!(snapshot.current_index, None);
        assert!(snapshot.current_track.is_none());
    }

    /// The snapshot is what a shell renders, and it crosses a wire.
    #[test]
    fn the_snapshot_survives_the_wire() {
        let mut queue = Queue::with_seed(7);
        let mut playing = track("1");
        playing.track_gain = Some(-6.0206);
        playing.album_peak = Some(0.8);
        let tracks = vec![playing.clone(), track("2")];
        queue.play_track(&playing, &tracks);
        queue.toggle_repeat();

        let json = serde_json::to_string(&queue.snapshot()).expect("the snapshot serialises");
        let back: QueueSnapshot = serde_json::from_str(&json).expect("the snapshot parses");
        assert_eq!(back, queue.snapshot());
        assert_eq!(back.repeat, RepeatMode::All);
        assert_eq!(
            back.current_track.as_ref().and_then(|t| t.track_gain),
            Some(-6.0206)
        );
    }

    #[test]
    fn a_shuffled_queue_still_holds_every_track() {
        let mut queue = Queue::with_seed(99);
        let tracks: Vec<QueuedTrack> = (0..12).map(|i| track(&i.to_string())).collect();
        queue.play_track(&track("0"), &tracks);
        queue.toggle_shuffle();
        assert_eq!(queue.tracks().len(), tracks.len());
        let mut sorted: Vec<&str> = ids(queue.tracks());
        sorted.sort();
        let mut expected: Vec<&str> = ids(&tracks);
        expected.sort();
        assert_eq!(sorted, expected);
    }

    #[test]
    fn persistence_round_trips_queue_state() {
        let conn = crate::db::in_memory_db();
        let tracks = vec![crate::db::QueuedTrackDto {
            id: "t1".into(),
            title: "A".into(),
            artist: "X".into(),
            duration: 180.0,
            cover_art: None,
            starred: None,
        }];
        let json = serde_json::to_string(&tracks).unwrap();
        save_queue_state(&conn, "srv-a", &json, 1, true, "all").unwrap();
        let loaded = load_queue_state(&conn, "srv-a").unwrap().unwrap();
        assert_eq!(loaded.index, 1);
        assert!(loaded.shuffle);
        assert_eq!(loaded.repeat_mode, "all");
        assert_eq!(loaded.tracks.len(), 1);
        assert_eq!(load_queue_track_json(&conn, "srv-a").unwrap(), Some(json));
    }
    #[test]
    fn save_and_load_queue_state() {
        let conn = in_memory_db();
        let tracks = vec![
            QueuedTrackDto {
                id: "t1".into(),
                title: "Song A".into(),
                artist: "Artist A".into(),
                duration: 180.0,
                cover_art: None,
                starred: None,
            },
            QueuedTrackDto {
                id: "t2".into(),
                title: "Song B".into(),
                artist: "Artist B".into(),
                duration: 240.0,
                cover_art: Some("art.jpg".into()),
                starred: Some("2024-01-01".into()),
            },
        ];
        let json = serde_json::to_string(&tracks).unwrap();

        save_queue_state(&conn, "", &json, 1, true, "all").unwrap();
        let loaded = load_queue_state(&conn, "").unwrap().unwrap();

        assert_eq!(loaded.index, 1);
        assert!(loaded.shuffle);
        assert_eq!(loaded.repeat_mode, "all");
        assert_eq!(loaded.tracks.len(), 2);
        assert_eq!(loaded.tracks[0].id, "t1");
        assert_eq!(loaded.tracks[1].id, "t2");
        // P0: persisted JSON must never contain stream URLs / tokens
        let raw: String = conn
            .query_row(
                "SELECT track_json FROM queue_state WHERE server_id = ''",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            !raw.contains("http"),
            "queue_state must not store URLs: {raw}"
        );
        assert!(
            !raw.contains("\"url\""),
            "queue_state must not store url field: {raw}"
        );
    }

    #[test]
    fn load_returns_none_when_empty() {
        let conn = in_memory_db();
        let result = load_queue_state(&conn, "").unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn save_upserts_single_row() {
        let conn = in_memory_db();
        let tracks_json = r#"[{"id":"t1","title":"T","artist":"A","duration":1.0,"cover_art":null,"starred":null}]"#;

        save_queue_state(&conn, "", tracks_json, 0, false, "off").unwrap();
        let new_json = r#"[{"id":"t2","title":"T","artist":"A","duration":1.0,"cover_art":null,"starred":null}]"#;
        save_queue_state(&conn, "", new_json, 2, true, "one").unwrap();

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM queue_state", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);

        let loaded = load_queue_state(&conn, "").unwrap().unwrap();
        assert_eq!(loaded.index, 2);
        assert!(loaded.shuffle);
        assert_eq!(loaded.repeat_mode, "one");
        assert_eq!(loaded.tracks[0].id, "t2");
    }

    #[test]
    fn malformed_json_returns_error() {
        let conn = in_memory_db();
        save_queue_state(&conn, "", "{invalid json", 0, false, "off").unwrap();
        let result = load_queue_state(&conn, "");
        assert!(result.is_err());
    }

    fn in_memory_db_with_tracks() -> rusqlite::Connection {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO tracks (id, title, duration) VALUES ('t1', 'Song A', 180)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tracks (id, title, duration) VALUES ('t3', 'Song C', 200)",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn prune_keeps_valid_tracks() {
        let conn = in_memory_db_with_tracks();
        let json = r#"[{"id":"t1","title":"A","artist":"X","duration":1.0,"cover_art":null,"starred":null}]"#;
        let result = prune_stale_tracks(&conn, "", json).unwrap();
        let parsed: Vec<QueuedTrackDto> = serde_json::from_str(&result).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "t1");
    }

    #[test]
    fn prune_removes_stale_tracks() {
        let conn = in_memory_db_with_tracks();
        let json = r#"[{"id":"t1","title":"A","artist":"X","duration":1.0,"cover_art":null,"starred":null},{"id":"t2","title":"B","artist":"Y","duration":2.0,"cover_art":null,"starred":null},{"id":"t3","title":"C","artist":"Z","duration":3.0,"cover_art":null,"starred":null}]"#;
        let result = prune_stale_tracks(&conn, "", json).unwrap();
        let parsed: Vec<QueuedTrackDto> = serde_json::from_str(&result).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].id, "t1");
        assert_eq!(parsed[1].id, "t3");
    }

    #[test]
    fn prune_empty_queue_returns_empty_array() {
        let conn = in_memory_db_with_tracks();
        let result = prune_stale_tracks(&conn, "", "[]").unwrap();
        assert_eq!(result, "[]");
    }

    #[test]
    fn prune_all_stale_returns_empty_array() {
        let conn = in_memory_db_with_tracks();
        let json = r#"[{"id":"t99","title":"X","artist":"Y","duration":1.0,"cover_art":null,"starred":null}]"#;
        let result = prune_stale_tracks(&conn, "", json).unwrap();
        assert_eq!(result, "[]");
    }

    #[test]
    fn prune_malformed_json_returns_error() {
        let conn = in_memory_db_with_tracks();
        let result = prune_stale_tracks(&conn, "", "{bad json");
        assert!(result.is_err());
    }

    #[test]
    fn queue_state_vectors_deserialize_and_round_trip() {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let vectors_path = manifest.join("../../test-vectors/queue-state.json");
        let raw = std::fs::read_to_string(&vectors_path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", vectors_path.display()));
        let vectors: Vec<serde_json::Value> = serde_json::from_str(&raw).unwrap();

        for (i, v) in vectors.iter().enumerate() {
            let tracks_value = &v["tracks"];
            let json_str = serde_json::to_string(tracks_value).unwrap();

            // Must deserialize without error
            let tracks: Vec<QueuedTrackDto> = serde_json::from_str(&json_str).unwrap_or_else(|e| {
                panic!(
                    "vector {} ({}) failed to deserialize: {e}",
                    i, v["description"]
                )
            });

            // Round-trip: serialize back and re-deserialize
            let re_serialized = serde_json::to_string(&tracks).unwrap();
            // P0: re-serialized queue must never reintroduce stream URL fields
            // (cover_art may legitimately be https — that is not a stream URL).
            assert!(
                !re_serialized.contains("\"url\"") && !re_serialized.contains("/rest/stream"),
                "vector {i} re-serialized with stream URL: {re_serialized}"
            );
            let round_tripped: Vec<QueuedTrackDto> = serde_json::from_str(&re_serialized).unwrap();

            assert_eq!(
                tracks.len(),
                round_tripped.len(),
                "vector {} ({}) length mismatch",
                i,
                v["description"]
            );

            for (j, (orig, rt)) in tracks.iter().zip(round_tripped.iter()).enumerate() {
                assert_eq!(orig.id, rt.id, "vector {i} track {j}: id mismatch");
                assert_eq!(orig.title, rt.title, "vector {i} track {j}: title mismatch");
                assert_eq!(
                    orig.artist, rt.artist,
                    "vector {i} track {j}: artist mismatch"
                );
                assert_eq!(
                    orig.duration, rt.duration,
                    "vector {i} track {j}: duration mismatch"
                );
                assert_eq!(
                    orig.cover_art, rt.cover_art,
                    "vector {i} track {j}: cover_art mismatch"
                );
                assert_eq!(
                    orig.starred, rt.starred,
                    "vector {i} track {j}: starred mismatch"
                );
            }
        }
    }

    #[test]
    fn migrate_strips_legacy_credential_urls() {
        let conn = in_memory_db();
        // Pre-fix row with full Subsonic auth query params (u/t/s)
        let legacy = r#"[{
            "id": "t1",
            "url": "https://music.example.com/rest/stream?id=t1&u=admin&t=deadbeef&s=salt123&v=1.16.1&c=resonance&f=json",
            "title": "Paranoid Android",
            "artist": "Radiohead",
            "duration": 382.0,
            "cover_art": null,
            "starred": null
        }]"#;
        save_queue_state(&conn, "", legacy, 0, false, "off").unwrap();

        migrate_strip_queue_urls(&conn).unwrap();

        let raw: String = conn
            .query_row(
                "SELECT track_json FROM queue_state WHERE server_id = ''",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(!raw.contains("deadbeef"), "token must be gone: {raw}");
        assert!(!raw.contains("\"url\""), "url field must be gone: {raw}");
        assert!(!raw.contains("http"), "URL must be gone: {raw}");
        assert!(
            raw.contains("Paranoid Android"),
            "metadata must remain: {raw}"
        );

        let loaded = load_queue_state(&conn, "").unwrap().unwrap();
        assert_eq!(loaded.tracks[0].id, "t1");
        assert_eq!(loaded.tracks[0].title, "Paranoid Android");
    }

    #[test]
    fn migrate_empty_db_is_noop() {
        let conn = in_memory_db();
        migrate_strip_queue_urls(&conn).unwrap();
    }

    #[test]
    fn dto_serialize_never_contains_url_or_auth_params() {
        let dto = QueuedTrackDto {
            id: "t1".into(),
            title: "Song".into(),
            artist: "Artist".into(),
            duration: 1.0,
            cover_art: None,
            starred: None,
        };
        let json = serde_json::to_string(&dto).unwrap();
        assert!(!json.contains("url"), "{json}");
        assert!(!json.contains("\"u\""), "{json}");
        assert!(!json.contains("\"t\""), "{json}");
        assert!(!json.contains("\"s\""), "{json}");
        assert!(!json.contains("http"), "{json}");
    }

    #[test]
    fn queue_state_scoped_per_server() {
        let conn = in_memory_db();
        save_queue_state(&conn, "srv-a", "[]", 0, false, "off").unwrap();
        // Another server must not see srv-a's queue
        assert!(load_queue_state(&conn, "srv-b").unwrap().is_none());
        // Owner does
        let loaded = load_queue_state(&conn, "srv-a").unwrap().unwrap();
        assert_eq!(loaded.index, 0);
    }

    /// Ticket 03: saving server B's queue must leave server A's row untouched,
    /// and restoring A must return exactly what A saved (previously the single
    /// `id = 1` row meant B's save overwrote A's).
    #[test]
    fn cross_server_saves_do_not_overwrite_each_other() {
        let conn = in_memory_db();
        let a_json = r#"[{"id":"a1","title":"A1","artist":"X","duration":1.0,"cover_art":null,"starred":null},{"id":"a2","title":"A2","artist":"X","duration":2.0,"cover_art":null,"starred":null}]"#;
        let b_json = r#"[{"id":"b1","title":"B1","artist":"Y","duration":3.0,"cover_art":null,"starred":null}]"#;

        save_queue_state(&conn, "srv-a", a_json, 1, true, "all").unwrap();
        save_queue_state(&conn, "srv-b", b_json, 0, false, "one").unwrap();

        // Restore A == what A saved (not B's queue).
        let a = load_queue_state(&conn, "srv-a").unwrap().unwrap();
        assert_eq!(a.tracks.len(), 2);
        assert_eq!(a.tracks[0].id, "a1");
        assert_eq!(a.tracks[1].id, "a2");
        assert_eq!(a.index, 1);
        assert!(a.shuffle);
        assert_eq!(a.repeat_mode, "all");

        // Restore B == what B saved.
        let b = load_queue_state(&conn, "srv-b").unwrap().unwrap();
        assert_eq!(b.tracks.len(), 1);
        assert_eq!(b.tracks[0].id, "b1");
        assert_eq!(b.index, 0);
        assert!(!b.shuffle);
        assert_eq!(b.repeat_mode, "one");

        // Saving B again must not disturb A either.
        save_queue_state(&conn, "srv-b", "[]", 5, true, "off").unwrap();
        let a = load_queue_state(&conn, "srv-a").unwrap().unwrap();
        assert_eq!(a.tracks.len(), 2);
        assert_eq!(a.index, 1);

        // One row per server — no shared global row remains.
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM queue_state", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 2);
    }

    /// Restore reads only the active server's row: switching servers switches
    /// the queue, and switching back returns the original.
    #[test]
    fn restore_reads_only_the_active_server() {
        let conn = in_memory_db();
        save_queue_state(&conn, "srv-a", r#"[{"id":"a1","title":"A","artist":"X","duration":1.0,"cover_art":null,"starred":null}]"#, 0, false, "off").unwrap();
        save_queue_state(&conn, "srv-b", r#"[{"id":"b1","title":"B","artist":"Y","duration":1.0,"cover_art":null,"starred":null}]"#, 0, false, "off").unwrap();

        // Active server = A.
        let active = "srv-a";
        let restored = load_queue_state(&conn, active).unwrap().unwrap();
        assert_eq!(restored.tracks[0].id, "a1");

        // Switch to B: only B's queue is visible.
        let active = "srv-b";
        let restored = load_queue_state(&conn, active).unwrap().unwrap();
        assert_eq!(restored.tracks[0].id, "b1");

        // Switch back to A: original intact.
        let active = "srv-a";
        let restored = load_queue_state(&conn, active).unwrap().unwrap();
        assert_eq!(restored.tracks[0].id, "a1");
    }

    /// Legacy pre-multi-server rows (`server_id = ''`) are readable as a
    /// fallback by an active server that has no row of its own, but a row the
    /// server saved itself always wins over the fallback.
    #[test]
    fn legacy_unscoped_row_is_read_fallback_only() {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO queue_state (server_id, track_json, queue_index, shuffle, repeat_mode, updated_at)
             VALUES ('', '[{\"id\":\"old\",\"title\":\"Old\",\"artist\":\"X\",\"duration\":1.0,\"cover_art\":null,\"starred\":null}]', 4, 0, 'one', 'now')",
            [],
        )
        .unwrap();

        // No row for srv-a yet → legacy '' row is the fallback.
        let loaded = load_queue_state(&conn, "srv-a").unwrap().unwrap();
        assert_eq!(loaded.tracks[0].id, "old");
        assert_eq!(loaded.index, 4);
        assert_eq!(loaded.repeat_mode, "one");

        // Once srv-a saves its own queue, its row wins over the fallback.
        save_queue_state(&conn, "srv-a", "[]", 0, false, "off").unwrap();
        let loaded = load_queue_state(&conn, "srv-a").unwrap().unwrap();
        assert!(loaded.tracks.is_empty());
        assert_eq!(loaded.index, 0);
    }

    /// Ticket 03 evidence: the per-server lookup must ride the PRIMARY KEY,
    /// not a table scan (EXPLAIN QUERY PLAN output asserted).
    #[test]
    fn queue_state_lookup_by_server_id_uses_primary_key() {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO queue_state (server_id, track_json, queue_index, updated_at)
             VALUES ('srv-a', '[]', 0, 'now')",
            [],
        )
        .unwrap();

        let mut stmt = conn
            .prepare(
                "EXPLAIN QUERY PLAN
                 SELECT track_json, queue_index, shuffle, repeat_mode
                 FROM queue_state WHERE server_id = ?1",
            )
            .unwrap();
        let plan: Vec<String> = stmt
            .query_map(["srv-a"], |row| row.get::<_, String>(3))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();

        // sqlite_autoindex_queue_state_1 is the implicit index backing
        // PRIMARY KEY (server_id); a SCAN would mean the PK is not used.
        assert!(
            plan.iter().any(|p| p.contains(
                "SEARCH queue_state USING INDEX sqlite_autoindex_queue_state_1 (server_id=?)"
            )),
            "queue_state server_id lookup must use the PK index, plan: {plan:?}"
        );
        assert!(
            !plan.iter().any(|p| p.contains("SCAN")),
            "queue_state server_id lookup must not scan, plan: {plan:?}"
        );
    }

    /// Ticket 13 AC: a queue READ succeeds on a separate reader connection
    /// while a write transaction is open (uncommitted) on the writer — the
    /// exact shape of a restore racing a sync/autosave write. The uncommitted
    /// write stays invisible (read committed).
    #[test]
    fn queue_read_succeeds_while_write_txn_held_on_other_connection() {
        let dir = std::env::temp_dir().join(format!("resonance_q13_raw_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("q.sqlite");

        let writer = rusqlite::Connection::open(&path).unwrap();
        writer
            .execute_batch(
                "PRAGMA foreign_keys = ON;
                 PRAGMA secure_delete = ON;
                 PRAGMA journal_mode = WAL;",
            )
            .unwrap();
        writer.execute_batch(SCHEMA).unwrap();
        let tracks = vec![QueuedTrackDto {
            id: "t1".into(),
            title: "Song A".into(),
            artist: "Artist A".into(),
            duration: 180.0,
            cover_art: None,
            starred: None,
        }];
        let json = serde_json::to_string(&tracks).unwrap();
        save_queue_state(&writer, "srv-a", &json, 0, false, "off").unwrap();

        // Hold an OPEN write transaction (uncommitted) on the writer.
        writer.execute_batch("BEGIN IMMEDIATE").unwrap();
        writer
            .execute(
                "INSERT INTO queue_state (server_id, track_json, queue_index, updated_at)
                 VALUES ('srv-b', '[]', 7, 'now')",
                [],
            )
            .unwrap();

        // The reader must not block on that writer transaction…
        let reader = rusqlite::Connection::open_with_flags(
            &path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
        )
        .unwrap();
        // …and must see the last committed state.
        let loaded = load_queue_state(&reader, "srv-a").unwrap().unwrap();
        assert_eq!(loaded.tracks.len(), 1);
        assert_eq!(loaded.tracks[0].id, "t1");
        // The uncommitted write is invisible.
        assert!(load_queue_state(&reader, "srv-b").unwrap().is_none());

        writer.execute_batch("COMMIT").unwrap();
        drop(reader);
        drop(writer);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
