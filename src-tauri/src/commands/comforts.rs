use crate::audio::output::AudioOutputDeviceInfo;
use crate::commands::audio_engine::{AudioDevicePayload, AudioEngineState};
use crate::db::DbState;
use crate::error::{AppError, AppResult};
use crate::queries::{EqProfileDto, PinnedComfortRow, TrackRow};
use tauri::State;

#[tauri::command]
pub async fn get_pinned_comforts(db_state: State<'_, DbState>) -> AppResult<Vec<PinnedComfortRow>> {
    resonance_core::queries::get_pinned_comforts(db_state.inner()).await
}

#[tauri::command]
pub async fn toggle_pinned_comfort(
    kind: String,
    entity_id: String,
    title: String,
    subtitle: Option<String>,
    cover_art: Option<String>,
    db_state: State<'_, DbState>,
) -> AppResult<bool> {
    resonance_core::queries::toggle_pinned_comfort(
        kind,
        entity_id,
        title,
        subtitle,
        cover_art,
        db_state.inner(),
    )
    .await
}

#[tauri::command]
pub async fn reorder_pinned_comforts(
    items: Vec<(String, String)>,
    db_state: State<'_, DbState>,
) -> AppResult<()> {
    resonance_core::queries::reorder_pinned_comforts(items, db_state.inner()).await
}

#[tauri::command]
pub async fn get_quiet_ritual_tracks(
    ritual_kind: String,
    limit: Option<u64>,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<TrackRow>> {
    resonance_core::queries::get_quiet_ritual_tracks(ritual_kind, limit, db_state.inner()).await
}

#[tauri::command]
pub async fn get_eq_profile(db_state: State<'_, DbState>) -> AppResult<Option<EqProfileDto>> {
    resonance_core::queries::get_eq_profile(db_state.inner()).await
}

#[tauri::command]
pub async fn save_eq_profile(
    preset_id: String,
    bands: Vec<f32>,
    db_state: State<'_, DbState>,
) -> AppResult<()> {
    resonance_core::queries::save_eq_profile(preset_id, bands, db_state.inner()).await
}

#[tauri::command]
pub fn get_audio_output_device(state: State<'_, AudioEngineState>) -> Option<AudioDevicePayload> {
    state.device_payload()
}

#[tauri::command]
pub async fn list_audio_output_devices() -> AppResult<Vec<AudioOutputDeviceInfo>> {
    tauri::async_runtime::spawn_blocking(|| {
        resonance_core::audio::output::list_output_devices()
            .map_err(|err| AppError::System(err.to_string()))
    })
    .await
    .map_err(|err| AppError::System(format!("failed to list audio output devices: {err}")))?
}
