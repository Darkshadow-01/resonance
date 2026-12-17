//! The Resonance domain core.
//!
//! Everything here is behaviour, and nothing here is presentation. The
//! crate exists because the product's rules — how a library is synced, how a
//! queue is ordered, what a track row is — were split across a Rust engine
//! and a TypeScript view layer, and the two halves were about to be rebuilt
//! as two native shells. A rule that lives in one place cannot drift.
//!
//! # What a shell may expect
//!
//! * **Commands** — `sync_all`, `albums`, `artists`. They take plain data
//!   and return plain data.
//! * **A snapshot** — `Core::snapshot()` answers "what is true now" without
//!   a subscription. There is no push channel: a shell reads when it wants
//!   to, and compares `version` to know whether anything changed.
//! * **No runtime types.** Nothing in the public API is a `tokio` channel or
//!   a Tauri event, so a shell is free to be immediate-mode (egui), reactive
//!   (Compose) or neither.
//!
//! # What a shell may not do
//!
//! * Re-implement a rule that lives here. If the shell needs the answer to
//!   a question the core can answer, the shell asks the core.
//! * Resolve its own paths on the core's behalf — it passes them in.

pub mod audio;
pub mod auth;
pub mod bytes;
pub mod core;
pub mod cover_cache;
pub mod credentials;
pub mod db;
pub mod download_manager;
pub mod error;
pub mod listening_history;
pub mod outbox;
pub mod perf;
pub mod playback_error;
pub mod player;
pub mod queries;
pub mod queue;
pub mod rate_limit;
pub mod rating;
pub mod redact;
pub mod star;
pub mod subsonic_client;
pub mod subsonic_source;
pub mod sync_engine;
pub mod token;
pub mod track;

// The test doubles are compiled always, not under `cfg(test)`: a dependency
// is never compiled with `cfg(test)`, so the Tauri app's own test build
// would find them empty. They are dead code in a release build and the
// linker removes them.
pub mod test_helpers;

// The eval harness measures this crate's read paths, so it lives here.
#[cfg(test)]
pub mod eval;

pub use audio::dsp::{
    select_gain, ReplayGainDecision, ReplayGainMode, ReplayGainTags, SelectedGain,
};
pub use bytes::{fetch_track_bytes, fetch_track_bytes_with_format, ByteError, TrackBytes};
pub use core::{ConnectionState, Core, CorePaths, CoreSnapshot, LibraryCounts, SyncState};
pub use credentials::{CredentialStore, MemoryCredentialStore, StoredServer};
pub use db::{in_memory_db, init_db_at, DbState};
pub use error::{AppError, AppResult};
pub use listening_history::PlayStat;
pub use playback_error::{
    classify, classify_error, PlaybackAction, PlaybackCause, PlaybackContext, PlaybackFailure,
};
pub use player::{Player, PlayerSnapshot};
pub use queue::{Queue, QueuedTrack, RepeatMode};
pub use subsonic_client::{
    AuthConfig, JukeboxAction, JukeboxApiClient, JukeboxStatus, SubsonicClient, SyncApiClient,
};
pub use sync_engine::{SyncCancel, SyncEngine};
pub use token::{derive_subsonic_token, TokenDerivation};
pub use track::{TrackError, TrackHandle, TranscodeFormat};
