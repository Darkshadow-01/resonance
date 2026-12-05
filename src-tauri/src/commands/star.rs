//! The Tauri adapter for starring an entity.
//!
//! The rule is the core's (`resonance_core::star::star_entity`); this is the
//! command signature the webview calls.

use tauri::State;

use crate::auth::AuthState;
use crate::db::DbState;
use crate::error::AppResult;

#[tauri::command]
pub async fn star_entity_cmd(
    id: String,
    entity_type: String,
    star: bool,
    auth_state: State<'_, AuthState>,
    db_state: State<'_, DbState>,
    client: State<'_, crate::subsonic_client::SubsonicClient>,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    resonance_core::star::star_entity(id, entity_type, star, &auth, &*client, &db_state.conn).await
}
