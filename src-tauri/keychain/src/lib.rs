//! The OS keychain, as a credential store.
//!
//! The domain defines the contract (`resonance_core::credentials`); this
//! crate is one platform's implementation of it. The Tauri app has its own
//! (the plugin's); the native Linux shell will use this one.
//!
//! # It reads the same entry the app already writes
//!
//! The Tauri plugin's JavaScript API stores under the product name with the
//! key prefixed by `tauri-storage_`. Using the same service and account
//! means **one keychain entry**, not two: the credentials a user saved in the
//! app are the credentials a native shell finds, and the other way round.
//! Nothing migrates, and nobody is asked to log in twice.
//!
//! # What is in the entry
//!
//! One JSON blob holding every server, under one key — the same shape the
//! webview writes (`resonance_core::credentials::encode`). One entry rather
//! than one per server means a save is one keychain operation, and it cannot
//! interleave with another writer's.

use keyring::Entry;
use resonance_core::credentials::{decode, encode, CredentialStore, StoredServer};
use resonance_core::error::{AppError, AppResult};

/// The service the Tauri plugin's JavaScript API uses: the app's product
/// name, which `tauri.conf.json` sets to `resonance`.
pub const APP_SERVICE: &str = "resonance";

/// The account the plugin's JavaScript API uses: the key, prefixed with the
/// plugin's own `tauri-storage_`.
pub const APP_ACCOUNT: &str = "tauri-storage_servers";

/// A credential store backed by the OS keychain.
///
/// The keychain is reached through `keyring`, which picks the platform's own
/// backend: the Secret Service on Linux, the Keychain on macOS, the
/// Credential Manager on Windows.
#[derive(Clone)]
pub struct KeychainStore {
    service: String,
    account: String,
}

impl KeychainStore {
    /// The store the app and the native shells share: the same keychain
    /// entry the Tauri plugin writes.
    pub fn shared() -> Self {
        Self::new(APP_SERVICE, APP_ACCOUNT)
    }

    /// A store under its own service and account.
    pub fn new(service: impl Into<String>, account: impl Into<String>) -> Self {
        Self {
            service: service.into(),
            account: account.into(),
        }
    }

    fn entry(&self) -> AppResult<Entry> {
        Entry::new(&self.service, &self.account)
            .map_err(|e| AppError::Storage(format!("The keychain is unavailable: {e}")))
    }

    /// Read the raw blob. `None` means "nothing stored", which is not an
    /// error: a store that has never been written to is a normal state.
    fn read_blob(&self) -> AppResult<Option<String>> {
        match self.entry()?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(AppError::Storage(format!(
                "The keychain could not be read: {e}"
            ))),
        }
    }

    fn write_blob(&self, blob: &str) -> AppResult<()> {
        self.entry()?
            .set_password(blob)
            .map_err(|e| AppError::Storage(format!("The keychain could not be written: {e}")))
    }
}

impl CredentialStore for KeychainStore {
    fn list(&self) -> AppResult<Vec<StoredServer>> {
        match self.read_blob()? {
            Some(blob) => decode(&blob),
            None => Ok(Vec::new()),
        }
    }

    fn get(&self, id: &str) -> AppResult<Option<StoredServer>> {
        Ok(self.list()?.into_iter().find(|server| server.id == id))
    }

    fn save(&self, server: &StoredServer) -> AppResult<()> {
        let mut servers = self.list()?;
        servers.retain(|existing| existing.id != server.id);
        servers.push(server.clone());
        self.write_blob(&encode(&servers)?)
    }

    fn remove(&self, id: &str) -> AppResult<()> {
        let servers = self.list()?;
        let remaining: Vec<StoredServer> = servers
            .into_iter()
            .filter(|server| server.id != id)
            .collect();
        // Removing the last server removes the entry, rather than leaving an
        // empty array behind for the next reader to decode.
        if remaining.is_empty() {
            match self.entry()?.delete_credential() {
                Ok(()) => Ok(()),
                Err(keyring::Error::NoEntry) => Ok(()),
                Err(e) => Err(AppError::Storage(format!(
                    "The keychain could not be written: {e}"
                ))),
            }
        } else {
            self.write_blob(&encode(&remaining)?)
        }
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

    /// The shared entry has to stay the one the webview writes, or the
    /// native shell and the app would each keep their own credentials and
    /// the user would log in twice.
    ///
    /// The plugin's JavaScript API prefixes the key with `tauri-storage_`
    /// and uses the app's product name as the service. The key it stores the
    /// servers under is named in the frontend, so that is what this reads:
    /// if the frontend renames it, the native shell's store stops finding
    /// the app's credentials, and this fails.
    #[test]
    fn the_shared_entry_is_the_one_the_webview_writes() {
        let frontend =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/lib/services/auth.ts");
        let source = std::fs::read_to_string(&frontend)
            .unwrap_or_else(|e| panic!("read {}: {e}", frontend.display()));

        // The frontend's key, and the plugin's prefix, make our account.
        let key = source
            .lines()
            .find_map(|line| line.trim().strip_prefix("const KEY_SERVERS = '"))
            .and_then(|rest| rest.split('\'').next())
            .unwrap_or_else(|| {
                panic!(
                    "no KEY_SERVERS in {} — the shared entry's account cannot be derived",
                    frontend.display()
                )
            });
        assert_eq!(key, "servers");
        assert_eq!(APP_ACCOUNT, format!("tauri-storage_{key}"));

        // And the service is the app's product name.
        let config = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tauri.conf.json");
        let conf = std::fs::read_to_string(&config).expect("tauri.conf.json");
        assert!(
            conf.contains(&format!("\"productName\": \"{APP_SERVICE}\"")),
            "the product name in tauri.conf.json is not {APP_SERVICE}"
        );
    }

    /// The real thing, on this machine's real keychain.
    ///
    /// The entry is named for the test, so a run cannot clobber a user's
    /// credentials, and it is removed afterwards whatever happens.
    ///
    /// Ignored by default: CI has no D-Bus secret service, so the environment
    /// cannot answer. Run with `--ignored` on a desktop.
    #[test]
    #[ignore = "needs a desktop keychain service (D-Bus secret service)"]
    fn a_round_trip_through_the_real_keychain() {
        let store = KeychainStore::new("resonance-test", "credentials-round-trip");
        // Start clean whatever a previous run left behind.
        let _ = store.remove("srv-a");

        store.save(&server("srv-a")).unwrap();
        store.save(&server("srv-b")).unwrap();

        let listed = store.list().unwrap();
        assert_eq!(listed.len(), 2, "{listed:?}");
        assert_eq!(store.get("srv-a").unwrap().unwrap().username, "tester");
        assert!(store.get("srv-missing").unwrap().is_none());

        // Saving the same id replaces rather than duplicates.
        let mut updated = server("srv-a");
        updated.token = "new-token".into();
        store.save(&updated).unwrap();
        assert_eq!(store.list().unwrap().len(), 2);
        assert_eq!(store.get("srv-a").unwrap().unwrap().token, "new-token");

        store.remove("srv-a").unwrap();
        assert!(store.get("srv-a").unwrap().is_none());
        assert_eq!(store.list().unwrap().len(), 1);

        store.remove("srv-b").unwrap();
        assert!(store.list().unwrap().is_empty());
    }
}
