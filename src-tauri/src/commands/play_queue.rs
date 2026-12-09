use crate::auth::AuthState;
use crate::error::AppResult;
use crate::subsonic_client::{PlayQueueApiClient, SubsonicClient};
use serde::Serialize;
use tauri::State;

/// The server play queue, flattened to what the webview restores. Same shape
/// as a locally persisted `QueueState`, plus the server's position.
#[derive(Serialize, Debug)]
pub struct ServerPlayQueueDto {
    pub tracks: Vec<ServerQueueTrackDto>,
    pub index: i32,
    pub position_ms: i64,
}

#[derive(Serialize, Debug)]
pub struct ServerQueueTrackDto {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub duration: i32,
    pub cover_art: Option<String>,
    pub starred: Option<String>,
}

/// Read the queue the user last saved from any client. `None` means the
/// server has no saved queue (Subsonic code 70), not that the read failed.
#[tauri::command]
pub async fn get_server_play_queue(
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<Option<ServerPlayQueueDto>> {
    let auth = auth_state.get()?;
    let Some(queue) = client.get_play_queue(&auth).await? else {
        return Ok(None);
    };
    if queue.entries.is_empty() {
        return Ok(None);
    }
    let index = queue
        .current
        .as_ref()
        .and_then(|current| queue.entries.iter().position(|e| &e.id == current))
        .unwrap_or(0) as i32;
    let tracks = queue
        .entries
        .iter()
        .map(|e| ServerQueueTrackDto {
            id: e.id.clone(),
            title: e.title.clone(),
            artist: e.artist.clone().unwrap_or_default(),
            duration: e.duration.unwrap_or(0),
            cover_art: e.cover_art.clone(),
            starred: e.starred.clone(),
        })
        .collect();
    Ok(Some(ServerPlayQueueDto {
        tracks,
        index,
        position_ms: queue.position_ms,
    }))
}

/// Save the queue for cross-client handoff. An empty queue is a no-op: the
/// Subsonic verb requires at least one song id.
#[tauri::command]
pub async fn save_server_play_queue(
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
    song_ids: Vec<String>,
    current: String,
    position_ms: i64,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    client
        .save_play_queue(&auth, &song_ids, &current, position_ms)
        .await
}
