//! Onboarding defaults and credential boundaries at the core seam.
//!
//! Onboarding presents the 10 GB offline cache cap and the “no password on
//! disk / redacted connection errors” promises. The UI drives those through
//! the core, so this integration test checks the shipped defaults and the
//! persistence/redaction rules without Tauri or the webview.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use resonance_core::credentials::{self, CredentialStore, MemoryCredentialStore, StoredServer};
use resonance_core::download_manager::{DownloadManager, DEFAULT_DOWNLOAD_TTL_DAYS};
use resonance_core::init_db_at;
use resonance_core::redact::redact_url_for_log;
use resonance_core::subsonic_client::AuthConfig;
use resonance_core::token::derive_subsonic_token;

const GIB: i64 = 1024 * 1024 * 1024;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "resonance-core-onboarding-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

#[tokio::test]
async fn fresh_onboarding_shows_a_ten_gb_cache_cap_and_persists_edits() {
    let dir = temp_dir("defaults");
    let db = init_db_at(dir.join("resonance.sqlite")).expect("database");
    let downloads = dir.join("downloads");
    std::fs::create_dir_all(&downloads).expect("downloads dir");

    let dm = DownloadManager::new(downloads.clone(), Arc::new(|_| {}));
    assert_eq!(dm.get_max_cache_size().await, 10 * GIB);
    assert_eq!(dm.get_download_ttl_days().await, DEFAULT_DOWNLOAD_TTL_DAYS);

    let conn = Mutex::new(db.conn.into_inner().expect("conn"));
    dm.configure_max_cache_size(20 * GIB, &conn)
        .await
        .expect("configure cap");
    assert_eq!(dm.get_max_cache_size().await, 20 * GIB);

    // A relaunch hydrates the edited cap from the local database.
    let reopened = DownloadManager::new(downloads, Arc::new(|_| {}));
    reopened.hydrate_settings(&conn).await.expect("hydrate");
    assert_eq!(reopened.get_max_cache_size().await, 20 * GIB);

    // Zero/negative caps are rejected instead of silently disabling eviction.
    assert!(reopened.configure_max_cache_size(0, &conn).await.is_err());
    assert_eq!(reopened.get_max_cache_size().await, 20 * GIB);
}

#[test]
fn onboarding_stores_only_the_derived_token_and_redacts_connection_errors() {
    let derived = derive_subsonic_token("hunter2".into(), "c19b2d".into()).expect("token");
    assert_eq!(derived.salt, "c19b2d");

    let auth = AuthConfig {
        server_url: "https://music.example.com".into(),
        username: "listener".into(),
        token: derived.token,
        salt: derived.salt,
    };
    let store = MemoryCredentialStore::new();
    store
        .save(&StoredServer::from_auth(&auth, true))
        .expect("save server");
    let saved = store.list().expect("list");
    assert_eq!(saved.len(), 1);
    let blob = credentials::encode(&saved).expect("encode");
    assert!(
        !blob.contains("hunter2"),
        "plaintext password leaked: {blob}"
    );
    assert!(blob.contains("\"serverUrl\":\"https://music.example.com\""));
    assert!(blob.contains("\"token\":"));
    assert!(blob.contains("\"allowInsecure\":true"));
    let restored = credentials::decode(&blob).expect("decode");
    assert_eq!(restored.len(), 1);
    assert!(restored[0].allow_insecure);

    // A failed ping may echo a credential-bearing URL; the display form must
    // strip userinfo and every Subsonic auth parameter.
    let failed_url = "https://listener:hunter2@music.example.com/rest/ping?u=listener&t=abc123&s=c19b2d&password=hunter2";
    let safe = redact_url_for_log(failed_url);
    for secret in [
        "listener",
        "hunter2",
        "abc123",
        "c19b2d",
        "password=hunter2",
    ] {
        assert!(!safe.contains(secret), "{secret} leaked in {safe}");
    }
    assert!(safe.contains("password=[redacted]"), "{safe}");
    assert!(safe.contains("t=[redacted]"), "{safe}");
}
