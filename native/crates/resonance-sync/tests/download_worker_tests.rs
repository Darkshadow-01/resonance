#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use resonance_domain::ErrorCode;
use resonance_sync::{AuthCredentials, DownloadRequest, DownloadWorker, SubsonicClient};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
struct LoggedRequest {
    method: String,
    range: Option<String>,
}

struct DownloadFixture {
    addr: SocketAddr,
    requests: Arc<Mutex<Vec<LoggedRequest>>>,
    shutdown: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl DownloadFixture {
    fn start(data: Arc<Vec<u8>>, truncate_first_get_to: Option<usize>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind fixture");
        listener.set_nonblocking(true).expect("nonblocking fixture");
        let addr = listener.local_addr().expect("fixture addr");
        let shutdown = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&requests);
        let stop = Arc::clone(&shutdown);
        let first_get = Arc::new(AtomicBool::new(true));
        let handle = thread::spawn(move || {
            while !stop.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = handle_connection(
                            stream,
                            &data,
                            truncate_first_get_to,
                            &log,
                            &first_get,
                        );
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
}

impl Drop for DownloadFixture {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn handle_connection(
    mut stream: TcpStream,
    data: &[u8],
    truncate_first_get_to: Option<usize>,
    requests: &Arc<Mutex<Vec<LoggedRequest>>>,
    first_get: &AtomicBool,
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
    let path = target.split_once('?').map(|(p, _)| p).unwrap_or(&target);
    let range = headers.get("range").cloned();
    if let Ok(mut log) = requests.lock() {
        log.push(LoggedRequest {
            method: method.clone(),
            range: range.clone(),
        });
    }
    if path != "/rest/stream" {
        return write_headers_only(&mut stream, 404, "Not Found");
    }
    if method != "GET" {
        return write_headers_only(&mut stream, 405, "Method Not Allowed");
    }

    let truncated = first_get.swap(false, Ordering::AcqRel)
        && range.is_none()
        && truncate_first_get_to.is_some();
    if truncated {
        let limit = truncate_first_get_to.unwrap_or(data.len()).min(data.len());
        let body = &data[..limit];
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(header.as_bytes())?;
        stream.write_all(body)?;
        return stream.flush();
    }

    if let Some(range) = range {
        let Some(spec) = range.strip_prefix("bytes=") else {
            return write_headers_only(&mut stream, 416, "Range Not Satisfiable");
        };
        let Some((start_s, end_s)) = spec.split_once('-') else {
            return write_headers_only(&mut stream, 416, "Range Not Satisfiable");
        };
        let Ok(start) = start_s.parse::<usize>() else {
            return write_headers_only(&mut stream, 416, "Range Not Satisfiable");
        };
        if start >= data.len() {
            return write_headers_only(&mut stream, 416, "Range Not Satisfiable");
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
            return write_headers_only(&mut stream, 416, "Range Not Satisfiable");
        }
        let body = &data[start..=end];
        let header = format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Type: application/octet-stream\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
            data.len(),
            body.len()
        );
        stream.write_all(header.as_bytes())?;
        stream.write_all(body)?;
        return stream.flush();
    }

    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
        data.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(data)?;
    stream.flush()
}

fn write_headers_only(stream: &mut TcpStream, status: u16, reason: &str) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Length: 0\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(header.as_bytes())?;
    stream.flush()
}

fn deterministic_bytes(len: usize) -> Vec<u8> {
    (0..len).map(|i| ((i * 31 + 7) % 251) as u8).collect()
}

fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("resonance_download_{tag}_{nanos}"));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn creds(server: &DownloadFixture) -> AuthCredentials {
    AuthCredentials::from_password_with_insecure_policy(
        server.base_url(),
        "fixture-user".into(),
        "pw",
        "salt".into(),
        true,
    )
}

#[test]
fn resume_continues_part_with_range_and_atomically_promotes_verified_file() {
    let data = Arc::new(deterministic_bytes(180_000));
    let fixture = DownloadFixture::start(Arc::clone(&data), None);
    let dir = temp_dir("resume");
    let final_path = dir.join("track.flac");
    let part_path = dir.join("track.flac.part");
    std::fs::write(&part_path, &data[..70_000]).expect("seed part");

    let client = SubsonicClient::new().expect("client");
    let req = DownloadRequest {
        server_id: "s1".into(),
        track_id: "tr-1".into(),
        part_path: part_path.clone(),
        final_path: final_path.clone(),
        expected_bytes: Some(data.len() as u64),
        expected_sha256: Some(sha256_hex(&data)),
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("runtime");
    let mut progress = Vec::new();
    let (bytes, digest) = runtime
        .block_on(
            DownloadWorker::new(&client).download_original_with_progress(
                &creds(&fixture),
                &req,
                |written| progress.push(written),
            ),
        )
        .expect("resumed download");

    assert_eq!(bytes, data.len() as u64);
    assert_eq!(digest, sha256_hex(&data));
    assert_eq!(progress.first().copied(), Some(70_000));
    assert_eq!(progress.last().copied(), Some(data.len() as u64));
    assert_eq!(std::fs::read(&final_path).expect("final file"), *data);
    assert!(
        !part_path.exists(),
        "part must be renamed away on promotion"
    );

    let requests = fixture.requests();
    assert_eq!(
        requests.len(),
        1,
        "resume must be one ranged GET: {requests:?}"
    );
    assert_eq!(requests[0].method, "GET");
    assert_eq!(requests[0].range.as_deref(), Some("bytes=70000-"));

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn short_response_fails_length_check_keeps_part_then_resumes_and_promotes() {
    let data = Arc::new(deterministic_bytes(150_000));
    let fixture = DownloadFixture::start(Arc::clone(&data), Some(55_000));
    let dir = temp_dir("partial");
    let final_path = dir.join("nested").join("track.flac");
    let part_path = dir.join("nested").join("track.flac.part");
    let client = SubsonicClient::new().expect("client");
    let req = DownloadRequest {
        server_id: "s1".into(),
        track_id: "tr-2".into(),
        part_path: part_path.clone(),
        final_path: final_path.clone(),
        expected_bytes: Some(data.len() as u64),
        expected_sha256: Some(sha256_hex(&data)),
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("runtime");

    let err = runtime
        .block_on(DownloadWorker::new(&client).download_original(&creds(&fixture), &req))
        .expect_err("short response must fail length verification");
    assert_eq!(err.code, ErrorCode::Network);
    assert!(
        !final_path.exists(),
        "incomplete file must never be promoted"
    );
    assert_eq!(
        std::fs::metadata(&part_path).expect("part kept").len(),
        55_000
    );

    let (bytes, digest) = runtime
        .block_on(DownloadWorker::new(&client).download_original(&creds(&fixture), &req))
        .expect("second attempt resumes");
    assert_eq!(bytes, data.len() as u64);
    assert_eq!(digest, sha256_hex(&data));
    assert_eq!(std::fs::read(&final_path).expect("final"), *data);
    assert!(!part_path.exists());

    let requests = fixture.requests();
    assert_eq!(
        requests.len(),
        2,
        "expected initial GET then ranged resume: {requests:?}"
    );
    assert_eq!(requests[0].range, None);
    assert_eq!(requests[1].range.as_deref(), Some("bytes=55000-"));

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn checksum_mismatch_removes_corrupt_part_and_never_promotes_final() {
    let data = Arc::new(deterministic_bytes(90_000));
    let fixture = DownloadFixture::start(Arc::clone(&data), None);
    let dir = temp_dir("checksum");
    let final_path = dir.join("track.flac");
    let part_path = dir.join("track.flac.part");
    let client = SubsonicClient::new().expect("client");
    let req = DownloadRequest {
        server_id: "s1".into(),
        track_id: "tr-3".into(),
        part_path: part_path.clone(),
        final_path: final_path.clone(),
        expected_bytes: Some(data.len() as u64),
        expected_sha256: Some("00".repeat(32)),
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("runtime");
    let err = runtime
        .block_on(DownloadWorker::new(&client).download_original(&creds(&fixture), &req))
        .expect_err("bad checksum must fail");
    assert_eq!(err.code, ErrorCode::Storage);
    assert!(!part_path.exists(), "corrupt part must be removed");
    assert!(
        !final_path.exists(),
        "corrupt file must never reach final path"
    );

    let _ = std::fs::remove_dir_all(dir);
}
