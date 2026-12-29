//! OpenSubsonic client, batched delta sync, HLC cross-device continuity,
//! remote HTTP ByteSources, and atomic resumable offline download worker.

pub mod continuity;
pub mod delta_sync;
pub mod download_worker;
pub mod hlc;
pub mod outbox_sync;
pub mod remote_source;
pub mod subsonic;

pub use continuity::{ContinuitySnapshot, DeviceHeartbeat, RelayClient};
pub use delta_sync::{DeltaSyncEngine, SyncPhase, SyncProgress, SyncSummary};
pub use download_worker::{DownloadRequest, DownloadWorker};
pub use hlc::{HlcClock, HlcTimestamp};
pub use outbox_sync::{retry_backoff_ms, OutboxFlushSummary, OutboxSyncEngine};
pub use remote_source::{
    resolve_playback_source, RangeHttpByteSource, RangeStreamControl, ResolvedPlaybackSource,
    TranscodeHttpByteSource, TranscodeStreamControl,
};
pub use subsonic::{
    validate_server_url, validate_server_url_with_policy, AuthCredentials, SubsonicClient,
};
