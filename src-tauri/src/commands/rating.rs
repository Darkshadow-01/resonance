//! The Tauri adapter for setting a rating.
//!
//! The rule is the core's (`resonance_core::rating::set_rating_inner`); this
//! is the command signature the webview calls.

use tauri::State;

use crate::auth::AuthState;
use crate::db::DbState;
use crate::error::AppResult;
use resonance_core::rating::RatingOutcome;

#[tauri::command]
pub async fn set_rating(
    id: String,
    entity_type: String,
    rating: i32,
    auth_state: State<'_, AuthState>,
    db_state: State<'_, DbState>,
    client: State<'_, crate::subsonic_client::SubsonicClient>,
) -> AppResult<RatingOutcome> {
    let auth = auth_state.get()?;
    resonance_core::rating::set_rating_inner(
        id,
        entity_type,
        rating,
        &auth,
        &*client,
        &db_state.conn,
    )
    .await
}
