#![allow(dead_code)]

use md5::{Digest, Md5};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub const USERNAME: &str = "fixture-user";
pub const PASSWORD: &str = "fixture password";
pub const SALT: &str = "fixture-salt";
pub const ALBUM_COUNT: usize = 30;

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

pub struct FixtureServer {
    pub base_url: String,
    pub request_log: Arc<Mutex<Vec<String>>>,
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
        let log_for_thread = Arc::clone(&request_log);
        let shutdown_for_thread = Arc::clone(&shutdown);
        let handle = thread::spawn(move || {
            while !shutdown_for_thread.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = handle_connection(stream, &log_for_thread);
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
            shutdown,
            handle: Some(handle),
        }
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

fn handle_connection(
    mut stream: TcpStream,
    request_log: &Arc<Mutex<Vec<String>>>,
) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line)?;
        if read == 0 || line == "\r\n" || line == "\n" {
            break;
        }
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    if method != "GET" {
        return write_response(&mut stream, 405, "application/json", b"{}");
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

    match path {
        "/rest/ping" => write_json(
            &mut stream,
            json!({"subsonic-response": {"status": "ok", "version": "1.16.1", "openSubsonic": true}}),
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
            write_response(&mut stream, 200, "image/png", &png)
        }
        _ => write_json(&mut stream, error_payload(0)),
    }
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
    write_response(stream, 200, "application/json", body.as_bytes())
}

fn write_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status} OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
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
            "suffix": "flac",
            "bitRate": 900,
            "samplingRate": 44100,
            "bitDepth": 16,
            "channelCount": 2,
            "size": 1024,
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
