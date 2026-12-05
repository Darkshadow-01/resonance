//! The player: what is playing, and what plays next.
//!
//! The engine is the core's, the queue is the core's, and the rule that
//! moves from one track to the next is the core's. A shell asks the player to
//! play an album or a track and then *reads* the state; it never decides
//! what plays next, and it never keeps a queue of its own.
//!
//! # Why this is in the core and not in a shell
//!
//! The webview had its own player — 1,680 lines of Svelte — and the queue
//! rules lived beside it in another file. Both were behaviour, both were in
//! the view layer, and both were in the files a rewrite would have deleted.
//! A rule that lives in two places is a rule that drifts; this is the rule
//! that lives in one.
//!
//! # Blocking
//!
//! Loading a track fetches bytes over the network, so [`Player::play_album`]
//! and [`Player::play_next`] block until the track is open. A shell with a
//! user interface must therefore call them **off** the interface thread —
//! the state is behind a lock precisely so that a worker thread can change
//! it while the interface reads it.
//!
//! # What the player does not do
//!
//! It does not push. A shell polls [`Player::snapshot`] when it wants to know
//! what is happening; nothing is delivered to it. The event that will carry
//! this — `PlaybackNotice` — is deferred to slice 3a-4, and until then the
//! pull is the whole contract.

use std::sync::{Arc, Mutex, RwLock};

use crate::audio::decode::DecodeError;
use crate::audio::dsp::{ReplayGainMode, ReplayGainSettings};
use crate::audio::engine::TrackInfo;
use crate::audio::engine::{Engine, EngineState};
use crate::core::Core;
use crate::error::{AppError, AppResult};
use crate::playback_error::{
    classify_engine_error, PlaybackAction, PlaybackCause, PlaybackContext,
};
use crate::queue::{Queue, QueuedTrack, RepeatMode};
use crate::subsonic_client::AuthConfig;
use crate::track::TrackHandle;

/// What the player is doing, right now.
///
/// Cheap to take, because a shell takes it every frame.
#[derive(Debug, Clone, Default)]
pub struct PlayerSnapshot {
    /// The track under the cursor.
    pub now_playing: Option<QueuedTrack>,
    /// How far into it the listener is, in seconds.
    pub position: f64,
    /// How long it is, when the container says.
    pub duration: Option<f64>,
    /// Whether audio is being produced.
    pub playing: bool,
    /// The queue, in playing order.
    pub queue: Vec<QueuedTrack>,
    /// Whether the queue is shuffled.
    pub shuffled: bool,
    /// What happens at the end of the queue.
    pub repeat: RepeatMode,
    /// The ReplayGain the current track was opened with, in dB.
    ///
    /// `None` when the track was opened without one — no tags, or the mode
    /// is off. A shell shows this as "ReplayGain −6.0 dB", which is the
    /// honest number: the gain that was actually applied, after clip
    /// prevention pulled it back.
    pub gain_db: Option<f32>,
    /// Why the last failure happened, if one did.
    pub cause: Option<PlaybackCause>,
    /// What the listener is told about it — the **fixed** copy for the cause,
    /// never the failure's own text, which a server may control.
    pub error: Option<String>,
}

/// The state behind the lock.
#[derive(Default)]
struct Inner {
    queue: Queue,
    now_playing: Option<QueuedTrack>,
    position: f64,
    duration: Option<f64>,
    playing: bool,
    gain_db: Option<f32>,
    cause: Option<PlaybackCause>,
    error: Option<String>,
}

/// The player.
pub struct Player {
    core: Arc<Core>,
    engine: Arc<Engine>,
    /// Which ReplayGain tags to normalise with.
    ///
    /// The *preference* is the listener's, so it lives here and the shell
    /// sets it; the *rule* that turns the tags into a gain is the core's.
    replay_gain_mode: RwLock<ReplayGainMode>,
    inner: Mutex<Inner>,
}

impl Player {
    /// A player over a core and an engine.
    ///
    /// The shell owns the engine — it is the shell that knows the runtime and
    /// the output device — and hands it over here.
    pub fn new(core: Arc<Core>, engine: Arc<Engine>) -> Self {
        Self {
            core,
            engine,
            replay_gain_mode: RwLock::new(ReplayGainMode::default()),
            inner: Mutex::new(Inner::default()),
        }
    }

    /// Which ReplayGain tags to normalise with.
    pub fn replay_gain_mode(&self) -> ReplayGainMode {
        *self
            .replay_gain_mode
            .read()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// Choose which ReplayGain tags to normalise with.
    ///
    /// The mode takes effect on the next track: a track already playing keeps
    /// the gain it was opened with, because changing the gain under a playing
    /// track would be a click.
    pub fn set_replay_gain_mode(&self, mode: ReplayGainMode) {
        if let Ok(mut guard) = self.replay_gain_mode.write() {
            *guard = mode;
        }
    }

    /// The engine underneath, for a shell that wants to seek or set the gain.
    pub fn engine(&self) -> &Arc<Engine> {
        &self.engine
    }

    /// The core underneath.
    pub fn core(&self) -> &Arc<Core> {
        &self.core
    }

    /// What is happening right now.
    pub fn snapshot(&self) -> PlayerSnapshot {
        let inner = self.lock();
        PlayerSnapshot {
            now_playing: inner.now_playing.clone(),
            position: inner.position,
            duration: inner.duration,
            playing: inner.playing,
            queue: inner.queue.tracks().to_vec(),
            shuffled: inner.queue.is_shuffled(),
            repeat: inner.queue.repeat(),
            gain_db: inner.gain_db,
            cause: inner.cause,
            error: inner.error.clone(),
        }
    }

    /// Read the engine's state into the snapshot.
    ///
    /// A shell calls this every frame; it is a handful of atomic reads.
    pub fn poll(&self) {
        let position = self.engine.position_seconds();
        let duration = self.engine.duration_seconds();
        let playing = matches!(self.engine.state(), EngineState::Playing);
        let mut inner = self.lock();
        inner.position = position;
        inner.duration = duration;
        inner.playing = playing;
    }

    /// Play an album: fill the queue with its tracks and start the first.
    pub fn play_album(&self, album_id: &str) -> AppResult<()> {
        let tracks = self.tracks_for_album(album_id)?;
        if tracks.is_empty() {
            return Err(AppError::Playback("That album has no tracks.".into()));
        }
        let queued: Vec<QueuedTrack> = tracks
            .iter()
            .map(|track| QueuedTrack {
                id: track.id.clone(),
                title: track.title.clone(),
                artist: track.artist.clone().unwrap_or_default(),
                duration: track.duration as f64,
                cover_art: track.cover_art.clone(),
                starred: track.starred.clone(),
                track_gain: track.track_gain,
                album_gain: track.album_gain,
                track_peak: track.track_peak,
                album_peak: track.album_peak,
            })
            .collect();
        {
            let mut inner = self.lock();
            let shuffled = inner.queue.is_shuffled();
            let repeat = inner.queue.repeat();
            inner.queue.restore(queued, 0, shuffled, repeat);
        }
        self.play_current()
    }

    /// The tracks of one album, in order.
    ///
    /// Read straight from the database rather than through the async query:
    /// the row read is synchronous underneath, and the player should not need
    /// a runtime of its own to look up an album.
    fn tracks_for_album(&self, album_id: &str) -> AppResult<Vec<crate::queries::TrackRow>> {
        let db = self.core.db();
        let conn = db
            .reader
            .lock()
            .map_err(|e| AppError::System(e.to_string()))?;
        let server_id = db.active_server_id()?;
        crate::queries::get_tracks_by_album_inner(&conn, &server_id, album_id)
    }

    /// Play whatever the queue's cursor is on.
    ///
    /// **The failure policy is the core's.** A failure is classified, and the
    /// cause decides what happens: a retryable cause is tried again once, an
    /// unplayable format is tried again as a server transcode, an outage
    /// holds the queue where it is, and anything else skips the track. The
    /// webview has always done this; the native shells now do the same thing,
    /// because the rule is here rather than in the view layer.
    pub fn play_current(&self) -> AppResult<()> {
        let track = {
            let mut inner = self.lock();
            inner.error = None;
            inner.cause = None;
            inner.queue.current_track().cloned()
        };
        let Some(track) = track else {
            return Err(AppError::Playback("Nothing is queued.".into()));
        };

        // No credentials: the listener must sign in again, and retrying a
        // rejected token would loop forever.
        let auth = match self.core.auth() {
            Ok(auth) => auth,
            Err(_) => {
                let mut inner = self.lock();
                inner.playing = false;
                inner.cause = Some(PlaybackCause::Reauth);
                inner.error = Some(PlaybackCause::Reauth.copy().to_string());
                return Ok(());
            }
        };

        let mut retried = false;
        let mut transcoded = false;
        loop {
            match self.open_track(&auth, &track, transcoded) {
                Ok(info) => {
                    self.engine.play();
                    let mut inner = self.lock();
                    inner.now_playing = Some(track);
                    inner.position = 0.0;
                    inner.duration = info.duration_seconds;
                    inner.playing = true;
                    inner.gain_db = (info.gain_db.abs() > f32::EPSILON).then_some(info.gain_db);
                    inner.error = None;
                    inner.cause = None;
                    return Ok(());
                }
                Err(e) => {
                    let cause = classify_engine_error(&e);
                    let context = PlaybackContext {
                        retried,
                        transcoded,
                        offline: false,
                    };
                    match cause.action(context) {
                        PlaybackAction::Retry => {
                            retried = true;
                            continue;
                        }
                        PlaybackAction::RetryAsTranscode => {
                            transcoded = true;
                            continue;
                        }
                        PlaybackAction::Hold => {
                            // The server is gone. The queue stays where it
                            // is, and the listener gets the fixed copy.
                            self.engine.pause();
                            let mut inner = self.lock();
                            inner.playing = false;
                            inner.cause = Some(cause);
                            inner.error = Some(cause.copy().to_string());
                            return Ok(());
                        }
                        PlaybackAction::Skip => {
                            let mut inner = self.lock();
                            inner.playing = false;
                            inner.cause = Some(cause);
                            inner.error = Some(cause.copy().to_string());
                            drop(inner);
                            // The track cannot be played: move on.
                            let _ = self.play_next();
                            return Ok(());
                        }
                    }
                }
            }
        }
    }

    /// Fetch and open a track, without playing it.
    ///
    /// **The ReplayGain decision is the core's**, resolved from the track's
    /// own tags: a native shell gets normalised playback without knowing the
    /// rule, and the rule cannot be wrong in one shell and right in another.
    ///
    /// The **engine's** error comes back, not a flattened one: the failure
    /// policy classifies by kind, and "the track is gone" has to stay
    /// distinguishable from "the server is gone".
    fn open_track(
        &self,
        auth: &AuthConfig,
        track: &QueuedTrack,
        transcode: bool,
    ) -> Result<TrackInfo, crate::audio::engine::EngineError> {
        let handle = TrackHandle::new(track.id.clone(), 0, transcode).map_err(|e| {
            crate::audio::engine::EngineError::Decode(DecodeError::Unsupported(e.to_string()))
        })?;
        let replay_gain = ReplayGainSettings::for_tags(self.replay_gain_mode(), &track.tags());
        self.engine.load(auth.clone(), handle, replay_gain)
    }

    /// Advance the queue and play what is next.
    ///
    /// The end of the queue is not a failure: the player stops, and says so
    /// in its snapshot. Only a track that could not be opened is an error.
    pub fn play_next(&self) -> AppResult<()> {
        let next = {
            let mut inner = self.lock();
            inner.queue.next_track().cloned()
        };
        match next {
            Some(_) => self.play_current(),
            None => {
                let mut inner = self.lock();
                inner.playing = false;
                Ok(())
            }
        }
    }

    /// Pause, or resume if it is paused.
    pub fn toggle(&self) {
        let playing = {
            let inner = self.lock();
            inner.playing
        };
        if playing {
            self.engine.pause();
        } else {
            self.engine.play();
        }
        let mut inner = self.lock();
        inner.playing = !playing;
    }

    /// Jump to a position in seconds.
    pub fn seek(&self, seconds: f64) {
        self.engine.seek(seconds);
    }

    /// Turn shuffle on or off.
    pub fn toggle_shuffle(&self) {
        let mut inner = self.lock();
        inner.queue.toggle_shuffle();
    }

    /// Cycle repeat: off → all → one → off.
    pub fn toggle_repeat(&self) {
        let mut inner = self.lock();
        inner.queue.toggle_repeat();
    }

    /// The lock, without the poisoning panic.
    ///
    /// A poisoned lock means a thread died while holding it; the state inside
    /// is still readable, and a player that has lost its queue is better than
    /// a player that has crashed.
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}
