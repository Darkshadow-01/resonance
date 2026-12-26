//! UniFFI facade + raw C ABI real-time audio boundary.
//!
//! Shells interact with `ResonanceCoreFacade` using three strictly separated lanes:
//! - Lane 1 (`library_version`): paged catalog, downloads, EQ rules, settings
//! - Lane 2 (`playback_version`): current track, phase, seek capability, queue summary
//! - Lane 3 (raw C ABI atomics): playhead ms, buffered ms, peaks, underrun count

pub mod c_abi;
pub mod snapshots;

use crate::c_abi::ResonanceAudioHandle;
use crate::snapshots::{
    AlbumCardDto, LibrarySnapshot, PlaybackSnapshot, SnapshotSeekKind, StateVersions,
};
use resonance_audio::{
    AudioCommand, AudioConfig, AudioEvent, AudioWorker, LocalFileSource, SharedRenderState,
};
use resonance_domain::{
    resolve_output_rule, AppResult, EqProfile, OutputRouteSignature, OutputRule, PageCursor,
    QueueState, SeekAction, SeekCapability,
};
use resonance_store::{
    open_read_conn, DownloadsRepo, LibraryReader, StorePaths, StoreWriter, WriteCommand,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;

pub trait WakeObserver: Send + Sync {
    fn on_versions_changed(&self, versions: StateVersions);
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

    fn bump_playback(&self, mutate: impl FnOnce(&mut PlaybackSnapshot)) {
        let v = self.playback_version.fetch_add(1, Ordering::AcqRel) + 1;
        if let Ok(mut snap) = self.playback_snap.lock() {
            snap.version = v;
            mutate(&mut snap);
        }
        self.notify_wake();
    }

    fn bump_library(&self, mutate: impl FnOnce(&mut LibrarySnapshot)) {
        let v = self.library_version.fetch_add(1, Ordering::AcqRel) + 1;
        if let Ok(mut snap) = self.library_snap.lock() {
            snap.version = v;
            mutate(&mut snap);
        }
        self.notify_wake();
    }

    fn notify_wake(&self) {
        if let Ok(guard) = self.wake.lock() {
            if let Some(observer) = guard.as_ref() {
                observer.on_versions_changed(self.versions());
            }
        }
    }
}

pub struct ResonanceCoreFacade {
    paths: StorePaths,
    writer: StoreWriter,
    audio_worker: AudioWorker,
    state: Arc<SharedState>,
    queue: Mutex<QueueState>,
    eq_profiles: Mutex<Vec<EqProfile>>,
    output_rules: Mutex<Vec<OutputRule>>,
    active_seek_cap: Mutex<SeekCapability>,
    audio_handle: *mut ResonanceAudioHandle,
}

// Safety: `audio_handle` is uniquely owned by this facade and dropped once on Drop;
// its consumer render method is invoked solely by the single OS audio callback thread.
#[allow(unsafe_code)]
unsafe impl Send for ResonanceCoreFacade {}
#[allow(unsafe_code)]
unsafe impl Sync for ResonanceCoreFacade {}

impl ResonanceCoreFacade {
    pub fn open(db_path: String, downloads_dir: String, covers_dir: String) -> AppResult<Self> {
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
            audio_worker,
            state,
            queue: Mutex::new(QueueState::default()),
            eq_profiles: Mutex::new(vec![EqProfile::flat()]),
            output_rules: Mutex::new(Vec::new()),
            active_seek_cap: Mutex::new(SeekCapability::ExactLocal),
            audio_handle,
        })
    }

    pub fn set_wake_observer(&self, observer: Arc<dyn WakeObserver>) {
        if let Ok(mut guard) = self.state.wake.lock() {
            *guard = Some(observer);
        }
    }

    pub fn versions(&self) -> StateVersions {
        self.state.versions()
    }

    pub fn library_snapshot(&self) -> LibrarySnapshot {
        self.state
            .library_snap
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn playback_snapshot(&self) -> PlaybackSnapshot {
        self.state
            .playback_snap
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn albums_page(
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
    pub fn play_local_if_downloaded(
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

    pub fn play(&self) {
        let _ = self.audio_worker.send(AudioCommand::Play);
        self.state.bump_playback(|s| s.is_playing = true);
    }

    pub fn pause(&self) {
        let _ = self.audio_worker.send(AudioCommand::Pause);
        self.state.bump_playback(|s| s.is_playing = false);
    }

    /// Plans seek through explicit `SeekCapability` state machine before dispatching.
    pub fn seek_ms(&self, requested_ms: u64) {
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

    pub fn toggle_shuffle(&self, seed: u64) {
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

    pub fn cycle_repeat(&self) {
        let mode = self
            .queue
            .lock()
            .map(|mut q| {
                q.cycle_repeat();
                q.repeat_mode as u8
            })
            .unwrap_or(0);
        self.state.bump_playback(|s| s.repeat_mode = mode);
    }

    /// Evaluates deterministic output-based EQ rule when OS route changes and dispatches live.
    pub fn update_output_route(&self, route: OutputRouteSignature) {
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

    /// Returns raw handle pointer strictly for OS audio host registration.
    pub fn audio_engine_handle_ptr(&self) -> u64 {
        self.audio_handle as usize as u64
    }
}

impl Drop for ResonanceCoreFacade {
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
