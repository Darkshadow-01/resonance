#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use resonance_audio::ByteSource;
use resonance_domain::{SeekCapability, StreamQualityMode};
use resonance_sync::remote_source::TRANSCODE_MAX_UNREAD_BYTES;
use resonance_sync::remote_source::{resolve_playback_source, ResolvedPlaybackSource};
use resonance_sync::{
    AuthCredentials, RangeHttpByteSource, SubsonicClient, TranscodeHttpByteSource,
};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use url::Url;

#[derive(Debug, Clone)]
struct LoggedRequest {
    method: String,
    target: String,
    range: Option<String>,
}

struct RangeFixture {
    addr: SocketAddr,
    requests: Arc<Mutex<Vec<LoggedRequest>>>,
    max_active: Arc<AtomicUsize>,
    shutdown: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl RangeFixture {
    fn start(data: Arc<Vec<u8>>, honor_range: bool) -> Self {
        Self::start_with_delay(data, honor_range, Duration::ZERO)
    }

    fn start_with_delay(data: Arc<Vec<u8>>, honor_range: bool, chunk_delay: Duration) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind fixture");
        listener.set_nonblocking(true).expect("nonblocking fixture");
        let addr = listener.local_addr().expect("fixture addr");
        let shutdown = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let active = Arc::new(AtomicUsize::new(0));
        let max_active = Arc::new(AtomicUsize::new(0));
        let requests_for_thread = Arc::clone(&requests);
        let active_for_thread = Arc::clone(&active);
        let max_active_for_thread = Arc::clone(&max_active);
        let shutdown_for_thread = Arc::clone(&shutdown);
        let handle = thread::spawn(move || {
            while !shutdown_for_thread.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let data = Arc::clone(&data);
                        let requests = Arc::clone(&requests_for_thread);
                        let active = Arc::clone(&active_for_thread);
                        let max_active = Arc::clone(&max_active_for_thread);
                        thread::spawn(move || {
                            let _ = handle_connection(
                                stream,
                                data.as_slice(),
                                honor_range,
                                chunk_delay,
                                &requests,
                                &active,
                                &max_active,
                            );
                        });
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            addr,
            requests,
            max_active,
            shutdown,
            handle: Some(handle),
        }
    }

    fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    fn requests(&self) -> Vec<LoggedRequest> {
        self.requests.lock().expect("requests lock").clone()
    }

    fn max_active(&self) -> usize {
        self.max_active.load(Ordering::Acquire)
    }
}

impl Drop for RangeFixture {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

struct ActiveGuard<'a>(&'a AtomicUsize);

impl Drop for ActiveGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn write_body(
    stream: &mut TcpStream,
    body: &[u8],
    chunk_delay: Duration,
    mut active_guard: Option<ActiveGuard<'_>>,
) -> std::io::Result<()> {
    if chunk_delay.is_zero() {
        drop(active_guard.take());
        stream.write_all(body)?;
    } else {
        let chunk_count = body.chunks(4096).count();
        for (index, chunk) in body.chunks(4096).enumerate() {
            if index + 1 == chunk_count {
                // Release before the final chunk so the client cannot drop its
                // semaphore permit before this fixture's active count catches up.
                drop(active_guard.take());
            }
            stream.write_all(chunk)?;
            stream.flush()?;
            if index + 1 < chunk_count {
                thread::sleep(chunk_delay);
            }
        }
    }
    stream.flush()
}

fn handle_connection(
    mut stream: TcpStream,
    data: &[u8],
    honor_range: bool,
    chunk_delay: Duration,
    requests: &Arc<Mutex<Vec<LoggedRequest>>>,
    active: &Arc<AtomicUsize>,
    max_active: &Arc<AtomicUsize>,
) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    let mut headers = HashMap::new();
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line)?;
        if read == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    let range = headers.get("range").cloned();
    if let Ok(mut log) = requests.lock() {
        log.push(LoggedRequest {
            method: method.clone(),
            target: target.clone(),
            range: range.clone(),
        });
    }

    let path = target.split_once('?').map(|(p, _)| p).unwrap_or(&target);
    if path != "/file" {
        return write_headers_only(&mut stream, 404, "Not Found", &[]);
    }
    let accept_ranges = "Accept-Ranges: bytes\r\n";
    if method == "HEAD" {
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n{accept_ranges}Connection: close\r\n\r\n",
            data.len()
        );
        stream.write_all(header.as_bytes())?;
        return stream.flush();
    }
    if method != "GET" {
        return write_headers_only(&mut stream, 405, "Method Not Allowed", &[]);
    }

    let current = active.fetch_add(1, Ordering::AcqRel) + 1;
    max_active.fetch_max(current, Ordering::AcqRel);
    let active_guard = ActiveGuard(active);

    if let Some(range) = range.filter(|_| honor_range) {
        let Some(spec) = range.strip_prefix("bytes=") else {
            return write_headers_only(&mut stream, 416, "Range Not Satisfiable", &[]);
        };
        let Some((start_s, end_s)) = spec.split_once('-') else {
            return write_headers_only(&mut stream, 416, "Range Not Satisfiable", &[]);
        };
        let Ok(start) = start_s.parse::<usize>() else {
            return write_headers_only(&mut stream, 416, "Range Not Satisfiable", &[]);
        };
        if start >= data.len() {
            return write_headers_only(&mut stream, 416, "Range Not Satisfiable", &[]);
        }
        let end = if end_s.is_empty() {
            data.len() - 1
        } else {
            end_s
                .parse::<usize>()
                .unwrap_or(data.len() - 1)
                .min(data.len() - 1)
        };
        if start > end {
            return write_headers_only(&mut stream, 416, "Range Not Satisfiable", &[]);
        }
        let body = &data[start..=end];
        let header = format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Type: application/octet-stream\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\n{accept_ranges}Connection: close\r\n\r\n",
            data.len(),
            body.len()
        );
        stream.write_all(header.as_bytes())?;
        return write_body(&mut stream, body, chunk_delay, Some(active_guard));
    }

    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n{accept_ranges}Connection: close\r\n\r\n",
        data.len()
    );
    stream.write_all(header.as_bytes())?;
    write_body(&mut stream, data, chunk_delay, Some(active_guard))
}

fn write_headers_only(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    extra_headers: &[&str],
) -> std::io::Result<()> {
    let extra = if extra_headers.is_empty() {
        String::new()
    } else {
        format!("{}\r\n", extra_headers.join("\r\n"))
    };
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Length: 0\r\nContent-Type: text/plain\r\n{extra}Connection: close\r\n\r\n"
    );
    stream.write_all(header.as_bytes())?;
    stream.flush()
}

fn deterministic_bytes(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

#[test]
fn range_http_source_streams_bounded_windows_and_seeks() {
    let data = deterministic_bytes(2_500_000);
    let server = RangeFixture::start(Arc::new(data.clone()), true);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("tokio runtime");
    let client = reqwest::Client::builder()
        .use_rustls_tls()
        .build()
        .expect("http client");
    let url = Url::parse(&format!("{}/file", server.base_url())).expect("url");
    let semaphore = Arc::new(tokio::sync::Semaphore::new(2));
    let mut source = RangeHttpByteSource::open(client, runtime.handle().clone(), url, semaphore)
        .expect("open source");

    assert_eq!(source.byte_len(), Some(data.len() as u64));
    assert_eq!(source.seek_capability(), SeekCapability::RangeHttp);

    let mut first = vec![0u8; 1024];
    source.read_exact(&mut first).expect("read first window");
    assert_eq!(&first[..], &data[..1024]);
    let requests = server.requests();
    assert_eq!(
        requests.len(),
        2,
        "expected HEAD + first range GET: {requests:?}"
    );
    assert_eq!(requests[0].method, "HEAD");
    assert_eq!(requests[1].method, "GET");
    assert_eq!(requests[1].target, "/file");
    assert!(
        requests[1]
            .range
            .as_deref()
            .is_some_and(|r| r.starts_with("bytes=0-")),
        "expected range header, got {:?}",
        requests[1].range
    );

    source
        .seek(SeekFrom::Start(1_500_000))
        .expect("seek inside window");
    let mut cached = vec![0u8; 64];
    source.read_exact(&mut cached).expect("read cached");
    assert_eq!(&cached[..], &data[1_500_000..1_500_064]);
    assert_eq!(
        server.requests().len(),
        2,
        "cached seek must not hit network"
    );

    source
        .seek(SeekFrom::Start(2_400_000))
        .expect("seek outside window");
    let mut tail = vec![0u8; 100_000];
    source.read_exact(&mut tail).expect("read tail window");
    assert_eq!(&tail[..], &data[2_400_000..]);
    let requests = server.requests();
    assert_eq!(
        requests.len(),
        3,
        "expected one new range GET: {requests:?}"
    );
    assert_eq!(
        requests[2].range.as_deref(),
        Some(format!("bytes=2400000-{}", data.len() - 1).as_str())
    );

    let mut eof = [0u8; 16];
    assert_eq!(source.read(&mut eof).expect("read eof"), 0);
}

#[test]
fn subsonic_client_bounds_stream_concurrency_per_host() {
    let data = Arc::new(deterministic_bytes(128 * 1024));
    let server = RangeFixture::start_with_delay(Arc::clone(&data), true, Duration::from_millis(15));
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .expect("tokio runtime");
    let client = SubsonicClient::new().expect("client");
    let url = Url::parse(&format!("{}/file", server.base_url())).expect("url");
    let same_host_url = Url::parse(&format!("{}/other", server.base_url())).expect("same host url");
    let other_host_url = Url::parse("https://other.example.test/file").expect("other host url");
    let slots = client.stream_semaphore_for(&url);
    assert!(Arc::ptr_eq(
        &slots,
        &client.stream_semaphore_for(&same_host_url)
    ));
    assert!(!Arc::ptr_eq(
        &slots,
        &client.stream_semaphore_for(&other_host_url)
    ));

    let barrier = Arc::new(Barrier::new(5));
    let mut threads = Vec::new();
    for _ in 0..4 {
        let http = client.http().clone();
        let handle = runtime.handle().clone();
        let url = url.clone();
        let slots = client.stream_semaphore_for(&url);
        let data = Arc::clone(&data);
        let barrier = Arc::clone(&barrier);
        threads.push(std::thread::spawn(move || {
            barrier.wait();
            let mut source =
                RangeHttpByteSource::open(http, handle, url, slots).expect("open source");
            let mut buf = vec![0u8; data.len()];
            source.read_exact(&mut buf).expect("read full window");
            assert_eq!(buf.as_slice(), data.as_slice());
        }));
    }
    barrier.wait();
    for thread in threads {
        thread.join().expect("join stream reader");
    }

    assert_eq!(
        server.max_active(),
        2,
        "per-host stream concurrency must be capped at 2 and still overlap: {}",
        server.requests().len()
    );
    assert_eq!(server.requests().len(), 8, "expected 4 HEAD + 4 range GET");
}

#[test]
fn range_http_source_rejects_unbounded_response_when_server_ignores_range() {
    let data = deterministic_bytes(2 * 1024 * 1024 + 4096);
    let server = RangeFixture::start(Arc::new(data), false);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("tokio runtime");
    let client = reqwest::Client::builder()
        .use_rustls_tls()
        .build()
        .expect("http client");
    let url = Url::parse(&format!("{}/file?t=super-secret-token", server.base_url())).expect("url");
    let semaphore = Arc::new(tokio::sync::Semaphore::new(2));
    let mut source = RangeHttpByteSource::open(client, runtime.handle().clone(), url, semaphore)
        .expect("open source");

    let mut buf = vec![0u8; 1024];
    let err = source
        .read(&mut buf)
        .expect_err("oversized full response must be rejected");
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    assert!(
        !err.to_string().contains("super-secret-token"),
        "error leaked URL secret: {err}"
    );
}

#[test]
fn range_http_source_open_fails_cleanly_without_leaking_auth_query() {
    let server = RangeFixture::start(Arc::new(deterministic_bytes(64)), true);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("tokio runtime");
    let client = reqwest::Client::builder()
        .use_rustls_tls()
        .build()
        .expect("http client");
    let url = Url::parse(&format!(
        "{}/missing?t=super-secret-token",
        server.base_url()
    ))
    .expect("url");
    let semaphore = Arc::new(tokio::sync::Semaphore::new(2));
    let err = RangeHttpByteSource::open(client, runtime.handle().clone(), url, semaphore)
        .err()
        .expect("404 must fail open");
    assert!(!err.to_string().contains("super-secret-token"));
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
}

#[test]
fn playback_source_resolution_prefers_local_then_original_then_requested_transcode() {
    let client = SubsonicClient::new().expect("client");
    let creds = AuthCredentials {
        server_url: "https://music.example.test".into(),
        username: "alice".into(),
        token_hex: "abc123".into(),
        salt: "salt".into(),
        allow_insecure: false,
        require_https: true,
    };

    let local = resolve_playback_source(
        Some("/downloads/local.flac".into()),
        &client,
        &creds,
        "tr-1",
        StreamQualityMode::Original,
    )
    .expect("local resolution");
    assert_eq!(
        local,
        ResolvedPlaybackSource::LocalDownload {
            path: "/downloads/local.flac".into()
        }
    );

    let local_over_transcode = resolve_playback_source(
        Some("/downloads/local.flac".into()),
        &client,
        &creds,
        "tr-1",
        StreamQualityMode::Mp3Transcode {
            max_bitrate_kbps: 192,
        },
    )
    .expect("local resolution over transcode");
    assert_eq!(
        local_over_transcode,
        ResolvedPlaybackSource::LocalDownload {
            path: "/downloads/local.flac".into()
        }
    );

    let original =
        resolve_playback_source(None, &client, &creds, "tr-1", StreamQualityMode::Original)
            .expect("original resolution");
    let ResolvedPlaybackSource::RemoteOriginal { url } = original else {
        panic!("expected original remote source");
    };
    let original_params: HashMap<_, _> = url.query_pairs().into_owned().collect();
    assert_eq!(
        original_params.get("format").map(String::as_str),
        Some("raw")
    );
    assert!(!original_params.contains_key("maxBitRate"));

    let transcode = resolve_playback_source(
        None,
        &client,
        &creds,
        "tr-1",
        StreamQualityMode::Mp3Transcode {
            max_bitrate_kbps: 192,
        },
    )
    .expect("transcode resolution");
    match transcode {
        ResolvedPlaybackSource::RemoteTranscode {
            url,
            max_bitrate_kbps,
        } => {
            let params: HashMap<_, _> = url.query_pairs().into_owned().collect();
            assert_eq!(params.get("format").map(String::as_str), Some("mp3"));
            assert_eq!(params.get("maxBitRate").map(String::as_str), Some("192"));
            assert_eq!(max_bitrate_kbps, 192);
        }
        other => panic!("expected transcode source, got {other:?}"),
    }
}

#[test]
fn transcode_source_keeps_bounded_unread_window_and_refetches_on_seek() {
    let data = deterministic_bytes(3 * 1024 * 1024 + 512);
    let server = RangeFixture::start(Arc::new(data.clone()), true);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("tokio runtime");
    let client = reqwest::Client::builder()
        .use_rustls_tls()
        .build()
        .expect("http client");
    let url = Url::parse(&format!("{}/file?format=mp3", server.base_url())).expect("url");
    let semaphore = Arc::new(tokio::sync::Semaphore::new(2));
    let mut source =
        TranscodeHttpByteSource::open(client, runtime.handle().clone(), url, semaphore, true, 192)
            .expect("open transcode source");
    assert_eq!(source.seek_capability(), SeekCapability::TranscodeOffset);

    let mut buf = vec![0u8; 64 * 1024];
    let mut consumed = 0usize;
    for _ in 0..40 {
        source.read_exact(&mut buf).expect("read transcode");
        assert_eq!(&buf[..], &data[consumed..consumed + buf.len()]);
        consumed += buf.len();
        assert!(
            source.buffered_unread_bytes() <= TRANSCODE_MAX_UNREAD_BYTES,
            "unread window must stay bounded: {}",
            source.buffered_unread_bytes()
        );
    }

    // Seek backwards outside the compacted window: deterministic range refetch.
    source.seek(SeekFrom::Start(1_000)).expect("seek refetch");
    let mut refetched = vec![0u8; 2_048];
    source.read_exact(&mut refetched).expect("read refetched");
    assert_eq!(&refetched[..], &data[1_000..3_048]);
    assert!(
        server
            .requests()
            .iter()
            .any(|r| r.range.as_deref() == Some("bytes=1000-")),
        "expected ranged refetch after seek outside window: {:?}",
        server.requests()
    );
}

#[test]
fn transcode_initial_chunk_is_clamped_to_bounded_window() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("tokio runtime");
    let _guard = runtime.enter();
    let oversized = vec![7u8; TRANSCODE_MAX_UNREAD_BYTES + 65_536];
    let mut source = TranscodeHttpByteSource::from_initial_chunk(oversized, true);
    assert_eq!(source.buffered_unread_bytes(), TRANSCODE_MAX_UNREAD_BYTES);
    let mut byte = [0u8; 1];
    assert_eq!(source.read(&mut byte).expect("read"), 1);
}
