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
    AlbumCardDto, AlbumPage, AlbumPageCursor, LibrarySnapshot, OutputRoute, PlaybackSnapshot,
    ServerCredentials, SnapshotRepeatMode, SnapshotSeekKind, SnapshotSyncPhase, StateVersions,
};
use resonance_audio::{
    AudioCommand, AudioConfig, AudioEvent, AudioWorker, LocalFileSource, SharedRenderState,
};
use resonance_domain::{
    resolve_output_rule, AppError, AppResult, EqProfile, ErrorCode, OutputRouteSignature,
    OutputRule, PageCursor, QueueState, RepeatMode, SeekAction, SeekCapability,
};
use resonance_store::{
    open_read_conn, DownloadsRepo, LibraryCounts, LibraryReader, StorePaths, StoreWriter,
    WriteCommand,
};
use resonance_sync::{AuthCredentials, DeltaSyncEngine, SubsonicClient, SyncPhase};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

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
    sync_in_flight: AtomicBool,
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

#[derive(uniffi::Object)]
pub struct ResonanceCore {
    paths: StorePaths,
    writer: Arc<StoreWriter>,
    client: Arc<SubsonicClient>,
    audio_worker: AudioWorker,
    state: Arc<SharedState>,
    credentials: Mutex<Option<AuthCredentials>>,
    queue: Mutex<QueueState>,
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
    ) -> Result<AlbumPage, FfiError> {
        self.albums_page_inner(&server_id, limit as usize, after_sort, after_id)
            .map_err(FfiError::from)
    }

    /// Verifies OpenSubsonic credentials, registers server metadata (never secrets),
    /// and returns the salt/token pair for the shell's Keystore vault.
    pub fn connect_server(
        &self,
        server_url: String,
        username: String,
        password: String,
        salt: String,
    ) -> Result<ServerCredentials, FfiError> {
        self.connect_server_inner(server_url, username, password, salt)
            .map_err(FfiError::from)
    }

    /// Restores a Keystore-vaulted server session without network IO.
    pub fn restore_server(&self, credentials: ServerCredentials) -> Result<(), FfiError> {
        self.restore_server_inner(credentials)
            .map_err(FfiError::from)
    }

    /// Starts OpenSubsonic delta sync on a background worker; progress is published
    /// through the Lane 1 library snapshot and wake observer.
    pub fn start_library_sync(&self, credentials: ServerCredentials) -> Result<(), FfiError> {
        self.start_library_sync_inner(credentials)
            .map_err(FfiError::from)
    }

    /// Builds an authenticated cover-art URL from active in-memory credentials.
    pub fn cover_art_url(
        &self,
        cover_art_id: String,
        size_px: u32,
    ) -> Result<Option<String>, FfiError> {
        self.cover_art_url_inner(cover_art_id, size_px)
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

    pub fn play(&self) {
        self.play_inner();
    }

    pub fn pause(&self) {
        self.pause_inner();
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
        let writer = Arc::new(StoreWriter::spawn(paths.db_path.clone())?);
        let client = Arc::new(SubsonicClient::new()?);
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
            sync_in_flight: AtomicBool::new(false),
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
                                s.duration_ms = duration_ms;
                                s.signal_summary = Some(summary);
                                s.error_message = None;
                            });
                        }
                        AudioEvent::NeedGaplessNext => {
                            // TODO: Resolve next track in queue (preferring local download) and dispatch PreloadNext.
                        }
                        AudioEvent::Ended => {
                            event_state.bump_playback(|s| s.is_playing = false);
                        }
                        AudioEvent::Error(err) => {
                            event_state.bump_playback(|s| {
                                s.is_playing = false;
                                s.is_buffering = false;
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
            client,
            audio_worker,
            state,
            credentials: Mutex::new(None),
            queue: Mutex::new(QueueState::default()),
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
    ) -> AppResult<AlbumPage> {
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
        let next_cursor = page.next_cursor.map(|cursor| AlbumPageCursor {
            sort_value: cursor.sort_value,
            tie_breaker_id: cursor.tie_breaker_id,
        });
        Ok(AlbumPage {
            items: page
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
                .collect(),
            next_cursor,
        })
    }

    fn connect_server_inner(
        &self,
        server_url: String,
        username: String,
        password: String,
        salt: String,
    ) -> AppResult<ServerCredentials> {
        if server_url.trim().is_empty() || username.trim().is_empty() || salt.is_empty() {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                "server URL, username, and salt are required",
                false,
            ));
        }
        if self.state.sync_in_flight.load(Ordering::Acquire) {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                "library sync already in progress",
                false,
            ));
        }
        let creds = AuthCredentials::from_password(server_url, username, password.as_str(), salt);
        let runtime = build_runtime()?;
        let response = runtime.block_on(self.client.ping(&creds))?;
        let open_subsonic = response
            .get("openSubsonic")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let server_id = creds.server_id();
        self.upsert_server_metadata(&creds, open_subsonic, now_ms())?;
        let counts = self.current_counts(&server_id)?;
        set_active_credentials(&self.credentials, creds.clone())?;
        self.state.bump_library(|s| {
            apply_counts(s, counts);
            s.syncing = false;
            s.sync_phase = SnapshotSyncPhase::Idle;
            s.sync_completed = 0;
            s.sync_total = 0;
            s.sync_error = None;
            s.active_server_id = Some(server_id.clone());
        });
        Ok(ServerCredentials {
            server_id,
            server_url: creds.server_url,
            username: creds.username,
            token_hex: creds.token_hex,
            salt: creds.salt,
        })
    }

    fn restore_server_inner(&self, credentials: ServerCredentials) -> AppResult<()> {
        if credentials.server_url.trim().is_empty()
            || credentials.username.trim().is_empty()
            || credentials.token_hex.is_empty()
            || credentials.salt.is_empty()
        {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                "stored server credentials are incomplete",
                false,
            ));
        }
        if self.state.sync_in_flight.load(Ordering::Acquire) {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                "library sync already in progress",
                false,
            ));
        }
        let creds = AuthCredentials {
            server_url: credentials.server_url,
            username: credentials.username,
            token_hex: credentials.token_hex,
            salt: credentials.salt,
        };
        let server_id = creds.server_id();
        self.upsert_server_metadata(&creds, true, now_ms())?;
        let counts = self.current_counts(&server_id)?;
        set_active_credentials(&self.credentials, creds)?;
        self.state.bump_library(|s| {
            apply_counts(s, counts);
            s.syncing = false;
            s.sync_phase = SnapshotSyncPhase::Idle;
            s.sync_completed = 0;
            s.sync_total = 0;
            s.sync_error = None;
            s.active_server_id = Some(server_id);
        });
        Ok(())
    }

    fn start_library_sync_inner(&self, credentials: ServerCredentials) -> AppResult<()> {
        if self
            .state
            .sync_in_flight
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                "library sync already in progress",
                false,
            ));
        }
        let result = self.launch_library_sync(credentials);
        if result.is_err() {
            self.state.sync_in_flight.store(false, Ordering::Release);
        }
        result
    }

    fn launch_library_sync(&self, credentials: ServerCredentials) -> AppResult<()> {
        if credentials.server_url.trim().is_empty()
            || credentials.username.trim().is_empty()
            || credentials.token_hex.is_empty()
            || credentials.salt.is_empty()
        {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                "stored server credentials are incomplete",
                false,
            ));
        }
        let creds = AuthCredentials {
            server_url: credentials.server_url,
            username: credentials.username,
            token_hex: credentials.token_hex,
            salt: credentials.salt,
        };
        let server_id = creds.server_id();
        self.upsert_server_metadata(&creds, true, now_ms())?;
        let counts = self.current_counts(&server_id)?;
        set_active_credentials(&self.credentials, creds.clone())?;
        self.state.bump_library(|s| {
            apply_counts(s, counts);
            s.syncing = true;
            s.sync_phase = SnapshotSyncPhase::Artists;
            s.sync_completed = 0;
            s.sync_total = 0;
            s.sync_error = None;
            s.active_server_id = Some(server_id.clone());
        });

        let state = Arc::clone(&self.state);
        let writer = Arc::clone(&self.writer);
        let client = Arc::clone(&self.client);
        let db_path = self.paths.db_path.clone();
        let spawned = thread::Builder::new()
            .name("resonance-library-sync".into())
            .spawn(move || {
                run_library_sync(&state, &writer, &client, &db_path, &server_id, &creds);
                state.sync_in_flight.store(false, Ordering::Release);
            });
        if spawned.is_err() {
            self.state.bump_library(|s| {
                s.syncing = false;
                s.sync_phase = SnapshotSyncPhase::Failed;
                s.sync_error = Some("unable to start library sync".into());
            });
            return Err(AppError::new(
                ErrorCode::Unknown,
                "unable to start library sync worker",
                true,
            ));
        }
        Ok(())
    }

    fn cover_art_url_inner(
        &self,
        cover_art_id: String,
        size_px: u32,
    ) -> AppResult<Option<String>> {
        if cover_art_id.trim().is_empty() {
            return Ok(None);
        }
        let creds = match self.credentials.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => None,
        };
        let Some(creds) = creds else {
            return Ok(None);
        };
        let size = size_px.clamp(16, 2048).to_string();
        let url = self.client.build_endpoint_url(
            &creds,
            "getCoverArt",
            &[("id", &cover_art_id), ("size", &size)],
        )?;
        Ok(Some(url.to_string()))
    }

    fn upsert_server_metadata(
        &self,
        creds: &AuthCredentials,
        open_subsonic: bool,
        last_active_at: i64,
    ) -> AppResult<()> {
        let (reply, rx) = mpsc::channel();
        self.writer.send(WriteCommand::UpsertServer {
            server_id: creds.server_id(),
            url: creds.server_url.clone(),
            username: creds.username.clone(),
            open_subsonic,
            capabilities_json: "{}".into(),
            last_active_at,
            reply,
        })?;
        match rx.recv() {
            Ok(result) => result,
            Err(_) => Err(AppError::new(
                ErrorCode::Storage,
                "writer channel closed",
                true,
            )),
        }
    }

    fn current_counts(&self, server_id: &str) -> AppResult<LibraryCounts> {
        let conn = open_read_conn(&self.paths.db_path)?;
        LibraryReader::new(&conn).counts(server_id)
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
        let source = LocalFileSource::open(Path::new(&local_path))?;
        if let Ok(mut cap) = self.active_seek_cap.lock() {
            *cap = SeekCapability::ExactLocal;
        }
        self.audio_worker.send(AudioCommand::LoadActive {
            source: Box::new(source),
            hint_ext,
            replay_gain_linear,
            autoplay: true,
        })?;
        self.state.bump_playback(|s| {
            s.current_track_id = Some(track_id.to_string());
            s.is_playing = true;
            s.is_buffering = true;
            s.seek_kind = SnapshotSeekKind::ExactLocal;
        });
        Ok(true)
    }

    fn play_inner(&self) {
        let _ = self.audio_worker.send(AudioCommand::Play);
        self.state.bump_playback(|s| s.is_playing = true);
    }

    fn pause_inner(&self) {
        let _ = self.audio_worker.send(AudioCommand::Pause);
        self.state.bump_playback(|s| s.is_playing = false);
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
        let enabled = self
            .queue
            .lock()
            .map(|mut q| {
                q.toggle_shuffle(seed);
                q.shuffle_enabled
            })
            .unwrap_or(false);
        self.state.bump_playback(|s| s.shuffle_enabled = enabled);
    }

    fn cycle_repeat_inner(&self) {
        let mode = self
            .queue
            .lock()
            .map(|mut q| {
                q.cycle_repeat();
                match q.repeat_mode {
                    RepeatMode::Off => SnapshotRepeatMode::Off,
                    RepeatMode::All => SnapshotRepeatMode::All,
                    RepeatMode::One => SnapshotRepeatMode::One,
                }
            })
            .unwrap_or(SnapshotRepeatMode::Off);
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

fn build_runtime() -> AppResult<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| AppError::new(ErrorCode::Unknown, format!("async runtime init failed: {e}"), false))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn set_active_credentials(
    slot: &Mutex<Option<AuthCredentials>>,
    creds: AuthCredentials,
) -> AppResult<()> {
    match slot.lock() {
        Ok(mut guard) => {
            *guard = Some(creds);
            Ok(())
        }
        Err(_) => Err(AppError::new(
            ErrorCode::Storage,
            "credential state unavailable",
            true,
        )),
    }
}

fn apply_counts(snapshot: &mut LibrarySnapshot, counts: LibraryCounts) {
    snapshot.album_count = counts.albums;
    snapshot.artist_count = counts.artists;
    snapshot.track_count = counts.tracks;
    snapshot.download_count = counts.downloads;
}

fn map_sync_phase(phase: SyncPhase) -> SnapshotSyncPhase {
    match phase {
        SyncPhase::Connecting => SnapshotSyncPhase::Connecting,
        SyncPhase::Artists => SnapshotSyncPhase::Artists,
        SyncPhase::Albums => SnapshotSyncPhase::Albums,
        SyncPhase::Tracks => SnapshotSyncPhase::Tracks,
        SyncPhase::Complete => SnapshotSyncPhase::Complete,
    }
}

fn mark_sync_complete(writer: &StoreWriter, server_id: &str) -> AppResult<()> {
    let (reply, rx) = mpsc::channel();
    writer.send(WriteCommand::MarkSyncComplete {
        server_id: server_id.to_string(),
        synced_at_ms: now_ms(),
        reply,
    })?;
    match rx.recv() {
        Ok(result) => result,
        Err(_) => Err(AppError::new(
            ErrorCode::Storage,
            "writer channel closed",
            true,
        )),
    }
}

fn run_library_sync(
    state: &Arc<SharedState>,
    writer: &Arc<StoreWriter>,
    client: &Arc<SubsonicClient>,
    db_path: &Path,
    server_id: &str,
    creds: &AuthCredentials,
) {
    let progress_state = Arc::clone(state);
    let outcome: AppResult<LibraryCounts> = (|| {
        let runtime = build_runtime()?;
        let engine = DeltaSyncEngine::new(client.as_ref(), writer.as_ref());
        runtime.block_on(engine.sync_library(server_id, creds, |progress| {
            let phase = map_sync_phase(progress.phase);
            progress_state.bump_library(|s| {
                s.syncing = true;
                s.sync_phase = phase;
                s.sync_completed = progress.completed;
                s.sync_total = progress.total;
            });
        }))?;
        mark_sync_complete(writer.as_ref(), server_id)?;
        let conn = open_read_conn(db_path)?;
        LibraryReader::new(&conn).counts(server_id)
    })();
    match outcome {
        Ok(counts) => state.bump_library(|s| {
            apply_counts(s, counts);
            s.syncing = false;
            s.sync_phase = SnapshotSyncPhase::Complete;
            s.sync_error = None;
        }),
        Err(err) => state.bump_library(|s| {
            s.syncing = false;
            s.sync_phase = SnapshotSyncPhase::Failed;
            s.sync_error = Some(err.message);
        }),
    }
}
