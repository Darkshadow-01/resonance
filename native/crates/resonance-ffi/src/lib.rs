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
    AlbumCardDto, AlbumPage, AlbumPageCursor, DownloadItemSnapshot, DownloadPinKind,
    EqBandSnapshot, EqFilterKindSnapshot, EqModeSnapshot, EqProfileSnapshot, LibrarySnapshot,
    LocalSearchResults, LocalTrackInput, OutboxFlushSummary, OutputRoute, OutputRuleSnapshot,
    PlaybackSnapshot, QueueTrackSnapshot, ServerCredentials, SnapshotDownloadState,
    SnapshotPlaybackPhase, SnapshotRepeatMode, SnapshotReplayGainMode, SnapshotSeekKind,
    SnapshotSourceKind, SnapshotSyncPhase, StateVersions, StreamQuality, TrackDto,
};
use resonance_audio::SignalPathReport;
use resonance_audio::{
    AudioCommand, AudioConfig, AudioEvent, AudioWorker, ByteSource, LocalFileSource,
    SharedRenderState,
};
use resonance_domain::{
    resolve_output_rule, select_replay_gain, AppError, AppResult, AudioCodec, DetectedCapabilities,
    EqBand, EqFilterKind, EqMode, EqProfile, ErrorCode, OutputRouteSignature, OutputRule,
    PageCursor, PinKind, QueueState, RepeatMode, ReplayGainMetadata, ReplayGainMode, SeekAction,
    SeekCapability, StreamQualityMode, Track,
};
use resonance_store::{
    load_eq_profiles, load_output_rules, load_player_queue, open_read_conn,
    DownloadState as StoreDownloadState, DownloadsRepo, LibraryCounts, LibraryReader,
    MutationReceipt, OutboxRepo, QueueTrackRecord, StoreMutation, StorePaths, StoreWriter,
    WriteCommand,
};
use resonance_sync::{
    resolve_playback_source, AuthCredentials, DeltaSyncEngine, DownloadRequest, DownloadWorker,
    OutboxFlushSummary as SyncFlushSummary, OutboxSyncEngine, RangeHttpByteSource,
    RangeStreamControl, ResolvedPlaybackSource, SubsonicClient, SyncPhase, TranscodeHttpByteSource,
    TranscodeStreamControl,
};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock, Weak};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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

fn lock_unpoison<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

struct SharedState {
    library_version: AtomicU64,
    playback_version: AtomicU64,
    library_snap: Mutex<LibrarySnapshot>,
    playback_snap: Mutex<PlaybackSnapshot>,
    wake: Mutex<Option<Arc<dyn WakeObserver>>>,
    sync_in_flight: AtomicBool,
    /// Monotonic per-load token correlating worker events with the active track.
    load_token: AtomicU64,
}

impl SharedState {
    fn versions(&self) -> StateVersions {
        StateVersions {
            library_version: self.library_version.load(Ordering::Acquire),
            playback_version: self.playback_version.load(Ordering::Acquire),
        }
    }

    fn library_snapshot(&self) -> LibrarySnapshot {
        lock_unpoison(&self.library_snap).clone()
    }

    fn playback_snapshot(&self) -> PlaybackSnapshot {
        lock_unpoison(&self.playback_snap).clone()
    }

    fn bump_playback(&self, mutate: impl FnOnce(&mut PlaybackSnapshot)) {
        {
            let mut snap = lock_unpoison(&self.playback_snap);
            let v = self.playback_version.fetch_add(1, Ordering::AcqRel) + 1;
            snap.version = v;
            mutate(&mut snap);
        }
        self.notify_wake();
    }

    fn bump_library(&self, mutate: impl FnOnce(&mut LibrarySnapshot)) {
        {
            let mut snap = lock_unpoison(&self.library_snap);
            let v = self.library_version.fetch_add(1, Ordering::AcqRel) + 1;
            snap.version = v;
            mutate(&mut snap);
        }
        self.notify_wake();
    }

    fn notify_wake(&self) {
        let observer = lock_unpoison(&self.wake).as_ref().cloned();
        if let Some(observer) = observer {
            observer.on_versions_changed(self.versions());
        }
    }
}

#[derive(Clone)]
struct QueueTrack {
    track_id: String,
    server_id: Option<String>,
    title: String,
    artist: String,
    album: String,
    cover_art_id: Option<String>,
    duration_ms: u64,
    path: Option<String>,
    hint_ext: Option<String>,
    replay_gain: ReplayGainMetadata,
    replay_gain_linear: f32,
}

fn empty_replay_gain() -> ReplayGainMetadata {
    ReplayGainMetadata {
        track_gain_db: None,
        track_peak: None,
        album_gain_db: None,
        album_peak: None,
    }
}

#[derive(Default)]
struct PlayerQueue {
    state: QueueState,
    tracks: HashMap<String, QueueTrack>,
    audio_loaded: bool,
    quality: StreamQualityMode,
    replay_gain_mode: SnapshotReplayGainMode,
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

    fn store_records(&self) -> Vec<QueueTrackRecord> {
        self.state
            .base_ids
            .iter()
            .filter_map(|id| self.tracks.get(id))
            .map(|t| QueueTrackRecord {
                track_id: t.track_id.clone(),
                title: t.title.clone(),
                artist: t.artist.clone(),
                album: t.album.clone(),
                cover_art_id: t.cover_art_id.clone(),
                duration_ms: t.duration_ms,
                path: t.path.clone().unwrap_or_default(),
                hint_ext: t.hint_ext.clone(),
                replay_gain_linear: t.replay_gain_linear,
                server_id: t.server_id.clone(),
            })
            .collect()
    }

    fn prune_unreferenced_tracks(&mut self) {
        let referenced: HashSet<&str> = self.state.base_ids.iter().map(String::as_str).collect();
        self.tracks.retain(|id, _| referenced.contains(id.as_str()));
    }

    fn repeat_snapshot(&self) -> SnapshotRepeatMode {
        match self.state.repeat_mode {
            RepeatMode::Off => SnapshotRepeatMode::Off,
            RepeatMode::All => SnapshotRepeatMode::All,
            RepeatMode::One => SnapshotRepeatMode::One,
        }
    }

    fn hint_ext_for(track: &QueueTrack) -> Option<String> {
        track.hint_ext.clone().or_else(|| {
            track.path.as_deref().and_then(|path| {
                Path::new(path)
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .map(str::to_owned)
            })
        })
    }
}

#[derive(uniffi::Object)]
pub struct ResonanceCore {
    paths: StorePaths,
    writer: Arc<StoreWriter>,
    client: Arc<SubsonicClient>,
    audio_worker: AudioWorker,
    state: Arc<SharedState>,
    credentials: Arc<Mutex<Option<AuthCredentials>>>,
    queue: Arc<Mutex<PlayerQueue>>,
    eq_profiles: Mutex<Vec<EqProfile>>,
    output_rules: Mutex<Vec<OutputRule>>,
    active_route: Mutex<Option<OutputRouteSignature>>,
    active_seek_cap: Arc<Mutex<SeekCapability>>,
    active_stream_control: Arc<Mutex<Option<ActiveStreamControl>>>,
    transcode_seek_generation: Arc<AtomicU64>,
    last_play_request: Arc<Mutex<Option<PlayTrackRequest>>>,
    scrobble_tracker: Arc<Mutex<ScrobbleTracker>>,
    download_cap_bytes: Mutex<u64>,
    audio_handle: ResonanceAudioHandle,
}

#[derive(Clone)]
enum ActiveStreamControl {
    Range(Arc<RangeStreamControl>),
    Transcode(Arc<TranscodeStreamControl>),
}

impl ActiveStreamControl {
    fn cancel(&self) {
        match self {
            Self::Range(control) => control.cancel_current(),
            Self::Transcode(control) => control.cancel(),
        }
    }
}

const TRANSCODE_SEEK_DEBOUNCE_MS: u64 = 100;

#[derive(Clone)]
struct PlayTrackRequest {
    server_id: String,
    track_id: String,
    quality: StreamQuality,
    replay_gain_linear: f32,
    duration_ms: u64,
}

struct PreloadMeta {
    track_id: String,
    source_kind: SnapshotSourceKind,
    source_summary: String,
    seek_cap: SeekCapability,
    seek_kind: SnapshotSeekKind,
    stream_control: Option<ActiveStreamControl>,
}

#[derive(Clone, Default)]
struct ScrobbleTracker {
    track_id: Option<String>,
    started_at_ms: i64,
    scrobbled: bool,
}

impl ScrobbleTracker {
    fn reset(&mut self, track_id: &str, now_ms: i64) {
        self.track_id = Some(track_id.to_string());
        self.started_at_ms = now_ms;
        self.scrobbled = false;
    }
}

fn reset_scrobble_tracker(tracker: &Mutex<ScrobbleTracker>, track_id: &str) {
    lock_unpoison(tracker).reset(track_id, now_ms());
}

struct AudioEventCtx {
    state: Arc<SharedState>,
    queue: Arc<Mutex<PlayerQueue>>,
    audio_tx: mpsc::Sender<AudioCommand>,
    writer: Weak<StoreWriter>,
    client: Arc<SubsonicClient>,
    credentials: Arc<Mutex<Option<AuthCredentials>>>,
    paths: StorePaths,
    active_stream_control: Arc<Mutex<Option<ActiveStreamControl>>>,
    active_seek_cap: Arc<Mutex<SeekCapability>>,
    pending_preload: Arc<Mutex<Option<PreloadMeta>>>,
    last_play_request: Arc<Mutex<Option<PlayTrackRequest>>>,
    scrobble_tracker: Arc<Mutex<ScrobbleTracker>>,
}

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
        *lock_unpoison(&self.state.wake) = Some(observer);
    }

    pub fn clear_wake_observer(&self) {
        *lock_unpoison(&self.state.wake) = None;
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

    /// Searches the locally synced catalog (SQLite FTS5); works offline.
    pub fn search_local(
        &self,
        server_id: String,
        query: String,
        limit: u32,
    ) -> Result<LocalSearchResults, FfiError> {
        self.search_local_inner(&server_id, &query, limit as usize)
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
        self.connect_server_inner(server_url, username, password, salt, false)
            .map_err(FfiError::from)
    }

    /// Connects with an explicit one-time per-server cleartext HTTP acknowledgement.
    /// Public HTTP servers are always refused; the acknowledgement only applies to
    /// loopback/LAN hosts and is persisted with the server row.
    pub fn connect_server_with_insecure(
        &self,
        server_url: String,
        username: String,
        password: String,
        salt: String,
        allow_insecure: bool,
    ) -> Result<ServerCredentials, FfiError> {
        self.connect_server_inner(server_url, username, password, salt, allow_insecure)
            .map_err(FfiError::from)
    }

    /// Reconnects a saved server by pinging with its vaulted token (no password
    /// re-entry) while still enforcing Require HTTPS and explicit HTTP intent.
    pub fn connect_saved_server(
        &self,
        credentials: ServerCredentials,
        allow_insecure: bool,
    ) -> Result<ServerCredentials, FfiError> {
        self.connect_saved_server_inner(credentials, allow_insecure)
            .map_err(FfiError::from)
    }

    /// Restores a Keystore-vaulted server session without network IO.
    pub fn restore_server(&self, credentials: ServerCredentials) -> Result<(), FfiError> {
        self.restore_server_inner(credentials)
            .map_err(FfiError::from)
    }

    /// Returns whether a saved server has a persisted cleartext HTTP acknowledgement.
    pub fn server_allow_insecure(&self, server_id: String) -> Result<bool, FfiError> {
        let conn = open_read_conn(&self.paths.db_path)?;
        LibraryReader::new(&conn)
            .server_allow_insecure(&server_id)
            .map_err(FfiError::from)
    }

    /// Starts OpenSubsonic delta sync on a background worker; progress is published
    /// through the Lane 1 library snapshot and wake observer.
    pub fn start_library_sync(&self, credentials: ServerCredentials) -> Result<(), FfiError> {
        self.start_library_sync_inner(credentials)
            .map_err(FfiError::from)
    }

    /// Fetches cover art through the Rust client (keeping credentials out of UI/Coil)
    /// and returns a stable file URI pointing at the exact-size cache entry.
    pub fn cover_art_url(
        &self,
        cover_art_id: String,
        size_px: u32,
    ) -> Result<Option<String>, FfiError> {
        self.cover_art_url_inner(cover_art_id, size_px)
            .map_err(FfiError::from)
    }

    /// Same Rust-side proxy, returning a plain cache file path instead of a URI.
    pub fn cover_art_path(
        &self,
        cover_art_id: String,
        size_px: u32,
    ) -> Result<Option<String>, FfiError> {
        self.cover_art_cache_path_inner(cover_art_id, size_px, true)
            .map(|path| path.map(|p| p.to_string_lossy().into_owned()))
            .map_err(FfiError::from)
    }

    /// Returns a cached cover URI without any network fetch (offline UI).
    pub fn cached_cover_art_url(
        &self,
        cover_art_id: String,
        size_px: u32,
    ) -> Result<Option<String>, FfiError> {
        self.cover_art_cache_path_inner(cover_art_id, size_px, false)
            .map(|path| path.map(|p| format!("file://{}", p.to_string_lossy())))
            .map_err(FfiError::from)
    }

    pub fn album_tracks(
        &self,
        server_id: String,
        album_id: String,
    ) -> Result<Vec<TrackDto>, FfiError> {
        self.album_tracks_inner(&server_id, &album_id)
            .map_err(FfiError::from)
    }

    /// Resolves and starts playback of a synced track: completed local download
    /// wins, otherwise original-quality range HTTP (or requested transcode mode).
    pub fn play_track(
        &self,
        server_id: String,
        track_id: String,
        quality: StreamQuality,
        replay_gain_linear: f32,
    ) -> Result<(), FfiError> {
        self.play_track_inner(&server_id, &track_id, quality, replay_gain_linear)
            .map_err(FfiError::from)
    }

    /// Plays a synced track with track/album ReplayGain (or off) resolved from
    /// stored ReplayGain tags, including peak-based clipping protection.
    pub fn play_track_with_replay_gain(
        &self,
        server_id: String,
        track_id: String,
        quality: StreamQuality,
        replay_gain_mode: SnapshotReplayGainMode,
    ) -> Result<(), FfiError> {
        self.play_track_with_replay_gain_inner(&server_id, &track_id, quality, replay_gain_mode)
            .map_err(FfiError::from)
    }

    /// Replaces the playback queue with a server context (album/playlist tracks)
    /// and starts at `start_index`. Maintains a durable production queue with
    /// local/download/remote resolution and gapless preload.
    pub fn play_tracks(
        &self,
        server_id: String,
        track_ids: Vec<String>,
        start_index: u32,
        quality: StreamQuality,
        replay_gain_mode: SnapshotReplayGainMode,
    ) -> Result<(), FfiError> {
        self.play_tracks_inner(
            &server_id,
            &track_ids,
            start_index as usize,
            quality,
            replay_gain_mode,
        )
        .map_err(FfiError::from)
    }

    /// Persists the preferred streaming quality for subsequent playback.
    pub fn set_stream_quality(&self, quality: StreamQuality) -> Result<(), FfiError> {
        self.set_stream_quality_inner(quality)
            .map_err(FfiError::from)
    }

    /// Applies and persists the ReplayGain mode live without reloading the stream.
    pub fn set_replay_gain_mode(
        &self,
        replay_gain_mode: SnapshotReplayGainMode,
    ) -> Result<(), FfiError> {
        self.apply_replay_gain_mode(replay_gain_mode)
            .map_err(FfiError::from)
    }

    pub fn retry_playback(&self) -> Result<(), FfiError> {
        self.retry_playback_inner().map_err(FfiError::from)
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

    /// Downloads one synced track at original quality into the local store.
    /// Optionally pins it to a track/album/playlist entity so eviction keeps it.
    pub fn download_track(
        &self,
        server_id: String,
        track_id: String,
        pin_kind: Option<DownloadPinKind>,
        pin_entity_id: Option<String>,
    ) -> Result<(), FfiError> {
        self.download_track_inner(&server_id, &track_id, pin_kind, pin_entity_id)
            .map_err(FfiError::from)
    }

    /// Deletes a completed download if no pin still references it.
    pub fn delete_download(&self, server_id: String, track_id: String) -> Result<(), FfiError> {
        self.delete_download_inner(&server_id, &track_id)
            .map_err(FfiError::from)
    }

    /// Releases an album/playlist/track pin group and deletes tracks left unpinned.
    pub fn delete_download_entity(
        &self,
        server_id: String,
        pin_kind: DownloadPinKind,
        pin_entity_id: String,
    ) -> Result<u64, FfiError> {
        self.delete_download_entity_inner(&server_id, pin_kind, &pin_entity_id)
            .map_err(FfiError::from)
    }

    /// Sets the storage cap and evicts oldest unpinned downloads down to it.
    pub fn set_download_storage_cap_bytes(&self, cap_bytes: u64) -> Result<(), FfiError> {
        self.set_download_storage_cap_inner(cap_bytes)
            .map_err(FfiError::from)
    }

    /// Persists whether Downloads require an unmetered connection (default true).
    pub fn set_wifi_only_downloads(&self, enabled: bool) -> Result<(), FfiError> {
        self.set_bool_preference_inner("wifi_only_downloads", enabled, |s, value| {
            s.wifi_only_downloads = value
        })
        .map_err(FfiError::from)
    }

    /// Persists the public-HTTPS policy (default true).
    pub fn set_require_https(&self, required: bool) -> Result<(), FfiError> {
        self.set_bool_preference_inner("require_https", required, |s, value| {
            s.require_https = value;
        })
        .map_err(FfiError::from)
    }

    /// Persists the explicit scrobbling opt-in (default false).
    pub fn set_scrobble_enabled(&self, enabled: bool) -> Result<(), FfiError> {
        self.set_bool_preference_inner("scrobble_enabled", enabled, |s, value| {
            s.scrobble_enabled = value;
        })
        .map_err(FfiError::from)
    }

    pub fn download_storage_used_bytes(&self) -> Result<u64, FfiError> {
        let conn = open_read_conn(&self.paths.db_path)?;
        DownloadsRepo::new(&conn)
            .total_completed_bytes()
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

    pub fn remove_queue_index(&self, index: u32) -> Result<(), FfiError> {
        self.remove_queue_index_inner(index as usize)
            .map_err(FfiError::from)
    }

    pub fn move_queue_item(&self, from_index: u32, to_index: u32) -> Result<(), FfiError> {
        self.move_queue_item_inner(from_index as usize, to_index as usize)
            .map_err(FfiError::from)
    }

    pub fn update_output_route(&self, route: OutputRoute) {
        self.update_output_route_inner(OutputRouteSignature {
            transport: route.transport,
            device_key: route.device_key,
            display_name: route.display_name,
            max_sample_rate_hz: route.max_sample_rate_hz,
        });
    }

    /// Persists a 5-band (or parametric) EQ profile and applies it if currently active.
    pub fn save_eq_profile(&self, profile: EqProfileSnapshot) -> Result<(), FfiError> {
        self.save_eq_profile_inner(profile).map_err(FfiError::from)
    }

    /// Persists an output-route rule and re-evaluates the active route immediately.
    pub fn save_output_rule(&self, rule: OutputRuleSnapshot) -> Result<(), FfiError> {
        self.save_output_rule_inner(rule).map_err(FfiError::from)
    }

    /// Raw opaque pointer passed straight to Swift/C++ real-time audio render host.
    pub fn audio_engine_handle_ptr(&self) -> u64 {
        (&self.audio_handle as *const ResonanceAudioHandle) as usize as u64
    }

    /// Optimistically stars/unstars a track locally and queues the mutation durably.
    pub fn set_track_starred(
        &self,
        server_id: String,
        track_id: String,
        starred: bool,
    ) -> Result<(), FfiError> {
        self.apply_mutation_inner(&server_id, StoreMutation::SetStarred { track_id, starred })
            .map_err(FfiError::from)
    }

    /// Optimistically rates a track locally (0-5) and queues the mutation durably.
    pub fn set_track_rating(
        &self,
        server_id: String,
        track_id: String,
        rating: u8,
    ) -> Result<(), FfiError> {
        self.apply_mutation_inner(&server_id, StoreMutation::SetRating { track_id, rating })
            .map_err(FfiError::from)
    }

    /// Records a play locally and queues a scrobble mutation durably.
    pub fn scrobble_track(
        &self,
        server_id: String,
        track_id: String,
        played_at_ms: i64,
    ) -> Result<(), FfiError> {
        self.apply_mutation_inner(
            &server_id,
            StoreMutation::Scrobble {
                track_id,
                played_at_ms,
            },
        )
        .map_err(FfiError::from)
    }

    /// Reports the current playhead to the core scrobble threshold check.
    /// Returns true only when this call queued the scrobble mutation.
    pub fn report_playback_position(&self, position_ms: u64) -> Result<bool, FfiError> {
        self.report_playback_position_inner(position_ms)
            .map_err(FfiError::from)
    }

    /// Creates a local placeholder playlist and queues the server create.
    pub fn create_playlist(
        &self,
        server_id: String,
        name: String,
        track_ids: Vec<String>,
    ) -> Result<String, FfiError> {
        let receipt = self
            .apply_mutation_receipt_inner(
                &server_id,
                StoreMutation::CreatePlaylist { name, track_ids },
            )
            .map_err(FfiError::from)?;
        receipt.playlist_id.ok_or_else(|| {
            FfiError::from(AppError::new(
                ErrorCode::Storage,
                "playlist creation did not return a local id",
                false,
            ))
        })
    }

    pub fn add_playlist_track(
        &self,
        server_id: String,
        playlist_id: String,
        track_id: String,
    ) -> Result<(), FfiError> {
        self.apply_mutation_inner(
            &server_id,
            StoreMutation::AddPlaylistTrack {
                playlist_id,
                track_id,
            },
        )
        .map_err(FfiError::from)
    }

    pub fn remove_playlist_track(
        &self,
        server_id: String,
        playlist_id: String,
        index: u32,
    ) -> Result<(), FfiError> {
        self.apply_mutation_inner(
            &server_id,
            StoreMutation::RemovePlaylistTrack { playlist_id, index },
        )
        .map_err(FfiError::from)
    }

    /// Flushes pending mutations through the active server session. Called by
    /// Android when connectivity returns or the app foregrounds.
    pub fn flush_outbox(
        &self,
        server_id: String,
        ignore_backoff: bool,
    ) -> Result<OutboxFlushSummary, FfiError> {
        self.flush_outbox_inner(&server_id, ignore_backoff)
            .map_err(FfiError::from)
    }

    /// Moves failed conflicts back to pending so the next flush retries them.
    pub fn retry_failed_mutations(&self, server_id: String) -> Result<u64, FfiError> {
        self.retry_failed_mutations_inner(&server_id)
            .map_err(FfiError::from)
    }
}

impl ResonanceCore {
    fn open_inner(db_path: String, downloads_dir: String, covers_dir: String) -> AppResult<Self> {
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
        let audio_tx = audio_worker.command_sender();

        let mut restored_queue = PlayerQueue::default();
        let (
            restored,
            mut restored_profiles,
            restored_rules,
            persisted_cap,
            persisted_cleartext,
            restored_quality,
            restored_rg_mode,
            persisted_wifi_only,
            persisted_require_https,
            persisted_scrobble,
            persisted_active_server,
        ) = {
            let conn = open_read_conn(&paths.db_path)?;
            let reader = LibraryReader::new(&conn);
            let cap = reader
                .setting("download_storage_cap_bytes")?
                .and_then(|raw| raw.parse::<u64>().ok())
                .filter(|value| *value > 0)
                .unwrap_or(DEFAULT_DOWNLOAD_CAP_BYTES);
            let cleartext = reader
                .setting("active_cleartext_http")?
                .map(|v| v == "1")
                .unwrap_or(false);
            let quality = reader
                .setting("playback_quality")?
                .and_then(|raw| parse_stream_quality_setting(&raw))
                .unwrap_or(StreamQuality::Original);
            let rg_mode = reader
                .setting("replay_gain_mode")?
                .and_then(|raw| parse_replay_gain_setting(&raw))
                .unwrap_or(SnapshotReplayGainMode::Album);
            let wifi_only = reader
                .setting("wifi_only_downloads")?
                .map(|raw| parse_bool_setting(&raw, DEFAULT_WIFI_ONLY_DOWNLOADS))
                .unwrap_or(DEFAULT_WIFI_ONLY_DOWNLOADS);
            let require_https = reader
                .setting("require_https")?
                .map(|raw| parse_bool_setting(&raw, DEFAULT_REQUIRE_HTTPS))
                .unwrap_or(DEFAULT_REQUIRE_HTTPS);
            let scrobble = reader
                .setting("scrobble_enabled")?
                .map(|raw| parse_bool_setting(&raw, DEFAULT_SCROBBLE_ENABLED))
                .unwrap_or(DEFAULT_SCROBBLE_ENABLED);
            let active_server = reader.setting("active_server_id")?;
            (
                load_player_queue(&conn)?,
                load_eq_profiles(&conn)?,
                load_output_rules(&conn)?,
                cap,
                cleartext,
                quality,
                rg_mode,
                wifi_only,
                require_https,
                scrobble,
                active_server,
            )
        };
        if !restored_profiles.iter().any(|p| p.id == "flat") {
            let flat = EqProfile::flat();
            write_call(&writer, |reply| WriteCommand::SaveEqProfile {
                profile: flat.clone(),
                reply,
            })?;
            restored_profiles.insert(0, flat);
        }
        restored_queue.quality = stream_quality_to_mode(restored_quality);
        restored_queue.replay_gain_mode = restored_rg_mode;
        if let Some(persisted) = restored {
            restored_queue.state = persisted.state;
            let conn = open_read_conn(&paths.db_path)?;
            let reader = LibraryReader::new(&conn);
            for record in persisted.tracks {
                let path = if record.path.trim().is_empty() {
                    None
                } else {
                    Some(record.path)
                };
                let mut queued = QueueTrack {
                    track_id: record.track_id,
                    server_id: record.server_id,
                    title: record.title,
                    artist: record.artist,
                    album: record.album,
                    cover_art_id: record.cover_art_id,
                    duration_ms: record.duration_ms,
                    path,
                    hint_ext: record.hint_ext,
                    replay_gain: empty_replay_gain(),
                    replay_gain_linear: record.replay_gain_linear,
                };
                if let Some(server_id) = queued.server_id.as_deref() {
                    if let Some(track) = reader.track(server_id, &queued.track_id)? {
                        queued.replay_gain = track.replay_gain;
                        if queued.hint_ext.is_none() {
                            queued.hint_ext = codec_hint_ext(track.codec).map(str::to_owned);
                        }
                        queued.replay_gain_linear = select_replay_gain(
                            replay_gain_mode_to_domain(restored_rg_mode),
                            &queued.replay_gain,
                            0.0,
                            true,
                        )
                        .linear_gain;
                    }
                }
                restored_queue
                    .tracks
                    .insert(queued.track_id.clone(), queued);
            }
        }
        let initial_playback = restored_playback_snapshot(&restored_queue);
        let queue = Arc::new(Mutex::new(restored_queue));
        let initial_eq_profiles: Vec<EqProfileSnapshot> = restored_profiles
            .iter()
            .map(eq_profile_to_snapshot)
            .collect();
        let initial_output_rules: Vec<OutputRuleSnapshot> =
            restored_rules.iter().map(output_rule_to_snapshot).collect();

        let state = Arc::new(SharedState {
            library_version: AtomicU64::new(1),
            playback_version: AtomicU64::new(1),
            library_snap: Mutex::new(LibrarySnapshot {
                version: 1,
                cleartext_http: persisted_cleartext,
                download_storage_cap_bytes: persisted_cap,
                stream_quality: restored_quality,
                replay_gain_mode: restored_rg_mode,
                wifi_only_downloads: persisted_wifi_only,
                require_https: persisted_require_https,
                scrobble_enabled: persisted_scrobble,
                active_server_id: persisted_active_server,
                eq_profiles: initial_eq_profiles,
                output_rules: initial_output_rules,
                ..Default::default()
            }),
            playback_snap: Mutex::new(initial_playback),
            wake: Mutex::new(None),
            sync_in_flight: AtomicBool::new(false),
            load_token: AtomicU64::new(0),
        });

        let credentials = Arc::new(Mutex::new(None));
        let active_stream_control = Arc::new(Mutex::new(None));
        let active_seek_cap = Arc::new(Mutex::new(SeekCapability::ExactLocal));
        let pending_preload = Arc::new(Mutex::new(None));
        let last_play_request = Arc::new(Mutex::new(None));
        let scrobble_tracker = Arc::new(Mutex::new(ScrobbleTracker::default()));

        // Bridge non-RT AudioEvent notifications into immutable Lane 2 snapshots,
        // resolving gapless preload/advance against the live queue.
        let event_ctx = Arc::new(AudioEventCtx {
            state: Arc::clone(&state),
            queue: Arc::clone(&queue),
            audio_tx: audio_tx.clone(),
            writer: Arc::downgrade(&writer),
            client: Arc::clone(&client),
            credentials: Arc::clone(&credentials),
            paths: paths.clone(),
            active_stream_control: Arc::clone(&active_stream_control),
            active_seek_cap: Arc::clone(&active_seek_cap),
            pending_preload: Arc::clone(&pending_preload),
            last_play_request: Arc::clone(&last_play_request),
            scrobble_tracker: Arc::clone(&scrobble_tracker),
        });
        let _ = thread::Builder::new()
            .name("resonance-audio-events".into())
            .spawn(move || {
                while let Ok(evt) = event_rx.recv() {
                    handle_audio_event(evt, &event_ctx);
                }
            });

        let audio_handle = ResonanceAudioHandle::new(render);

        Ok(Self {
            paths,
            writer,
            client,
            audio_worker,
            state,
            credentials,
            queue,
            eq_profiles: Mutex::new(restored_profiles),
            output_rules: Mutex::new(restored_rules),
            active_route: Mutex::new(None),
            active_seek_cap,
            active_stream_control,
            transcode_seek_generation: Arc::new(AtomicU64::new(0)),
            last_play_request,
            scrobble_tracker,
            download_cap_bytes: Mutex::new(persisted_cap),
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
        allow_insecure: bool,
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
        let require_https = self.state.library_snapshot().require_https;
        resonance_sync::validate_server_url_with_policy(
            &server_url,
            allow_insecure,
            require_https,
        )?;
        let creds = AuthCredentials::from_password_with_policy(
            server_url,
            username,
            password.as_str(),
            salt,
            allow_insecure,
            require_https,
        );
        let runtime = shared_runtime()?;
        let response = runtime.block_on(self.client.ping(&creds))?;
        let open_subsonic = response
            .get("openSubsonic")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let capabilities = runtime.block_on(self.client.detect_capabilities(&creds, open_subsonic));
        self.activate_connected_server(creds, open_subsonic, &capabilities)
    }

    fn connect_saved_server_inner(
        &self,
        credentials: ServerCredentials,
        allow_insecure: bool,
    ) -> AppResult<ServerCredentials> {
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
        let require_https = self.state.library_snapshot().require_https;
        resonance_sync::validate_server_url_with_policy(
            &credentials.server_url,
            allow_insecure,
            require_https,
        )?;
        let creds = AuthCredentials {
            server_url: credentials.server_url,
            username: credentials.username,
            token_hex: credentials.token_hex,
            salt: credentials.salt,
            allow_insecure,
            require_https,
        };
        let runtime = shared_runtime()?;
        let response = runtime.block_on(self.client.ping(&creds))?;
        let open_subsonic = response
            .get("openSubsonic")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let capabilities = runtime.block_on(self.client.detect_capabilities(&creds, open_subsonic));
        self.activate_connected_server(creds, open_subsonic, &capabilities)
    }

    fn activate_connected_server(
        &self,
        creds: AuthCredentials,
        open_subsonic: bool,
        capabilities: &DetectedCapabilities,
    ) -> AppResult<ServerCredentials> {
        let server_id = creds.server_id();
        self.upsert_server_metadata(&creds, open_subsonic, capabilities, now_ms())?;
        let counts = self.current_counts(&server_id)?;
        let cleartext = creds
            .server_url
            .trim()
            .to_ascii_lowercase()
            .starts_with("http://");
        self.persist_active_cleartext(cleartext)?;
        self.persist_active_server(&server_id)?;
        set_active_credentials(&self.credentials, creds.clone())?;
        self.state.bump_library(|s| {
            apply_counts(s, counts);
            s.syncing = false;
            s.sync_phase = SnapshotSyncPhase::Idle;
            s.sync_completed = 0;
            s.sync_total = 0;
            s.sync_error = None;
            s.active_server_id = Some(server_id.clone());
            s.cleartext_http = cleartext;
        });
        self.refresh_downloads(&server_id);
        self.refresh_outbox_snapshot(&server_id);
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
        let server_id = AuthCredentials {
            server_url: credentials.server_url.clone(),
            username: credentials.username.clone(),
            token_hex: credentials.token_hex.clone(),
            salt: credentials.salt.clone(),
            allow_insecure: false,
            require_https: true,
        }
        .server_id();
        let (stored_caps, allow_insecure) = {
            let conn = open_read_conn(&self.paths.db_path)?;
            let reader = LibraryReader::new(&conn);
            (
                reader.server_capabilities(&server_id)?.unwrap_or_default(),
                reader.server_allow_insecure(&server_id)?,
            )
        };
        let require_https = self.state.library_snapshot().require_https;
        resonance_sync::validate_server_url_with_policy(
            &credentials.server_url,
            allow_insecure,
            require_https,
        )?;
        let creds = AuthCredentials {
            server_url: credentials.server_url,
            username: credentials.username,
            token_hex: credentials.token_hex,
            salt: credentials.salt,
            allow_insecure,
            require_https,
        };
        self.upsert_server_metadata(&creds, stored_caps.open_subsonic, &stored_caps, now_ms())?;
        let counts = self.current_counts(&server_id)?;
        let cleartext = creds
            .server_url
            .trim()
            .to_ascii_lowercase()
            .starts_with("http://");
        self.persist_active_cleartext(cleartext)?;
        self.persist_active_server(&server_id)?;
        set_active_credentials(&self.credentials, creds)?;
        self.state.bump_library(|s| {
            apply_counts(s, counts);
            s.syncing = false;
            s.sync_phase = SnapshotSyncPhase::Idle;
            s.sync_completed = 0;
            s.sync_total = 0;
            s.sync_error = None;
            s.active_server_id = Some(server_id.clone());
            s.cleartext_http = cleartext;
        });
        self.refresh_downloads(&server_id);
        self.refresh_outbox_snapshot(&server_id);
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
        let server_id = AuthCredentials {
            server_url: credentials.server_url.clone(),
            username: credentials.username.clone(),
            token_hex: credentials.token_hex.clone(),
            salt: credentials.salt.clone(),
            allow_insecure: false,
            require_https: true,
        }
        .server_id();
        let (stored_caps, allow_insecure) = {
            let conn = open_read_conn(&self.paths.db_path)?;
            let reader = LibraryReader::new(&conn);
            (
                reader.server_capabilities(&server_id)?.unwrap_or_default(),
                reader.server_allow_insecure(&server_id)?,
            )
        };
        let require_https = self.state.library_snapshot().require_https;
        resonance_sync::validate_server_url_with_policy(
            &credentials.server_url,
            allow_insecure,
            require_https,
        )?;
        let creds = AuthCredentials {
            server_url: credentials.server_url,
            username: credentials.username,
            token_hex: credentials.token_hex,
            salt: credentials.salt,
            allow_insecure,
            require_https,
        };
        self.upsert_server_metadata(&creds, stored_caps.open_subsonic, &stored_caps, now_ms())?;
        let counts = self.current_counts(&server_id)?;
        let cleartext = creds
            .server_url
            .trim()
            .to_ascii_lowercase()
            .starts_with("http://");
        self.persist_active_cleartext(cleartext)?;
        self.persist_active_server(&server_id)?;
        set_active_credentials(&self.credentials, creds.clone())?;
        self.state.bump_library(|s| {
            apply_counts(s, counts);
            s.syncing = true;
            s.sync_phase = SnapshotSyncPhase::Artists;
            s.sync_completed = 0;
            s.sync_total = 0;
            s.sync_error = None;
            s.active_server_id = Some(server_id.clone());
            s.cleartext_http = cleartext;
        });
        self.refresh_downloads(&server_id);
        self.refresh_outbox_snapshot(&server_id);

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

    fn cover_art_url_inner(&self, cover_art_id: String, size_px: u32) -> AppResult<Option<String>> {
        let Some(path) = self.cover_art_cache_path_inner(cover_art_id, size_px, true)? else {
            return Ok(None);
        };
        // Cache path is local-only; UI/Coil never receives credentialed server URLs.
        Ok(Some(format!("file://{}", path.to_string_lossy())))
    }

    fn cover_art_cache_path_inner(
        &self,
        cover_art_id: String,
        size_px: u32,
        allow_network: bool,
    ) -> AppResult<Option<PathBuf>> {
        if cover_art_id.trim().is_empty() {
            return Ok(None);
        }
        let creds = lock_unpoison(&self.credentials).clone();
        let server_id = creds
            .as_ref()
            .map(AuthCredentials::server_id)
            .or_else(|| self.state.library_snapshot().active_server_id);
        let Some(server_id) = server_id else {
            return Ok(None);
        };
        let size = size_px.clamp(16, 2048);
        let key = format!("{}\0{}\0{}", server_id, cover_art_id, size);
        let cache_path = self.paths.covers_dir.join(format!(
            "{:016x}-{:016x}-{}.img",
            fnv64(key.as_bytes()),
            fnv64(cover_art_id.as_bytes()),
            size
        ));
        if cache_path.metadata().map(|m| m.len() > 0).unwrap_or(false) {
            return Ok(Some(cache_path));
        }
        if !allow_network {
            return Ok(None);
        }
        let Some(creds) = creds else {
            return Ok(None);
        };
        let size_str = size.to_string();
        let url = self.client.build_endpoint_url(
            &creds,
            "getCoverArt",
            &[("id", &cover_art_id), ("size", &size_str)],
        )?;
        let bytes = shared_runtime()?.block_on(async {
            let _permit = self
                .client
                .cover_semaphore()
                .acquire_owned()
                .await
                .map_err(|_| AppError::new(ErrorCode::Cancelled, "cover art gate closed", false))?;
            let response =
                self.client.http().get(url).send().await.map_err(|_| {
                    AppError::new(ErrorCode::Network, "cover art request failed", true)
                })?;
            let status = response.status();
            if !status.is_success() {
                return Err(AppError::new(
                    ErrorCode::Network,
                    format!("cover art HTTP {}", status.as_u16()),
                    status.is_server_error(),
                ));
            }
            if response.content_length().unwrap_or(0) > 16 * 1024 * 1024 {
                return Err(AppError::new(
                    ErrorCode::Storage,
                    "cover art response too large",
                    false,
                ));
            }
            let bytes = response
                .bytes()
                .await
                .map_err(|_| AppError::new(ErrorCode::Network, "cover art body failed", true))?;
            if bytes.len() > 16 * 1024 * 1024 {
                return Err(AppError::new(
                    ErrorCode::Storage,
                    "cover art response too large",
                    false,
                ));
            }
            Ok(bytes.to_vec())
        })?;
        std::fs::create_dir_all(&self.paths.covers_dir).map_err(|e| {
            AppError::new(ErrorCode::Storage, format!("cover cache dir: {e}"), false)
        })?;
        let tmp = cache_path.with_extension(format!("{}.tmp", std::process::id()));
        {
            let mut file = std::fs::File::create(&tmp).map_err(|e| {
                AppError::new(
                    ErrorCode::Storage,
                    format!("cover cache create: {e}"),
                    false,
                )
            })?;
            file.write_all(&bytes).map_err(|e| {
                AppError::new(ErrorCode::Storage, format!("cover cache write: {e}"), false)
            })?;
        }
        std::fs::rename(&tmp, &cache_path).map_err(|e| {
            AppError::new(
                ErrorCode::Storage,
                format!("cover cache rename: {e}"),
                false,
            )
        })?;
        Ok(Some(cache_path))
    }

    fn persist_active_server(&self, server_id: &str) -> AppResult<()> {
        write_call(&self.writer, |reply| WriteCommand::SetSetting {
            key: "active_server_id".to_string(),
            value: server_id.to_string(),
            now_ms: now_ms(),
            reply,
        })
    }

    fn persist_active_cleartext(&self, cleartext: bool) -> AppResult<()> {
        let key = "active_cleartext_http".to_string();
        let value = if cleartext { "1" } else { "0" }.to_string();
        let now = now_ms();
        write_call(&self.writer, |reply| WriteCommand::SetSetting {
            key,
            value,
            now_ms: now,
            reply,
        })
    }

    fn upsert_server_metadata(
        &self,
        creds: &AuthCredentials,
        open_subsonic: bool,
        capabilities: &DetectedCapabilities,
        last_active_at: i64,
    ) -> AppResult<()> {
        let (reply, rx) = mpsc::channel();
        self.writer.send(WriteCommand::UpsertServer {
            server_id: creds.server_id(),
            url: creds.server_url.clone(),
            username: creds.username.clone(),
            open_subsonic,
            allow_insecure: creds.allow_insecure,
            capabilities_json: serde_json::to_string(capabilities).unwrap_or_else(|_| "{}".into()),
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

    fn album_tracks_inner(&self, server_id: &str, album_id: &str) -> AppResult<Vec<TrackDto>> {
        let conn = open_read_conn(&self.paths.db_path)?;
        let tracks = LibraryReader::new(&conn).album_tracks(server_id, album_id)?;
        Ok(tracks
            .into_iter()
            .map(|t| TrackDto {
                id: t.id,
                title: t.title,
                artist: t.artist,
                album: t.album,
                track_number: t.track_number,
                duration_ms: t.duration_ms,
                cover_art_id: t.cover_art_id,
                codec: codec_label(t.codec).to_string(),
                starred: t.starred_at_ms.is_some(),
                rating: t.rating.unwrap_or(0),
            })
            .collect())
    }

    fn search_local_inner(
        &self,
        server_id: &str,
        query: &str,
        limit: usize,
    ) -> AppResult<LocalSearchResults> {
        let limit = limit.clamp(1, 100);
        let conn = open_read_conn(&self.paths.db_path)?;
        let reader = LibraryReader::new(&conn);
        let hits = reader.search_ids(server_id, query, 100)?;
        let mut albums = Vec::new();
        let mut tracks = Vec::new();
        for (kind, id) in hits {
            if kind == "album" && albums.len() < limit {
                if let Some(album) = reader.album(server_id, &id)? {
                    albums.push(AlbumCardDto {
                        id: album.id,
                        name: album.name,
                        artist: album.artist,
                        year: album.year.map(|y| y as u32),
                        cover_art_id: album.cover_art_id,
                        track_count: album.track_count,
                    });
                }
            } else if kind == "track" && tracks.len() < limit {
                if let Some(track) = reader.track(server_id, &id)? {
                    tracks.push(TrackDto {
                        id: track.id,
                        title: track.title,
                        artist: track.artist,
                        album: track.album,
                        track_number: track.track_number,
                        duration_ms: track.duration_ms,
                        cover_art_id: track.cover_art_id,
                        codec: codec_label(track.codec).to_string(),
                        starred: track.starred_at_ms.is_some(),
                        rating: track.rating.unwrap_or(0),
                    });
                }
            }
            if albums.len() >= limit && tracks.len() >= limit {
                break;
            }
        }
        Ok(LocalSearchResults { albums, tracks })
    }

    fn active_credentials(&self, server_id: &str) -> AppResult<AuthCredentials> {
        let creds = lock_unpoison(&self.credentials).clone().ok_or_else(|| {
            AppError::new(
                ErrorCode::InvalidState,
                "no active server session for playback",
                false,
            )
        })?;
        if creds.server_id() != server_id {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                "server session is no longer active",
                false,
            ));
        }
        Ok(creds)
    }

    fn retry_playback_inner(&self) -> AppResult<()> {
        let request = lock_unpoison(&self.last_play_request)
            .clone()
            .ok_or_else(|| AppError::new(ErrorCode::InvalidState, "nothing to retry", false))?;
        self.play_track_inner(
            &request.server_id,
            &request.track_id,
            request.quality,
            request.replay_gain_linear,
        )
    }

    fn play_track_with_replay_gain_inner(
        &self,
        server_id: &str,
        track_id: &str,
        quality: StreamQuality,
        replay_gain_mode: SnapshotReplayGainMode,
    ) -> AppResult<()> {
        let conn = open_read_conn(&self.paths.db_path)?;
        let track = LibraryReader::new(&conn)
            .track(server_id, track_id)?
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::NotFound,
                    "track metadata is missing from the library store",
                    false,
                )
            })?;
        drop(conn);
        let mode = replay_gain_mode_to_domain(replay_gain_mode);
        let decision = select_replay_gain(mode, &track.replay_gain, 0.0, true);
        self.play_track_inner(server_id, track_id, quality, decision.linear_gain)?;
        {
            let mut queue = lock_unpoison(&self.queue);
            queue.quality = stream_quality_to_mode(quality);
            queue.replay_gain_mode = replay_gain_mode;
        }
        let now = now_ms();
        for (key, value) in [
            (
                "playback_quality".to_string(),
                format_stream_quality_setting(quality),
            ),
            (
                "replay_gain_mode".to_string(),
                format_replay_gain_setting(replay_gain_mode),
            ),
        ] {
            write_call(&self.writer, |reply| WriteCommand::SetSetting {
                key,
                value,
                now_ms: now,
                reply,
            })?;
        }
        self.state.bump_library(|s| {
            s.stream_quality = quality;
            s.replay_gain_mode = replay_gain_mode;
        });
        self.state
            .bump_playback(|s| s.replay_gain_mode = replay_gain_mode);
        Ok(())
    }

    fn set_stream_quality_inner(&self, quality: StreamQuality) -> AppResult<()> {
        lock_unpoison(&self.queue).quality = stream_quality_to_mode(quality);
        write_call(&self.writer, |reply| WriteCommand::SetSetting {
            key: "playback_quality".into(),
            value: format_stream_quality_setting(quality),
            now_ms: now_ms(),
            reply,
        })?;
        self.state.bump_library(|s| s.stream_quality = quality);
        Ok(())
    }

    fn play_tracks_inner(
        &self,
        server_id: &str,
        track_ids: &[String],
        start_index: usize,
        quality: StreamQuality,
        replay_gain_mode: SnapshotReplayGainMode,
    ) -> AppResult<()> {
        if track_ids.is_empty() {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                "queue cannot be empty",
                false,
            ));
        }
        if start_index >= track_ids.len() {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                "queue start index is out of range",
                false,
            ));
        }
        let mode = replay_gain_mode_to_domain(replay_gain_mode);
        let (mut ids, mut by_id) = (
            Vec::with_capacity(track_ids.len()),
            HashMap::with_capacity(track_ids.len()),
        );
        {
            let conn = open_read_conn(&self.paths.db_path)?;
            let reader = LibraryReader::new(&conn);
            for track_id in track_ids {
                if by_id.contains_key(track_id) {
                    return Err(AppError::new(
                        ErrorCode::InvalidState,
                        "queue contains duplicate track id",
                        false,
                    ));
                }
                let track = reader.track(server_id, track_id)?.ok_or_else(|| {
                    AppError::new(
                        ErrorCode::NotFound,
                        "queue track metadata is missing from the library store",
                        false,
                    )
                })?;
                let decision = select_replay_gain(mode, &track.replay_gain, 0.0, true);
                ids.push(track.id.clone());
                by_id.insert(
                    track.id.clone(),
                    QueueTrack {
                        track_id: track.id,
                        server_id: Some(server_id.to_string()),
                        title: track.title,
                        artist: track.artist,
                        album: track.album,
                        cover_art_id: track.cover_art_id,
                        duration_ms: track.duration_ms,
                        path: None,
                        hint_ext: codec_hint_ext(track.codec).map(str::to_owned),
                        replay_gain: track.replay_gain,
                        replay_gain_linear: decision.linear_gain,
                    },
                );
            }
        }
        let quality_mode = stream_quality_to_mode(quality);
        let (state_copy, records) = {
            let mut queue = lock_unpoison(&self.queue);
            queue.tracks = by_id;
            queue.state = QueueState::default();
            queue.state.set_queue(ids, start_index);
            queue.quality = quality_mode;
            queue.replay_gain_mode = replay_gain_mode;
            queue.audio_loaded = false;
            (queue.state.clone(), queue.store_records())
        };
        save_player_queue(&self.writer, &state_copy, &records)?;
        let now = now_ms();
        for (key, value) in [
            (
                "playback_quality".to_string(),
                format_stream_quality_setting(quality),
            ),
            (
                "replay_gain_mode".to_string(),
                format_replay_gain_setting(replay_gain_mode),
            ),
        ] {
            write_call(&self.writer, |reply| WriteCommand::SetSetting {
                key,
                value,
                now_ms: now,
                reply,
            })?;
        }
        self.state.bump_library(|s| {
            s.stream_quality = quality;
            s.replay_gain_mode = replay_gain_mode;
        });
        self.state
            .bump_playback(|s| s.replay_gain_mode = replay_gain_mode);
        if !self.dispatch_current_track()? {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                "queue has no current track",
                false,
            ));
        }
        Ok(())
    }

    fn play_track_inner(
        &self,
        server_id: &str,
        track_id: &str,
        quality: StreamQuality,
        replay_gain_linear: f32,
    ) -> AppResult<()> {
        let conn = open_read_conn(&self.paths.db_path)?;
        let reader = LibraryReader::new(&conn);
        let track = reader.track(server_id, track_id)?.ok_or_else(|| {
            AppError::new(
                ErrorCode::NotFound,
                "track metadata is missing from the library store",
                false,
            )
        })?;
        let local_path = DownloadsRepo::new(&conn).completed_local_path(server_id, track_id)?;
        let server_caps = reader.server_capabilities(server_id)?.unwrap_or_default();
        drop(conn);
        if local_path.is_some() {
            let _ = self.writer.send(WriteCommand::TouchDownload {
                server_id: server_id.to_string(),
                track_id: track_id.to_string(),
                now_ms: now_ms(),
            });
        }

        *lock_unpoison(&self.last_play_request) = Some(PlayTrackRequest {
            server_id: server_id.to_string(),
            track_id: track_id.to_string(),
            quality,
            replay_gain_linear,
            duration_ms: track.duration_ms,
        });

        let mode = match quality {
            StreamQuality::Original => StreamQualityMode::Original,
            StreamQuality::Mp3Transcode { max_bitrate_kbps } => {
                StreamQualityMode::Mp3Transcode { max_bitrate_kbps }
            }
        };
        if let Some(local_path) = local_path {
            let source = match LocalFileSource::open(Path::new(&local_path)) {
                Ok(source) => source,
                Err(err) => {
                    return self.fail_play(
                        &track,
                        SnapshotSourceKind::LocalDownload,
                        SnapshotSeekKind::ExactLocal,
                        err,
                    );
                }
            };
            let hint_ext = Path::new(&local_path)
                .extension()
                .and_then(|ext| ext.to_str())
                .map(str::to_owned)
                .or_else(|| codec_hint_ext(track.codec).map(str::to_owned));
            return self.dispatch_selected_track(
                &track,
                Box::new(source),
                hint_ext,
                replay_gain_linear,
                SnapshotSourceKind::LocalDownload,
                None,
            );
        }
        let creds = match self.active_credentials(server_id) {
            Ok(creds) => creds,
            Err(err) => {
                return self.fail_play(
                    &track,
                    source_kind_for_mode(mode),
                    seek_kind_for_mode(mode),
                    err,
                );
            }
        };
        let resolved = match resolve_playback_source(None, &self.client, &creds, track_id, mode) {
            Ok(source) => source,
            Err(err) => {
                return self.fail_play(
                    &track,
                    source_kind_for_mode(mode),
                    seek_kind_for_mode(mode),
                    err,
                );
            }
        };

        match resolved {
            ResolvedPlaybackSource::LocalDownload { path } => {
                let source = match LocalFileSource::open(Path::new(&path)) {
                    Ok(source) => source,
                    Err(err) => {
                        return self.fail_play(
                            &track,
                            SnapshotSourceKind::LocalDownload,
                            SnapshotSeekKind::ExactLocal,
                            err,
                        );
                    }
                };
                let hint_ext = Path::new(&path)
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .map(str::to_owned)
                    .or_else(|| codec_hint_ext(track.codec).map(str::to_owned));
                self.dispatch_selected_track(
                    &track,
                    Box::new(source),
                    hint_ext,
                    replay_gain_linear,
                    SnapshotSourceKind::LocalDownload,
                    None,
                )
            }
            ResolvedPlaybackSource::RemoteOriginal { url } => {
                let stream_slots = self.client.stream_semaphore_for(&url);
                let source = match RangeHttpByteSource::open(
                    self.client.http().clone(),
                    shared_runtime()?.handle().clone(),
                    url,
                    stream_slots,
                ) {
                    Ok(source) => source,
                    Err(err) => {
                        let app_err = AppError::new(
                            ErrorCode::Network,
                            format!("remote stream unavailable: {err}"),
                            stream_error_retryable(err.kind()),
                        );
                        return self.fail_play(
                            &track,
                            SnapshotSourceKind::RemoteOriginal,
                            SnapshotSeekKind::RangeHttp,
                            app_err,
                        );
                    }
                };
                let control = source.control();
                self.dispatch_selected_track(
                    &track,
                    Box::new(source),
                    codec_hint_ext(track.codec).map(str::to_owned),
                    replay_gain_linear,
                    SnapshotSourceKind::RemoteOriginal,
                    Some(ActiveStreamControl::Range(control)),
                )
            }
            ResolvedPlaybackSource::RemoteTranscode {
                url,
                max_bitrate_kbps,
            } => {
                let supports_offset = server_caps.transcode_offset;
                let stream_slots = self.client.stream_semaphore_for(&url);
                let source = match TranscodeHttpByteSource::open(
                    self.client.http().clone(),
                    shared_runtime()?.handle().clone(),
                    url,
                    stream_slots,
                    supports_offset,
                    max_bitrate_kbps,
                ) {
                    Ok(source) => source,
                    Err(err) => {
                        let app_err = AppError::new(
                            ErrorCode::Network,
                            format!("remote transcode unavailable: {err}"),
                            stream_error_retryable(err.kind()),
                        );
                        let seek_kind = if supports_offset {
                            SnapshotSeekKind::TranscodeOffset
                        } else {
                            SnapshotSeekKind::BufferedOnly
                        };
                        return self.fail_play(
                            &track,
                            SnapshotSourceKind::RemoteTranscode,
                            seek_kind,
                            app_err,
                        );
                    }
                };
                let control = source.control();
                self.dispatch_selected_track(
                    &track,
                    Box::new(source),
                    Some("mp3".into()),
                    replay_gain_linear,
                    SnapshotSourceKind::RemoteTranscode,
                    Some(ActiveStreamControl::Transcode(control)),
                )
            }
        }
    }

    fn dispatch_selected_track(
        &self,
        track: &Track,
        source: Box<dyn ByteSource>,
        hint_ext: Option<String>,
        replay_gain_linear: f32,
        source_kind: SnapshotSourceKind,
        stream_control: Option<ActiveStreamControl>,
    ) -> AppResult<()> {
        let source_summary = source_summary_for_track(source_kind, track.codec);
        let seek_cap = source.seek_capability();
        let seek_kind = match seek_cap {
            SeekCapability::ExactLocal => SnapshotSeekKind::ExactLocal,
            SeekCapability::RangeHttp => SnapshotSeekKind::RangeHttp,
            SeekCapability::TranscodeOffset => SnapshotSeekKind::TranscodeOffset,
            SeekCapability::BufferedOnly { .. } => SnapshotSeekKind::BufferedOnly,
        };
        let max_seekable_ms = match seek_cap {
            SeekCapability::BufferedOnly { max_seekable_ms } => max_seekable_ms,
            _ => track.duration_ms,
        };
        // A directly selected remote/download track replaces any local queue.
        *lock_unpoison(&self.queue) = PlayerQueue::default();
        reset_scrobble_tracker(&self.scrobble_tracker, &track.id);
        self.replace_stream_control(stream_control);
        let token = self.state.load_token.fetch_add(1, Ordering::AcqRel) + 1;
        *lock_unpoison(&self.active_seek_cap) = seek_cap;
        if let Err(err) = self.audio_worker.send(AudioCommand::LoadActive {
            source,
            hint_ext,
            replay_gain_linear,
            autoplay: true,
            token,
            track_id: track.id.clone(),
            start_position_ms: 0,
            queue_version: 0,
        }) {
            return self.fail_play(track, source_kind, seek_kind, err);
        }
        let queue_item = queue_track_snapshot(track);
        self.state.bump_playback(|s| {
            fill_track_metadata(s, track);
            s.queue = vec![queue_item];
            s.queue_index = 0;
            s.is_playing = true;
            s.is_buffering = true;
            s.phase = SnapshotPlaybackPhase::Buffering;
            s.seek_kind = seek_kind;
            s.max_seekable_ms = max_seekable_ms;
            s.source_kind = Some(source_kind);
            s.source_summary = Some(source_summary);
            s.signal_summary = None;
            s.error_message = None;
        });
        Ok(())
    }

    fn replace_stream_control(&self, control: Option<ActiveStreamControl>) {
        let previous = std::mem::replace(&mut *lock_unpoison(&self.active_stream_control), control);
        if let Some(previous) = previous {
            previous.cancel();
        }
    }

    fn take_stream_control(&self) -> Option<ActiveStreamControl> {
        lock_unpoison(&self.active_stream_control).take()
    }

    fn fail_play<T>(
        &self,
        track: &Track,
        source_kind: SnapshotSourceKind,
        seek_kind: SnapshotSeekKind,
        err: AppError,
    ) -> AppResult<T> {
        self.record_play_failure(
            track,
            source_kind,
            source_summary_for_track(source_kind, track.codec),
            seek_kind,
            &err.message,
        );
        Err(err)
    }

    fn record_play_failure(
        &self,
        track: &Track,
        source_kind: SnapshotSourceKind,
        source_summary: String,
        seek_kind: SnapshotSeekKind,
        message: &str,
    ) {
        let queue_item = queue_track_snapshot(track);
        self.state.bump_playback(|s| {
            fill_track_metadata(s, track);
            s.queue = vec![queue_item];
            s.queue_index = 0;
            s.is_playing = false;
            s.is_buffering = false;
            s.phase = SnapshotPlaybackPhase::Ended;
            s.seek_kind = seek_kind;
            s.max_seekable_ms = track.duration_ms;
            s.source_kind = Some(source_kind);
            s.source_summary = Some(source_summary);
            s.signal_summary = None;
            s.error_message = Some(message.to_string());
        });
    }

    fn download_track_inner(
        &self,
        server_id: &str,
        track_id: &str,
        pin_kind: Option<DownloadPinKind>,
        pin_entity_id: Option<String>,
    ) -> AppResult<()> {
        let creds = self.active_credentials(server_id)?;
        let pin = parse_download_pin(pin_kind, pin_entity_id)?;
        let track = {
            let conn = open_read_conn(&self.paths.db_path)?;
            LibraryReader::new(&conn)
                .track(server_id, track_id)?
                .ok_or_else(|| {
                    AppError::new(
                        ErrorCode::NotFound,
                        "track metadata is missing from the library store",
                        false,
                    )
                })?
        };
        if let Some(existing) = {
            let conn = open_read_conn(&self.paths.db_path)?;
            DownloadsRepo::new(&conn).completed_local_path(server_id, track_id)?
        } {
            if Path::new(&existing).is_file() {
                if let Some((kind, ref entity)) = pin {
                    self.add_download_pin(server_id, track_id, kind, entity)?;
                }
                self.refresh_downloads(server_id);
                return Ok(());
            }
        }

        let (final_path, part_path) = download_paths(&self.paths, server_id, track_id, track.codec);
        let final_string = final_path.to_string_lossy().into_owned();
        let part_string = part_path.to_string_lossy().into_owned();
        let existing_bytes = std::fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
        write_call(&self.writer, |reply| WriteCommand::DownloadQueued {
            server_id: server_id.to_string(),
            track_id: track_id.to_string(),
            part_path: part_string,
            expected_bytes: track.file_size_bytes,
            downloaded_bytes: existing_bytes,
            now_ms: now_ms(),
            reply,
        })?;
        if let Some((kind, entity)) = pin {
            self.add_download_pin(server_id, track_id, kind, &entity)?;
        }
        self.refresh_downloads(server_id);
        write_call(&self.writer, |reply| WriteCommand::DownloadDownloading {
            server_id: server_id.to_string(),
            track_id: track_id.to_string(),
            reply,
        })?;
        self.refresh_downloads(server_id);

        let request = DownloadRequest {
            server_id: server_id.to_string(),
            track_id: track_id.to_string(),
            part_path: part_path.clone(),
            final_path: final_path.clone(),
            expected_bytes: track.file_size_bytes,
            expected_sha256: track.checksum_sha256.clone(),
        };
        let state = &self.state;
        let writer = &self.writer;
        let mut last_reported = existing_bytes;
        let mut last_released = Instant::now() - Duration::from_secs(1);
        let outcome = {
            let runtime = shared_runtime()?;
            runtime.block_on(
                DownloadWorker::new(&self.client).download_original_with_progress(
                    &creds,
                    &request,
                    |written| {
                        let now = Instant::now();
                        if written > last_reported
                            && written.saturating_sub(last_reported) < 32 * 1024
                            && now.duration_since(last_released) < Duration::from_millis(100)
                        {
                            return;
                        }
                        last_reported = written;
                        last_released = now;
                        let _ = writer.send(WriteCommand::DownloadProgress {
                            server_id: server_id.to_string(),
                            track_id: track_id.to_string(),
                            downloaded_bytes: written,
                        });
                        state.bump_library(|snapshot| {
                            if let Some(item) = snapshot
                                .downloads
                                .iter_mut()
                                .find(|item| item.track_id == track_id)
                            {
                                item.state = SnapshotDownloadState::Downloading;
                                item.downloaded_bytes = written;
                            }
                        });
                    },
                ),
            )
        };

        match outcome {
            Ok((bytes, sha256_hex)) => {
                write_call(&self.writer, |reply| WriteCommand::DownloadComplete {
                    server_id: server_id.to_string(),
                    track_id: track_id.to_string(),
                    final_path: final_string,
                    bytes,
                    sha256_hex,
                    now_ms: now_ms(),
                    reply,
                })?;
                self.refresh_downloads(server_id);
                self.enforce_download_cap()?;
                self.refresh_downloads(server_id);
                Ok(())
            }
            Err(err) => {
                let downloaded = std::fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
                let _ = write_call(&self.writer, |reply| WriteCommand::DownloadFailed {
                    server_id: server_id.to_string(),
                    track_id: track_id.to_string(),
                    downloaded_bytes: Some(downloaded),
                    reply,
                });
                self.refresh_downloads(server_id);
                Err(err)
            }
        }
    }

    fn add_download_pin(
        &self,
        server_id: &str,
        track_id: &str,
        kind: PinKind,
        entity_id: &str,
    ) -> AppResult<()> {
        write_call(&self.writer, |reply| WriteCommand::AddDownloadPin {
            server_id: server_id.to_string(),
            track_id: track_id.to_string(),
            kind,
            entity_id: entity_id.to_string(),
            now_ms: now_ms(),
            reply,
        })
    }

    fn delete_download_inner(&self, server_id: &str, track_id: &str) -> AppResult<()> {
        write_call(&self.writer, |reply| WriteCommand::DeleteDownload {
            server_id: server_id.to_string(),
            track_id: track_id.to_string(),
            reply,
        })?;
        self.refresh_downloads(server_id);
        Ok(())
    }

    fn delete_download_entity_inner(
        &self,
        server_id: &str,
        pin_kind: DownloadPinKind,
        pin_entity_id: &str,
    ) -> AppResult<u64> {
        let kind = pin_kind_to_domain(pin_kind);
        let removed = write_call(&self.writer, |reply| WriteCommand::DeleteDownloadEntity {
            server_id: server_id.to_string(),
            kind,
            entity_id: pin_entity_id.to_string(),
            reply,
        })?;
        self.refresh_downloads(server_id);
        Ok(removed)
    }

    fn set_bool_preference_inner(
        &self,
        key: &str,
        value: bool,
        apply: fn(&mut LibrarySnapshot, bool),
    ) -> AppResult<()> {
        write_call(&self.writer, |reply| WriteCommand::SetSetting {
            key: key.into(),
            value: bool_setting_value(value).into(),
            now_ms: now_ms(),
            reply,
        })?;
        self.state.bump_library(|s| apply(s, value));
        Ok(())
    }

    fn set_download_storage_cap_inner(&self, cap_bytes: u64) -> AppResult<()> {
        if cap_bytes == 0 {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                "download storage cap must be positive",
                false,
            ));
        }
        let now = now_ms();
        write_call(&self.writer, |reply| WriteCommand::SetSetting {
            key: "download_storage_cap_bytes".into(),
            value: cap_bytes.to_string(),
            now_ms: now,
            reply,
        })?;
        {
            *lock_unpoison(&self.download_cap_bytes) = cap_bytes;
        }
        self.enforce_download_cap()?;
        self.state
            .bump_library(|s| s.download_storage_cap_bytes = cap_bytes);
        if let Some(server_id) = self.state.library_snapshot().active_server_id {
            self.refresh_downloads(&server_id);
        }
        Ok(())
    }

    fn enforce_download_cap(&self) -> AppResult<()> {
        let cap_bytes = *lock_unpoison(&self.download_cap_bytes);
        write_call(&self.writer, |reply| WriteCommand::EvictDownloadsToCap {
            cap_bytes,
            reply,
        })?;
        Ok(())
    }

    fn refresh_downloads(&self, server_id: &str) {
        let Ok(conn) = open_read_conn(&self.paths.db_path) else {
            return;
        };
        let Ok(entries) = DownloadsRepo::new(&conn).list_for_server(server_id) else {
            return;
        };
        let items: Vec<DownloadItemSnapshot> = entries
            .into_iter()
            .map(|entry| DownloadItemSnapshot {
                track_id: entry.track_id,
                state: match entry.state {
                    StoreDownloadState::Queued => SnapshotDownloadState::Queued,
                    StoreDownloadState::Downloading => SnapshotDownloadState::Downloading,
                    StoreDownloadState::Complete => SnapshotDownloadState::Complete,
                    StoreDownloadState::Failed => SnapshotDownloadState::Failed,
                },
                downloaded_bytes: entry.downloaded_bytes,
                expected_bytes: entry.expected_bytes,
                pinned: entry.pinned,
            })
            .collect();
        let completed = items
            .iter()
            .filter(|item| item.state == SnapshotDownloadState::Complete)
            .count() as u64;
        self.state.bump_library(|snapshot| {
            snapshot.download_count = completed;
            snapshot.downloads = items;
        });
    }

    fn refresh_outbox_snapshot(&self, server_id: &str) {
        let Ok(conn) = open_read_conn(&self.paths.db_path) else {
            return;
        };
        let repo = OutboxRepo::new(&conn);
        let Ok(counts) = repo.counts(server_id) else {
            return;
        };
        let last_error = repo.last_failed_error(server_id).ok().flatten();
        self.state.bump_library(|snapshot| {
            snapshot.outbox_pending = counts.pending;
            snapshot.outbox_failed = counts.failed;
            snapshot.outbox_last_error = last_error;
        });
    }

    fn report_playback_position_inner(&self, position_ms: u64) -> AppResult<bool> {
        if !self.state.library_snapshot().scrobble_enabled {
            return Ok(false);
        }
        let snap = self.state.playback_snapshot();
        let Some(track_id) = snap.current_track_id.clone() else {
            return Ok(false);
        };
        if matches!(
            snap.phase,
            SnapshotPlaybackPhase::Idle | SnapshotPlaybackPhase::Ended
        ) {
            return Ok(false);
        }
        let playback_meta = {
            let last = lock_unpoison(&self.last_play_request).clone();
            last.filter(|request| request.track_id == track_id)
                .map(|request| (request.server_id, request.duration_ms))
                .or_else(|| {
                    let queue = lock_unpoison(&self.queue);
                    queue
                        .state
                        .current_track_id()
                        .and_then(|id| queue.tracks.get(id))
                        .and_then(|track| Some((track.server_id.clone()?, track.duration_ms)))
                })
        };
        let Some((server_id, metadata_duration_ms)) = playback_meta else {
            return Ok(false);
        };
        // Threshold uses synced track metadata; decoded duration can lag metadata
        // while buffering or on gapless transitions.
        let duration_ms = if metadata_duration_ms > 0 {
            metadata_duration_ms
        } else {
            snap.duration_ms
        };
        if duration_ms <= 30_000 {
            return Ok(false);
        }
        let threshold_ms = (duration_ms / 2).min(240_000);
        if position_ms < threshold_ms {
            return Ok(false);
        }
        let played_at_ms = {
            let mut tracker = lock_unpoison(&self.scrobble_tracker);
            if tracker.track_id.as_deref() != Some(track_id.as_str()) {
                tracker.reset(&track_id, now_ms());
            }
            if tracker.scrobbled {
                return Ok(false);
            }
            tracker.scrobbled = true;
            tracker.started_at_ms
        };
        let mutation = StoreMutation::Scrobble {
            track_id,
            played_at_ms,
        };
        if let Err(err) = self.apply_mutation_inner(&server_id, mutation) {
            lock_unpoison(&self.scrobble_tracker).scrobbled = false;
            return Err(err);
        }
        Ok(true)
    }

    fn apply_mutation_inner(&self, server_id: &str, mutation: StoreMutation) -> AppResult<()> {
        self.apply_mutation_receipt_inner(server_id, mutation)?;
        Ok(())
    }

    fn apply_mutation_receipt_inner(
        &self,
        server_id: &str,
        mutation: StoreMutation,
    ) -> AppResult<MutationReceipt> {
        let receipt = write_call(&self.writer, |reply| WriteCommand::ApplyMutation {
            server_id: server_id.to_string(),
            mutation,
            now_ms: now_ms(),
            reply,
        })?;
        self.refresh_outbox_snapshot(server_id);
        Ok(receipt)
    }

    fn flush_outbox_inner(
        &self,
        server_id: &str,
        ignore_backoff: bool,
    ) -> AppResult<OutboxFlushSummary> {
        let creds = self.active_credentials(server_id)?;
        self.state.bump_library(|s| s.outbox_flushing = true);
        let outcome = (|| {
            let runtime = shared_runtime()?;
            let engine = OutboxSyncEngine::new(&self.client, &self.writer, &self.paths.db_path);
            runtime.block_on(engine.flush(server_id, &creds, ignore_backoff))
        })();
        self.state.bump_library(|s| s.outbox_flushing = false);
        self.refresh_outbox_snapshot(server_id);
        let SyncFlushSummary {
            applied,
            retried,
            failed,
            pending,
            failed_total,
        } = outcome?;
        Ok(OutboxFlushSummary {
            applied,
            retried,
            failed,
            pending,
            failed_total,
        })
    }

    fn retry_failed_mutations_inner(&self, server_id: &str) -> AppResult<u64> {
        let retried = write_call(&self.writer, |reply| WriteCommand::RetryFailedMutations {
            server_id: server_id.to_string(),
            now_ms: now_ms(),
            reply,
        })?;
        self.refresh_outbox_snapshot(server_id);
        Ok(retried as u64)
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
        let mut by_id: HashMap<String, QueueTrack> = HashMap::with_capacity(tracks.len());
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
            let id = track.track_id.clone();
            ids.push(id.clone());
            by_id.insert(
                id,
                QueueTrack {
                    track_id: track.track_id,
                    server_id: None,
                    title: track.title,
                    artist: track.artist,
                    album: track.album,
                    cover_art_id: track.cover_art_id,
                    duration_ms: track.duration_ms,
                    path: Some(track.path),
                    hint_ext: track.hint_ext,
                    replay_gain: empty_replay_gain(),
                    replay_gain_linear: track.replay_gain_linear,
                },
            );
        }
        let start_id = ids.get(start_index).cloned().ok_or_else(|| {
            AppError::new(
                ErrorCode::InvalidState,
                "local queue start index is out of range",
                false,
            )
        })?;
        let start_track = by_id.get(&start_id).ok_or_else(|| {
            AppError::new(
                ErrorCode::InvalidState,
                "local queue start track is missing",
                false,
            )
        })?;
        let start_path = start_track.path.clone().unwrap_or_default();
        // Validate the start file before replacing the active queue.
        let _ = LocalFileSource::open(Path::new(&start_path))?;

        let (state_copy, records) = {
            let mut queue = lock_unpoison(&self.queue);
            queue.tracks = by_id;
            queue.state = QueueState::default();
            queue.state.set_queue(ids, start_index);
            queue.audio_loaded = false;
            (queue.state.clone(), queue.store_records())
        };
        save_player_queue(&self.writer, &state_copy, &records)?;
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
        let (
            track,
            items,
            queue_index,
            shuffle_enabled,
            repeat_mode,
            queue_version,
            quality,
            rg_mode,
        ) = {
            let queue = lock_unpoison(&self.queue);
            let Some(current_id) = queue.state.current_track_id().map(str::to_owned) else {
                return Ok(false);
            };
            let Some(track) = queue.tracks.get(&current_id).cloned() else {
                return Ok(false);
            };
            let items = queue.snapshot_items();
            let queue_index = queue.snapshot_index(items.len());
            (
                track,
                items,
                queue_index,
                queue.state.shuffle_enabled,
                queue.repeat_snapshot(),
                queue.state.version,
                queue.quality,
                queue.replay_gain_mode,
            )
        };
        let opened = open_queue_track_source(
            &self.client,
            &self.credentials,
            &self.paths,
            &track,
            quality,
        )?;
        reset_scrobble_tracker(&self.scrobble_tracker, &track.track_id);
        if let Some(server_id) = track.server_id.as_deref() {
            *lock_unpoison(&self.last_play_request) = Some(PlayTrackRequest {
                server_id: server_id.to_string(),
                track_id: track.track_id.clone(),
                quality: mode_to_stream_quality(quality),
                replay_gain_linear: track.replay_gain_linear,
                duration_ms: track.duration_ms,
            });
        }
        self.replace_stream_control(opened.stream_control.clone());
        *lock_unpoison(&self.active_seek_cap) = opened.seek_cap;
        let token = self.state.load_token.fetch_add(1, Ordering::AcqRel) + 1;
        self.audio_worker.send(AudioCommand::LoadActive {
            source: opened.source,
            hint_ext: opened.hint_ext,
            replay_gain_linear: track.replay_gain_linear,
            autoplay: true,
            token,
            track_id: track.track_id.clone(),
            start_position_ms: 0,
            queue_version,
        })?;
        lock_unpoison(&self.queue).audio_loaded = true;
        let max_seekable_ms = match opened.seek_cap {
            SeekCapability::BufferedOnly { max_seekable_ms } => max_seekable_ms,
            _ => track.duration_ms,
        };
        self.state.bump_playback(|s| {
            s.current_track_id = Some(track.track_id.clone());
            s.title = Some(track.title.clone());
            s.artist = Some(track.artist.clone());
            s.album = Some(track.album.clone());
            s.cover_art_id = track.cover_art_id.clone();
            s.duration_ms = track.duration_ms;
            s.max_seekable_ms = max_seekable_ms;
            s.is_playing = true;
            s.is_buffering = true;
            s.phase = SnapshotPlaybackPhase::Buffering;
            s.seek_kind = opened.seek_kind;
            s.shuffle_enabled = shuffle_enabled;
            s.repeat_mode = repeat_mode;
            s.queue = items;
            s.queue_index = queue_index;
            s.replay_gain_mode = rg_mode;
            s.signal_summary = None;
            s.source_kind = Some(opened.source_kind);
            s.source_summary = Some(opened.source_summary);
            s.error_message = None;
        });
        Ok(true)
    }

    fn invalidate_preload(&self, queue_version: u64) {
        let token = self.state.load_token.load(Ordering::Acquire);
        if token == 0 {
            return;
        }
        let loaded = lock_unpoison(&self.queue).audio_loaded;
        if loaded {
            let _ = self.audio_worker.send(AudioCommand::InvalidatePreload {
                token,
                queue_version,
            });
        }
    }

    fn persist_queue_state(&self, state: &QueueState) {
        save_queue_state_send(&self.writer, state);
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
        let mut queue = lock_unpoison(&self.queue);
        let state_copy = if queue.state.advance_next().is_some() {
            Some(queue.state.clone())
        } else {
            None
        };
        drop(queue);
        if let Some(state) = state_copy {
            self.persist_queue_state(&state);
            self.dispatch_current_track_or_error();
        }
    }

    fn previous_track_inner(&self) {
        let mut queue = lock_unpoison(&self.queue);
        let state_copy = if queue.state.step_previous().is_some() {
            Some(queue.state.clone())
        } else {
            None
        };
        drop(queue);
        if let Some(state) = state_copy {
            self.persist_queue_state(&state);
            self.dispatch_current_track_or_error();
        }
    }

    fn play_queue_index_inner(&self, index: usize) -> AppResult<()> {
        let state_copy = {
            let mut queue = lock_unpoison(&self.queue);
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
            queue.state.clone()
        };
        self.persist_queue_state(&state_copy);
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
        let failed = {
            let s = lock_unpoison(&self.state.playback_snap);
            s.phase == SnapshotPlaybackPhase::Ended && s.error_message.is_some()
        };
        if failed {
            // A failed track has no loaded decoder; UI must call retryPlayback explicitly.
            return;
        }
        let needs_load = {
            let q = lock_unpoison(&self.queue);
            !q.audio_loaded && q.state.current_track_id().is_some()
        };
        if needs_load {
            self.dispatch_current_track_or_error();
            return;
        }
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
        let active_control = lock_unpoison(&self.active_stream_control).clone();
        let mut cap = *lock_unpoison(&self.active_seek_cap);
        if matches!(cap, SeekCapability::BufferedOnly { .. }) {
            if let Some(ActiveStreamControl::Transcode(control)) = active_control.as_ref() {
                cap = SeekCapability::BufferedOnly {
                    max_seekable_ms: control.buffered_ms().max(1),
                };
                *lock_unpoison(&self.active_seek_cap) = cap;
            }
        }
        let duration_ms = lock_unpoison(&self.state.playback_snap).duration_ms;

        match cap.plan(requested_ms, duration_ms) {
            SeekAction::ExactSample { target_ms } | SeekAction::RangeRestart { target_ms } => {
                if let Some(ActiveStreamControl::Range(control)) = active_control.as_ref() {
                    control.cancel_current();
                }
                let _ = self.audio_worker.send(AudioCommand::SeekMs(target_ms));
                self.state.bump_playback(|s| s.is_buffering = true);
            }
            SeekAction::ClampedBuffered { target_ms } => {
                let max_seekable_ms = match cap {
                    SeekCapability::BufferedOnly { max_seekable_ms } => max_seekable_ms,
                    _ => target_ms,
                };
                let _ = self.audio_worker.send(AudioCommand::SeekMs(target_ms));
                self.state.bump_playback(|s| {
                    s.is_buffering = true;
                    s.seek_kind = SnapshotSeekKind::BufferedOnly;
                    s.max_seekable_ms = max_seekable_ms;
                });
            }
            SeekAction::TranscodeRestart { target_sec } => {
                self.restart_transcode_seek(target_sec);
            }
        }
    }

    fn restart_transcode_seek(&self, target_sec: u32) {
        let Some(request) = lock_unpoison(&self.last_play_request).clone() else {
            return;
        };
        let StreamQuality::Mp3Transcode { max_bitrate_kbps } = request.quality else {
            return;
        };
        let Ok(creds) = self.active_credentials(&request.server_id) else {
            return;
        };
        let Ok(url) = self.client.build_stream_url(
            &creds,
            &request.track_id,
            StreamQualityMode::Mp3Transcode { max_bitrate_kbps },
            Some(target_sec),
        ) else {
            return;
        };
        let generation = self
            .transcode_seek_generation
            .fetch_add(1, Ordering::AcqRel)
            + 1;
        let token = self.state.load_token.fetch_add(1, Ordering::AcqRel) + 1;
        if let Some(previous) = self.take_stream_control() {
            previous.cancel();
        }
        let autoplay = self.playback_snapshot().is_playing;
        let start_position_ms = u64::from(target_sec) * 1_000;
        self.state.bump_playback(|s| {
            s.is_buffering = true;
            s.phase = SnapshotPlaybackPhase::Buffering;
            s.seek_kind = SnapshotSeekKind::TranscodeOffset;
            s.max_seekable_ms = s.duration_ms;
            s.signal_summary = None;
            s.error_message = None;
        });

        let state = Arc::clone(&self.state);
        let controls = Arc::clone(&self.active_stream_control);
        let generation_counter = Arc::clone(&self.transcode_seek_generation);
        let audio_tx = self.audio_worker.command_sender();
        let http = self.client.http().clone();
        let stream_slots = self.client.stream_semaphore_for(&url);
        let Ok(rt) = shared_runtime() else {
            return;
        };
        let runtime = rt.handle().clone();
        let track_id = request.track_id;
        let replay_gain_linear = request.replay_gain_linear;
        rt.spawn(async move {
            tokio::time::sleep(Duration::from_millis(TRANSCODE_SEEK_DEBOUNCE_MS)).await;
            if generation_counter.load(Ordering::Acquire) != generation {
                return;
            }
            let open_runtime = runtime;
            let open_url = url;
            let opened = tokio::task::spawn_blocking(move || {
                TranscodeHttpByteSource::open(
                    http,
                    open_runtime,
                    open_url,
                    stream_slots,
                    true,
                    max_bitrate_kbps,
                )
            })
            .await;
            if generation_counter.load(Ordering::Acquire) != generation {
                return;
            }
            match opened {
                Ok(Ok(source)) => {
                    let control = source.control();
                    *lock_unpoison(&controls) = Some(ActiveStreamControl::Transcode(control));
                    let sent = audio_tx.send(AudioCommand::LoadActive {
                        source: Box::new(source),
                        hint_ext: Some("mp3".into()),
                        replay_gain_linear,
                        autoplay,
                        token,
                        track_id,
                        start_position_ms,
                        queue_version: 0,
                    });
                    if sent.is_err() {
                        state.bump_playback(|s| {
                            s.is_playing = false;
                            s.is_buffering = false;
                            s.phase = SnapshotPlaybackPhase::Ended;
                            s.signal_summary = None;
                            s.error_message = Some("audio worker stopped".into());
                        });
                    }
                }
                Ok(Err(err)) => {
                    state.bump_playback(|s| {
                        s.is_playing = false;
                        s.is_buffering = false;
                        s.phase = SnapshotPlaybackPhase::Ended;
                        s.signal_summary = None;
                        s.error_message = Some(format!("remote transcode seek unavailable: {err}"));
                    });
                }
                Err(_) => {
                    state.bump_playback(|s| {
                        s.is_playing = false;
                        s.is_buffering = false;
                        s.phase = SnapshotPlaybackPhase::Ended;
                        s.signal_summary = None;
                        s.error_message = Some("remote transcode seek task cancelled".into());
                    });
                }
            }
        });
    }

    fn toggle_shuffle_inner(&self, seed: u64) {
        let (enabled, items, index, queue_version, state_copy) = {
            let mut queue = lock_unpoison(&self.queue);
            queue.state.toggle_shuffle(seed);
            let items = queue.snapshot_items();
            let index = queue.snapshot_index(items.len());
            (
                queue.state.shuffle_enabled,
                items,
                index,
                queue.state.version,
                queue.state.clone(),
            )
        };
        self.persist_queue_state(&state_copy);
        self.invalidate_preload(queue_version);
        self.state.bump_playback(|s| {
            s.shuffle_enabled = enabled;
            s.queue = items;
            s.queue_index = index;
        });
    }

    fn cycle_repeat_inner(&self) {
        let (mode, queue_version, state_copy) = {
            let mut queue = lock_unpoison(&self.queue);
            queue.state.cycle_repeat();
            let mode = match queue.state.repeat_mode {
                RepeatMode::Off => SnapshotRepeatMode::Off,
                RepeatMode::All => SnapshotRepeatMode::All,
                RepeatMode::One => SnapshotRepeatMode::One,
            };
            (mode, queue.state.version, queue.state.clone())
        };
        self.persist_queue_state(&state_copy);
        self.invalidate_preload(queue_version);
        self.state.bump_playback(|s| s.repeat_mode = mode);
    }

    fn remove_queue_index_inner(&self, index: usize) -> AppResult<()> {
        let (current_changed, state_copy, view) = {
            let mut queue = lock_unpoison(&self.queue);
            let before_current = queue.state.current_track_id().map(ToOwned::to_owned);
            if !queue.state.remove_at(index) {
                return Err(AppError::new(
                    ErrorCode::InvalidState,
                    "queue index is out of range",
                    false,
                ));
            }
            queue.prune_unreferenced_tracks();
            let after_current = queue.state.current_track_id().map(ToOwned::to_owned);
            let items = queue.snapshot_items();
            let view = (
                items.clone(),
                queue.snapshot_index(items.len()),
                queue.state.shuffle_enabled,
                queue.repeat_snapshot(),
            );
            (before_current != after_current, queue.state.clone(), view)
        };
        self.persist_queue_state(&state_copy);
        if current_changed {
            match self.dispatch_current_track() {
                Ok(true) => {}
                Ok(false) => self.stop_empty_queue(),
                Err(err) => {
                    self.state.bump_playback(|s| {
                        s.is_playing = false;
                        s.is_buffering = false;
                        s.phase = SnapshotPlaybackPhase::Ended;
                        s.error_message = Some(err.message);
                    });
                }
            }
        } else {
            self.invalidate_preload(state_copy.version);
            let (items, index, shuffle_enabled, repeat_mode) = view;
            self.state.bump_playback(|s| {
                s.shuffle_enabled = shuffle_enabled;
                s.repeat_mode = repeat_mode;
                s.queue = items;
                s.queue_index = index;
            });
        }
        Ok(())
    }

    fn move_queue_item_inner(&self, from_index: usize, to_index: usize) -> AppResult<()> {
        let (state_copy, view) = {
            let mut queue = lock_unpoison(&self.queue);
            if !queue.state.move_item(from_index, to_index) {
                return Err(AppError::new(
                    ErrorCode::InvalidState,
                    "queue move indices are out of range",
                    false,
                ));
            }
            let items = queue.snapshot_items();
            let view = (
                items.clone(),
                queue.snapshot_index(items.len()),
                queue.state.shuffle_enabled,
                queue.repeat_snapshot(),
            );
            (queue.state.clone(), view)
        };
        self.persist_queue_state(&state_copy);
        self.invalidate_preload(state_copy.version);
        let (items, index, shuffle_enabled, repeat_mode) = view;
        self.state.bump_playback(|s| {
            s.shuffle_enabled = shuffle_enabled;
            s.repeat_mode = repeat_mode;
            s.queue = items;
            s.queue_index = index;
        });
        Ok(())
    }

    fn stop_empty_queue(&self) {
        let token = self.state.load_token.fetch_add(1, Ordering::AcqRel) + 1;
        let _ = self.audio_worker.send(AudioCommand::Unload { token });
        lock_unpoison(&self.queue).audio_loaded = false;
        self.state.bump_playback(|s| {
            s.is_playing = false;
            s.is_buffering = false;
            s.phase = SnapshotPlaybackPhase::Ended;
            s.current_track_id = None;
            s.title = None;
            s.artist = None;
            s.album = None;
            s.cover_art_id = None;
            s.duration_ms = 0;
            s.max_seekable_ms = 0;
            s.queue = Vec::new();
            s.queue_index = 0;
            s.signal_summary = None;
        });
    }

    /// Evaluates deterministic output-based EQ rule when OS route changes and dispatches live.
    fn update_output_route_inner(&self, route: OutputRouteSignature) {
        *lock_unpoison(&self.active_route) = Some(route.clone());
        self.apply_resolved_eq_profile(Some(output_route_snapshot(&route)));
    }

    fn apply_resolved_eq_profile(&self, route_update: Option<OutputRoute>) {
        let rules = lock_unpoison(&self.output_rules).clone();
        let active_route = lock_unpoison(&self.active_route).clone();
        let resolved_rule = active_route
            .as_ref()
            .and_then(|route| resolve_output_rule(route, &rules));
        let profile_id = resolved_rule
            .as_ref()
            .map(|r| r.eq_profile_id.clone())
            .unwrap_or_else(|| "flat".into());
        let rule_rg_mode = resolved_rule
            .as_ref()
            .and_then(|r| r.replay_gain_mode)
            .map(replay_gain_to_snapshot);
        let profile = lock_unpoison(&self.eq_profiles)
            .iter()
            .find(|p| p.id == profile_id)
            .cloned()
            .unwrap_or_else(EqProfile::flat);
        let _ = self.audio_worker.send(AudioCommand::ApplyEq {
            profile: profile.clone(),
        });
        self.state.bump_playback(|s| {
            s.active_eq_profile_id = profile.id.clone();
            if route_update.is_some() {
                s.active_output_route = route_update;
            }
        });
        if let Some(mode) = rule_rg_mode {
            let _ = self.apply_replay_gain_mode(mode);
        }
    }

    /// Applies a ReplayGain mode to the live queue and active stream without reloading.
    fn apply_replay_gain_mode(&self, mode: SnapshotReplayGainMode) -> AppResult<()> {
        let mode_domain = replay_gain_mode_to_domain(mode);
        let (current_linear, has_current) = {
            let mut queue = lock_unpoison(&self.queue);
            queue.replay_gain_mode = mode;
            let current_id = queue.state.current_track_id().map(str::to_owned);
            for track in queue.tracks.values_mut() {
                track.replay_gain_linear =
                    select_replay_gain(mode_domain, &track.replay_gain, 0.0, true).linear_gain;
            }
            match current_id.and_then(|id| queue.tracks.get(&id).map(|t| t.replay_gain_linear)) {
                Some(linear) => (linear, true),
                None => (1.0, false),
            }
        };
        if has_current {
            let _ = self.audio_worker.send(AudioCommand::SetReplayGain {
                linear_gain: current_linear,
            });
        }
        if let Some(request) = lock_unpoison(&self.last_play_request).as_mut() {
            request.replay_gain_linear = current_linear;
        }
        write_call(&self.writer, |reply| WriteCommand::SetSetting {
            key: "replay_gain_mode".into(),
            value: format_replay_gain_setting(mode),
            now_ms: now_ms(),
            reply,
        })?;
        self.state.bump_library(|s| s.replay_gain_mode = mode);
        self.state.bump_playback(|s| s.replay_gain_mode = mode);
        Ok(())
    }

    fn refresh_eq_library_snapshot(&self) {
        let profiles: Vec<EqProfileSnapshot> = lock_unpoison(&self.eq_profiles)
            .iter()
            .map(eq_profile_to_snapshot)
            .collect();
        let rules: Vec<OutputRuleSnapshot> = lock_unpoison(&self.output_rules)
            .iter()
            .map(output_rule_to_snapshot)
            .collect();
        self.state.bump_library(|snapshot| {
            snapshot.eq_profiles = profiles;
            snapshot.output_rules = rules;
        });
    }

    fn save_eq_profile_inner(&self, input: EqProfileSnapshot) -> AppResult<()> {
        let profile = eq_profile_from_snapshot(input)?;
        let to_save = profile.clone();
        write_call(&self.writer, |reply| WriteCommand::SaveEqProfile {
            profile: to_save,
            reply,
        })?;
        {
            let mut list = lock_unpoison(&self.eq_profiles);
            if let Some(existing) = list.iter_mut().find(|p| p.id == profile.id) {
                *existing = profile;
            } else {
                list.push(profile);
            }
        }
        self.refresh_eq_library_snapshot();
        self.apply_resolved_eq_profile(None);
        Ok(())
    }

    fn save_output_rule_inner(&self, input: OutputRuleSnapshot) -> AppResult<()> {
        let rule = output_rule_from_snapshot(input)?;
        let profile_exists = lock_unpoison(&self.eq_profiles)
            .iter()
            .any(|p| p.id == rule.eq_profile_id);
        if !profile_exists {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                format!("EQ profile '{}' does not exist", rule.eq_profile_id),
                false,
            ));
        }
        let to_save = rule.clone();
        write_call(&self.writer, |reply| WriteCommand::SaveOutputRule {
            rule: to_save,
            reply,
        })?;
        {
            let mut list = lock_unpoison(&self.output_rules);
            if let Some(existing) = list.iter_mut().find(|r| r.id == rule.id) {
                *existing = rule;
            } else {
                list.push(rule);
            }
        }
        self.refresh_eq_library_snapshot();
        self.apply_resolved_eq_profile(None);
        Ok(())
    }
}

fn codec_label(codec: AudioCodec) -> &'static str {
    match codec {
        AudioCodec::Flac => "FLAC",
        AudioCodec::Alac => "ALAC",
        AudioCodec::Wav => "WAV",
        AudioCodec::Aac => "AAC",
        AudioCodec::Mp3 => "MP3",
        AudioCodec::OggVorbis => "OGG",
        AudioCodec::Opus => "OPUS",
        AudioCodec::Unknown => "Audio",
    }
}

fn codec_hint_ext(codec: AudioCodec) -> Option<&'static str> {
    match codec {
        AudioCodec::Flac => Some("flac"),
        AudioCodec::Alac => Some("m4a"),
        AudioCodec::Wav => Some("wav"),
        AudioCodec::Aac => Some("aac"),
        AudioCodec::Mp3 => Some("mp3"),
        AudioCodec::OggVorbis => Some("ogg"),
        AudioCodec::Opus => Some("opus"),
        AudioCodec::Unknown => None,
    }
}

fn codec_label_from_hint(hint_ext: Option<&str>) -> &'static str {
    match hint_ext.map(str::to_ascii_lowercase).as_deref() {
        Some("flac") => "FLAC",
        Some("m4a") | Some("aac") => "AAC",
        Some("mp3") => "MP3",
        Some("ogg") | Some("oga") => "OGG",
        Some("opus") => "OPUS",
        Some("wav") | Some("wave") => "WAV",
        _ => "Audio",
    }
}

fn source_kind_for_mode(mode: StreamQualityMode) -> SnapshotSourceKind {
    match mode {
        StreamQualityMode::Original => SnapshotSourceKind::RemoteOriginal,
        StreamQualityMode::Mp3Transcode { .. } => SnapshotSourceKind::RemoteTranscode,
    }
}

fn source_summary_for_track(kind: SnapshotSourceKind, codec: AudioCodec) -> String {
    let label = codec_label(codec);
    match kind {
        SnapshotSourceKind::LocalFile => format!("Local file · {label}"),
        SnapshotSourceKind::LocalDownload => format!("Local download · {label}"),
        SnapshotSourceKind::RemoteOriginal => format!("Remote original · {label}"),
        SnapshotSourceKind::RemoteTranscode => "Remote transcode · MP3".to_string(),
    }
}

fn seek_kind_for_mode(mode: StreamQualityMode) -> SnapshotSeekKind {
    match mode {
        StreamQualityMode::Original => SnapshotSeekKind::RangeHttp,
        StreamQualityMode::Mp3Transcode { .. } => SnapshotSeekKind::TranscodeOffset,
    }
}

fn stream_error_retryable(kind: std::io::ErrorKind) -> bool {
    !matches!(
        kind,
        std::io::ErrorKind::NotFound
            | std::io::ErrorKind::PermissionDenied
            | std::io::ErrorKind::InvalidData
    )
}

struct OpenedTrackSource {
    source: Box<dyn ByteSource>,
    hint_ext: Option<String>,
    source_kind: SnapshotSourceKind,
    source_summary: String,
    seek_cap: SeekCapability,
    seek_kind: SnapshotSeekKind,
    stream_control: Option<ActiveStreamControl>,
}

fn snapshot_seek_kind(cap: SeekCapability) -> SnapshotSeekKind {
    match cap {
        SeekCapability::ExactLocal => SnapshotSeekKind::ExactLocal,
        SeekCapability::RangeHttp => SnapshotSeekKind::RangeHttp,
        SeekCapability::TranscodeOffset => SnapshotSeekKind::TranscodeOffset,
        SeekCapability::BufferedOnly { .. } => SnapshotSeekKind::BufferedOnly,
    }
}

fn snapshot_replay_gain_mode_to_domain(mode: SnapshotReplayGainMode) -> ReplayGainMode {
    match mode {
        SnapshotReplayGainMode::Track => ReplayGainMode::Track,
        SnapshotReplayGainMode::Album => ReplayGainMode::Album,
        SnapshotReplayGainMode::Off => ReplayGainMode::Off,
    }
}

fn replay_gain_mode_to_domain(mode: SnapshotReplayGainMode) -> ReplayGainMode {
    snapshot_replay_gain_mode_to_domain(mode)
}

fn mode_to_stream_quality(mode: StreamQualityMode) -> StreamQuality {
    match mode {
        StreamQualityMode::Original => StreamQuality::Original,
        StreamQualityMode::Mp3Transcode { max_bitrate_kbps } => {
            StreamQuality::Mp3Transcode { max_bitrate_kbps }
        }
    }
}

fn stream_quality_to_mode(quality: StreamQuality) -> StreamQualityMode {
    match quality {
        StreamQuality::Original => StreamQualityMode::Original,
        StreamQuality::Mp3Transcode { max_bitrate_kbps } => {
            StreamQualityMode::Mp3Transcode { max_bitrate_kbps }
        }
    }
}

fn format_stream_quality_setting(quality: StreamQuality) -> String {
    match quality {
        StreamQuality::Original => "original".to_string(),
        StreamQuality::Mp3Transcode { max_bitrate_kbps } => {
            format!("mp3:{max_bitrate_kbps}")
        }
    }
}

fn parse_stream_quality_setting(raw: &str) -> Option<StreamQuality> {
    let raw = raw.trim();
    if raw.eq_ignore_ascii_case("original") {
        return Some(StreamQuality::Original);
    }
    let kbps = raw.strip_prefix("mp3:")?.parse::<u16>().ok()?;
    Some(StreamQuality::Mp3Transcode {
        max_bitrate_kbps: kbps.clamp(64, 320),
    })
}

fn format_replay_gain_setting(mode: SnapshotReplayGainMode) -> String {
    match mode {
        SnapshotReplayGainMode::Track => "track",
        SnapshotReplayGainMode::Album => "album",
        SnapshotReplayGainMode::Off => "off",
    }
    .to_string()
}

fn parse_replay_gain_setting(raw: &str) -> Option<SnapshotReplayGainMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "track" => Some(SnapshotReplayGainMode::Track),
        "album" => Some(SnapshotReplayGainMode::Album),
        "off" => Some(SnapshotReplayGainMode::Off),
        _ => None,
    }
}

fn open_queue_track_source(
    client: &SubsonicClient,
    credentials: &Mutex<Option<AuthCredentials>>,
    paths: &StorePaths,
    track: &QueueTrack,
    quality: StreamQualityMode,
) -> AppResult<OpenedTrackSource> {
    if let Some(path) = track.path.as_deref() {
        let source = LocalFileSource::open(Path::new(path))?;
        let hint_ext = PlayerQueue::hint_ext_for(track);
        let source_summary = format!(
            "Local file · {}",
            codec_label_from_hint(hint_ext.as_deref())
        );
        let seek_cap = source.seek_capability();
        return Ok(OpenedTrackSource {
            source: Box::new(source),
            hint_ext,
            source_kind: SnapshotSourceKind::LocalFile,
            source_summary,
            seek_cap,
            seek_kind: snapshot_seek_kind(seek_cap),
            stream_control: None,
        });
    }
    let server_id = track.server_id.as_deref().ok_or_else(|| {
        AppError::new(
            ErrorCode::InvalidState,
            "queue track has neither a local path nor a server reference",
            false,
        )
    })?;
    let (local_path, supports_offset) = {
        let conn = open_read_conn(&paths.db_path)?;
        let local = DownloadsRepo::new(&conn).completed_local_path(server_id, &track.track_id)?;
        let caps = LibraryReader::new(&conn)
            .server_capabilities(server_id)?
            .unwrap_or_default();
        (local, caps.transcode_offset)
    };
    if let Some(path) = local_path {
        let source = LocalFileSource::open(Path::new(&path))?;
        let hint_ext = Path::new(&path)
            .extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_owned)
            .or_else(|| track.hint_ext.clone());
        let source_summary = format!(
            "Local download · {}",
            codec_label_from_hint(hint_ext.as_deref())
        );
        let seek_cap = source.seek_capability();
        return Ok(OpenedTrackSource {
            source: Box::new(source),
            hint_ext,
            source_kind: SnapshotSourceKind::LocalDownload,
            source_summary,
            seek_cap,
            seek_kind: snapshot_seek_kind(seek_cap),
            stream_control: None,
        });
    }
    let creds = lock_unpoison(credentials).clone().ok_or_else(|| {
        AppError::new(
            ErrorCode::InvalidState,
            "no active server session for playback",
            false,
        )
    })?;
    if creds.server_id() != server_id {
        return Err(AppError::new(
            ErrorCode::InvalidState,
            "server session is no longer active",
            false,
        ));
    }
    match resolve_playback_source(None, client, &creds, &track.track_id, quality)? {
        ResolvedPlaybackSource::LocalDownload { path } => {
            let source = LocalFileSource::open(Path::new(&path))?;
            let hint_ext = Path::new(&path)
                .extension()
                .and_then(|ext| ext.to_str())
                .map(str::to_owned)
                .or_else(|| track.hint_ext.clone());
            let source_summary = format!(
                "Local download · {}",
                codec_label_from_hint(hint_ext.as_deref())
            );
            let seek_cap = source.seek_capability();
            Ok(OpenedTrackSource {
                source: Box::new(source),
                hint_ext,
                source_kind: SnapshotSourceKind::LocalDownload,
                source_summary,
                seek_cap,
                seek_kind: snapshot_seek_kind(seek_cap),
                stream_control: None,
            })
        }
        ResolvedPlaybackSource::RemoteOriginal { url } => {
            let stream_slots = client.stream_semaphore_for(&url);
            let source = RangeHttpByteSource::open(
                client.http().clone(),
                shared_runtime()?.handle().clone(),
                url,
                stream_slots,
            )
            .map_err(|err| {
                AppError::new(
                    ErrorCode::Network,
                    format!("remote stream unavailable: {err}"),
                    stream_error_retryable(err.kind()),
                )
            })?;
            let control = source.control();
            let seek_cap = source.seek_capability();
            Ok(OpenedTrackSource {
                source: Box::new(source),
                hint_ext: track.hint_ext.clone(),
                source_kind: SnapshotSourceKind::RemoteOriginal,
                source_summary: source_summary_for_track(
                    SnapshotSourceKind::RemoteOriginal,
                    AudioCodec::Unknown,
                ),
                seek_cap,
                seek_kind: snapshot_seek_kind(seek_cap),
                stream_control: Some(ActiveStreamControl::Range(control)),
            })
        }
        ResolvedPlaybackSource::RemoteTranscode {
            url,
            max_bitrate_kbps,
        } => {
            let stream_slots = client.stream_semaphore_for(&url);
            let source = TranscodeHttpByteSource::open(
                client.http().clone(),
                shared_runtime()?.handle().clone(),
                url,
                stream_slots,
                supports_offset,
                max_bitrate_kbps,
            )
            .map_err(|err| {
                AppError::new(
                    ErrorCode::Network,
                    format!("remote transcode unavailable: {err}"),
                    stream_error_retryable(err.kind()),
                )
            })?;
            let control = source.control();
            let seek_cap = source.seek_capability();
            Ok(OpenedTrackSource {
                source: Box::new(source),
                hint_ext: Some("mp3".into()),
                source_kind: SnapshotSourceKind::RemoteTranscode,
                source_summary: source_summary_for_track(
                    SnapshotSourceKind::RemoteTranscode,
                    AudioCodec::Mp3,
                ),
                seek_cap,
                seek_kind: snapshot_seek_kind(seek_cap),
                stream_control: Some(ActiveStreamControl::Transcode(control)),
            })
        }
    }
}

fn queue_track_snapshot(track: &Track) -> QueueTrackSnapshot {
    QueueTrackSnapshot {
        id: track.id.clone(),
        title: track.title.clone(),
        artist: track.artist.clone(),
        album: track.album.clone(),
        cover_art_id: track.cover_art_id.clone(),
        duration_ms: track.duration_ms,
    }
}

fn fill_track_metadata(snapshot: &mut PlaybackSnapshot, track: &Track) {
    snapshot.current_track_id = Some(track.id.clone());
    snapshot.title = Some(track.title.clone());
    snapshot.artist = Some(track.artist.clone());
    snapshot.album = Some(track.album.clone());
    snapshot.cover_art_id = track.cover_art_id.clone();
    snapshot.duration_ms = track.duration_ms;
}

fn restored_playback_snapshot(queue: &PlayerQueue) -> PlaybackSnapshot {
    let current_id = queue.state.current_track_id().map(str::to_owned);
    let track = current_id
        .as_ref()
        .and_then(|id| queue.tracks.get(id))
        .cloned();
    let items = queue.snapshot_items();
    let queue_index = queue.snapshot_index(items.len());
    let duration_ms = track.as_ref().map(|t| t.duration_ms).unwrap_or(0);
    PlaybackSnapshot {
        version: 1,
        is_playing: false,
        is_buffering: false,
        phase: if track.is_some() {
            SnapshotPlaybackPhase::Paused
        } else {
            SnapshotPlaybackPhase::Idle
        },
        current_track_id: current_id,
        title: track.as_ref().map(|t| t.title.clone()),
        artist: track.as_ref().map(|t| t.artist.clone()),
        album: track.as_ref().map(|t| t.album.clone()),
        cover_art_id: track.as_ref().and_then(|t| t.cover_art_id.clone()),
        duration_ms,
        seek_kind: SnapshotSeekKind::ExactLocal,
        max_seekable_ms: duration_ms,
        shuffle_enabled: queue.state.shuffle_enabled,
        repeat_mode: queue.repeat_snapshot(),
        queue: items,
        queue_index,
        replay_gain_mode: queue.replay_gain_mode,
        active_eq_profile_id: "flat".into(),
        signal_summary: None,
        active_output_route: None,
        source_kind: None,
        source_summary: None,
        error_message: None,
    }
}

fn save_player_queue(
    writer: &StoreWriter,
    state: &QueueState,
    tracks: &[QueueTrackRecord],
) -> AppResult<()> {
    let (reply, rx) = mpsc::channel();
    writer.send(WriteCommand::SavePlayerQueue {
        state: state.clone(),
        tracks: tracks.to_vec(),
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

fn save_queue_state_send(writer: &StoreWriter, state: &QueueState) {
    let (reply, _rx) = mpsc::channel();
    let _ = writer.send(WriteCommand::SavePlayerQueueState {
        state: state.clone(),
        reply,
    });
}

fn save_queue_state_async(writer: &Weak<StoreWriter>, state: &QueueState) {
    if let Some(writer) = writer.upgrade() {
        save_queue_state_send(&writer, state);
    }
}

fn format_signal_summary(signal_path: &SignalPathReport) -> String {
    format!(
        "{:.1} kHz{} · EQ: {}{}",
        signal_path.source_sample_rate_hz as f32 / 1_000.0,
        if signal_path.resampling_active {
            format!(
                " → {:.1} kHz",
                signal_path.output_sample_rate_hz as f32 / 1_000.0
            )
        } else {
            " (bit-direct)".into()
        },
        signal_path.eq_profile_id,
        if signal_path.replay_gain_db.abs() > 0.05 {
            format!(" · RG {:+.1} dB", signal_path.replay_gain_db)
        } else {
            String::new()
        }
    )
}

fn handle_audio_event(evt: AudioEvent, ctx: &AudioEventCtx) {
    let state = &ctx.state;
    let is_current_token = |token: u64| state.load_token.load(Ordering::Acquire) == token;
    match evt {
        AudioEvent::TrackStarted {
            signal_path,
            duration_ms,
            token,
        } => {
            if !is_current_token(token) {
                return;
            }
            let summary = format_signal_summary(&signal_path);
            state.bump_playback(|s| {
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
        AudioEvent::NeedGaplessNext { token, track_id } => {
            if !is_current_token(token) {
                return;
            }
            let resolved = {
                let queue = lock_unpoison(&ctx.queue);
                let queue_version = queue.state.version;
                let quality = queue.quality;
                queue
                    .state
                    .next_track_id_after(&track_id)
                    .and_then(|next_id| queue.tracks.get(next_id).cloned())
                    .map(|track| (track, queue_version, quality))
            };
            let Some((track, queue_version, quality)) = resolved else {
                return;
            };
            let Ok(opened) =
                open_queue_track_source(&ctx.client, &ctx.credentials, &ctx.paths, &track, quality)
            else {
                return;
            };
            let OpenedTrackSource {
                source,
                hint_ext,
                source_kind,
                source_summary,
                seek_cap,
                seek_kind,
                stream_control,
            } = opened;
            *lock_unpoison(&ctx.pending_preload) = Some(PreloadMeta {
                track_id: track.track_id.clone(),
                source_kind,
                source_summary,
                seek_cap,
                seek_kind,
                stream_control,
            });
            let _ = ctx.audio_tx.send(AudioCommand::PreloadNext {
                source,
                hint_ext,
                replay_gain_linear: track.replay_gain_linear,
                token,
                track_id: track.track_id,
                queue_version,
            });
        }
        AudioEvent::GaplessAdvanced {
            token,
            track_id,
            signal_path,
            duration_ms,
        } => {
            if !is_current_token(token) {
                return;
            }
            reset_scrobble_tracker(&ctx.scrobble_tracker, &track_id);
            let (
                track,
                items,
                queue_index,
                shuffle_enabled,
                repeat_mode,
                state_copy,
                quality,
                rg_mode,
            ) = {
                let mut queue = lock_unpoison(&ctx.queue);
                let order = queue.state.effective_order();
                let Some(pos) = order.iter().position(|&idx| {
                    queue.state.base_ids.get(idx).map(String::as_str) == Some(track_id.as_str())
                }) else {
                    return;
                };
                // Auto-advance changes only the cursor; keep queue.version stable so
                // subsequent preloads for the same queue generation remain valid.
                queue.state.cursor = pos;
                let track = queue.tracks.get(&track_id).cloned();
                let items = queue.snapshot_items();
                let queue_index = queue.snapshot_index(items.len());
                (
                    track,
                    items,
                    queue_index,
                    queue.state.shuffle_enabled,
                    queue.repeat_snapshot(),
                    queue.state.clone(),
                    queue.quality,
                    queue.replay_gain_mode,
                )
            };
            save_queue_state_async(&ctx.writer, &state_copy);
            let meta = lock_unpoison(&ctx.pending_preload).take();
            let meta = meta.filter(|m| m.track_id == track_id);
            let (source_kind, source_summary, seek_cap, seek_kind, stream_control) = match meta {
                Some(m) => (
                    Some(m.source_kind),
                    Some(m.source_summary),
                    m.seek_cap,
                    m.seek_kind,
                    m.stream_control,
                ),
                None => (
                    None,
                    None,
                    SeekCapability::ExactLocal,
                    SnapshotSeekKind::ExactLocal,
                    None,
                ),
            };
            let previous = std::mem::replace(
                &mut *lock_unpoison(&ctx.active_stream_control),
                stream_control,
            );
            if let Some(previous) = previous {
                previous.cancel();
            }
            *lock_unpoison(&ctx.active_seek_cap) = seek_cap;
            if let Some(track) = &track {
                if let Some(server_id) = track.server_id.as_deref() {
                    *lock_unpoison(&ctx.last_play_request) = Some(PlayTrackRequest {
                        server_id: server_id.to_string(),
                        track_id: track.track_id.clone(),
                        quality: mode_to_stream_quality(quality),
                        replay_gain_linear: track.replay_gain_linear,
                        duration_ms: track.duration_ms,
                    });
                }
            }
            let summary = format_signal_summary(&signal_path);
            let resolved_duration = if duration_ms > 0 {
                duration_ms
            } else {
                track.as_ref().map(|t| t.duration_ms).unwrap_or(0)
            };
            let max_seekable_ms = match seek_cap {
                SeekCapability::BufferedOnly { max_seekable_ms } => max_seekable_ms,
                _ => resolved_duration,
            };
            state.bump_playback(|s| {
                s.is_playing = true;
                s.is_buffering = false;
                s.phase = SnapshotPlaybackPhase::Playing;
                s.current_track_id = Some(track_id);
                if let Some(track) = &track {
                    s.title = Some(track.title.clone());
                    s.artist = Some(track.artist.clone());
                    s.album = Some(track.album.clone());
                    s.cover_art_id = track.cover_art_id.clone();
                }
                s.duration_ms = resolved_duration;
                s.max_seekable_ms = max_seekable_ms;
                s.seek_kind = seek_kind;
                s.shuffle_enabled = shuffle_enabled;
                s.repeat_mode = repeat_mode;
                s.queue = items;
                s.queue_index = queue_index;
                s.replay_gain_mode = rg_mode;
                s.signal_summary = Some(summary);
                s.source_kind = source_kind;
                s.source_summary = source_summary;
                s.error_message = None;
            });
        }
        AudioEvent::SignalPathChanged { signal_path, token } => {
            if !is_current_token(token) {
                return;
            }
            let summary = format_signal_summary(&signal_path);
            state.bump_playback(|s| {
                s.signal_summary = Some(summary);
            });
        }
        AudioEvent::Ended { token } => {
            if !is_current_token(token) {
                return;
            }
            state.bump_playback(|s| {
                s.is_playing = false;
                s.is_buffering = false;
                s.phase = SnapshotPlaybackPhase::Ended;
            });
        }
        AudioEvent::Error { error, token } => {
            if !is_current_token(token) {
                return;
            }
            state.bump_playback(|s| {
                s.is_playing = false;
                s.is_buffering = false;
                s.phase = SnapshotPlaybackPhase::Ended;
                s.signal_summary = None;
                s.error_message = Some(error.message);
            });
        }
        AudioEvent::SeekCompleted { token } => {
            if !is_current_token(token) {
                return;
            }
            state.bump_playback(|s| {
                s.is_buffering = false;
                if s.phase != SnapshotPlaybackPhase::Ended {
                    s.phase = if s.is_playing {
                        SnapshotPlaybackPhase::Playing
                    } else {
                        SnapshotPlaybackPhase::Paused
                    };
                }
            });
        }
    }
}

fn shared_runtime() -> AppResult<&'static tokio::runtime::Runtime> {
    static RUNTIME: OnceLock<Result<tokio::runtime::Runtime, String>> = OnceLock::new();
    let result = RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| e.to_string())
    });
    match result {
        Ok(runtime) => Ok(runtime),
        Err(err) => Err(AppError::new(
            ErrorCode::Unknown,
            format!("async runtime init failed: {err}"),
            false,
        )),
    }
}

fn fnv64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

const DEFAULT_DOWNLOAD_CAP_BYTES: u64 = 10 * 1024 * 1024 * 1024;
const DEFAULT_WIFI_ONLY_DOWNLOADS: bool = true;
const DEFAULT_REQUIRE_HTTPS: bool = true;
const DEFAULT_SCROBBLE_ENABLED: bool = false;

fn bool_setting_value(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}

fn parse_bool_setting(raw: &str, default: bool) -> bool {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => true,
        "false" | "0" => false,
        _ => default,
    }
}

fn write_call<T>(
    writer: &StoreWriter,
    build: impl FnOnce(mpsc::Sender<AppResult<T>>) -> WriteCommand,
) -> AppResult<T> {
    let (reply, rx) = mpsc::channel();
    writer.send(build(reply))?;
    match rx.recv() {
        Ok(result) => result,
        Err(_) => Err(AppError::new(
            ErrorCode::Storage,
            "writer channel closed",
            true,
        )),
    }
}

fn eq_filter_kind_from_snapshot(kind: EqFilterKindSnapshot) -> EqFilterKind {
    match kind {
        EqFilterKindSnapshot::Peaking => EqFilterKind::Peaking,
        EqFilterKindSnapshot::LowShelf => EqFilterKind::LowShelf,
        EqFilterKindSnapshot::HighShelf => EqFilterKind::HighShelf,
        EqFilterKindSnapshot::LowPass => EqFilterKind::LowPass,
        EqFilterKindSnapshot::HighPass => EqFilterKind::HighPass,
    }
}

fn eq_filter_kind_to_snapshot(kind: EqFilterKind) -> EqFilterKindSnapshot {
    match kind {
        EqFilterKind::Peaking => EqFilterKindSnapshot::Peaking,
        EqFilterKind::LowShelf => EqFilterKindSnapshot::LowShelf,
        EqFilterKind::HighShelf => EqFilterKindSnapshot::HighShelf,
        EqFilterKind::LowPass => EqFilterKindSnapshot::LowPass,
        EqFilterKind::HighPass => EqFilterKindSnapshot::HighPass,
    }
}

fn eq_profile_from_snapshot(input: EqProfileSnapshot) -> AppResult<EqProfile> {
    let id = input.id.trim();
    if id.is_empty() || id.len() > 128 {
        return Err(AppError::new(
            ErrorCode::InvalidState,
            "EQ profile id must be 1-128 characters",
            false,
        ));
    }
    if input.bands.is_empty() || input.bands.len() > 16 {
        return Err(AppError::new(
            ErrorCode::InvalidState,
            "EQ profile must have 1-16 bands",
            false,
        ));
    }
    if !input.preamp_db.is_finite() {
        return Err(AppError::new(
            ErrorCode::InvalidState,
            "EQ preamp must be finite",
            false,
        ));
    }
    let mut bands = Vec::with_capacity(input.bands.len());
    for band in input.bands {
        if !band.freq_hz.is_finite() || !band.gain_db.is_finite() || !band.q.is_finite() {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                "EQ band parameters must be finite",
                false,
            ));
        }
        bands.push(EqBand {
            enabled: band.enabled,
            kind: eq_filter_kind_from_snapshot(band.kind),
            freq_hz: band.freq_hz.clamp(10.0, 24_000.0),
            gain_db: band.gain_db.clamp(-24.0, 24.0),
            q: band.q.clamp(0.1, 20.0),
        });
    }
    let name = {
        let trimmed = input.name.trim();
        if trimmed.is_empty() {
            "Custom".to_string()
        } else {
            trimmed.chars().take(128).collect()
        }
    };
    let mode = match input.mode {
        EqModeSnapshot::Simple => EqMode::Simple,
        EqModeSnapshot::Parametric => EqMode::Parametric,
    };
    Ok(EqProfile {
        id: id.to_string(),
        name,
        mode,
        enabled: input.enabled,
        auto_preamp: input.auto_preamp,
        preamp_db: input.preamp_db.clamp(-24.0, 12.0),
        bands,
        updated_hlc: input.updated_hlc,
    })
}

fn eq_profile_to_snapshot(profile: &EqProfile) -> EqProfileSnapshot {
    EqProfileSnapshot {
        id: profile.id.clone(),
        name: profile.name.clone(),
        mode: match profile.mode {
            EqMode::Simple => EqModeSnapshot::Simple,
            EqMode::Parametric => EqModeSnapshot::Parametric,
        },
        enabled: profile.enabled,
        auto_preamp: profile.auto_preamp,
        preamp_db: profile.preamp_db,
        bands: profile
            .bands
            .iter()
            .map(|band| EqBandSnapshot {
                enabled: band.enabled,
                kind: eq_filter_kind_to_snapshot(band.kind),
                freq_hz: band.freq_hz,
                gain_db: band.gain_db,
                q: band.q,
            })
            .collect(),
        updated_hlc: profile.updated_hlc,
    }
}

fn replay_gain_to_snapshot(mode: ReplayGainMode) -> SnapshotReplayGainMode {
    match mode {
        ReplayGainMode::Track => SnapshotReplayGainMode::Track,
        ReplayGainMode::Album => SnapshotReplayGainMode::Album,
        ReplayGainMode::Off => SnapshotReplayGainMode::Off,
    }
}

fn output_rule_from_snapshot(input: OutputRuleSnapshot) -> AppResult<OutputRule> {
    let id = input.id.trim();
    let transport = input.transport_pattern.trim();
    let device = input.device_pattern.trim();
    let profile_id = input.eq_profile_id.trim();
    if id.is_empty() || transport.is_empty() || device.is_empty() || profile_id.is_empty() {
        return Err(AppError::new(
            ErrorCode::InvalidState,
            "output rule requires id, transport, device pattern, and EQ profile id",
            false,
        ));
    }
    Ok(OutputRule {
        id: id.to_string(),
        transport_pattern: transport.to_ascii_lowercase(),
        device_pattern: device.to_string(),
        eq_profile_id: profile_id.to_string(),
        replay_gain_mode: input.replay_gain_mode.map(|mode| match mode {
            SnapshotReplayGainMode::Track => ReplayGainMode::Track,
            SnapshotReplayGainMode::Album => ReplayGainMode::Album,
            SnapshotReplayGainMode::Off => ReplayGainMode::Off,
        }),
        updated_hlc: input.updated_hlc,
    })
}

fn output_rule_to_snapshot(rule: &OutputRule) -> OutputRuleSnapshot {
    OutputRuleSnapshot {
        id: rule.id.clone(),
        transport_pattern: rule.transport_pattern.clone(),
        device_pattern: rule.device_pattern.clone(),
        eq_profile_id: rule.eq_profile_id.clone(),
        replay_gain_mode: rule.replay_gain_mode.map(replay_gain_to_snapshot),
        updated_hlc: rule.updated_hlc,
    }
}

fn output_route_snapshot(route: &OutputRouteSignature) -> OutputRoute {
    OutputRoute {
        transport: route.transport.clone(),
        device_key: route.device_key.clone(),
        display_name: route.display_name.clone(),
        max_sample_rate_hz: route.max_sample_rate_hz,
    }
}

fn pin_kind_to_domain(kind: DownloadPinKind) -> PinKind {
    match kind {
        DownloadPinKind::Track => PinKind::Track,
        DownloadPinKind::Album => PinKind::Album,
        DownloadPinKind::Playlist => PinKind::Playlist,
    }
}

fn parse_download_pin(
    pin_kind: Option<DownloadPinKind>,
    pin_entity_id: Option<String>,
) -> AppResult<Option<(PinKind, String)>> {
    match (pin_kind, pin_entity_id) {
        (None, None) => Ok(None),
        (Some(kind), Some(entity_id)) if !entity_id.trim().is_empty() => {
            Ok(Some((pin_kind_to_domain(kind), entity_id)))
        }
        _ => Err(AppError::new(
            ErrorCode::InvalidState,
            "download pin requires both a kind and entity id",
            false,
        )),
    }
}

fn safe_path_component(input: &str) -> String {
    let mut out = String::new();
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            out.push(ch);
        } else {
            out.push('_');
        }
        if out.len() >= 96 {
            break;
        }
    }
    if out.is_empty() || out == "." || out == ".." {
        "default".to_string()
    } else {
        out
    }
}

fn download_paths(
    paths: &StorePaths,
    server_id: &str,
    track_id: &str,
    codec: AudioCodec,
) -> (PathBuf, PathBuf) {
    let ext = codec_hint_ext(codec).unwrap_or("bin");
    let dir = paths.downloads_dir.join(safe_path_component(server_id));
    let final_path = dir.join(format!("{}.{}", safe_path_component(track_id), ext));
    let part_path = PathBuf::from(format!("{}.part", final_path.to_string_lossy()));
    (final_path, part_path)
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
    *lock_unpoison(slot) = Some(creds);
    Ok(())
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
        let runtime = shared_runtime()?;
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
