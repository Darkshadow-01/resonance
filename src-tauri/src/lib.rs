pub mod auth;
pub mod commands;
pub mod db;
pub mod download_manager;
pub mod error;
pub mod queries;
pub mod star;
pub mod subsonic_client;
pub mod sync_engine;

#[cfg(test)]
pub mod test_helpers;

use auth::AuthState;
use commands::download as download_cmds;
use commands::queue as queue_cmds;
use commands::sync as sync_cmds;
use db::init_db;
use download_manager::DownloadManager;
use subsonic_client::SubsonicClient;
use tauri::Manager;

// Suppress unwrap/panic warnings in test code — idiomatic in tests.
// Allow expect() in run() for startup-critical initialization (DB, dirs, Tauri bootstrap).
#[cfg_attr(test, allow(clippy::unwrap_used, clippy::panic))]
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

    tracing::info!(version = env!("CARGO_PKG_VERSION"), "Starting Resonance");

    tauri::Builder::default()
        .setup(|app| {
            let db_state = init_db(app.handle()).expect("Failed to initialize database");
            app.manage(db_state);
            app.manage(AuthState::new());
            app.manage(crate::commands::rate_limit::RateLimitState::new());
            app.manage(SubsonicClient::new());

            let dm = DownloadManager::new(app.handle().clone());
            dm.ensure_downloads_dir()
                .expect("Failed to create downloads directory");
            let dm_clone = dm.clone();
            tauri::async_runtime::spawn(async move {
                let _ = dm_clone.cleanup_orphaned_files().await;
            });
            app.manage(dm);

            Ok(())
        })
        .plugin(tauri_plugin_secure_storage::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_native_audio::init())
        .invoke_handler(tauri::generate_handler![
            sync_cmds::start_sync,
            star::star_entity_cmd,
            queries::get_all_artists,
            queries::get_artist,
            queries::get_all_albums,
            queries::get_discover_picks,
            queries::get_albums_by_artist,
            queries::get_tracks_by_album,
            queries::get_starred,
            queries::get_playlists,
            queries::get_playlist_tracks,
            queries::search_local,
            queries::get_genres,
            queries::get_albums_by_genre,
            queries::get_years,
            queries::get_albums_by_year,
            download_cmds::download_track,
            download_cmds::get_downloaded_tracks,
            download_cmds::delete_download,
            download_cmds::clear_cache,
            download_cmds::get_storage_usage,
            download_cmds::download_album_tracks,
            sync_cmds::run_delta_sync,
            sync_cmds::update_auth,
            sync_cmds::ping_server,
            queue_cmds::save_queue_state,
            queue_cmds::load_queue_state,
            queue_cmds::prune_stale_queue_state,
            queue_cmds::load_queue_track_json,
            crate::commands::scrobble::now_playing,
            crate::commands::scrobble::submit_scrobble,
            crate::commands::scrobble::flush_scrobbles,
            crate::commands::lyrics::get_lyrics,
            crate::commands::search::search_remote,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
