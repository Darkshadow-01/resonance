pub mod commands;
pub mod db;
pub mod download_manager;
pub mod error;
pub mod queries;
pub mod star;
pub mod subsonic_client;
pub mod sync;
pub mod sync_engine;

use commands::download as download_cmds;
use commands::sync::{self as sync_cmds, AuthState};
use db::{init_db, DbState};
use download_manager::DownloadManager;
use std::sync::Mutex;
use tauri::Manager;

// Suppress unwrap/expect/panic warnings in test code — idiomatic in tests.
#[cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
#[cfg_attr(mobile, tauri::mobile_entry_point)]
#[allow(clippy::expect_used)]
pub fn run() {
    // Initialize structured logging. RUST_LOG env var controls level; defaults to "warn".
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    tracing::info!(version = env!("CARGO_PKG_VERSION"), "Starting Aurora");

    tauri::Builder::default()
        .setup(|app| {
            let conn = init_db(app.handle()).expect("Failed to initialize database");
            app.manage(DbState {
                conn: Mutex::new(conn),
            });
            app.manage(AuthState::new());

            let dm = DownloadManager::new(app.handle().clone());
            dm.ensure_downloads_dir()
                .expect("Failed to create downloads directory");
            let dm_clone = dm.clone();
            let rt = tokio::runtime::Handle::current();
            rt.spawn(async move {
                let _ = dm_clone.cleanup_orphaned_files().await;
            });
            app.manage(dm);

            Ok(())
        })
        .plugin(tauri_plugin_secure_storage::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            sync::start_sync,
            star::star_entity_cmd,
            queries::get_all_artists,
            queries::get_artist,
            queries::get_all_albums,
            queries::get_albums_by_artist,
            queries::get_tracks_by_album,
            queries::get_starred,
            queries::get_playlists,
            queries::get_playlist_tracks,
            queries::search_local,
            download_cmds::download_track,
            download_cmds::cancel_download,
            download_cmds::get_download_status,
            download_cmds::is_track_downloaded,
            download_cmds::get_downloaded_tracks,
            download_cmds::delete_download,
            download_cmds::get_cache_size,
            download_cmds::clear_cache,
            download_cmds::get_storage_usage,
            download_cmds::get_lru_tracks,
            download_cmds::evict_cache,
            download_cmds::set_max_cache_size,
            download_cmds::get_max_cache_size,
            download_cmds::download_album_tracks,
            sync_cmds::run_delta_sync,
            sync_cmds::update_auth,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
