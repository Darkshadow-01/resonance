use serde::{Deserialize, Serialize};

/// Coalesced version counters telling native shells *which* slice changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, uniffi::Record)]
pub struct StateVersions {
    pub library_version: u64,
    pub playback_version: u64,
}

/// Lane 1: progress phase of the OpenSubsonic library sync.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum SnapshotSyncPhase {
    #[default]
    Idle,
    Connecting,
    Artists,
    Albums,
    Tracks,
    Complete,
    Failed,
}

/// Lane 1: Immutable library/settings summary snapshot (0-2 Hz).
#[derive(Debug, Clone, Default, Serialize, Deserialize, uniffi::Record)]
pub struct LibrarySnapshot {
    pub version: u64,
    pub album_count: u64,
    pub artist_count: u64,
    pub track_count: u64,
    pub download_count: u64,
    pub downloads: Vec<DownloadItemSnapshot>,
    pub syncing: bool,
    pub sync_phase: SnapshotSyncPhase,
    pub sync_completed: u64,
    pub sync_total: u64,
    pub sync_error: Option<String>,
    pub active_server_id: Option<String>,
    /// True while the active server session permits cleartext HTTP (persistent indicator).
    pub cleartext_http: bool,
    pub download_storage_cap_bytes: u64,
    pub stream_quality: StreamQuality,
    pub replay_gain_mode: SnapshotReplayGainMode,
    /// Keep Downloads off metered/cellular connections. Defaults to true.
    pub wifi_only_downloads: bool,
    /// Refuse public plain-HTTP servers. Defaults to true.
    pub require_https: bool,
    /// Explicit opt-in to scrobbling plays. Defaults to false.
    pub scrobble_enabled: bool,
    pub outbox_pending: u64,
    pub outbox_failed: u64,
    pub outbox_flushing: bool,
    pub outbox_last_error: Option<String>,
    pub eq_profiles: Vec<EqProfileSnapshot>,
    pub output_rules: Vec<OutputRuleSnapshot>,
}

/// Result of one core outbox flush pass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct OutboxFlushSummary {
    pub applied: u64,
    pub retried: u64,
    pub failed: u64,
    pub pending: u64,
    pub failed_total: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum SnapshotDownloadState {
    Queued,
    Downloading,
    Complete,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum DownloadPinKind {
    Track,
    Album,
    Playlist,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct DownloadItemSnapshot {
    pub track_id: String,
    pub state: SnapshotDownloadState,
    pub downloaded_bytes: u64,
    pub expected_bytes: Option<u64>,
    pub pinned: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum SnapshotReplayGainMode {
    Track,
    #[default]
    Album,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum EqFilterKindSnapshot {
    Peaking,
    LowShelf,
    HighShelf,
    LowPass,
    HighPass,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct EqBandSnapshot {
    pub enabled: bool,
    pub kind: EqFilterKindSnapshot,
    pub freq_hz: f32,
    pub gain_db: f32,
    pub q: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum EqModeSnapshot {
    Simple,
    Parametric,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct EqProfileSnapshot {
    pub id: String,
    pub name: String,
    pub mode: EqModeSnapshot,
    pub enabled: bool,
    pub auto_preamp: bool,
    pub preamp_db: f32,
    pub bands: Vec<EqBandSnapshot>,
    pub updated_hlc: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct OutputRuleSnapshot {
    pub id: String,
    pub transport_pattern: String,
    pub device_pattern: String,
    pub eq_profile_id: String,
    pub replay_gain_mode: Option<SnapshotReplayGainMode>,
    pub updated_hlc: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum StreamQuality {
    /// Default: stream the original file untouched over range HTTP.
    #[default]
    Original,
    /// Optional bandwidth saver (MP3 transcode at the requested bitrate).
    Mp3Transcode { max_bitrate_kbps: u16 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum SnapshotSourceKind {
    LocalFile,
    LocalDownload,
    RemoteOriginal,
    RemoteTranscode,
}

#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
pub struct TrackDto {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub track_number: Option<u32>,
    pub duration_ms: u64,
    pub cover_art_id: Option<String>,
    pub codec: String,
    pub starred: bool,
    pub rating: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum SnapshotSeekKind {
    ExactLocal,
    RangeHttp,
    TranscodeOffset,
    BufferedOnly,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum SnapshotRepeatMode {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum SnapshotPlaybackPhase {
    #[default]
    Idle,
    Buffering,
    Playing,
    Paused,
    Ended,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct LocalTrackInput {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover_art_id: Option<String>,
    pub duration_ms: u64,
    pub path: String,
    pub hint_ext: Option<String>,
    pub replay_gain_linear: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct QueueTrackSnapshot {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover_art_id: Option<String>,
    pub duration_ms: u64,
}

/// Lane 2: Immutable playback control snapshot (0-10 Hz).
/// Never carries 60 Hz playhead ticks — those live in `AtomicAudioMetrics` (Lane 3).
#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
pub struct PlaybackSnapshot {
    pub version: u64,
    pub is_playing: bool,
    pub is_buffering: bool,
    pub phase: SnapshotPlaybackPhase,
    pub current_track_id: Option<String>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub cover_art_id: Option<String>,
    pub duration_ms: u64,
    pub seek_kind: SnapshotSeekKind,
    pub max_seekable_ms: u64,
    pub shuffle_enabled: bool,
    pub repeat_mode: SnapshotRepeatMode,
    pub queue: Vec<QueueTrackSnapshot>,
    pub queue_index: u32,
    pub replay_gain_mode: SnapshotReplayGainMode,
    pub active_eq_profile_id: String,
    pub signal_summary: Option<String>,
    pub active_output_route: Option<OutputRoute>,
    pub source_kind: Option<SnapshotSourceKind>,
    pub source_summary: Option<String>,
    pub error_message: Option<String>,
}

impl Default for PlaybackSnapshot {
    fn default() -> Self {
        Self {
            version: 0,
            is_playing: false,
            is_buffering: false,
            phase: SnapshotPlaybackPhase::Idle,
            current_track_id: None,
            title: None,
            artist: None,
            album: None,
            cover_art_id: None,
            duration_ms: 0,
            seek_kind: SnapshotSeekKind::ExactLocal,
            max_seekable_ms: 0,
            shuffle_enabled: false,
            repeat_mode: SnapshotRepeatMode::Off,
            queue: Vec::new(),
            queue_index: 0,
            replay_gain_mode: SnapshotReplayGainMode::Album,
            active_eq_profile_id: "flat".into(),
            signal_summary: None,
            active_output_route: None,
            source_kind: None,
            source_summary: None,
            error_message: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
pub struct AlbumCardDto {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub year: Option<u32>,
    pub cover_art_id: Option<String>,
    pub track_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct AlbumPageCursor {
    pub sort_value: String,
    pub tie_breaker_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
pub struct AlbumPage {
    pub items: Vec<AlbumCardDto>,
    pub next_cursor: Option<AlbumPageCursor>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, uniffi::Record)]
pub struct LocalSearchResults {
    pub albums: Vec<AlbumCardDto>,
    pub tracks: Vec<TrackDto>,
}

/// Server credentials returned to the Android Keystore vault after password
/// exchange. Persisted encrypted by the shell; never written to SQLite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct ServerCredentials {
    pub server_id: String,
    pub server_url: String,
    pub username: String,
    pub token_hex: String,
    pub salt: String,
}

/// OS audio-route description supplied by the native shell for EQ rule resolution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct OutputRoute {
    pub transport: String,
    pub device_key: String,
    pub display_name: String,
    pub max_sample_rate_hz: u32,
}
