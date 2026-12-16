//! The Tauri adapter for the domain's queries.
//!
//! The behaviour lives in `resonance_core::queries`; this module is the
//! webview's door onto it. Each function here is the same rule the core
//! already has, with the two things the core must not know about added:
//! a `#[tauri::command]` signature, and Tauri's `State` injection.
//!
//! Nothing is decided here. A shell that is not Tauri — egui, Compose —
//! calls `resonance_core::queries` directly and skips this file entirely.

use tauri::State;

use crate::db::DbState;
use crate::error::AppResult;

// The row types are the core's, re-exported so that `crate::queries::TrackRow`
// and the rest keep resolving for the rest of the app.
pub use resonance_core::queries::*;

#[tauri::command]
pub async fn get_all_albums(
    limit: Option<u64>,
    offset: Option<u64>,
    sort_by: Option<String>,
    sort_dir: Option<String>,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<AlbumRow>> {
    resonance_core::queries::get_all_albums(limit, offset, sort_by, sort_dir, db_state.inner())
        .await
}

#[tauri::command]
pub async fn get_album_by_id(
    album_id: String,
    db_state: State<'_, DbState>,
) -> AppResult<Option<AlbumRow>> {
    resonance_core::queries::get_album_by_id(album_id, db_state.inner()).await
}

#[tauri::command]
pub async fn get_discover_picks(db_state: State<'_, DbState>) -> AppResult<Vec<AlbumRow>> {
    resonance_core::queries::get_discover_picks(db_state.inner()).await
}

#[tauri::command]
pub async fn get_albums_by_artist(
    artist_id: String,
    sort_by: Option<String>,
    sort_dir: Option<String>,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<AlbumRow>> {
    resonance_core::queries::get_albums_by_artist(artist_id, sort_by, sort_dir, db_state.inner())
        .await
}

#[tauri::command]
pub async fn get_genres(db_state: State<'_, DbState>) -> AppResult<Vec<GenreCount>> {
    resonance_core::queries::get_genres(db_state.inner()).await
}

#[tauri::command]
pub async fn get_albums_by_genre(
    genre: String,
    limit: Option<u64>,
    offset: Option<u64>,
    cursor: Option<String>,
    db_state: State<'_, DbState>,
) -> AppResult<AlbumPage> {
    resonance_core::queries::get_albums_by_genre(genre, limit, offset, cursor, db_state.inner())
        .await
}

#[tauri::command]
pub async fn get_years(db_state: State<'_, DbState>) -> AppResult<Vec<YearCount>> {
    resonance_core::queries::get_years(db_state.inner()).await
}

#[tauri::command]
pub async fn get_albums_by_year(
    year: i64,
    limit: Option<u64>,
    offset: Option<u64>,
    cursor: Option<String>,
    db_state: State<'_, DbState>,
) -> AppResult<AlbumPage> {
    resonance_core::queries::get_albums_by_year(year, limit, offset, cursor, db_state.inner()).await
}

#[tauri::command]
pub async fn get_all_artists(
    limit: Option<u64>,
    offset: Option<u64>,
    sort_by: Option<String>,
    sort_dir: Option<String>,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<ArtistRow>> {
    resonance_core::queries::get_all_artists(limit, offset, sort_by, sort_dir, db_state.inner())
        .await
}

#[tauri::command]
pub async fn get_artist(
    artist_id: String,
    db_state: State<'_, DbState>,
) -> AppResult<Option<ArtistRow>> {
    resonance_core::queries::get_artist(artist_id, db_state.inner()).await
}

#[tauri::command]
pub async fn get_tracks_by_album(
    album_id: String,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<TrackRow>> {
    resonance_core::queries::get_tracks_by_album(album_id, db_state.inner()).await
}

#[tauri::command]
pub async fn get_playlist_tracks(
    playlist_id: String,
    db_state: State<'_, DbState>,
    auth_state: State<'_, crate::auth::AuthState>,
    client: State<'_, crate::subsonic_client::SubsonicClient>,
) -> AppResult<Vec<TrackRow>> {
    // A smart playlist re-fetches its snapshot on open; without credentials
    // the core serves the last local snapshot rather than failing.
    let auth = auth_state.get().ok();
    resonance_core::queries::get_playlist_tracks(
        playlist_id,
        db_state.inner(),
        auth.as_ref(),
        client.inner(),
    )
    .await
}

#[tauri::command]
pub async fn get_recently_played(
    db_state: State<'_, DbState>,
    limit: Option<u64>,
) -> AppResult<Vec<PlayedTrackRow>> {
    resonance_core::queries::get_recently_played(db_state.inner(), limit).await
}

#[tauri::command]
pub async fn get_playlists(
    sort_by: Option<String>,
    sort_dir: Option<String>,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<PlaylistRow>> {
    resonance_core::queries::get_playlists(sort_by, sort_dir, db_state.inner()).await
}

#[tauri::command]
pub fn search_local(
    query: String,
    section: Option<String>,
    limit: Option<u64>,
    offset: Option<u64>,
    db_state: State<'_, DbState>,
) -> AppResult<SearchResultsPage> {
    resonance_core::queries::search_local(query, section, limit, offset, db_state.inner())
}

#[tauri::command]
pub async fn search_playlists_local(
    query: String,
    limit: Option<u64>,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<PlaylistRow>> {
    resonance_core::queries::search_playlists_local(query, limit, db_state.inner()).await
}

#[tauri::command]
pub async fn get_starred(
    artist_sort_by: Option<String>,
    artist_sort_dir: Option<String>,
    album_sort_by: Option<String>,
    album_sort_dir: Option<String>,
    track_sort_by: Option<String>,
    track_sort_dir: Option<String>,
    db_state: State<'_, DbState>,
) -> AppResult<EntityResults> {
    resonance_core::queries::get_starred(
        artist_sort_by,
        artist_sort_dir,
        album_sort_by,
        album_sort_dir,
        track_sort_by,
        track_sort_dir,
        db_state.inner(),
    )
    .await
}

#[tauri::command]
pub async fn get_local_discovery(db_state: State<'_, DbState>) -> AppResult<LocalDiscoveryDto> {
    resonance_core::queries::get_local_discovery(db_state.inner()).await
}

#[tauri::command]
pub async fn query_smart_filter_tracks(
    filter: SmartFilterQueryDto,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<TrackRow>> {
    resonance_core::queries::query_smart_filter_tracks(filter, db_state.inner()).await
}

#[tauri::command]
pub fn browse_library_facets(
    params: BrowseFacetsQueryDto,
    db_state: State<'_, DbState>,
) -> AppResult<SearchResultsPage> {
    resonance_core::queries::browse_library_facets(params, db_state.inner())
}

#[tauri::command]
pub async fn get_library_decades(db_state: State<'_, DbState>) -> AppResult<Vec<i64>> {
    resonance_core::queries::get_library_decades(db_state.inner()).await
}
