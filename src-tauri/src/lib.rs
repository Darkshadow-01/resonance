pub mod auth;
pub mod commands;
pub mod cover_cache;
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
use cover_cache::CoverCache;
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

            let cover_cache = CoverCache::new(app.handle());
            cover_cache
                .ensure_dir()
                .expect("Failed to create cover cache dir");
            app.manage(cover_cache);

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
        // Credential-free cover protocol: webview requests cover://localhost/<id>?size=N;
        // Rust mints Subsonic URL with AuthState and serves from LRU disk cache.
        .register_asynchronous_uri_scheme_protocol("cover", |ctx, request, responder| {
            let uri = request.uri();
            // Linux/macOS: cover://localhost/<id>?size=300
            // Windows:     http://cover.localhost/<id>?size=300
            let path = uri.path().trim_matches('/').to_string();
            let host = uri.host().unwrap_or("");
            let raw_id = if host.is_empty() || host == "localhost" || host.ends_with(".localhost") {
                path
            } else if path.is_empty() {
                host.to_string()
            } else {
                path
            };
            let cover_id = urlencoding::decode(&raw_id)
                .map(|s| s.into_owned())
                .unwrap_or(raw_id);

            let size = uri
                .query()
                .and_then(|q| {
                    q.split('&').find_map(|kv| {
                        let (k, v) = kv.split_once('=')?;
                        (k == "size").then(|| v.to_string())
                    })
                })
                .unwrap_or_else(|| "300".to_string());

            let app = ctx.app_handle().clone();

            if cover_id.is_empty() {
                responder.respond(
                    tauri::http::Response::builder()
                        .status(400)
                        .header("Content-Type", "text/plain")
                        .body(b"missing cover id".to_vec())
                        .unwrap_or_else(|_| tauri::http::Response::new(Vec::new())),
                );
                return;
            }

            tauri::async_runtime::spawn(async move {
                let auth = app.state::<AuthState>().get();
                let response = match auth {
                    Err(_) => tauri::http::Response::builder()
                        .status(401)
                        .header("Content-Type", "text/plain")
                        .body(b"not authenticated".to_vec())
                        .unwrap_or_else(|_| tauri::http::Response::new(Vec::new())),
                    Ok(auth) => {
                        let cache = app.state::<CoverCache>();
                        match cache.get_or_fetch(&auth, &cover_id, &size).await {
                            Ok(bytes) => {
                                let mime = cover_cache::sniff_image_mime(&bytes);
                                tauri::http::Response::builder()
                                    .status(200)
                                    .header("Content-Type", mime)
                                    .header("Cache-Control", "private, max-age=86400")
                                    .body(bytes)
                                    .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
                            }
                            Err(_) => tauri::http::Response::builder()
                                .status(404)
                                .header("Content-Type", "text/plain")
                                .body(b"cover not found".to_vec())
                                .unwrap_or_else(|_| tauri::http::Response::new(Vec::new())),
                        }
                    }
                };
                responder.respond(response);
            });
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
            crate::commands::cover::clear_cover_cache,
            crate::commands::cover::get_cover_cache_size,
            crate::commands::privacy::wipe_all_data,
            crate::commands::playlists::create_playlist,
            crate::commands::playlists::rename_playlist,
            crate::commands::playlists::delete_playlist,
            crate::commands::playlists::add_track_to_playlist,
            crate::commands::playlists::remove_track_from_playlist,
            crate::commands::playlists::get_open_subsonic_extensions,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
