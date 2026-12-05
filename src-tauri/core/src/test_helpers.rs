#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod sync_mocks {
    use crate::error::AppResult;
    use crate::subsonic_client::*;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;
    use std::time::Duration;

    pub struct SyncMockApi {
        pub artists: Vec<Artist>,
        pub albums: Vec<Album>,
        pub album_details: HashMap<String, AlbumDetail>,
        pub playlists: Vec<Playlist>,
        pub playlist_entries: HashMap<String, Vec<AlbumSong>>,
        pub scanning: bool,
        pub indexes: Indexes,
        pub starred2: Starred2,
        /// When true, get_starred2 returns Err (simulates server unreachable).
        pub fail_starred2: bool,
        /// Remaining failures per album id: each `get_album` call for that id
        /// fails (network) until the count hits 0, then succeeds. Drives the
        /// retry/backoff tests.
        pub fail_get_album_times: Mutex<HashMap<String, usize>>,
        /// Albums whose `get_album` always fails, regardless of attempts.
        pub fail_get_album_forever: Vec<String>,
        /// When true, `get_indexes` returns Err — drives the delta error
        /// terminal-path test.
        pub fail_get_indexes: bool,
        /// Artificial latency per `get_album`, so concurrent fetches overlap
        /// enough to observe the in-flight gauge.
        pub get_album_delay: Duration,
        /// Highest number of `get_album` calls observed in flight at once.
        pub max_inflight: AtomicUsize,
        /// Currently in-flight `get_album` calls.
        pub inflight: AtomicUsize,
        /// Total `get_album` calls per album id (attempt counting).
        pub get_album_attempts: Mutex<HashMap<String, usize>>,
        /// `if_modified_since` argument the last `get_indexes` received.
        pub last_indexes_since: Mutex<Option<Option<i64>>>,
        /// `musicFolderId` argument the last folder-scoped call received
        /// (drives the ticket 38 scoping tests).
        pub last_music_folder_id: Mutex<Option<Option<i32>>>,
        /// Fixtures returned by `get_music_folders`.
        pub music_folders: Vec<MusicFolder>,
        /// Fixture returned by `get_music_directory` (folder browsing).
        pub music_directory: Directory,
        /// `id` argument the last `get_music_directory` received — `None` means
        /// the call went to the root (`get_indexes`) instead.
        pub last_music_directory_id: Mutex<Option<String>>,
        /// Make `get_playlist` fail (ticket 36 offline-fallback tests).
        pub fail_get_playlist: bool,
        /// Optional hook fired at the start of every `get_album` (tests use it
        /// to cancel a sync mid-flight deterministically).
        pub on_get_album: Option<Box<dyn Fn() + Send + Sync>>,
    }

    impl SyncMockApi {
        pub fn empty() -> Self {
            Self {
                artists: vec![],
                albums: vec![],
                album_details: HashMap::new(),
                playlists: vec![],
                playlist_entries: HashMap::new(),
                scanning: false,
                indexes: Indexes::default(),
                starred2: Starred2::default(),
                fail_starred2: false,
                fail_get_album_times: Mutex::new(HashMap::new()),
                fail_get_album_forever: Vec::new(),
                fail_get_indexes: false,
                get_album_delay: Duration::ZERO,
                max_inflight: AtomicUsize::new(0),
                inflight: AtomicUsize::new(0),
                get_album_attempts: Mutex::new(HashMap::new()),
                last_indexes_since: Mutex::new(None),
                last_music_folder_id: Mutex::new(None),
                music_folders: vec![],
                music_directory: Directory::default(),
                last_music_directory_id: Mutex::new(None),
                fail_get_playlist: false,
                on_get_album: None,
            }
        }

        /// How many times `get_album` was called for this album id.
        pub fn attempts_for(&self, album_id: &str) -> usize {
            *self
                .get_album_attempts
                .lock()
                .unwrap()
                .get(album_id)
                .unwrap_or(&0)
        }
    }

    impl SyncApiClient for SyncMockApi {
        async fn ping(&self, _auth: &AuthConfig) -> AppResult<()> {
            Ok(())
        }
        async fn get_artists(
            &self,
            _auth: &AuthConfig,
            _music_folder_id: Option<i32>,
        ) -> AppResult<Vec<Artist>> {
            Ok(self.artists.clone())
        }
        async fn get_album_list(
            &self,
            _auth: &AuthConfig,
            _list_type: &str,
            offset: u32,
            size: u32,
            _music_folder_id: Option<i32>,
        ) -> AppResult<Vec<Album>> {
            // Real servers page: `sync_albums` stops only when a page comes
            // back short, so returning the full clone for every offset would
            // loop forever once a fixture exceeds one page (500).
            let start = (offset as usize).min(self.albums.len());
            let end = start.saturating_add(size as usize).min(self.albums.len());
            Ok(self.albums[start..end].to_vec())
        }
        async fn get_album(&self, _auth: &AuthConfig, album_id: &str) -> AppResult<AlbumDetail> {
            *self
                .get_album_attempts
                .lock()
                .unwrap()
                .entry(album_id.to_string())
                .or_insert(0) += 1;
            let now_inflight = self.inflight.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_inflight.fetch_max(now_inflight, Ordering::SeqCst);

            if let Some(hook) = &self.on_get_album {
                hook();
            }
            if !self.get_album_delay.is_zero() {
                tokio::time::sleep(self.get_album_delay).await;
            }

            let outcome = if self.fail_get_album_forever.iter().any(|id| id == album_id) {
                Err(crate::error::AppError::Network(format!(
                    "{album_id} unreachable"
                )))
            } else {
                let should_fail = {
                    let mut times = self.fail_get_album_times.lock().unwrap();
                    match times.get_mut(album_id) {
                        Some(remaining) if *remaining > 0 => {
                            *remaining -= 1;
                            true
                        }
                        _ => false,
                    }
                };
                if should_fail {
                    Err(crate::error::AppError::Network(format!(
                        "{album_id} timed out"
                    )))
                } else {
                    Ok(self
                        .album_details
                        .get(album_id)
                        .cloned()
                        .unwrap_or_default())
                }
            };

            self.inflight.fetch_sub(1, Ordering::SeqCst);
            outcome
        }
        async fn get_playlists(&self, _auth: &AuthConfig) -> AppResult<Vec<Playlist>> {
            Ok(self.playlists.clone())
        }
        async fn get_playlist(&self, _auth: &AuthConfig, pid: &str) -> AppResult<Vec<AlbumSong>> {
            if self.fail_get_playlist {
                return Err(crate::error::AppError::Network("Connection failed".into()));
            }
            Ok(self.playlist_entries.get(pid).cloned().unwrap_or_default())
        }
        async fn get_scan_status(&self, _auth: &AuthConfig) -> AppResult<ScanStatus> {
            Ok(ScanStatus {
                scanning: self.scanning,
                count: None,
            })
        }
        async fn get_indexes(
            &self,
            _auth: &AuthConfig,
            if_modified_since: Option<i64>,
            music_folder_id: Option<i32>,
        ) -> AppResult<Indexes> {
            *self.last_indexes_since.lock().unwrap() = Some(if_modified_since);
            *self.last_music_folder_id.lock().unwrap() = Some(music_folder_id);
            if self.fail_get_indexes {
                return Err(crate::error::AppError::Network(
                    "getIndexes unreachable".into(),
                ));
            }
            Ok(self.indexes.clone())
        }
        async fn get_music_directory(&self, _auth: &AuthConfig, id: &str) -> AppResult<Directory> {
            *self.last_music_directory_id.lock().unwrap() = Some(id.to_string());
            Ok(self.music_directory.clone())
        }
        async fn get_starred2(&self, _auth: &AuthConfig) -> AppResult<Starred2> {
            if self.fail_starred2 {
                return Err(crate::error::AppError::Network(
                    "getStarred2 unavailable".into(),
                ));
            }
            Ok(self.starred2.clone())
        }
        async fn get_song(&self, _auth: &AuthConfig, song_id: &str) -> AppResult<AlbumSong> {
            Ok(self
                .playlist_entries
                .values()
                .flatten()
                .find(|s| s.id == song_id)
                .cloned()
                .unwrap_or_default())
        }
        async fn get_music_folders(&self, _auth: &AuthConfig) -> AppResult<Vec<MusicFolder>> {
            Ok(self.music_folders.clone())
        }
    }

    impl PlaylistApiClient for PlaylistMockApi {
        async fn create_playlist(&self, _auth: &AuthConfig, name: &str) -> AppResult<Playlist> {
            self.created.lock().unwrap().push(name.to_string());
            Ok(Playlist {
                id: format!("pl-{}", self.created.lock().unwrap().len()),
                name: name.to_string(),
                comment: None,
                owner: Some("test".into()),
                song_count: Some(0),
                duration: None,
                created: None,
                cover_art: None,
                readonly: None,
                valid_until: None,
            })
        }
        async fn rename_playlist(
            &self,
            _auth: &AuthConfig,
            playlist_id: &str,
            name: &str,
        ) -> AppResult<()> {
            self.renamed
                .lock()
                .unwrap()
                .push((playlist_id.to_string(), name.to_string()));
            Ok(())
        }
        async fn delete_playlist(&self, _auth: &AuthConfig, playlist_id: &str) -> AppResult<()> {
            self.deleted.lock().unwrap().push(playlist_id.to_string());
            Ok(())
        }
        async fn add_track_to_playlist(
            &self,
            _auth: &AuthConfig,
            playlist_id: &str,
            track_id: &str,
        ) -> AppResult<()> {
            self.added
                .lock()
                .unwrap()
                .push((playlist_id.to_string(), track_id.to_string()));
            Ok(())
        }
        async fn remove_track_from_playlist(
            &self,
            _auth: &AuthConfig,
            playlist_id: &str,
            index: u32,
        ) -> AppResult<()> {
            self.removed
                .lock()
                .unwrap()
                .push((playlist_id.to_string(), index));
            Ok(())
        }
        async fn reorder_playlist(
            &self,
            _auth: &AuthConfig,
            playlist_id: &str,
            current_count: u32,
            track_ids: &[String],
        ) -> AppResult<()> {
            self.reordered.lock().unwrap().push((
                playlist_id.to_string(),
                current_count,
                track_ids.to_vec(),
            ));
            Ok(())
        }
    }

    pub struct PlaylistMockApi {
        pub created: Mutex<Vec<String>>,
        pub renamed: Mutex<Vec<(String, String)>>,
        pub deleted: Mutex<Vec<String>>,
        pub added: Mutex<Vec<(String, String)>>,
        pub removed: Mutex<Vec<(String, u32)>>,
        pub reordered: Mutex<Vec<(String, u32, Vec<String>)>>,
    }

    impl Default for PlaylistMockApi {
        fn default() -> Self {
            Self::new()
        }
    }

    impl PlaylistMockApi {
        pub fn new() -> Self {
            Self {
                created: Mutex::new(Vec::new()),
                renamed: Mutex::new(Vec::new()),
                deleted: Mutex::new(Vec::new()),
                added: Mutex::new(Vec::new()),
                removed: Mutex::new(Vec::new()),
                reordered: Mutex::new(Vec::new()),
            }
        }
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod star_mocks {
    use crate::error::AppResult;
    use crate::subsonic_client::*;

    pub struct StarMockApi;

    impl StarApiClient for StarMockApi {
        async fn star(&self, _auth: &AuthConfig, _id: &str) -> AppResult<()> {
            Ok(())
        }
        async fn unstar(&self, _auth: &AuthConfig, _id: &str) -> AppResult<()> {
            Ok(())
        }
    }
}

/// Minimal Range-aware HTTP stub, shared by the ticket 15 download tests and the
/// 19f-b audio byte layer. The crate has no test-only dependencies, so it speaks
/// raw HTTP on std threads (the tokio runtime only ever acts as the client side).
/// The `Download*` names are historical — it is a general range stub, and the
/// audio tests are why an honoured range is `206` even at offset 0.
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod http_mocks {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpListener, TcpStream};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    /// Canned behaviour of the download stub server.
    #[derive(Clone)]
    pub struct DownloadBehavior {
        /// Bytes served for the (remaining) body.
        pub body: Vec<u8>,
        /// Bytes written per `write` call — small values make the client see
        /// many chunks (progress-throttling tests).
        pub chunk_size: usize,
        /// Sleep between body writes (keeps the response streaming over time).
        pub chunk_delay: Duration,
        /// Sleep before the first response byte: holds several requests in
        /// flight at once so a concurrency bound is observable.
        pub head_delay: Duration,
        /// Honour `Range` with `206` + `Content-Range` (resume support).
        /// `false` answers a plain `200` with the full body instead.
        pub honor_range: bool,
        /// Answer `416` to *any* `Range` request (stale-partial simulation).
        pub reject_range: bool,
        /// `Content-Type` to answer with. `None` sends no header at all, which is
        /// what every existing test relies on; a server's error document is
        /// recognised by this header, so the tests that prove that set it.
        pub content_type: Option<String>,
    }

    impl Default for DownloadBehavior {
        fn default() -> Self {
            Self {
                body: vec![b'x'; 4096],
                chunk_size: 4096,
                chunk_delay: Duration::ZERO,
                head_delay: Duration::ZERO,
                honor_range: true,
                reject_range: false,
                content_type: None,
            }
        }
    }

    pub struct DownloadServer {
        pub addr: SocketAddr,
        /// Raw request heads in arrival order (assert `Range` headers here).
        pub hits: Arc<Mutex<Vec<String>>>,
        /// Highest number of requests seen in flight at once.
        pub max_in_flight: Arc<AtomicUsize>,
    }

    impl DownloadServer {
        pub fn start(behavior: DownloadBehavior) -> Self {
            let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind download stub");
            let addr = listener.local_addr().expect("local addr of download stub");
            let hits = Arc::new(Mutex::new(Vec::new()));
            let max_in_flight = Arc::new(AtomicUsize::new(0));
            let in_flight = Arc::new(AtomicUsize::new(0));
            let shared = (hits.clone(), max_in_flight.clone(), in_flight);

            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(stream) = stream else { break };
                    let (hits, max_in_flight, in_flight) = shared.clone();
                    let behavior = behavior.clone();
                    std::thread::spawn(move || {
                        serve(stream, behavior, hits, max_in_flight, in_flight)
                    });
                }
            });

            Self {
                addr,
                hits,
                max_in_flight,
            }
        }

        /// Base URL to point an `AuthConfig` at (`server_url`).
        pub fn base_url(&self) -> String {
            format!("http://{}", self.addr)
        }

        pub fn hits(&self) -> Vec<String> {
            self.hits.lock().unwrap_or_else(|e| e.into_inner()).clone()
        }

        pub fn hit_count(&self) -> usize {
            self.hits.lock().unwrap_or_else(|e| e.into_inner()).len()
        }

        pub fn max_in_flight(&self) -> usize {
            self.max_in_flight.load(Ordering::SeqCst)
        }
    }

    fn serve(
        mut stream: TcpStream,
        behavior: DownloadBehavior,
        hits: Arc<Mutex<Vec<String>>>,
        max_in_flight: Arc<AtomicUsize>,
        in_flight: Arc<AtomicUsize>,
    ) {
        let head = read_head(&mut stream);
        let range = parse_range(&head);
        hits.lock().unwrap_or_else(|e| e.into_inner()).push(head);
        let _ = stream.set_nodelay(true);

        // Stale or refused range: exactly what the client's 416 path expects.
        if range.is_some() && behavior.reject_range {
            let _ = stream.write_all(
                b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
            return;
        }

        let total = behavior.body.len();
        let (start, partial) = match range {
            Some(offset) if behavior.honor_range => {
                if offset as usize >= total {
                    // Genuine out-of-range request: 416 per RFC 7233.
                    let _ = stream.write_all(
                        b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                    return;
                }
                (offset as usize, true)
            }
            _ => (0, false),
        };
        let payload = &behavior.body[start..];
        // A honoured range is `206` **even at offset 0** — that is what a real
        // server answers, and the audio byte layer's length probe (`bytes=0-0`)
        // depends on it: a `200` there means "this server ignores Range".
        let status = if partial {
            "206 Partial Content"
        } else {
            "200 OK"
        };

        // Counted from request arrival until the last body byte is written —
        // the window a concurrency bound must be observable in.
        in_flight.fetch_add(1, Ordering::SeqCst);
        max_in_flight.fetch_max(in_flight.load(Ordering::SeqCst), Ordering::SeqCst);

        if !behavior.head_delay.is_zero() {
            std::thread::sleep(behavior.head_delay);
        }

        let mut response = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\n",
            payload.len()
        );
        if let Some(content_type) = &behavior.content_type {
            response.push_str(&format!("Content-Type: {content_type}\r\n"));
        }
        if partial {
            response.push_str(&format!(
                "Content-Range: bytes {}-{}/{}\r\n",
                start,
                total - 1,
                total
            ));
        }
        response.push_str("Connection: close\r\n\r\n");
        let _ = stream.write_all(response.as_bytes());

        for chunk in payload.chunks(behavior.chunk_size.max(1)) {
            let _ = stream.write_all(chunk);
            let _ = stream.flush();
            if !behavior.chunk_delay.is_zero() {
                std::thread::sleep(behavior.chunk_delay);
            }
        }
        in_flight.fetch_sub(1, Ordering::SeqCst);
    }

    /// Read until the header/body separator (max 64 KB).
    fn read_head(stream: &mut TcpStream) -> String {
        let mut head = Vec::new();
        let mut tmp = [0u8; 1024];
        while head.len() < 64 * 1024 {
            match stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => {
                    head.extend_from_slice(&tmp[..n]);
                    if head.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        String::from_utf8_lossy(&head).to_string()
    }

    /// `Range: bytes=<start>-` → `<start>` (case-insensitive header name).
    fn parse_range(head: &str) -> Option<u64> {
        head.lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.trim()
                    .eq_ignore_ascii_case("range")
                    .then_some(value.trim())
            })
            .and_then(|value| value.strip_prefix("bytes="))
            .and_then(|range| range.split('-').next())
            .and_then(|start| start.parse().ok())
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod shared {
    use crate::db;
    use crate::subsonic_client::AuthConfig;
    use rusqlite::Connection;
    use std::sync::Mutex;

    pub fn test_auth() -> AuthConfig {
        AuthConfig {
            server_url: "http://localhost:4533".into(),
            username: "test".into(),
            token: "abc".into(),
            salt: "def".into(),
        }
    }

    /// One async runtime for the whole test binary, for anything that fetches.
    ///
    /// `stream_protocol::stream_client()` is a process-wide `reqwest` client, and a
    /// client is bound to the runtime whose reactor registered its sockets — so a
    /// runtime per test would leave later tests handing sockets to a driver that has
    /// shut down. One runtime that lives until the process exits is the honest
    /// fixture, and it is shared rather than duplicated for exactly that reason.
    pub fn audio_test_runtime() -> tokio::runtime::Handle {
        static RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
        RUNTIME
            .get_or_init(|| {
                tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                    .expect("a test runtime must build")
            })
            .handle()
            .clone()
    }

    /// Server id matching `test_auth()` — seed rows with this so scoped
    /// queries issued under the test auth find them.
    pub fn test_server_id() -> String {
        test_auth().server_id()
    }

    pub fn in_memory_db() -> Mutex<Connection> {
        Mutex::new(db::in_memory_db())
    }

    /// Serialises tests that exercise the process-wide active-sync registry
    /// (`begin_active_sync` / `request_active_cancel`). That registry is a
    /// real global, so two tests asserting its state concurrently would read
    /// each other's registrations. Hold it for the whole test body.
    pub static ACTIVE_SYNC_TEST_LOCK: Mutex<()> = Mutex::new(());
}

/// The eval harness's shared scaffolding. Both harnesses — the core's library
/// metrics and the app's audio metric — print in the same format and take the
/// same median, so the format lives in one place.
pub mod eval_support {
    use std::time::Instant;

    /// Runs per metric; the median is reported so a scheduler hiccup cannot
    /// move it.
    pub const RUNS: usize = 21;

    /// Print one metric in the format `scripts/eval/run.mjs` parses.
    pub fn emit(metric: &str, unit: &str, value: f64) {
        println!(
            "EVAL {{\"metric\":\"{metric}\",\"unit\":\"{unit}\",\"value\":{:.3}}}",
            value
        );
    }

    /// Median wall-clock time of `runs` executions of `f`, in milliseconds.
    pub fn median_ms(mut f: impl FnMut(), runs: usize) -> f64 {
        let mut samples = Vec::with_capacity(runs);
        for _ in 0..runs {
            let start = Instant::now();
            f();
            samples.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        // `total_cmp` rather than `partial_cmp(..).unwrap()`: a NaN timing
        // must not panic the harness, and the order of finite values is the
        // same either way.
        samples.sort_by(|a, b| a.total_cmp(b));
        samples[samples.len() / 2]
    }
}

/// A server that serves one audio file the way a Subsonic server serves a
/// stream, and a device that keeps what it hears.
///
/// Together they make the audio path testable without a speaker and without a
/// real server: the bytes go over a real socket with real `Range` semantics,
/// and the samples come out of the engine into something a test can read.
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod audio_mocks {
    use crate::audio::output::{AudioOutput, DeviceConfig, OutputError, SampleProducer};
    use std::io::{BufRead, BufReader, Write};
    use std::net::{SocketAddr, TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};

    /// A loopback HTTP server that serves one file, with `Range` support.
    ///
    /// It answers what a Subsonic server answers for `stream`: a `206` with a
    /// `Content-Range` for a ranged request, a `200` for the whole file
    /// otherwise, and `Accept-Ranges: bytes` so the client knows to ask.
    pub struct StreamServer {
        addr: SocketAddr,
        stop: Arc<AtomicBool>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl StreamServer {
        pub fn start(body: Vec<u8>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
            let addr = listener.local_addr().expect("local addr");
            let stop = Arc::new(AtomicBool::new(false));
            let stop_flag = Arc::clone(&stop);
            let total = body.len() as u64;

            let handle = std::thread::spawn(move || {
                for stream in listener.incoming() {
                    if stop_flag.load(Ordering::Relaxed) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    let body = Arc::new(body.clone());
                    std::thread::spawn(move || {
                        let _ = serve(stream, body, total);
                    });
                }
            });

            Self {
                addr,
                stop,
                handle: Some(handle),
            }
        }

        /// The URL to point an `AuthConfig` at.
        pub fn base_url(&self) -> String {
            format!("http://{}", self.addr)
        }
    }

    impl Drop for StreamServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            // Unblock the accept loop with one last connection.
            let _ = TcpStream::connect(self.addr);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn serve(stream: TcpStream, body: Arc<Vec<u8>>, total: u64) -> std::io::Result<()> {
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut request_line = String::new();
        reader.read_line(&mut request_line)?;

        let mut range: Option<(u64, u64)> = None;
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header)? == 0 {
                break;
            }
            let trimmed = header.trim_end();
            if trimmed.is_empty() {
                break;
            }
            if let Some((name, value)) = trimmed.split_once(':') {
                if name.eq_ignore_ascii_case("range") {
                    range = parse_range(value.trim());
                }
            }
        }

        let mut stream = stream;
        match range {
            Some((start, end)) => {
                let end = end.min(total.saturating_sub(1));
                let slice = if start >= total || body.is_empty() {
                    Vec::new()
                } else {
                    body[(start as usize)..=((end as usize).min(body.len() - 1))].to_vec()
                };
                let header = format!(
                    "HTTP/1.1 206 Partial Content\r\n\
                     Content-Type: audio/wav\r\n\
                     Accept-Ranges: bytes\r\n\
                     Content-Range: bytes {start}-{end}/{total}\r\n\
                     Content-Length: {}\r\n\
                     Connection: close\r\n\r\n",
                    slice.len()
                );
                stream.write_all(header.as_bytes())?;
                stream.write_all(&slice)?;
            }
            None => {
                let header = format!(
                    "HTTP/1.1 200 OK\r\n\
                     Content-Type: audio/wav\r\n\
                     Accept-Ranges: bytes\r\n\
                     Content-Length: {total}\r\n\
                     Connection: close\r\n\r\n"
                );
                stream.write_all(header.as_bytes())?;
                stream.write_all(&body)?;
            }
        }
        stream.flush()?;
        Ok(())
    }

    /// `bytes=0-1023` → `Some((0, 1023))`; `bytes=100-` → `Some((100, u64::MAX))`.
    fn parse_range(value: &str) -> Option<(u64, u64)> {
        let spec = value.strip_prefix("bytes=")?;
        let (start, end) = spec.split_once('-')?;
        let start: u64 = start.trim().parse().ok()?;
        let end = end.trim();
        let end = if end.is_empty() {
            u64::MAX
        } else {
            end.parse().ok()?
        };
        Some((start, end))
    }

    /// A WAV file holding a sine wave.
    ///
    /// A tone rather than a click, so a test can assert on the *audio* — the
    /// frequency that went in is the frequency that came out — and not merely
    /// on a frame count.
    pub fn sine_wav(seconds: f64, rate: u32, hz: f64, amplitude: f32) -> Vec<u8> {
        let frames = (seconds * f64::from(rate)) as usize;
        let mut samples = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let t = i as f64 / f64::from(rate);
            let value = (2.0 * std::f64::consts::PI * hz * t).sin() as f32 * amplitude;
            let pcm = (value * i16::MAX as f32) as i16;
            samples.extend_from_slice(&pcm.to_le_bytes());
        }
        let data_len = samples.len() as u32;
        let mut out = Vec::with_capacity(44 + samples.len());
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_len).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes()); // PCM header size
        out.extend_from_slice(&1u16.to_le_bytes()); // PCM
        out.extend_from_slice(&1u16.to_le_bytes()); // mono
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * 2).to_le_bytes()); // byte rate
        out.extend_from_slice(&2u16.to_le_bytes()); // block align
        out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_len.to_le_bytes());
        out.extend_from_slice(&samples);
        out
    }

    /// What the device heard.
    #[derive(Default)]
    pub struct Captured {
        /// Every interleaved sample the device pulled.
        pub samples: Vec<f32>,
        /// The device's channel count.
        pub channels: usize,
    }

    impl Captured {
        /// The captured signal mixed down to one channel.
        pub fn mono(&self) -> Vec<f32> {
            let channels = self.channels.max(1);
            self.samples
                .chunks(channels)
                .map(|frame| frame[0])
                .collect()
        }

        /// The loudest sample captured.
        pub fn peak(&self) -> f32 {
            self.samples.iter().fold(0.0f32, |acc, s| acc.max(s.abs()))
        }

        /// The frequency of the captured signal, from its zero crossings.
        ///
        /// For a tone this is accurate to a fraction of a percent, which is
        /// what makes it a *proof* that the right audio came through: a
        /// resampler that guessed, or a mixer that dropped a channel, would
        /// show up here.
        pub fn frequency(&self, sample_rate: u32) -> f64 {
            let mono = self.mono();
            let mut crossings = 0usize;
            for pair in mono.windows(2) {
                if (pair[0] < 0.0) != (pair[1] < 0.0) {
                    crossings += 1;
                }
            }
            if mono.is_empty() {
                return 0.0;
            }
            let seconds = mono.len() as f64 / f64::from(sample_rate);
            crossings as f64 / 2.0 / seconds
        }
    }

    /// An [`AudioOutput`] that keeps what it hears instead of playing it.
    ///
    /// It pulls from the producer exactly the way a card's callback does — in
    /// periods, on its own thread — so the engine's ring, decoder and
    /// resampler are all on the path. The only thing missing is the speaker.
    pub struct CapturingOutput {
        config: DeviceConfig,
        captured: Arc<Mutex<Captured>>,
        running: Arc<AtomicBool>,
        frames: Arc<AtomicU64>,
    }

    impl CapturingOutput {
        pub fn new(sample_rate: u32, channels: usize) -> Self {
            Self {
                config: DeviceConfig {
                    sample_rate,
                    channels,
                },
                captured: Arc::new(Mutex::new(Captured::default())),
                running: Arc::new(AtomicBool::new(false)),
                frames: Arc::new(AtomicU64::new(0)),
            }
        }

        /// A handle to what the device heard.
        pub fn captured(&self) -> Arc<Mutex<Captured>> {
            Arc::clone(&self.captured)
        }

        /// How many frames the device has pulled.
        pub fn frames(&self) -> Arc<AtomicU64> {
            Arc::clone(&self.frames)
        }
    }

    impl AudioOutput for CapturingOutput {
        fn config(&self) -> DeviceConfig {
            self.config
        }

        fn play(&mut self, producer: Box<dyn SampleProducer>) -> Result<(), OutputError> {
            let captured = Arc::clone(&self.captured);
            let running = Arc::clone(&self.running);
            let frames = Arc::clone(&self.frames);
            let channels = self.config.channels;

            running.store(true, Ordering::Relaxed);
            std::thread::spawn(move || {
                let mut producer = producer;
                let mut buffer = vec![0.0f32; 512];
                let mut guard = captured.lock().expect("capture lock");
                guard.channels = channels;
                while running.load(Ordering::Relaxed) {
                    let written = producer.fill(&mut buffer);
                    if written > 0 {
                        guard.samples.extend_from_slice(&buffer[..written]);
                        frames.fetch_add(written as u64, Ordering::Relaxed);
                    } else {
                        // A short read means an underrun: the device renders
                        // silence for the rest of the period.
                        std::thread::sleep(std::time::Duration::from_millis(2));
                    }
                }
            });
            Ok(())
        }

        fn pause(&mut self) -> Result<(), OutputError> {
            self.running.store(false, Ordering::Relaxed);
            Ok(())
        }

        fn resume(&mut self) -> Result<(), OutputError> {
            self.running.store(true, Ordering::Relaxed);
            Ok(())
        }

        fn error_count(&self) -> u64 {
            0
        }
    }
}
