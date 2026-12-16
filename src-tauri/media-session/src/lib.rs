#![forbid(unsafe_code)]
//! ADR-0006's Android side: Media3 `MediaSessionService`, notification actions,
//! audio focus / noisy-sink handling, and the two-size home widget.
//!
//! On non-Android desktop hosts, commands succeed cleanly as lightweight no-ops
//! because Linux (MPRIS) and Windows/macOS (`souvlaki` SMTC / MPNowPlayingInfoCenter)
//! handle OS media controls directly in the main shell.

use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Runtime};

#[cfg(target_os = "android")]
use tauri::plugin::PluginHandle;

#[cfg(target_os = "android")]
struct MediaSessionPluginHandle<R: Runtime>(PluginHandle<R>);

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SessionPlaybackStatus {
    Playing,
    Paused,
    Stopped,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MediaSessionSnapshot {
    pub status: SessionPlaybackStatus,
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover_uri: Option<String>,
    pub duration_ms: u64,
    pub position_ms: u64,
    pub has_next: bool,
    pub has_previous: bool,
    pub shuffle: bool,
    pub repeat: String,
}

#[tauri::command]
async fn sync_session<R: Runtime>(
    app: AppHandle<R>,
    snapshot: MediaSessionSnapshot,
) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let handle = app
            .try_state::<MediaSessionPluginHandle<R>>()
            .ok_or_else(|| "Android media-session plugin handle unavailable".to_string())?;
        handle
            .0
            .run_mobile_plugin::<serde_json::Value>("syncSession", snapshot)
            .map_err(|err| err.to_string())?;
        return Ok(());
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, snapshot);
        Ok(())
    }
}

#[tauri::command]
async fn clear_session<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let handle = app
            .try_state::<MediaSessionPluginHandle<R>>()
            .ok_or_else(|| "Android media-session plugin handle unavailable".to_string())?;
        handle
            .0
            .run_mobile_plugin::<serde_json::Value>("clearSession", ())
            .map_err(|err| err.to_string())?;
        return Ok(());
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(())
    }
}

#[tauri::command]
async fn update_widget<R: Runtime>(
    app: AppHandle<R>,
    snapshot: MediaSessionSnapshot,
) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let handle = app
            .try_state::<MediaSessionPluginHandle<R>>()
            .ok_or_else(|| "Android media-session plugin handle unavailable".to_string())?;
        handle
            .0
            .run_mobile_plugin::<serde_json::Value>("updateWidget", snapshot)
            .map_err(|err| err.to_string())?;
        return Ok(());
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, snapshot);
        Ok(())
    }
}

/// Registers the plugin with the app.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("media-session")
        .invoke_handler(tauri::generate_handler![
            sync_session,
            clear_session,
            update_widget
        ])
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            {
                let handle = api.register_android_plugin(
                    "com.darkshadow.resonance.mediasession",
                    "MediaSessionPlugin",
                )?;
                app.manage(MediaSessionPluginHandle(handle));
            }
            #[cfg(not(target_os = "android"))]
            {
                let _ = (app, api);
            }
            Ok(())
        })
        .build()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    #[test]
    fn snapshot_serializes_in_camel_case_for_kotlin() {
        let json = serde_json::to_string(&MediaSessionSnapshot {
            status: SessionPlaybackStatus::Playing,
            track_id: "tr-1".to_string(),
            title: "Breakwater".to_string(),
            artist: "Aurora Vale".to_string(),
            album: "Tidal Rooms".to_string(),
            cover_uri: None,
            duration_ms: 312_000,
            position_ms: 15_000,
            has_next: true,
            has_previous: false,
            shuffle: false,
            repeat: "off".to_string(),
        })
        .expect("serialize MediaSessionSnapshot");
        assert!(json.contains("\"trackId\":\"tr-1\""));
        assert!(json.contains("\"durationMs\":312000"));
        assert!(json.contains("\"hasNext\":true"));
    }
}
