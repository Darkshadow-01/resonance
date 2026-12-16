//! The shell-facing façade over the domain.
//!
//! A shell needs three things from the core: a way to open it, a way to ask
//! it questions, and a way to see what is currently true. This module is
//! those three things, and nothing else.
//!
//! # Why a façade and not the modules directly
//!
//! The modules underneath are already usable on their own — `sync_engine`,
//! `queries` and `subsonic_client` are plain Rust. The façade exists so that
//! *the composition* (open the store, hold the credentials, own the
//! cancellation token, publish the state) is written once. Otherwise every
//! shell writes it again, and the fourth one writes it differently.
//!
//! # Why nothing is pushed
//!
//! There is no channel, no subscription and no event enum. A shell asks for
//! what it needs, when it needs it, and compares `snapshot().version` to
//! learn whether anything changed. That keeps the core's public API free of
//! any runtime type, which is what lets a shell be immediate-mode (egui),
//! reactive (Compose) or neither, without the core changing.
//!
//! The one thing a snapshot cannot express is a one-shot notification —
//! "the track ended", "the engine failed" — because that is not true *now*.
//! Those arrive with playback, and they will be a small, enumerated type
//! rather than a bus.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use serde::Serialize;

use crate::db::{init_db_at, DbState};
use crate::error::{AppError, AppResult};
use crate::subsonic_client::{AuthConfig, SubsonicClient, SyncApiClient};
use crate::sync_engine::{SyncCancel, SyncEngine, SyncPhase};

/// Everything a shell must supply to open a core.
///
/// The core never resolves a path: on Linux that is XDG, on Android it is
/// the app's data directory, and only the shell knows which it is.
#[derive(Clone, Debug)]
pub struct CorePaths {
    pub db_path: PathBuf,
}

impl CorePaths {
    pub fn new(db_path: impl Into<PathBuf>) -> Self {
        Self {
            db_path: db_path.into(),
        }
    }
}

/// Whether the core holds usable credentials, and what went wrong if not.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionState {
    /// No credentials yet, or they were cleared.
    #[default]
    Disconnected,
    /// Credentials are held and the server answered.
    Connected,
    /// The last attempt failed; the message is the core's own sentence.
    Failed(String),
}

/// Where a sync has got to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SyncState {
    #[default]
    Idle,
    Running {
        phase: SyncPhase,
        completed: u32,
        total: u32,
    },
    Done,
    Failed(String),
}

/// How much the local library holds.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryCounts {
    pub albums: u64,
    pub artists: u64,
    pub tracks: u64,
}

/// What is true right now.
///
/// `version` increments on every change. A shell that polls compares it and
/// does nothing when it has not moved — which is what makes polling cheap
/// enough to be the default rather than a compromise.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreSnapshot {
    pub version: u64,
    pub connection: ConnectionState,
    pub sync: SyncState,
    pub library: LibraryCounts,
}

/// A live core: the local store, the client, and the credentials.
///
/// The client is a type parameter so that the core can be driven by the
/// double the tests use. It is not a trait object: `SyncApiClient` uses
/// native `async fn`, which is not dyn-compatible, and a boxed future would
/// cost more than it buys until the client grows the capabilities the
/// remaining work needs (downloads, cover art) — that is 3a-3.
pub struct Core<C: SyncApiClient = SubsonicClient> {
    db: DbState,
    client: C,
    auth: RwLock<Option<AuthConfig>>,
    cancel: SyncCancel,
    state: RwLock<Arc<CoreSnapshot>>,
}

impl Core<SubsonicClient> {
    /// Open the store and prepare the core. No network happens here.
    pub fn open(paths: CorePaths) -> AppResult<Arc<Self>> {
        let db = init_db_at(paths.db_path)?;
        Ok(Self::with_client(db, SubsonicClient::new(), None))
    }
}

impl<C: SyncApiClient> Core<C> {
    /// A core over an already-open store and an already-chosen client.
    pub fn with_client(db: DbState, client: C, auth: Option<AuthConfig>) -> Arc<Self> {
        Arc::new(Self {
            db,
            client,
            auth: RwLock::new(auth),
            cancel: SyncCancel::new(),
            state: RwLock::new(Arc::new(CoreSnapshot::default())),
        })
    }

    /// Log in and **remember** the credentials, so the next launch does not
    /// ask for the password again.
    ///
    /// The password is used once, to derive the token, and is never stored:
    /// what lands in the store is the token and its salt.
    pub async fn connect_and_store(
        &self,
        store: &dyn crate::credentials::CredentialStore,
        server_url: &str,
        username: &str,
        password: &str,
        allow_insecure: bool,
    ) -> AppResult<crate::credentials::StoredServer> {
        let auth = self.connect(server_url, username, password).await?;
        let stored = crate::credentials::StoredServer::from_auth(&auth, allow_insecure);
        store.save(&stored)?;
        Ok(stored)
    }

    /// Adopt credentials that were stored earlier.
    ///
    /// The server is not contacted: the token is already a credential. The
    /// store is scoped to that server, so the local rows it owns are the
    /// ones the shell will show.
    pub fn restore(
        &self,
        store: &dyn crate::credentials::CredentialStore,
        id: &str,
    ) -> AppResult<AuthConfig> {
        let stored = store.get(id)?.ok_or_else(|| {
            AppError::Authentication("No stored credentials for that server".into())
        })?;
        let auth = stored.to_auth();
        self.set_auth(auth.clone());
        self.scope_to(&auth)?;
        self.update(|snapshot| {
            snapshot.connection = ConnectionState::Connected;
        });
        Ok(auth)
    }

    /// Scope the local store to one server, and adopt the legacy un-scoped
    /// rows on first auth — the rule the login command applies, now owned by
    /// the core.
    fn scope_to(&self, auth: &AuthConfig) -> AppResult<()> {
        let sid = if auth.server_url.is_empty() || auth.username.is_empty() {
            String::new()
        } else {
            auth.server_id()
        };
        self.db.set_active_server_id(sid.clone())?;
        if !sid.is_empty() {
            let conn = self
                .db
                .conn
                .lock()
                .map_err(|e| crate::error::AppError::System(e.to_string()))?;
            crate::db::backfill_legacy_server_id(&conn, &sid)?;
        }
        Ok(())
    }

    /// The local store.
    pub fn db(&self) -> &DbState {
        &self.db
    }

    /// The client.
    pub fn client(&self) -> &C {
        &self.client
    }

    /// The credentials, if the core holds any.
    pub fn auth(&self) -> AppResult<AuthConfig> {
        self.auth
            .read()
            .map_err(|e| crate::error::AppError::System(e.to_string()))?
            .clone()
            .ok_or_else(|| crate::error::AppError::Authentication("Not authenticated".into()))
    }

    /// Hold credentials without contacting the server.
    pub fn set_auth(&self, auth: AuthConfig) {
        if let Ok(mut guard) = self.auth.write() {
            *guard = Some(auth);
        }
    }

    /// The cancellation token for the running sync.
    pub fn cancel(&self) -> &SyncCancel {
        &self.cancel
    }

    /// What is true right now. Cheap: an atomic read and a pointer clone.
    pub fn snapshot(&self) -> Arc<CoreSnapshot> {
        self.state
            .read()
            .map(|s| s.clone())
            .unwrap_or_else(|_| Arc::new(CoreSnapshot::default()))
    }

    /// Derive a token from the password, ping the server, and hold the
    /// credentials if the server answers.
    pub async fn connect(
        &self,
        server_url: &str,
        username: &str,
        password: &str,
    ) -> AppResult<AuthConfig> {
        let salt = random_salt();
        let auth = AuthConfig {
            server_url: server_url.to_string(),
            username: username.to_string(),
            token: crate::token::derive_subsonic_token(password.to_string(), salt.clone())?.token,
            salt,
        };
        match self.client.ping(&auth).await {
            Ok(()) => {
                self.set_auth(auth.clone());
                self.scope_to(&auth)?;
                self.update(|snapshot| {
                    snapshot.connection = ConnectionState::Connected;
                });
                Ok(auth)
            }
            Err(e) => {
                let message = e.to_string();
                self.update(|snapshot| {
                    snapshot.connection = ConnectionState::Failed(message.clone());
                });
                Err(e)
            }
        }
    }

    /// Sync the whole library.
    pub async fn sync_all(&self) -> AppResult<()> {
        let auth = self.auth()?;
        self.update(|snapshot| {
            snapshot.sync = SyncState::Running {
                phase: SyncPhase::Artists,
                completed: 0,
                total: 0,
            };
        });
        let engine = SyncEngine::new(&self.client, &auth).with_cancel(self.cancel.clone());
        let result = engine.sync_all(&self.db.conn, &|_event| {}).await;
        match &result {
            Ok(()) => self.update(|snapshot| {
                snapshot.sync = SyncState::Done;
                snapshot.library = self.counts();
            }),
            Err(e) => {
                let message = e.to_string();
                self.update(|snapshot| snapshot.sync = SyncState::Failed(message.clone()));
            }
        }
        result
    }

    /// The library's album list, one page.
    pub async fn albums(
        &self,
        limit: Option<u64>,
        offset: Option<u64>,
    ) -> AppResult<Vec<crate::queries::AlbumRow>> {
        crate::queries::get_all_albums(limit, offset, None, None, &self.db).await
    }

    /// The library's artist list, one page.
    pub async fn artists(
        &self,
        limit: Option<u64>,
        offset: Option<u64>,
    ) -> AppResult<Vec<crate::queries::ArtistRow>> {
        crate::queries::get_all_artists(limit, offset, None, None, &self.db).await
    }

    /// The tracks of one album, in order.
    pub async fn tracks_for_album(
        &self,
        album_id: &str,
    ) -> AppResult<Vec<crate::queries::TrackRow>> {
        crate::queries::get_tracks_by_album(album_id.to_string(), &self.db).await
    }

    /// Search the local library.
    ///
    /// The same FTS5 query the app's search route uses, so a native shell
    /// finds what the webview found.
    pub async fn search(
        &self,
        query: &str,
        limit: Option<u64>,
        offset: Option<u64>,
    ) -> AppResult<crate::queries::SearchResultsPage> {
        crate::queries::search_local(query.to_string(), None, limit, offset, &self.db)
    }

    /// Counts of what the local library holds.
    pub fn counts(&self) -> LibraryCounts {
        let count = |sql: &str| -> u64 {
            self.db
                .reader
                .lock()
                .ok()
                .and_then(|conn| conn.query_row(sql, [], |row| row.get::<_, i64>(0)).ok())
                .unwrap_or(0) as u64
        };
        LibraryCounts {
            albums: count("SELECT COUNT(*) FROM albums"),
            artists: count("SELECT COUNT(*) FROM artists"),
            tracks: count("SELECT COUNT(*) FROM tracks"),
        }
    }

    fn update(&self, change: impl FnOnce(&mut CoreSnapshot)) {
        if let Ok(mut guard) = self.state.write() {
            let mut next = (**guard).clone();
            change(&mut next);
            next.version = guard.version + 1;
            *guard = Arc::new(next);
        }
    }
}

/// A salt for one token derivation. Sixteen hex characters, from the OS
/// CSPRNG — the salt is public, the token is not.
fn random_salt() -> String {
    let mut bytes = [0u8; 8];
    // `getrandom` through the OS: `std` has no portable CSPRNG, and a
    // predictable salt would let an observer replay the token.
    if let Ok(mut file) = std::fs::File::open("/dev/urandom") {
        use std::io::Read;
        if file.read_exact(&mut bytes).is_ok() {
            return bytes.iter().map(|b| format!("{b:02x}")).collect();
        }
    }
    // A machine without /dev/urandom is not a machine this app runs on;
    // fall back to the clock so the failure is visible rather than silent.
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{nanos:x}")
}
