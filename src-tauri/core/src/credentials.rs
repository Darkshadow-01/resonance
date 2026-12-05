//! Where credentials live.
//!
//! The core never implements a credential store: the *platform* does — the
//! OS keychain — and the shell supplies it. That is the same rule the core
//! follows for paths ("where the database lives" is XDG on Linux and an app
//! directory on Android, and only the shell knows which it is), and it is
//! why this module is a trait and not a struct.
//!
//! # What is stored
//!
//! **Never the password.** A Subsonic server is authenticated by
//! `md5(password + salt)`, so the token and the salt are enough to talk to
//! the server and useless without them. The password is used once, at
//! login, to derive the token — and is not written anywhere.
//!
//! # The shape
//!
//! One JSON array under one key, exactly as the webview's keychain entry
//! already holds it (`src/lib/services/auth.ts`). The Rust store and the
//! webview's therefore read and write the *same bytes*, so the frontend
//! moving onto this contract is a change of caller, not a migration.

use std::sync::RwLock;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::subsonic_client::AuthConfig;

/// The key the stored servers live under.
pub const SERVERS_KEY: &str = "servers";

/// One server's stored credentials.
///
/// The field names are the webview's, byte for byte: `camelCase` in JSON, so
/// an entry written by the frontend is readable here and the other way
/// round.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredServer {
    /// The server's stable identity: `server_id()` — the URL and the
    /// username, joined and lowercased.
    pub id: String,
    pub server_url: String,
    pub username: String,
    /// `md5(password + salt)`. A credential, but not the password.
    pub token: String,
    /// The salt the token was derived with. A credential.
    pub salt: String,
    /// The user confirmed a plain-HTTP server. Only ever written after that
    /// confirmation, and only ever read back to re-ask.
    #[serde(default)]
    pub allow_insecure: bool,
}

impl StoredServer {
    /// The credentials as the client wants them.
    pub fn to_auth(&self) -> AuthConfig {
        AuthConfig {
            server_url: self.server_url.clone(),
            username: self.username.clone(),
            token: self.token.clone(),
            salt: self.salt.clone(),
        }
    }

    /// Build a stored entry from a live credential.
    pub fn from_auth(auth: &AuthConfig, allow_insecure: bool) -> Self {
        Self {
            id: auth.server_id(),
            server_url: auth.server_url.clone(),
            username: auth.username.clone(),
            token: auth.token.clone(),
            salt: auth.salt.clone(),
            allow_insecure,
        }
    }
}

/// A place credentials live.
///
/// Implementations are platform code: the OS keychain. Two exist so far —
/// the Tauri plugin, in the shell, and the freedesktop Secret Service, for
/// the native Linux shell.
///
/// The operations are synchronous because the platforms' are: the Tauri
/// plugin's API is synchronous, and the Secret Service client does its
/// blocking D-Bus calls on a dedicated thread.
pub trait CredentialStore: Send + Sync {
    /// Every stored server.
    fn list(&self) -> AppResult<Vec<StoredServer>>;

    /// One stored server, if it is there. `None` means "not stored", which
    /// is not an error: a store that has never been written to is a normal
    /// state, and a caller must be able to tell it from a store that could
    /// not be read.
    fn get(&self, id: &str) -> AppResult<Option<StoredServer>>;

    /// Store (or replace) one server's credentials.
    fn save(&self, server: &StoredServer) -> AppResult<()>;

    /// Forget one server's credentials. Removing one that is not there is
    /// not an error.
    fn remove(&self, id: &str) -> AppResult<()>;
}

/// The shared blob: one JSON array under one key.
///
/// A store that keeps several servers keeps them in one entry, so a write
/// is one keychain operation rather than one per server, and so the webview
/// and the Rust side cannot interleave writes to the same file.
pub fn encode(servers: &[StoredServer]) -> AppResult<String> {
    serde_json::to_string(servers).map_err(|e| AppError::Storage(e.to_string()))
}

/// Read the shared blob.
///
/// A blob that cannot be understood is a **storage** error, not an empty
/// list: silently treating unreadable credentials as "no credentials" would
/// log the user out and lose their server list.
pub fn decode(blob: &str) -> AppResult<Vec<StoredServer>> {
    serde_json::from_str(blob)
        .map_err(|e| AppError::Storage(format!("Stored credentials are unreadable: {e}")))
}

/// A store that keeps credentials in memory, and forgets them when it drops.
///
/// For tests, and for a shell with no keychain to speak of. It is never a
/// production store: the credentials are as exposed as any other memory.
#[derive(Default)]
pub struct MemoryCredentialStore {
    inner: RwLock<Vec<StoredServer>>,
}

impl MemoryCredentialStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl CredentialStore for MemoryCredentialStore {
    fn list(&self) -> AppResult<Vec<StoredServer>> {
        self.inner
            .read()
            .map(|servers| servers.clone())
            .map_err(|e| AppError::Storage(e.to_string()))
    }

    fn get(&self, id: &str) -> AppResult<Option<StoredServer>> {
        Ok(self
            .inner
            .read()
            .map_err(|e| AppError::Storage(e.to_string()))?
            .iter()
            .find(|server| server.id == id)
            .cloned())
    }

    fn save(&self, server: &StoredServer) -> AppResult<()> {
        let mut servers = self
            .inner
            .write()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        servers.retain(|existing| existing.id != server.id);
        servers.push(server.clone());
        Ok(())
    }

    fn remove(&self, id: &str) -> AppResult<()> {
        let mut servers = self
            .inner
            .write()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        servers.retain(|existing| existing.id != id);
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn server(id: &str) -> StoredServer {
        StoredServer {
            id: id.into(),
            server_url: "http://music.local".into(),
            username: "tester".into(),
            token: "token".into(),
            salt: "salt".into(),
            allow_insecure: false,
        }
    }

    #[test]
    fn the_blob_is_the_webview_shape() {
        let json = encode(&[server("srv-a")]).unwrap();
        // The field names the webview's `StoredServer` interface uses — the
        // same bytes, so the two sides cannot drift.
        assert!(json.contains("\"serverUrl\""), "{json}");
        assert!(json.contains("\"username\""), "{json}");
        assert!(json.contains("\"allowInsecure\""), "{json}");
        assert!(json.contains("\"id\""), "{json}");
    }

    #[test]
    fn a_blob_round_trips() {
        let servers = vec![server("srv-a"), server("srv-b")];
        let decoded = decode(&encode(&servers).unwrap()).unwrap();
        assert_eq!(decoded, servers);
    }

    #[test]
    fn an_unreadable_blob_is_an_error_not_an_empty_list() {
        // Treating this as "no credentials" would log the user out and lose
        // their server list.
        let err = decode("{not json").unwrap_err();
        assert!(matches!(err, AppError::Storage(_)), "{err:?}");
    }

    #[test]
    fn a_store_saves_lists_gets_and_removes() {
        let store = MemoryCredentialStore::new();
        assert!(store.list().unwrap().is_empty());
        assert!(store.get("srv-a").unwrap().is_none());

        store.save(&server("srv-a")).unwrap();
        store.save(&server("srv-b")).unwrap();
        assert_eq!(store.list().unwrap().len(), 2);
        assert_eq!(store.get("srv-a").unwrap().unwrap().username, "tester");

        // Saving the same id replaces rather than duplicates.
        let mut updated = server("srv-a");
        updated.token = "new-token".into();
        store.save(&updated).unwrap();
        assert_eq!(store.list().unwrap().len(), 2);
        assert_eq!(store.get("srv-a").unwrap().unwrap().token, "new-token");

        store.remove("srv-a").unwrap();
        assert!(store.get("srv-a").unwrap().is_none());
        assert_eq!(store.list().unwrap().len(), 1);

        // Removing one that is not there is not an error.
        store.remove("srv-a").unwrap();
    }

    #[test]
    fn a_stored_server_round_trips_into_a_credential() {
        let auth = AuthConfig {
            server_url: "http://music.local/".into(),
            username: "Tester".into(),
            token: "token".into(),
            salt: "salt".into(),
        };
        let stored = StoredServer::from_auth(&auth, false);
        // `server_id` strips one trailing slash and lowercases — the same
        // rule the webview's `makeServerId` uses.
        assert_eq!(stored.id, "http://music.local::tester");
        assert_eq!(stored.to_auth().server_url, "http://music.local/");
    }
}
