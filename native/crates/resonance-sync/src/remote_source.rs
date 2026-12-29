use crate::subsonic::{AuthCredentials, SubsonicClient};
use futures_util::future::{select, Either};
use resonance_audio::ByteSource;
use resonance_domain::{AppResult, SeekCapability, StreamQualityMode};
use std::future::Future;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::runtime::Handle;
use tokio::sync::{watch, OwnedSemaphorePermit, Semaphore};
use url::Url;

const WINDOW_BYTES: usize = 2 * 1024 * 1024; // 2 MB sliding cache keeps mobile RSS tight.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedPlaybackSource {
    LocalDownload { path: String },
    RemoteOriginal { url: Url },
    RemoteTranscode { url: Url, max_bitrate_kbps: u16 },
}

/// Resolves playback for one synced track: completed local download always wins,
/// otherwise original-quality range HTTP by default (or requested MP3 transcode).
pub fn resolve_playback_source(
    local_path: Option<String>,
    client: &SubsonicClient,
    creds: &AuthCredentials,
    track_id: &str,
    quality: StreamQualityMode,
) -> AppResult<ResolvedPlaybackSource> {
    if let Some(path) = local_path.filter(|path| !path.trim().is_empty()) {
        return Ok(ResolvedPlaybackSource::LocalDownload { path });
    }
    let url = client.build_stream_url(creds, track_id, quality, None)?;
    match quality {
        StreamQualityMode::Original => Ok(ResolvedPlaybackSource::RemoteOriginal { url }),
        StreamQualityMode::Mp3Transcode { max_bitrate_kbps } => {
            Ok(ResolvedPlaybackSource::RemoteTranscode {
                url,
                max_bitrate_kbps,
            })
        }
    }
}

/// Cancellation handle for an in-flight range request. A seek cancels the
/// superseded GET and resets the flag before the next window fetch.
pub struct RangeStreamControl {
    cancel_tx: watch::Sender<bool>,
}

impl RangeStreamControl {
    fn new() -> Self {
        let (cancel_tx, _) = watch::channel(false);
        Self { cancel_tx }
    }

    pub fn cancel_current(&self) {
        self.cancel_tx.send_replace(true);
    }

    fn reset(&self) {
        self.cancel_tx.send_replace(false);
    }

    fn subscribe(&self) -> watch::Receiver<bool> {
        self.cancel_tx.subscribe()
    }
}

async fn await_or_cancel<F: Future>(
    future: F,
    cancel: &mut watch::Receiver<bool>,
) -> Option<F::Output> {
    if *cancel.borrow() {
        return None;
    }
    let future = std::pin::pin!(future);
    let changed = std::pin::pin!(cancel.changed());
    match select(future, changed).await {
        Either::Left((value, _)) => Some(value),
        Either::Right((_, _)) => None,
    }
}

/// Range-backed HTTP ByteSource for original-quality remote streams (`Accept-Ranges: bytes`).
/// Uses a bounded 2 MB read-ahead window; seeks outside the window trigger a single Range GET.
pub struct RangeHttpByteSource {
    http: reqwest::Client,
    runtime: Handle,
    url: Url,
    content_len: Option<u64>,
    position: u64,
    buf: Vec<u8>,
    buf_start: u64,
    buf_pos: usize,
    stream_slots: Arc<Semaphore>,
    control: Arc<RangeStreamControl>,
}

impl RangeHttpByteSource {
    pub fn open(
        http: reqwest::Client,
        runtime: Handle,
        url: Url,
        stream_slots: Arc<Semaphore>,
    ) -> io::Result<Self> {
        let head = runtime
            .block_on(http.head(url.clone()).send())
            .map_err(|_| {
                io::Error::new(
                    io::ErrorKind::ConnectionAborted,
                    "stream metadata request failed",
                )
            })?;

        let status = head.status();
        if !status.is_success() {
            return Err(io::Error::new(
                status_error_kind(status.as_u16()),
                format!("stream metadata HTTP {}", status.as_u16()),
            ));
        }

        let content_len = head
            .headers()
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok());

        Ok(Self {
            http,
            runtime,
            url,
            content_len,
            position: 0,
            buf: Vec::with_capacity(256 * 1024),
            buf_start: 0,
            buf_pos: 0,
            stream_slots,
            control: Arc::new(RangeStreamControl::new()),
        })
    }

    pub fn control(&self) -> Arc<RangeStreamControl> {
        Arc::clone(&self.control)
    }

    /// Returns `Ok(false)` when the in-flight request was superseded by a seek.
    fn fetch_window(&mut self, offset: u64) -> io::Result<bool> {
        let end = match self.content_len {
            Some(total) if offset >= total => {
                self.buf.clear();
                self.buf_start = offset;
                self.buf_pos = 0;
                return Ok(true);
            }
            Some(total) => (offset + WINDOW_BYTES as u64 - 1).min(total - 1),
            None => offset + WINDOW_BYTES as u64 - 1,
        };
        let expected_len = (end - offset + 1) as usize;

        let permit = self
            .runtime
            .block_on(self.stream_slots.acquire())
            .map_err(|_| io::Error::new(io::ErrorKind::Interrupted, "stream gate closed"))?;

        let range_hdr = format!("bytes={offset}-{end}");
        let mut cancel = self.control.subscribe();
        let request = self
            .http
            .get(self.url.clone())
            .header("Range", range_hdr)
            .send();
        let Some(send_result) = self.runtime.block_on(await_or_cancel(request, &mut cancel)) else {
            return Ok(false);
        };
        let mut resp = send_result.map_err(|_| {
            io::Error::new(io::ErrorKind::ConnectionAborted, "stream request failed")
        })?;

        let status = resp.status();
        if status.as_u16() == 206 {
            // Range honored; read bounded body below.
        } else if status.as_u16() == 200 && offset == 0 {
            // Small full response is acceptable only if it stays inside the read-ahead bound.
        } else if status.is_success() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "server ignored byte range",
            ));
        } else {
            return Err(io::Error::new(
                status_error_kind(status.as_u16()),
                format!("stream HTTP {}", status.as_u16()),
            ));
        }
        if let Some(len) = resp.content_length() {
            if len as usize > expected_len {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "stream exceeded requested byte range",
                ));
            }
        }

        let mut window = Vec::with_capacity(expected_len.min(256 * 1024));
        loop {
            let Some(chunk_result) = self
                .runtime
                .block_on(await_or_cancel(resp.chunk(), &mut cancel))
            else {
                return Ok(false);
            };
            let chunk = chunk_result.map_err(|_| {
                io::Error::new(io::ErrorKind::ConnectionAborted, "stream body failed")
            })?;
            let Some(chunk) = chunk else { break };
            if window.len() + chunk.len() > expected_len {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "stream exceeded requested byte range",
                ));
            }
            window.extend_from_slice(&chunk);
        }
        drop(permit);

        if window.is_empty() && expected_len > 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "stream returned empty byte range",
            ));
        }
        if window.len() < expected_len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "stream truncated byte range",
            ));
        }

        self.buf = window;
        self.buf_start = offset;
        self.buf_pos = 0;
        Ok(true)
    }
}

fn status_error_kind(status: u16) -> io::ErrorKind {
    match status {
        401 | 403 => io::ErrorKind::PermissionDenied,
        404 => io::ErrorKind::NotFound,
        408 | 504 => io::ErrorKind::TimedOut,
        _ => io::ErrorKind::ConnectionAborted,
    }
}

impl Read for RangeHttpByteSource {
    fn read(&mut self, dst: &mut [u8]) -> io::Result<usize> {
        if self.buf_pos >= self.buf.len() {
            if !self.fetch_window(self.position)? {
                // Superseded by a seek: surface EOF so the decode loop can process SeekMs.
                return Ok(0);
            }
            if self.buf.is_empty() {
                return Ok(0);
            }
        }
        let avail = self.buf.len() - self.buf_pos;
        let n = avail.min(dst.len());
        dst[..n].copy_from_slice(&self.buf[self.buf_pos..self.buf_pos + n]);
        self.buf_pos += n;
        self.position += n as u64;
        Ok(n)
    }
}

impl Seek for RangeHttpByteSource {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let target: i128 = match pos {
            SeekFrom::Start(n) => n as i128,
            SeekFrom::Current(delta) => self.position as i128 + delta as i128,
            SeekFrom::End(delta) => match self.content_len {
                Some(len) => len as i128 + delta as i128,
                None => return Err(io::Error::new(io::ErrorKind::Unsupported, "unknown length")),
            },
        };
        if target < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "negative seek"));
        }
        let t = target as u64;
        self.control.reset();
        let buf_end = self.buf_start + self.buf.len() as u64;
        if t >= self.buf_start && t <= buf_end && !self.buf.is_empty() {
            // Instant cache hit inside sliding window — zero network call.
            self.buf_pos = (t - self.buf_start) as usize;
        } else {
            self.buf.clear();
            self.buf_start = t;
            self.buf_pos = 0;
        }
        self.position = t;
        Ok(t)
    }
}

impl ByteSource for RangeHttpByteSource {
    fn byte_len(&self) -> Option<u64> {
        self.content_len
    }

    fn buffered_frontier_bytes(&self) -> u64 {
        self.buf_start + self.buf.len() as u64
    }

    fn seek_capability(&self) -> SeekCapability {
        SeekCapability::RangeHttp
    }
}

/// Control handle for a live transcode stream: cancels superseded HTTP
/// streams and reports how many compressed bytes have arrived so far.
pub struct TranscodeStreamControl {
    cancel_tx: watch::Sender<bool>,
    buffered_bytes: Arc<AtomicU64>,
    bitrate_kbps: u16,
}

impl TranscodeStreamControl {
    fn new(bitrate_kbps: u16) -> Self {
        let (cancel_tx, _) = watch::channel(false);
        Self {
            cancel_tx,
            buffered_bytes: Arc::new(AtomicU64::new(0)),
            bitrate_kbps,
        }
    }

    pub fn cancel(&self) {
        self.cancel_tx.send_replace(true);
    }

    pub fn buffered_bytes(&self) -> u64 {
        self.buffered_bytes.load(Ordering::Acquire)
    }

    pub fn buffered_ms(&self) -> u64 {
        let kbps = u64::from(self.bitrate_kbps.max(1));
        self.buffered_bytes().saturating_mul(8) / kbps
    }
}

/// Sequential live HTTP ByteSource for transcoded streams (e.g. MP3 bandwidth-saver mode).
/// Keeps a bounded sliding window of unread bytes and supports deterministic seek via
/// range refetch when the server honors `Range`; `timeOffset` restarts remain control-plane.
struct TranscodeRefetch {
    http: reqwest::Client,
    url: Url,
}

pub struct TranscodeHttpByteSource {
    runtime: Handle,
    response: Option<reqwest::Response>,
    /// Unread window; consumed bytes are dropped/compacted to keep RSS bounded.
    bytes: Vec<u8>,
    /// Absolute byte offset at `bytes[0]`.
    buf_start: u64,
    /// Index into `bytes` of the current logical read position.
    start_off: usize,
    /// Absolute logical position (buf_start + start_off).
    position: u64,
    eof: bool,
    control: Arc<TranscodeStreamControl>,
    _permit: Option<OwnedSemaphorePermit>,
    capability: SeekCapability,
    refetch: Option<TranscodeRefetch>,
}

const TRANSCODE_COMPACT_THRESHOLD: usize = 64 * 1024;
/// Hard bound on retained unread transcode bytes (2 MB intent).
pub const TRANSCODE_MAX_UNREAD_BYTES: usize = WINDOW_BYTES;

impl TranscodeHttpByteSource {
    pub fn open(
        http: reqwest::Client,
        runtime: Handle,
        url: Url,
        stream_slots: Arc<Semaphore>,
        supports_time_offset: bool,
        bitrate_kbps: u16,
    ) -> io::Result<Self> {
        let permit = runtime
            .block_on(Arc::clone(&stream_slots).acquire_owned())
            .map_err(|_| io::Error::new(io::ErrorKind::ConnectionAborted, "stream gate closed"))?;
        let response = runtime
            .block_on(http.get(url.clone()).send())
            .map_err(|_| {
                io::Error::new(io::ErrorKind::ConnectionAborted, "stream request failed")
            })?;
        let status = response.status();
        if !status.is_success() {
            return Err(io::Error::new(
                status_error_kind(status.as_u16()),
                format!("stream HTTP {}", status.as_u16()),
            ));
        }
        let capability = if supports_time_offset {
            SeekCapability::TranscodeOffset
        } else {
            SeekCapability::BufferedOnly { max_seekable_ms: 0 }
        };
        Ok(Self {
            runtime,
            response: Some(response),
            bytes: Vec::new(),
            buf_start: 0,
            start_off: 0,
            position: 0,
            eof: false,
            control: Arc::new(TranscodeStreamControl::new(bitrate_kbps)),
            _permit: Some(permit),
            capability,
            refetch: Some(TranscodeRefetch { http, url }),
        })
    }

    pub fn from_initial_chunk(mut bytes: Vec<u8>, supports_time_offset: bool) -> Self {
        // Bound retained memory even when a caller supplies an oversized initial chunk.
        if bytes.len() > TRANSCODE_MAX_UNREAD_BYTES {
            bytes.truncate(TRANSCODE_MAX_UNREAD_BYTES);
        }
        let capability = if supports_time_offset {
            SeekCapability::TranscodeOffset
        } else {
            SeekCapability::BufferedOnly { max_seekable_ms: 0 }
        };
        let control = Arc::new(TranscodeStreamControl::new(128));
        control
            .buffered_bytes
            .store(bytes.len() as u64, Ordering::Release);
        Self {
            runtime: Handle::current(),
            response: None,
            bytes,
            buf_start: 0,
            start_off: 0,
            position: 0,
            eof: true,
            control,
            _permit: None,
            capability,
            refetch: None,
        }
    }

    pub fn control(&self) -> Arc<TranscodeStreamControl> {
        Arc::clone(&self.control)
    }

    /// Unread bytes currently retained in the bounded sliding window.
    pub fn buffered_unread_bytes(&self) -> usize {
        self.bytes.len().saturating_sub(self.start_off)
    }

    fn compact_consumed(&mut self) {
        if self.start_off == 0 {
            return;
        }
        if self.start_off >= TRANSCODE_COMPACT_THRESHOLD || self.start_off == self.bytes.len() {
            self.bytes.copy_within(self.start_off.., 0);
            self.bytes.truncate(self.bytes.len() - self.start_off);
            self.buf_start = self.position;
            self.start_off = 0;
        }
    }

    fn publish_buffered(&self) {
        // Report absolute stream frontier (compressed bytes received from start), not the
        // retained unread window, so seek clamping matches decoder timeline semantics.
        self.control.buffered_bytes.store(
            self.buf_start.saturating_add(self.bytes.len() as u64),
            Ordering::Release,
        );
    }

    fn refetch_at(&mut self, target: u64) -> io::Result<()> {
        let (http, url) = {
            let Some(refetch) = self.refetch.as_ref() else {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "transcode seek outside buffered window has no network source",
                ));
            };
            (refetch.http.clone(), refetch.url.clone())
        };
        self.response = None;
        self.control.cancel_tx.send_replace(false);
        let mut request = http.get(url);
        if target > 0 {
            request = request.header("Range", format!("bytes={target}-"));
        }
        let response = self.runtime.block_on(request.send()).map_err(|_| {
            io::Error::new(io::ErrorKind::ConnectionAborted, "stream request failed")
        })?;
        let status = response.status();
        if target > 0 {
            if status.as_u16() != 206 {
                if status.is_success() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "server ignored byte range",
                    ));
                }
                return Err(io::Error::new(
                    status_error_kind(status.as_u16()),
                    format!("stream HTTP {}", status.as_u16()),
                ));
            }
            let start = response
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.strip_prefix("bytes "))
                .and_then(|v| v.split_once('-'))
                .and_then(|(start, _)| start.parse::<u64>().ok());
            if start != Some(target) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "server returned an unexpected byte range",
                ));
            }
        } else if !status.is_success() {
            return Err(io::Error::new(
                status_error_kind(status.as_u16()),
                format!("stream HTTP {}", status.as_u16()),
            ));
        }
        self.bytes.clear();
        self.buf_start = target;
        self.start_off = 0;
        self.position = target;
        self.eof = false;
        self.response = Some(response);
        self.publish_buffered();
        Ok(())
    }
}

impl Read for TranscodeHttpByteSource {
    fn read(&mut self, dst: &mut [u8]) -> io::Result<usize> {
        if dst.is_empty() {
            return Ok(0);
        }
        self.compact_consumed();
        let mut cancel = self.control.cancel_tx.subscribe();
        loop {
            let available = self.bytes.len().saturating_sub(self.start_off);
            if available > 0 {
                let n = available.min(dst.len());
                dst[..n].copy_from_slice(&self.bytes[self.start_off..self.start_off + n]);
                self.start_off += n;
                self.position += n as u64;
                self.compact_consumed();
                self.publish_buffered();
                return Ok(n);
            }
            if self.eof {
                return Ok(0);
            }
            if *cancel.borrow() {
                return Err(io::Error::new(
                    io::ErrorKind::ConnectionAborted,
                    "stream cancelled",
                ));
            }
            let Some(response) = self.response.as_mut() else {
                self.eof = true;
                return Ok(0);
            };
            let Some(chunk_result) = self
                .runtime
                .block_on(await_or_cancel(response.chunk(), &mut cancel))
            else {
                if *cancel.borrow() {
                    return Err(io::Error::new(
                        io::ErrorKind::ConnectionAborted,
                        "stream cancelled",
                    ));
                }
                self.control.cancel_tx.send_replace(false);
                continue;
            };
            let chunk = chunk_result.map_err(|_| {
                io::Error::new(io::ErrorKind::ConnectionAborted, "stream body failed")
            })?;
            let Some(chunk) = chunk else {
                self.eof = true;
                return Ok(0);
            };
            if chunk.is_empty() {
                continue;
            }
            if self.buffered_unread_bytes() + chunk.len() > TRANSCODE_MAX_UNREAD_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "transcode stream chunk exceeds bounded unread window",
                ));
            }
            self.bytes.extend_from_slice(&chunk);
            self.publish_buffered();
            // Deliver from bounded buffer; chunk-sized overrun (if any) is drained first next read.
        }
    }
}

impl Seek for TranscodeHttpByteSource {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let target: i128 = match pos {
            SeekFrom::Start(n) => n as i128,
            SeekFrom::Current(delta) => self.position as i128 + delta as i128,
            SeekFrom::End(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "transcode stream length is unknown",
                ));
            }
        };
        if target < 0 || target > u64::MAX as i128 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "negative seek"));
        }
        let target = target as u64;
        let end = self.buf_start + self.bytes.len() as u64;
        if target >= self.buf_start && target <= end {
            self.start_off = (target - self.buf_start) as usize;
            self.position = target;
            self.compact_consumed();
            self.publish_buffered();
            return Ok(target);
        }
        self.refetch_at(target)?;
        self.publish_buffered();
        Ok(target)
    }
}

impl ByteSource for TranscodeHttpByteSource {
    fn byte_len(&self) -> Option<u64> {
        None
    }

    fn buffered_frontier_bytes(&self) -> u64 {
        self.buf_start + self.bytes.len() as u64
    }

    fn seek_capability(&self) -> SeekCapability {
        self.capability
    }
}
