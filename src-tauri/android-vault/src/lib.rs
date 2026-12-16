#![forbid(unsafe_code)]
//! Android Keystore-backed credential storage plugin for Resonance (Ticket 49).
//!
//! Desktop builds keep using the pinned `tauri-plugin-secure-storage` (`=1.5.0`,
//! ADR-0010). On Android, `tauri-plugin-secure-storage` is not an encrypted
//! Keystore bridge, so Resonance routes secret persistence to this workspace
//! plugin backed by `AndroidKeyStore` AES-256-GCM wrapping keys.
//!
//! Fail-closed by design: if `AndroidKeyStore` is unavailable or unsealing fails,
//! calls return a typed error instead of falling back to plaintext storage.

use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Runtime};

#[cfg(target_os = "android")]
use tauri::plugin::PluginHandle;

#[cfg(target_os = "android")]
struct AndroidVaultHandle<R: Runtime>(PluginHandle<R>);

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyPayload {
    pub key: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetItemPayload {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GetItemResponse {
    pub value: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailabilityResponse {
    pub available: bool,
}

#[tauri::command]
async fn is_available<R: Runtime>(app: AppHandle<R>) -> Result<AvailabilityResponse, String> {
    #[cfg(target_os = "android")]
    {
        let handle = app
            .try_state::<AndroidVaultHandle<R>>()
            .ok_or_else(|| "Android vault plugin handle unavailable".to_string())?;
        return handle
            .0
            .run_mobile_plugin::<AvailabilityResponse>("isAvailable", ())
            .map_err(|err| err.to_string());
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(AvailabilityResponse { available: false })
    }
}

#[tauri::command]
async fn get_item<R: Runtime>(app: AppHandle<R>, key: String) -> Result<GetItemResponse, String> {
    if key.trim().is_empty() {
        return Err("Vault key must not be empty".to_string());
    }

    #[cfg(target_os = "android")]
    {
        let handle = app
            .try_state::<AndroidVaultHandle<R>>()
            .ok_or_else(|| "Android vault plugin unavailable".to_string())?;
        return handle
            .0
            .run_mobile_plugin::<GetItemResponse>("getItem", KeyPayload { key })
            .map_err(|err| err.to_string());
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, key);
        Err("Android Keystore vault is only available on Android hosts".to_string())
    }
}

#[tauri::command]
async fn set_item<R: Runtime>(app: AppHandle<R>, key: String, value: String) -> Result<(), String> {
    if key.trim().is_empty() {
        return Err("Vault key must not be empty".to_string());
    }

    #[cfg(target_os = "android")]
    {
        let handle = app
            .try_state::<AndroidVaultHandle<R>>()
            .ok_or_else(|| "Android vault plugin unavailable".to_string())?;
        handle
            .0
            .run_mobile_plugin::<serde_json::Value>("setItem", SetItemPayload { key, value })
            .map_err(|err| err.to_string())?;
        return Ok(());
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, key, value);
        Err("Android Keystore vault is only available on Android hosts".to_string())
    }
}

#[tauri::command]
async fn remove_item<R: Runtime>(app: AppHandle<R>, key: String) -> Result<(), String> {
    if key.trim().is_empty() {
        return Err("Vault key must not be empty".to_string());
    }

    #[cfg(target_os = "android")]
    {
        let handle = app
            .try_state::<AndroidVaultHandle<R>>()
            .ok_or_else(|| "Android vault plugin unavailable".to_string())?;
        handle
            .0
            .run_mobile_plugin::<serde_json::Value>("removeItem", KeyPayload { key })
            .map_err(|err| err.to_string())?;
        return Ok(());
    }

    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, key);
        Err("Android Keystore vault is only available on Android hosts".to_string())
    }
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("android-vault")
        .invoke_handler(tauri::generate_handler![
            get_item,
            set_item,
            remove_item,
            is_available
        ])
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            {
                let handle = api.register_android_plugin(
                    "com.darkshadow.resonance.vault",
                    "AndroidVaultPlugin",
                )?;
                app.manage(AndroidVaultHandle(handle));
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
    fn key_payload_uses_camel_case() {
        let json = serde_json::to_string(&SetItemPayload {
            key: "servers".to_string(),
            value: "encrypted".to_string(),
        })
        .expect("serialize SetItemPayload");
        assert!(json.contains("\"key\":\"servers\""));
        assert!(json.contains("\"value\":\"encrypted\""));
    }
}
