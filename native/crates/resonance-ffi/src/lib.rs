//! UniFFI facade + raw C ABI real-time audio boundary.
//!
//! Shells interact with `ResonanceCore` using three strictly separated lanes:
//! - Lane 1 (`library_version`): paged catalog, downloads, EQ rules, settings
//! - Lane 2 (`playback_version`): current track, phase, seek capability, queue summary
//! - Lane 3 (raw C ABI atomics): playhead ms, buffered ms, peaks, underrun count

pub mod c_abi;
pub mod snapshots;

use crate::c_abi::ResonanceAudioHandle;
use crate::snapshots::{
    AlbumCardDto, LibrarySnapshot, LocalTrackInput, OutputRoute, PlaybackSnapshot,
    QueueTrackSnapshot, SnapshotPlaybackPhase, SnapshotRepeatMode, SnapshotSeekKind, StateVersions,
};
use resonance_audio::{
    AudioCommand, AudioConfig, AudioEvent, AudioWorker, LocalFileSource, SharedRenderState,
};
use resonance_domain::{
    resolve_output_rule, AppError, AppResult, EqProfile, ErrorCode, OutputRouteSignature,
    OutputRule, PageCursor, QueueState, RepeatMode, SeekAction, SeekCapability,
};
use resonance_store::{
    open_read_conn, DownloadsRepo, LibraryReader, StorePaths, StoreWriter, WriteCommand,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;

uniffi::setup_scaffolding!("resonance");

#[uniffi::export(with_foreign)]
pub trait WakeObserver: Send + Sync {
    fn on_versions_changed(&self, versions: StateVersions);
}

#[derive(Debug, uniffi::Error)]
pub enum FfiError {
    Failure {
        code: String,
        detail: String,
        retryable: bool,
    },
}

impl std::fmt::Display for FfiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Failure { detail, .. } => f.write_str(detail),
        }
    }
}

impl std::error::Error for FfiError {}

impl From<AppError> for FfiError {
    fn from(err: AppError) -> Self {
        Self::Failure {
            code: format!("{:?}", err.code),
            detail: err.message,
            retryable: err.retryable,
        }
    }
}

struct SharedState {
    library_version: AtomicU64,
    playback_version: AtomicU64,
    library_snap: Mutex<LibrarySnapshot>,
    playback_snap: Mutex<PlaybackSnapshot>,
    wake: Mutex<Option<Arc<dyn WakeObserver>>>,
}

impl SharedState {
    fn versions(&self) -> StateVersions {
        StateVersions {
            library_version: self.library_version.load(Ordering::Acquire),
            playback_version: self.playback_version.load(Ordering::Acquire),
        }
    }

    fn library_snapshot(&self) -> LibrarySnapshot {
        self.library_snap
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    fn playback_snapshot(&self) -> PlaybackSnapshot {
        self.playback_snap
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    fn bump_playback(&self, mutate: impl FnOnce(&mut PlaybackSnapshot)) {
        if let Ok(mut snap) = self.playback_snap.lock() {
            let v = self.playback_version.fetch_add(1, Ordering::AcqRel) + 1;
            snap.version = v;
            mutate(&mut snap);
        }
        self.notify_wake();
    }

    fn bump_library(&self, mutate: impl FnOnce(&mut LibrarySnapshot)) {
        if let Ok(mut snap) = self.library_snap.lock() {
            let v = self.library_version.fetch_add(1, Ordering::AcqRel) + 1;
            snap.version = v;
            mutate(&mut snap);
        }
        self.notify_wake();
    }

    fn notify_wake(&self) {
        let observer = self.wake.lock().ok().and_then(|g| g.as_ref().cloned());
        if let Some(observer) = observer {
            observer.on_versions_changed(self.versions());
        }
    }
}

#[derive(Default)]
struct PlayerQueue {
    state: QueueState,
    tracks: HashMap<String, LocalTrackInput>,
}

impl PlayerQueue {
    fn snapshot_items(&self) -> Vec<QueueTrackSnapshot> {
        self.state
            .effective_order()
            .into_iter()
            .filter_map(|base_idx| self.state.base_ids.get(base_idx))
            .filter_map(|id| self.tracks.get(id))
            .map(|t| QueueTrackSnapshot {
                id: t.track_id.clone(),
                title: t.title.clone(),
                artist: t.artist.clone(),
                album: t.album.clone(),
                cover_art_id: t.cover_art_id.clone(),
                duration_ms: t.duration_ms,
            })
            .collect()
    }

    fn snapshot_index(&self, item_count: usize) -> u32 {
        if item_count == 0 {
            0
        } else {
            (self.state.cursor.min(item_count - 1)) as u32
        }
    }
}

#[derive(uniffi::Object)]
pub struct ResonanceCore {
    paths: StorePaths,
    writer: StoreWriter,
    audio_worker: AudioWorker,
    state: Arc<SharedState>,
    queue: Mutex<PlayerQueue>,
    eq_profiles: Mutex<Vec<EqProfile>>,
    output_rules: Mutex<Vec<OutputRule>>,
    active_seek_cap: Mutex<SeekCapability>,
    audio_handle: *mut ResonanceAudioHandle,
}

// Safety: `audio_handle` is uniquely owned by this facade and dropped once on Drop;
// its consumer render method is invoked solely by the single OS audio callback thread.
#[allow(unsafe_code)]
unsafe impl Send for ResonanceCore {}
#[allow(unsafe_code)]
unsafe impl Sync for ResonanceCore {}

#[uniffi::export]
impl ResonanceCore {
    #[uniffi::constructor]
    pub fn open(
        db_path: String,
        downloads_dir: String,
        covers_dir: String,
    ) -> Result<Arc<Self>, FfiError> {
        Self::open_inner(db_path, downloads_dir, covers_dir)
            .map(Arc::new)
            .map_err(FfiError::from)
    }

    pub fn set_wake_observer(&self, observer: Arc<dyn WakeObserver>) {
        if let Ok(mut guard) = self.state.wake.lock() {
            *guard = Some(observer);
        }
    }

    pub fn clear_wake_observer(&self) {
        if let Ok(mut guard) = self.state.wake.lock() {
            *guard = None;
        }
    }

    pub fn versions(&self) -> StateVersions {
        self.state.versions()
    }

    pub fn library_snapshot(&self) -> LibrarySnapshot {
        self.state.library_snapshot()
    }

    pub fn playback_snapshot(&self) -> PlaybackSnapshot {
        self.state.playback_snapshot()
    }

    pub fn albums_page(
        &self,
        server_id: String,
        limit: u32,
        after_sort: Option<String>,
        after_id: Option<String>,
    ) -> Result<Vec<AlbumCardDto>, FfiError> {
        self.albums_page_inner(&server_id, limit as usize, after_sort, after_id)
            .map_err(FfiError::from)
    }

    pub fn play_local_if_downloaded(
        &self,
        server_id: String,
        track_id: String,
        hint_ext: Option<String>,
        replay_gain_linear: f32,
    ) -> Result<bool, FfiError> {
        self.play_local_if_downloaded_inner(&server_id, &track_id, hint_ext, replay_gain_linear)
            .map_err(FfiError::from)
    }

    pub fn load_local_queue(
        &self,
        tracks: Vec<LocalTrackInput>,
        start_index: u32,
    ) -> Result<(), FfiError> {
        self.load_local_queue_inner(tracks, start_index as usize)
            .map_err(FfiError::from)
    }

    pub fn play_queue_index(&self, index: u32) -> Result<(), FfiError> {
        self.play_queue_index_inner(index as usize)
            .map_err(FfiError::from)
    }

    pub fn play(&self) {
        self.play_inner();
    }

    pub fn pause(&self) {
        self.pause_inner();
    }

    pub fn next_track(&self) {
        self.next_track_inner();
    }

    pub fn previous_track(&self) {
        self.previous_track_inner();
    }

    pub fn seek_ms(&self, requested_ms: u64) {
        self.seek_ms_inner(requested_ms);
    }

    pub fn toggle_shuffle(&self, seed: u64) {
        self.toggle_shuffle_inner(seed);
    }

    pub fn cycle_repeat(&self) {
        self.cycle_repeat_inner();
    }

    pub fn update_output_route(&self, route: OutputRoute) {
        self.update_output_route_inner(OutputRouteSignature {
            transport: route.transport,
            device_key: route.device_key,
            display_name: route.display_name,
            max_sample_rate_hz: route.max_sample_rate_hz,
        });
    }

    /// Raw opaque pointer passed straight to Swift/C++ real-time audio render host.
    pub fn audio_engine_handle_ptr(&self) -> u64 {
        self.audio_handle as usize as u64
    }
}

impl ResonanceCore {
    fn open_inner(
        db_path: String,
        downloads_dir: String,
        covers_dir: String,
    ) -> AppResult<Self> {
        let paths = StorePaths {
            db_path: PathBuf::from(db_path),
            downloads_dir: PathBuf::from(downloads_dir),
            covers_dir: PathBuf::from(covers_dir),
        };
        let writer = StoreWriter::spawn(paths.db_path.clone())?;
        let config = AudioConfig::default();
        let render = Arc::new(SharedRenderState::new(&config));
        let (event_tx, event_rx) = mpsc::channel();
        let audio_worker = AudioWorker::spawn(config, Arc::clone(&render), event_tx)?;

        let state = Arc::new(SharedState {
            library_version: AtomicU64::new(1),
            playback_version: AtomicU64::new(1),
            library_snap: Mutex::new(LibrarySnapshot {
                version: 1,
                ..Default::default()
            }),
            playback_snap: Mutex::new(PlaybackSnapshot {
                version: 1,
                ..Default::default()
            }),
            wake: Mutex::new(None),
        });

        // Bridge non-RT AudioEvent notifications into immutable Lane 2 snapshots.
        let event_state = Arc::clone(&state);
        let _ = thread::Builder::new()
            .name("resonance-audio-events".into())
            .spawn(move || {
                while let Ok(evt) = event_rx.recv() {
                    match evt {
                        AudioEvent::TrackStarted {
                            signal_path,
                            duration_ms,
                        } => {
                            let summary = format!(
                                "{:.1} kHz{} · EQ: {}{}",
                                signal_path.source_sample_rate_hz as f32 / 1_000.0,
                                if signal_path.resampling_active {
                                    format!(" → {:.1} kHz", signal_path.output_sample_rate_hz as f32 / 1_000.0)
                                } else {
                                    " (bit-direct)".into()
                                },
                                signal_path.eq_profile_id,
                                if signal_path.replay_gain_db.abs() > 0.05 {
                                    format!(" · RG {:+.1} dB", signal_path.replay_gain_db)
                                } else {
                                    String::new()
                                }
                            );
                            event_state.bump_playback(|s| {
                                s.is_buffering = false;
                                if duration_ms > 0 {
                                    s.duration_ms = duration_ms;
                                }
                                s.signal_summary = Some(summary);
                                s.error_message = None;
                                s.phase = if s.is_playing {
                                    SnapshotPlaybackPhase::Playing
                                } else {
                                    SnapshotPlaybackPhase::Paused
                                };
                            });
                        }
                        AudioEvent::NeedGaplessNext => {
                            // TODO: Resolve next track in queue (preferring local download) and dispatch PreloadNext.
                        }
                        AudioEvent::Ended => {
                            event_state.bump_playback(|s| {
                                s.is_playing = false;
                                s.is_buffering = false;
                                s.phase = SnapshotPlaybackPhase::Ended;
                            });
                        }
                        AudioEvent::Error(err) => {
                            event_state.bump_playback(|s| {
                                s.is_playing = false;
                                s.is_buffering = false;
                                s.phase = SnapshotPlaybackPhase::Ended;
                                s.error_message = Some(err.message);
                            });
                        }
                    }
                }
            });

        let audio_handle = Box::into_raw(Box::new(ResonanceAudioHandle::new(render)));

        Ok(Self {
            paths,
            writer,
            audio_worker,
            state,
            queue: Mutex::new(PlayerQueue::default()),
            eq_profiles: Mutex::new(vec![EqProfile::flat()]),
            output_rules: Mutex::new(Vec::new()),
            active_seek_cap: Mutex::new(SeekCapability::ExactLocal),
            audio_handle,
        })
    }

    fn albums_page_inner(
        &self,
        server_id: &str,
        limit: usize,
        after_sort: Option<String>,
        after_id: Option<String>,
    ) -> AppResult<Vec<AlbumCardDto>> {
        let conn = open_read_conn(&self.paths.db_path)?;
        let reader = LibraryReader::new(&conn);
        let cursor = match (after_sort, after_id) {
            (Some(sort_value), Some(tie_breaker_id)) => Some(PageCursor {
                sort_value,
                tie_breaker_id,
            }),
            _ => None,
        };
        let page = reader.albums_page(server_id, limit, cursor.as_ref())?;
        Ok(page
            .items
            .into_iter()
            .map(|a| AlbumCardDto {
                id: a.id,
                name: a.name,
                artist: a.artist,
                year: a.year.map(|y| y as u32),
                cover_art_id: a.cover_art_id,
                track_count: a.track_count,
            })
            .collect())
    }

    /// Plays a local completed download if available (always preferred over remote streaming).
    fn play_local_if_downloaded_inner(
        &self,
        server_id: &str,
        track_id: &str,
        hint_ext: Option<String>,
        replay_gain_linear: f32,
    ) -> AppResult<bool> {
        let conn = open_read_conn(&self.paths.db_path)?;
        let repo = DownloadsRepo::new(&conn);
        let Some(local_path) = repo.completed_local_path(server_id, track_id)? else {
            return Ok(false);
        };
        let reader = LibraryReader::new(&conn);
        let Some(track) = reader.track(server_id, track_id)? else {
            return Err(AppError::new(
                ErrorCode::NotFound,
                "local track metadata is missing from the library store",
                false,
            ));
        };
        let input = LocalTrackInput {
            track_id: track.id,
            title: track.title,
            artist: track.artist,
            album: track.album,
            cover_art_id: track.cover_art_id,
            duration_ms: track.duration_ms,
            path: local_path,
            hint_ext,
            replay_gain_linear,
        };
        self.load_local_queue_inner(vec![input], 0)?;
        Ok(true)
    }

    fn load_local_queue_inner(
        &self,
        tracks: Vec<LocalTrackInput>,
        start_index: usize,
    ) -> AppResult<()> {
        if tracks.is_empty() {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                "local queue cannot be empty",
                false,
            ));
        }
        if start_index >= tracks.len() {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                "local queue start index is out of range",
                false,
            ));
        }
        let mut ids = Vec::with_capacity(tracks.len());
        let mut by_id = HashMap::with_capacity(tracks.len());
        for track in tracks {
            if track.track_id.trim().is_empty() || track.path.trim().is_empty() {
                return Err(AppError::new(
                    ErrorCode::InvalidState,
                    "local queue track requires an id and path",
                    false,
                ));
            }
            if by_id.contains_key(&track.track_id) {
                return Err(AppError::new(
                    ErrorCode::InvalidState,
                    "local queue contains duplicate track id",
                    false,
                ));
            }
            ids.push(track.track_id.clone());
            by_id.insert(track.track_id.clone(), track);
        }
        let start_id = ids.get(start_index).cloned().ok_or_else(|| {
            AppError::new(ErrorCode::InvalidState, "local queue start index is out of range", false)
        })?;
        let start_track = by_id.get(&start_id).ok_or_else(|| {
            AppError::new(ErrorCode::InvalidState, "local queue start track is missing", false)
        })?;
        // Validate the start file before replacing the active queue.
        let _ = LocalFileSource::open(Path::new(&start_track.path))?;

        {
            let mut queue = self.queue.lock().map_err(|_| {
                AppError::new(ErrorCode::InvalidState, "player queue lock poisoned", false)
            })?;
            queue.tracks = by_id;
            queue.state = QueueState::default();
            queue.state.set_queue(ids, start_index);
        }
        if !self.dispatch_current_track()? {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                "local queue has no current track",
                false,
            ));
        }
        Ok(())
    }

    fn dispatch_current_track(&self) -> AppResult<bool> {
        let (track, items, queue_index, shuffle_enabled) = {
            let queue = self.queue.lock().map_err(|_| {
                AppError::new(ErrorCode::InvalidState, "player queue lock poisoned", false)
            })?;
            let Some(current_id) = queue.state.current_track_id().map(str::to_owned) else {
                return Ok(false);
            };
            let Some(track) = queue.tracks.get(&current_id).cloned() else {
                return Ok(false);
            };
            let items = queue.snapshot_items();
            let queue_index = queue.snapshot_index(items.len());
            (track, items, queue_index, queue.state.shuffle_enabled)
        };
        let source = LocalFileSource::open(Path::new(&track.path))?;
        let hint_ext = track.hint_ext.clone().or_else(|| {
            Path::new(&track.path)
                .extension()
                .and_then(|ext| ext.to_str())
                .map(str::to_owned)
        });
        if let Ok(mut cap) = self.active_seek_cap.lock() {
            *cap = SeekCapability::ExactLocal;
        }
        self.audio_worker.send(AudioCommand::LoadActive {
            source: Box::new(source),
            hint_ext,
            replay_gain_linear: track.replay_gain_linear,
            autoplay: true,
        })?;
        self.state.bump_playback(|s| {
            s.current_track_id = Some(track.track_id.clone());
            s.title = Some(track.title.clone());
            s.artist = Some(track.artist.clone());
            s.album = Some(track.album.clone());
            s.cover_art_id = track.cover_art_id.clone();
            s.duration_ms = track.duration_ms;
            s.max_seekable_ms = track.duration_ms;
            s.is_playing = true;
            s.is_buffering = true;
            s.phase = SnapshotPlaybackPhase::Buffering;
            s.seek_kind = SnapshotSeekKind::ExactLocal;
            s.shuffle_enabled = shuffle_enabled;
            s.queue = items;
            s.queue_index = queue_index;
            s.signal_summary = None;
            s.error_message = None;
        });
        Ok(true)
    }

    fn dispatch_current_track_or_error(&self) {
        if let Err(err) = self.dispatch_current_track() {
            self.state.bump_playback(|s| {
                s.is_playing = false;
                s.is_buffering = false;
                s.phase = SnapshotPlaybackPhase::Ended;
                s.error_message = Some(err.message);
            });
        }
    }

    fn next_track_inner(&self) {
        let moved = match self.queue.lock() {
            Ok(mut queue) => queue.state.advance_next().is_some(),
            Err(_) => false,
        };
        if moved {
            self.dispatch_current_track_or_error();
        }
    }

    fn previous_track_inner(&self) {
        let moved = match self.queue.lock() {
            Ok(mut queue) => queue.state.step_previous().is_some(),
            Err(_) => false,
        };
        if moved {
            self.dispatch_current_track_or_error();
        }
    }

    fn play_queue_index_inner(&self, index: usize) -> AppResult<()> {
        {
            let mut queue = self.queue.lock().map_err(|_| {
                AppError::new(ErrorCode::InvalidState, "player queue lock poisoned", false)
            })?;
            let len = queue.state.effective_order().len();
            if index >= len {
                return Err(AppError::new(
                    ErrorCode::InvalidState,
                    "queue index is out of range",
                    false,
                ));
            }
            queue.state.cursor = index;
            queue.state.version += 1;
        }
        if !self.dispatch_current_track()? {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                "queue has no current track",
                false,
            ));
        }
        Ok(())
    }

    fn play_inner(&self) {
        let _ = self.audio_worker.send(AudioCommand::Play);
        self.state.bump_playback(|s| {
            s.is_playing = true;
            s.phase = if s.is_buffering {
                SnapshotPlaybackPhase::Buffering
            } else {
                SnapshotPlaybackPhase::Playing
            };
        });
    }

    fn pause_inner(&self) {
        let _ = self.audio_worker.send(AudioCommand::Pause);
        self.state.bump_playback(|s| {
            s.is_playing = false;
            s.phase = if s.current_track_id.is_some() {
                SnapshotPlaybackPhase::Paused
            } else {
                SnapshotPlaybackPhase::Idle
            };
        });
    }

    /// Plans seek through explicit `SeekCapability` state machine before dispatching.
    fn seek_ms_inner(&self, requested_ms: u64) {
        let cap = self
            .active_seek_cap
            .lock()
            .map(|g| *g)
            .unwrap_or(SeekCapability::ExactLocal);
        let duration_ms = self
            .state
            .playback_snap
            .lock()
            .map(|s| s.duration_ms)
            .unwrap_or(0);

        match cap.plan(requested_ms, duration_ms) {
            SeekAction::ExactSample { target_ms } | SeekAction::RangeRestart { target_ms } => {
                let _ = self.audio_worker.send(AudioCommand::SeekMs(target_ms));
                self.state.bump_playback(|s| s.is_buffering = true);
            }
            SeekAction::ClampedBuffered { target_ms } => {
                let _ = self.audio_worker.send(AudioCommand::SeekMs(target_ms));
                self.state.bump_playback(|s| {
                    s.seek_kind = SnapshotSeekKind::BufferedOnly;
                    s.max_seekable_ms = target_ms;
                });
            }
            SeekAction::TranscodeRestart { target_sec: _ } => {
                // TODO: Abort superseded HTTP stream and reopen with `?timeOffset=<target_sec>`.
                self.state.bump_playback(|s| s.is_buffering = true);
            }
        }
    }

    fn toggle_shuffle_inner(&self, seed: u64) {
        let (enabled, items, index) = match self.queue.lock() {
            Ok(mut queue) => {
                queue.state.toggle_shuffle(seed);
                let items = queue.snapshot_items();
                let index = queue.snapshot_index(items.len());
                (queue.state.shuffle_enabled, items, index)
            }
            Err(_) => (false, Vec::new(), 0),
        };
        self.state.bump_playback(|s| {
            s.shuffle_enabled = enabled;
            s.queue = items;
            s.queue_index = index;
        });
    }

    fn cycle_repeat_inner(&self) {
        let mode = match self.queue.lock() {
            Ok(mut queue) => {
                queue.state.cycle_repeat();
                match queue.state.repeat_mode {
                    RepeatMode::Off => SnapshotRepeatMode::Off,
                    RepeatMode::All => SnapshotRepeatMode::All,
                    RepeatMode::One => SnapshotRepeatMode::One,
                }
            }
            Err(_) => SnapshotRepeatMode::Off,
        };
        self.state.bump_playback(|s| s.repeat_mode = mode);
    }

    /// Evaluates deterministic output-based EQ rule when OS route changes and dispatches live.
    fn update_output_route_inner(&self, route: OutputRouteSignature) {
        let rules = self.output_rules.lock().map(|g| g.clone()).unwrap_or_default();
        let profile_id = resolve_output_rule(&route, &rules)
            .map(|r| r.eq_profile_id.clone())
            .unwrap_or_else(|| "flat".into());
        let profile = self
            .eq_profiles
            .lock()
            .ok()
            .and_then(|list| list.iter().find(|p| p.id == profile_id).cloned())
            .unwrap_or_else(EqProfile::flat);

        let _ = self.audio_worker.send(AudioCommand::ApplyEq {
            profile: profile.clone(),
            replay_gain_linear: 1.0,
        });
        self.state
            .bump_playback(|s| s.active_eq_profile_id = profile.id.clone());
    }

    pub fn save_eq_profile(&self, profile: EqProfile) -> AppResult<()> {
        self.writer
            .send(WriteCommand::SaveEqProfile(profile.clone()))?;
        if let Ok(mut list) = self.eq_profiles.lock() {
            if let Some(existing) = list.iter_mut().find(|p| p.id == profile.id) {
                *existing = profile.clone();
            } else {
                list.push(profile.clone());
            }
        }
        let _ = self.audio_worker.send(AudioCommand::ApplyEq {
            profile,
            replay_gain_linear: 1.0,
        });
        self.state.bump_library(|_| {});
        Ok(())
    }

}

impl Drop for ResonanceCore {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // Caller must stop OS audio callback before releasing the facade.
        if !self.audio_handle.is_null() {
            unsafe {
                drop(Box::from_raw(self.audio_handle));
            }
        }
    }
}
