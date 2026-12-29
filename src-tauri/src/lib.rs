// This crate is the Tauri shell: it owns the audio engine, the protocol
// handlers, the plugins and the platform integrations. The product's
// behaviour — the Subsonic client, the local store, the sync engine, the
// queries — lives in `resonance_core`, one crate below, where no UI can
// reach it.
//
// These re-exports keep every `crate::db::…`, `crate::error::…`,
// `crate::subsonic_client::…` and `crate::sync_engine::…` path in this
// crate resolving, so the adapter is a thin layer over the core rather
// than a fork of it.
pub use resonance_core::{
    audio, auth, cover_cache, db, download_manager, error, rate_limit, rating, star,
    subsonic_client, subsonic_source, sync_engine, test_helpers,
};

pub mod commands;
pub mod mpris;
pub mod panic_stats;
pub mod paths;
pub mod queries;
mod remote_image;
pub mod stream_protocol;

#[cfg(test)]
mod test_support;

use auth::AuthState;
use commands::download as download_cmds;
use commands::queue as queue_cmds;
use commands::sync as sync_cmds;
use cover_cache::CoverCache;
use db::init_db_at;
use download_manager::DownloadManager;
use paths::{covers_dir, default_db_path, downloads_dir};
use remote_image::RemoteImageCache;
use std::sync::Arc;
use subsonic_client::SubsonicClient;
use tauri::{Emitter, Manager};

// The Android FFI boundary is linked **only** for its `#[no_mangle]` JNI entry
// point, which the JVM calls — so nothing in this crate names it, and rustc never
// codegens it without this import. Measured: before this line the packaged
// `libresonance_lib.so` did not export
// `Java_com_darkshadow_resonance_MainActivity_initAndroidContext` at all, and the
// crate's own error string was absent from the binary (its paths in `strings` came
// from wry's unrelated `run_on_android_context`). `as _` is the idiom: it marks the
// crate reachable without importing a name.
#[cfg(target_os = "android")]
use resonance_android_context as _;

// Suppress unwrap/panic warnings in test code — idiomatic in tests.
// Allow expect() in run() for startup-critical initialization (DB, dirs, Tauri bootstrap).
#[cfg_attr(test, allow(clippy::unwrap_used, clippy::panic))]
#[cfg_attr(mobile, tauri::mobile_entry_point)]
#[allow(clippy::expect_used)]
pub fn run() {
    // Ticket 23: install the panic hook first so even failures during logging
    // or Tauri setup are recorded. In-memory only — zero telemetry.
    panic_stats::install_panic_hook();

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
            let db_state =
                init_db_at(default_db_path(app.handle())).expect("Failed to initialize database");
            app.manage(db_state);
            app.manage(AuthState::new());
            app.manage(crate::rate_limit::RateLimitState::open_or_memory(
                &default_db_path(app.handle()),
            ));
            app.manage(SubsonicClient::new());
            // The live queue: the core's rules, held by the shell (ADR-0011).
            // The webview asks the shell, the shell asks the core, and the
            // core answers — so the webview keeps no second copy of the rules.
            app.manage(crate::commands::queue::LiveQueue::default());
            // The native audio engine (ADR-0005) starts lazily, when the
            // controller first needs it, so an app with no output device still
            // opens and can fall back to the webview element.
            app.manage(crate::commands::audio_engine::AudioEngineState::new());

            let cover_cache = CoverCache::new(covers_dir(app.handle()));
            cover_cache
                .ensure_dir()
                .expect("Failed to create cover cache dir");
            app.manage(cover_cache);
            app.manage(RemoteImageCache::new());
            // MPRIS (Linux): registers org.mpris.MediaPlayer2.Resonance when a
            // session bus exists; degrades to a no-op handle otherwise.
            app.manage(mpris::MprisHandle::init(app.handle()));

            // The core's manager takes a directory and a progress *sink*: the
            // core does not push (ADR-0011), so what a download report
            // becomes is the shell's decision — here, a Tauri event.
            let handle = app.handle().clone();
            let dm = DownloadManager::new(downloads_dir(app.handle()), Arc::new(move |progress| {
                let _ = handle.emit("download-progress", progress);
            }));
            dm.ensure_downloads_dir()
                .expect("Failed to create downloads directory");
            app.manage(dm);

            // Ticket 15: restore the persisted cache cap / download TTL, then
            // sweep expired downloads + stale partials now and every
            // TTL_SWEEP_INTERVAL (the interval's first tick fires immediately).
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let db_state = handle.state::<db::DbState>();
                let dm = handle.state::<DownloadManager>();
                if let Err(e) = dm.hydrate_settings(&db_state.conn).await {
                    tracing::warn!(target: "download", error = %e, "settings hydration failed; defaults apply");
                }
                let mut ticker = tokio::time::interval(download_manager::TTL_SWEEP_INTERVAL);
                ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                loop {
                    ticker.tick().await;
                    if let Err(e) = dm.cleanup_expired(&db_state.conn).await {
                        tracing::warn!(target: "download", error = %e, "TTL sweep failed");
                    }
                    if let Err(e) = dm.cleanup_orphaned_files().await {
                        tracing::warn!(target: "download", error = %e, "partial-download sweep failed");
                    }
                }
            });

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

            // `cover://localhost/remote?url=…` proxies a third-party artist
            // image (SSRF-hardened, see stream_protocol). Detected before the
            // cover-id path so it never hits the CoverCache.
            let wants_remote = cover_id == "remote";
            let remote_url = uri.query().and_then(|q| {
                q.split('&').find_map(|kv| {
                    let (k, v) = kv.split_once('=')?;
                    (k == "url").then(|| v.to_string())
                })
            });
            let remote_url =
                remote_url.and_then(|v| urlencoding::decode(&v).ok().map(|s| s.into_owned()));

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
                let response = if wants_remote {
                    let cache = app.state::<RemoteImageCache>();
                    remote_image::remote_image_response(&cache, auth, remote_url.as_deref())
                        .await
                } else {
                    match auth {
                        Err(_) => tauri::http::Response::builder()
                            .status(401)
                            .header("Content-Type", "text/plain")
                            .body(b"not authenticated".to_vec())
                            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new())),
                        Ok(auth) => {
                            let cache = app.state::<CoverCache>();
                            match cache.get_or_fetch(&auth, &cover_id, &size).await {
                                Ok(bytes) => {
                                    let mime =
                                        cover_cache::sniff_image_mime(&bytes).unwrap_or("image/jpeg");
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
                    }
                };
                responder.respond(response);
            });
        })
        // Credential-free stream protocol: webview asks stream://localhost/<id>
        // (?maxBitRate=N); Rust mints the credentialed URL from AuthState,
        // proxies the bytes and relays status/headers (see stream_protocol).
        .register_asynchronous_uri_scheme_protocol("stream", |ctx, request, responder| {
            let uri = request.uri().to_string();
            let range = request
                .headers()
                .get(tauri::http::header::RANGE)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn(async move {
                let auth = app.state::<AuthState>().get();
                let response =
                    stream_protocol::handle_stream_request(auth, &uri, range.as_deref()).await;
                responder.respond(response);
            });
        })
        .plugin(tauri_plugin_secure_storage::init())
        .plugin(tauri_plugin_android_vault::init())
        .plugin(tauri_plugin_native_audio::init())
        .plugin(tauri_plugin_media_session::init())
        // Update checks are opt-out (Settings → About) and the only network
        // host besides the user's own server: the pinned GitHub Releases
        // endpoint in tauri.conf.json.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .invoke_handler(tauri::generate_handler![
            sync_cmds::start_sync,
            sync_cmds::refresh_starred,
            commands::star::star_entity_cmd,
            commands::rating::set_rating,
            queries::get_all_artists,
            queries::get_artist,
            queries::get_all_albums,
            queries::get_album_by_id,
            queries::get_discover_picks,
            queries::get_albums_by_artist,
            queries::get_tracks_by_album,
            queries::get_starred,
            queries::get_playlists,
            queries::get_playlist_tracks,
            queries::get_recently_played,
            crate::commands::play_stats::record_playback,
            crate::commands::play_stats::apply_server_play_stats,
            queries::search_local,
            queries::search_playlists_local,
            queries::browse_library_facets,
            queries::get_library_decades,
            queries::get_local_discovery,
            queries::query_smart_filter_tracks,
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
            download_cmds::get_max_cache_size,
            download_cmds::set_max_cache_size,
            download_cmds::get_download_ttl,
            download_cmds::set_download_ttl,
            download_cmds::cleanup_downloads,
            download_cmds::get_downloads_dir,
            download_cmds::set_downloads_dir,
            download_cmds::reset_downloads_dir,
            sync_cmds::run_delta_sync,
            sync_cmds::update_auth,
            sync_cmds::ping_server,
            sync_cmds::get_song,
            sync_cmds::get_music_folders,
            sync_cmds::set_music_folder,
            queue_cmds::save_queue_state,
            queue_cmds::load_queue_state,
            queue_cmds::prune_stale_queue_state,
            queue_cmds::queue_state,
            queue_cmds::queue_play_track,
            queue_cmds::queue_next,
            queue_cmds::queue_previous,
            queue_cmds::queue_toggle_shuffle,
            queue_cmds::queue_toggle_repeat,
            queue_cmds::queue_remove,
            queue_cmds::queue_add,
            queue_cmds::queue_jump_to,
            queue_cmds::queue_move,
            queue_cmds::queue_clear,
            queue_cmds::queue_restore,
            queue_cmds::queue_adopt,
            queue_cmds::replay_gain_decision,
            queue_cmds::classify_playback_failure,
            queue_cmds::load_queue_track_json,
            crate::commands::scrobble::scrobble_threshold,
            crate::commands::scrobble::now_playing,
            crate::commands::scrobble::submit_scrobble,
            crate::commands::scrobble::queue_scrobble,
            crate::commands::scrobble::flush_scrobbles,
            crate::commands::play_queue::get_server_play_queue,
            crate::commands::play_queue::save_server_play_queue,
            crate::commands::jukebox::jukebox_control,
            crate::commands::lyrics::get_lyrics,
            crate::commands::lyrics::fetch_lrclib_lyrics,
            crate::commands::comforts::get_pinned_comforts,
            crate::commands::comforts::toggle_pinned_comfort,
            crate::commands::comforts::reorder_pinned_comforts,
            crate::commands::comforts::get_quiet_ritual_tracks,
            crate::commands::comforts::get_eq_profile,
            crate::commands::comforts::save_eq_profile,
            crate::commands::comforts::get_audio_output_device,
            crate::commands::comforts::list_audio_output_devices,
            crate::commands::search::search_remote,
            crate::commands::search::get_album_list_remote,
            crate::commands::search::get_artist_info,
            crate::commands::search::get_album_fallback,
            crate::commands::folders::get_music_directory,
            crate::commands::cover::clear_cover_cache,
            crate::commands::cover::get_cover_cache_size,
            crate::commands::privacy::wipe_all_data,
            crate::commands::playlists::create_playlist,
            crate::commands::playlists::rename_playlist,
            crate::commands::playlists::delete_playlist,
            crate::commands::playlists::get_playlist_snapshot,
            crate::commands::playlists::save_playlist_snapshot,
            crate::commands::playlists::add_track_to_playlist,
            crate::commands::playlists::remove_track_from_playlist,
            crate::commands::playlists::reorder_playlist,
            crate::commands::playlists::get_open_subsonic_extensions,
            crate::commands::offline_outbox::enqueue_mutation,
            crate::commands::offline_outbox::flush_pending_mutations,
            crate::commands::offline_outbox::clear_mutations_for_server,
            crate::commands::discovery::get_similar_songs_remote,
            crate::commands::discovery::get_random_songs_remote,
            crate::commands::discovery::get_top_songs_remote,
            crate::commands::discovery::get_now_playing_remote,
            crate::commands::token::derive_subsonic_token,
            mpris::report_playback_state,
            stream_protocol::mint_stream_url,
            crate::commands::audio_engine::audio_engine_start,
            crate::commands::audio_engine::audio_engine_shutdown,
            crate::commands::audio_engine::audio_engine_load,
            crate::commands::audio_engine::audio_engine_play,
            crate::commands::audio_engine::audio_engine_pause,
            crate::commands::audio_engine::audio_engine_seek,
            crate::commands::audio_engine::audio_engine_stop,
            crate::commands::audio_engine::audio_engine_set_volume,
            crate::commands::audio_engine::audio_engine_set_eq_bands,
            crate::commands::audio_engine::audio_engine_queue_next,
            crate::commands::audio_engine::audio_engine_clear_next,
            crate::commands::audio_engine::audio_engine_status,
            crate::commands::audio_engine::set_audio_output_device,
            crate::commands::audio_engine::set_audio_buffer_profile,
            panic_stats::get_panic_count,
            crate::commands::perf::get_process_rss_mb,
            crate::commands::perf::get_eq_cpu_pct,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    #[test]
    fn unknown_cover_bytes_still_serve_jpeg() {
        assert_eq!(
            super::cover_cache::sniff_image_mime(b"unknown").unwrap_or("image/jpeg"),
            "image/jpeg"
        );
    }
}
