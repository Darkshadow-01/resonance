#![allow(dead_code)]

use md5::{Digest, Md5};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub const USERNAME: &str = "fixture-user";
pub const PASSWORD: &str = "fixture password";
pub const SALT: &str = "fixture-salt";
pub const ALBUM_COUNT: usize = 32;
const FLAC_BYTES: &[u8] = include_bytes!("../fixtures/tone.flac");
const AAC_BYTES: &[u8] = include_bytes!("../fixtures/tone.m4a");
const MP3_BYTES: &[u8] = include_bytes!("../fixtures/tone.mp3");

#[derive(Debug, Clone, Copy)]
struct OriginalMedia {
    suffix: &'static str,
    content_type: &'static str,
    bytes: &'static [u8],
    bit_rate_kbps: u32,
    sampling_rate_hz: u32,
}

fn original_media(album_number: usize) -> OriginalMedia {
    match album_number {
        31 => OriginalMedia {
            suffix: "m4a",
            content_type: "audio/mp4",
            bytes: AAC_BYTES,
            bit_rate_kbps: 128,
            sampling_rate_hz: 48_000,
        },
        32 => OriginalMedia {
            suffix: "mp3",
            content_type: "audio/mpeg",
            bytes: MP3_BYTES,
            bit_rate_kbps: 128,
            sampling_rate_hz: 48_000,
        },
        _ => OriginalMedia {
            suffix: "flac",
            content_type: "audio/flac",
            bytes: FLAC_BYTES,
            bit_rate_kbps: 900,
            sampling_rate_hz: 44_100,
        },
    }
}

fn album_number_for_track_id(id: &str) -> usize {
    id.split('-')
        .nth(1)
        .and_then(|value| value.parse().ok())
        .unwrap_or(1)
}

pub fn expected_token() -> String {
    let mut hasher = Md5::new();
    hasher.update(PASSWORD.as_bytes());
    hasher.update(SALT.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MutationRecord {
    pub endpoint: String,
    pub idempotency_key: String,
    pub params: HashMap<String, String>,
}

pub struct FixtureServer {
    pub base_url: String,
    pub request_log: Arc<Mutex<Vec<String>>>,
    pub stream_request_log: Arc<Mutex<Vec<String>>>,
    pub mutation_requests: Arc<Mutex<Vec<MutationRecord>>>,
    pub applied_mutations: Arc<Mutex<Vec<MutationRecord>>>,
    stream_failure: Arc<AtomicBool>,
    transcode_offset_supported: Arc<AtomicBool>,
    stream_chunk_delay_ms: Arc<AtomicU64>,
    offline: Arc<AtomicBool>,
    conflict: Arc<AtomicBool>,
    apply_then_fail_once: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl FixtureServer {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind fixture");
        listener.set_nonblocking(true).expect("nonblocking fixture");
        let addr = listener.local_addr().expect("fixture addr");
        let shutdown = Arc::new(AtomicBool::new(false));
        let request_log = Arc::new(Mutex::new(Vec::new()));
        let stream_request_log = Arc::new(Mutex::new(Vec::new()));
        let mutation_requests = Arc::new(Mutex::new(Vec::new()));
        let applied_mutations = Arc::new(Mutex::new(Vec::new()));
        let stream_failure = Arc::new(AtomicBool::new(false));
        let transcode_offset_supported = Arc::new(AtomicBool::new(true));
        let stream_chunk_delay_ms = Arc::new(AtomicU64::new(0));
        let offline = Arc::new(AtomicBool::new(false));
        let conflict = Arc::new(AtomicBool::new(false));
        let apply_then_fail_once = Arc::new(AtomicBool::new(false));
        let log_for_thread = Arc::clone(&request_log);
        let stream_log_for_thread = Arc::clone(&stream_request_log);
        let mutation_requests_for_thread = Arc::clone(&mutation_requests);
        let applied_mutations_for_thread = Arc::clone(&applied_mutations);
        let stream_failure_for_thread = Arc::clone(&stream_failure);
        let transcode_offset_supported_for_thread = Arc::clone(&transcode_offset_supported);
        let stream_chunk_delay_ms_for_thread = Arc::clone(&stream_chunk_delay_ms);
        let offline_for_thread = Arc::clone(&offline);
        let conflict_for_thread = Arc::clone(&conflict);
        let apply_then_fail_once_for_thread = Arc::clone(&apply_then_fail_once);
        let shutdown_for_thread = Arc::clone(&shutdown);
        let handle = thread::spawn(move || {
            let mut seen = HashMap::new();
            let mut next_playlist = 1usize;
            while !shutdown_for_thread.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = handle_connection(
                            stream,
                            &log_for_thread,
                            &stream_log_for_thread,
                            &mutation_requests_for_thread,
                            &applied_mutations_for_thread,
                            &stream_failure_for_thread,
                            &transcode_offset_supported_for_thread,
                            &stream_chunk_delay_ms_for_thread,
                            &offline_for_thread,
                            &conflict_for_thread,
                            &apply_then_fail_once_for_thread,
                            &mut seen,
                            &mut next_playlist,
                        );
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            base_url: format!("http://{addr}"),
            request_log,
            stream_request_log,
            mutation_requests,
            applied_mutations,
            stream_failure,
            transcode_offset_supported,
            stream_chunk_delay_ms,
            offline,
            conflict,
            apply_then_fail_once,
            shutdown,
            handle: Some(handle),
        }
    }

    pub fn set_stream_failure(&self, failing: bool) {
        self.stream_failure.store(failing, Ordering::Release);
    }

    pub fn set_transcode_offset_supported(&self, supported: bool) {
        self.transcode_offset_supported.store(supported, Ordering::Release);
    }

    pub fn set_stream_chunk_delay_ms(&self, delay_ms: u64) {
        self.stream_chunk_delay_ms.store(delay_ms, Ordering::Release);
    }

    pub fn set_offline(&self, offline: bool) {
        self.offline.store(offline, Ordering::Release);
    }

    pub fn set_conflict(&self, conflict: bool) {
        self.conflict.store(conflict, Ordering::Release);
    }

    pub fn set_apply_then_fail_once(&self, fail_once: bool) {
        self.apply_then_fail_once.store(fail_once, Ordering::Release);
    }

    pub fn stop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for FixtureServer {
    fn drop(&mut self) {
        self.stop();
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_connection(
    mut stream: TcpStream,
    request_log: &Arc<Mutex<Vec<String>>>,
    stream_request_log: &Arc<Mutex<Vec<String>>>,
    mutation_requests: &Arc<Mutex<Vec<MutationRecord>>>,
    applied_mutations: &Arc<Mutex<Vec<MutationRecord>>>,
    stream_failure: &Arc<AtomicBool>,
    transcode_offset_supported: &Arc<AtomicBool>,
    stream_chunk_delay_ms: &Arc<AtomicU64>,
    offline: &Arc<AtomicBool>,
    conflict: &Arc<AtomicBool>,
    apply_then_fail_once: &Arc<AtomicBool>,
    seen_mutations: &mut HashMap<String, Value>,
    next_playlist: &mut usize,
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
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    if method != "GET" && method != "HEAD" {
        return write_response(&mut stream, 405, "application/json", b"{}", method);
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let params = parse_query(query);
    if let Ok(mut log) = request_log.lock() {
        log.push(path.to_string());
    }

    let authed = params.get("u").map(String::as_str) == Some(USERNAME)
        && params.get("t").map(String::as_str) == Some(expected_token().as_str())
        && params.get("s").map(String::as_str) == Some(SALT);
    if !authed {
        return write_json(&mut stream, error_payload(40));
    }

    if is_mutation_path(path) {
        return handle_mutation(
            &mut stream,
            path,
            &params,
            mutation_requests,
            applied_mutations,
            offline,
            conflict,
            apply_then_fail_once,
            seen_mutations,
            next_playlist,
        );
    }

    match path {
        "/rest/ping" => write_json(
            &mut stream,
            json!({"subsonic-response": {"status": "ok", "version": "1.16.1", "openSubsonic": true}}),
        ),
        "/rest/getOpenSubsonicExtensions" => write_json(
            &mut stream,
            open_subsonic_extensions_payload(transcode_offset_supported.load(Ordering::Acquire)),
        ),
        "/rest/getArtists" => write_json(&mut stream, artists_payload()),
        "/rest/getAlbumList2" => {
            let offset = params
                .get("offset")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0);
            let size = params
                .get("size")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(10);
            write_json(&mut stream, album_list_payload(offset, size))
        }
        "/rest/getAlbum" => {
            let id = params.get("id").map(String::as_str).unwrap_or("");
            write_json(&mut stream, album_payload(id))
        }
        "/rest/getCoverArt" => {
            let png: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
            write_response(&mut stream, 200, "image/png", &png, method)
        }
        "/rest/stream" => handle_stream(
            &mut stream,
            method,
            path,
            &params,
            &headers,
            stream_request_log,
            stream_failure,
            stream_chunk_delay_ms,
        ),
        _ => write_json(&mut stream, error_payload(0)),
    }
}

fn is_mutation_path(path: &str) -> bool {
    matches!(
        path,
        "/rest/star"
            | "/rest/unstar"
            | "/rest/setRating"
            | "/rest/scrobble"
            | "/rest/createPlaylist"
            | "/rest/updatePlaylist"
    )
}

#[allow(clippy::too_many_arguments)]
fn handle_mutation(
    stream: &mut TcpStream,
    path: &str,
    params: &HashMap<String, String>,
    mutation_requests: &Arc<Mutex<Vec<MutationRecord>>>,
    applied_mutations: &Arc<Mutex<Vec<MutationRecord>>>,
    offline: &Arc<AtomicBool>,
    conflict: &Arc<AtomicBool>,
    apply_then_fail_once: &Arc<AtomicBool>,
    seen_mutations: &mut HashMap<String, Value>,
    next_playlist: &mut usize,
) -> std::io::Result<()> {
    let record = MutationRecord {
        endpoint: path.trim_start_matches("/rest/").to_string(),
        idempotency_key: params.get("idempotencyKey").cloned().unwrap_or_default(),
        params: params.clone(),
    };
    if let Ok(mut log) = mutation_requests.lock() {
        log.push(record.clone());
    }
    if offline.load(Ordering::Acquire) {
        return write_response(stream, 503, "application/json", b"{}", "GET");
    }
    if conflict.load(Ordering::Acquire) {
        return write_json(stream, error_payload(70));
    }
    if !record.idempotency_key.is_empty() {
        if let Some(response) = seen_mutations.get(&record.idempotency_key) {
            return write_json(stream, response.clone());
        }
    }
    let response = if record.endpoint == "createPlaylist" {
        let id = format!("pl-remote-{}", *next_playlist);
        *next_playlist += 1;
        json!({
            "subsonic-response": {
                "status": "ok",
                "version": "1.16.1",
                "openSubsonic": true,
                "playlist": {"id": id, "name": params.get("name").cloned().unwrap_or_default()}
            }
        })
    } else {
        json!({
            "subsonic-response": {
                "status": "ok",
                "version": "1.16.1",
                "openSubsonic": true
            }
        })
    };
    if let Ok(mut applied) = applied_mutations.lock() {
        applied.push(record.clone());
    }
    if !record.idempotency_key.is_empty() {
        seen_mutations.insert(record.idempotency_key.clone(), response.clone());
    }
    if apply_then_fail_once.swap(false, Ordering::AcqRel) {
        return write_response(stream, 503, "application/json", b"{}", "GET");
    }
    write_json(stream, response)
}

#[allow(clippy::too_many_arguments)]
fn handle_stream(
    stream: &mut TcpStream,
    method: &str,
    path: &str,
    params: &HashMap<String, String>,
    headers: &HashMap<String, String>,
    stream_request_log: &Arc<Mutex<Vec<String>>>,
    stream_failure: &Arc<AtomicBool>,
    stream_chunk_delay_ms: &Arc<AtomicU64>,
) -> std::io::Result<()> {
    let range = headers.get("range").map(String::as_str);
    let id = params.get("id").map(String::as_str).unwrap_or("");
    let format = params.get("format").map(String::as_str).unwrap_or("");
    let time_offset = params
        .get("timeOffset")
        .and_then(|v| v.parse::<u32>().ok());
    let offset_suffix = time_offset
        .map(|v| format!(" timeOffset={v}"))
        .unwrap_or_default();
    if let Ok(mut log) = stream_request_log.lock() {
        log.push(format!(
            "{method} {path} id={id} format={format} range={}{offset_suffix}",
            range.unwrap_or("")
        ));
    }
    let is_transcode = format == "mp3";
    let original = original_media(album_number_for_track_id(id));
    let content_type = if is_transcode {
        "audio/mpeg"
    } else {
        original.content_type
    };
    if stream_failure.load(Ordering::Acquire) {
        return write_response(stream, 503, content_type, b"", method);
    }
    let transcode_offset = if is_transcode {
        time_offset.unwrap_or(0)
    } else {
        0
    };
    let sliced;
    let stream_bytes: &[u8] = if is_transcode {
        if transcode_offset > 0 {
            sliced = slice_mp3_from_seconds(MP3_BYTES, transcode_offset);
            &sliced
        } else {
            MP3_BYTES
        }
    } else {
        original.bytes
    };

    let total = stream_bytes.len();
    let (status, start, end) = if let Some(range) = range {
        let Some(spec) = range.strip_prefix("bytes=") else {
            return write_response(stream, 416, "text/plain", b"", method);
        };
        let Some((start_s, end_s)) = spec.split_once('-') else {
            return write_response(stream, 416, "text/plain", b"", method);
        };
        let Ok(start) = start_s.parse::<usize>() else {
            return write_response(stream, 416, "text/plain", b"", method);
        };
        if start >= total {
            return write_response(stream, 416, "text/plain", b"", method);
        }
        let end = if end_s.is_empty() {
            total - 1
        } else {
            end_s.parse::<usize>().unwrap_or(total - 1).min(total - 1)
        };
        if start > end {
            return write_response(stream, 416, "text/plain", b"", method);
        }
        (206, start, end)
    } else {
        (200, 0, total - 1)
    };
    let body = &stream_bytes[start..=end];
    let mut header = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: {content_type}\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n",
        if status == 206 { "Partial Content" } else { "OK" },
        body.len()
    );
    if status == 206 {
        header.push_str(&format!("Content-Range: bytes {start}-{end}/{total}\r\n"));
    }
    header.push_str("\r\n");
    stream.write_all(header.as_bytes())?;
    if method != "HEAD" {
        let delay_ms = stream_chunk_delay_ms.load(Ordering::Acquire);
        if delay_ms == 0 {
            stream.write_all(body)?;
        } else {
            for chunk in body.chunks(4096) {
                stream.write_all(chunk)?;
                thread::sleep(Duration::from_millis(delay_ms));
            }
        }
    }
    stream.flush()
}

fn open_subsonic_extensions_payload(transcode_offset_supported: bool) -> Value {
    if transcode_offset_supported {
        json!({
            "subsonic-response": {
                "status": "ok",
                "version": "1.16.1",
                "openSubsonic": true,
                "openSubsonicExtensions": [
                    {"name": "transcodeOffset", "versions": [1]}
                ]
            }
        })
    } else {
        json!({
            "subsonic-response": {
                "status": "ok",
                "version": "1.16.1",
                "openSubsonic": true,
                "openSubsonicExtensions": []
            }
        })
    }
}

fn slice_mp3_from_seconds(bytes: &[u8], offset_sec: u32) -> Vec<u8> {
    if offset_sec == 0 {
        return bytes.to_vec();
    }
    let target_ms = u64::from(offset_sec).saturating_mul(1_000);
    let mut pos = if bytes.starts_with(b"ID3") && bytes.len() >= 10 {
        let size = ((bytes[6] as usize) << 21)
            | ((bytes[7] as usize) << 14)
            | ((bytes[8] as usize) << 7)
            | (bytes[9] as usize);
        10 + size
    } else {
        0
    };
    let mut elapsed_ms = 0u64;
    while pos + 4 <= bytes.len() {
        if bytes[pos] != 0xFF || (bytes[pos + 1] & 0xE0) != 0xE0 {
            pos += 1;
            continue;
        }
        let version = (bytes[pos + 1] >> 3) & 0x03;
        let layer = (bytes[pos + 1] >> 1) & 0x03;
        let bitrate_idx = (bytes[pos + 2] >> 4) & 0x0F;
        let sample_rate_idx = (bytes[pos + 2] >> 2) & 0x03;
        let padding = (bytes[pos + 2] >> 1) & 0x01;
        if version != 3 || layer != 1 {
            pos += 1;
            continue;
        }
        let bitrate_kbps = match bitrate_idx {
            1 => 32,
            2 => 40,
            3 => 48,
            4 => 56,
            5 => 64,
            6 => 80,
            7 => 96,
            8 => 112,
            9 => 128,
            10 => 160,
            11 => 192,
            12 => 224,
            13 => 256,
            14 => 320,
            _ => {
                pos += 1;
                continue;
            }
        };
        let sample_rate = match sample_rate_idx {
            0 => 44_100,
            1 => 48_000,
            2 => 32_000,
            _ => {
                pos += 1;
                continue;
            }
        };
        let frame_len = (144 * bitrate_kbps * 1_000 / sample_rate) as usize + padding as usize;
        if frame_len == 0 || pos + frame_len > bytes.len() {
            break;
        }
        if elapsed_ms >= target_ms {
            return bytes[pos..].to_vec();
        }
        elapsed_ms += 1_152 * 1_000 / sample_rate as u64;
        pos += frame_len;
    }
    Vec::new()
}

fn parse_query(query: &str) -> HashMap<String, String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn write_json(stream: &mut TcpStream, response: Value) -> std::io::Result<()> {
    let body = response.to_string();
    write_response(stream, 200, "application/json", body.as_bytes(), "GET")
}

fn write_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
    method: &str,
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        405 => "Method Not Allowed",
        409 => "Conflict",
        416 => "Range Not Satisfiable",
        503 => "Service Unavailable",
        _ => "Error",
    };
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    if method != "HEAD" {
        stream.write_all(body)?;
    }
    stream.flush()
}

fn error_payload(code: u64) -> Value {
    json!({
        "subsonic-response": {
            "status": "failed",
            "version": "1.16.1",
            "error": {"code": code, "message": "fixture failure"}
        }
    })
}

fn artists_payload() -> Value {
    json!({
        "subsonic-response": {
            "status": "ok",
            "version": "1.16.1",
            "openSubsonic": true,
            "artists": {
                "index": [{
                    "name": "F",
                    "artist": [
                        {"id": "ar-1", "name": "Fixture Artist", "albumCount": ALBUM_COUNT},
                        {"id": "ar-2", "name": "Second Artist", "albumCount": 0}
                    ]
                }]
            }
        }
    })
}

fn album_json(number: usize) -> Value {
    let id = format!("al-{number:02}");
    json!({
        "id": id,
        "name": format!("Album {number:02}"),
        "artist": "Fixture Artist",
        "artistId": "ar-1",
        "year": 2024,
        "genre": "Test",
        "songCount": 2,
        "duration": 240,
        "coverArt": id
    })
}

fn album_list_payload(offset: usize, size: usize) -> Value {
    let mut albums = Vec::new();
    if offset < ALBUM_COUNT {
        let end = (offset + size).min(ALBUM_COUNT);
        for number in (offset + 1)..=end {
            albums.push(album_json(number));
        }
    }
    json!({
        "subsonic-response": {
            "status": "ok",
            "version": "1.16.1",
            "openSubsonic": true,
            "albumList2": {"album": albums}
        }
    })
}

fn album_payload(album_id: &str) -> Value {
    let number = album_id
        .strip_prefix("al-")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(1);
    let mut songs = Vec::new();
    let media = original_media(number);
    for track in 1..=2 {
        songs.push(json!({
            "id": format!("tr-{number:02}-{track}"),
            "title": format!("Track {track}"),
            "artist": "Fixture Artist",
            "artistId": "ar-1",
            "album": format!("Album {number:02}"),
            "albumId": album_id,
            "track": track,
            "discNumber": 1,
            "year": 2024,
            "genre": "Test",
            "duration": 120,
            "coverArt": album_id,
            "suffix": media.suffix,
            "bitRate": media.bit_rate_kbps,
            "samplingRate": media.sampling_rate_hz,
            "bitDepth": 16,
            "channelCount": 2,
            "size": media.bytes.len(),
            "replayGain": {
                "trackGain": -3.0,
                "trackPeak": 0.95,
                "albumGain": -2.5,
                "albumPeak": 0.99
            }
        }));
    }
    json!({
        "subsonic-response": {
            "status": "ok",
            "version": "1.16.1",
            "openSubsonic": true,
            "album": {
                "id": album_id,
                "name": format!("Album {number:02}"),
                "artist": "Fixture Artist",
                "artistId": "ar-1",
                "coverArt": album_id,
                "song": songs
            }
        }
    })
}
