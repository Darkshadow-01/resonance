//! SQLite WAL persistence, single-writer mutation lane, keyset pagination,
//! reference-counted offline downloads, and durable outbox.

pub mod db;
pub mod downloads;
pub mod eq;
pub mod outbox;
pub mod queries;
pub mod queue;
pub mod writer;

pub use db::{open_read_conn, open_write_conn, StorePaths};
pub use downloads::{DownloadEntry, DownloadState, DownloadsRepo, EvictionSummary};
pub use eq::{load_eq_profiles, load_output_rules, save_eq_profile, save_output_rule};
pub use outbox::{MutationReceipt, OutboxCounts, OutboxOp, OutboxRepo, StoreMutation};
pub use queries::{LibraryCounts, LibraryReader};
pub use queue::{load_player_queue, PersistedQueue, QueueTrackRecord};
pub use writer::{StoreWriter, WriteCommand};
