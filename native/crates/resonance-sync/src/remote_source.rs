use crate::subsonic::{AuthCredentials, SubsonicClient};
use resonance_audio::ByteSource;
use resonance_domain::{AppResult, SeekCapability, StreamQualityMode};
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::Arc;
use tokio::runtime::Handle;
use url::Url;

const WINDOW_BYTES: usize = 2 * 1024 * 1024; // 2 MB sliding cache keeps mobile RSS tight.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedPlaybackSource {
    LocalDownload {
        path: String,
    },
    RemoteOriginal {
        url: Url,
    },
    RemoteTranscode {
        url: Url,
        max_bitrate_kbps: u16,
    },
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
    stream_slots: Arc<tokio::sync::Semaphore>,
}

impl RangeHttpByteSource {
    pub fn open(
        http: reqwest::Client,
        runtime: Handle,
        url: Url,
        stream_slots: Arc<tokio::sync::Semaphore>,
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
        })
    }

    fn fetch_window(&mut self, offset: u64) -> io::Result<()> {
        let end = match self.content_len {
            Some(total) if offset >= total => {
                self.buf.clear();
                self.buf_start = offset;
                self.buf_pos = 0;
                return Ok(());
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
        let mut resp = self
            .runtime
            .block_on(self.http.get(self.url.clone()).header("Range", range_hdr).send())
            .map_err(|_| {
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
            let chunk = self
                .runtime
                .block_on(resp.chunk())
                .map_err(|_| io::Error::new(io::ErrorKind::ConnectionAborted, "stream body failed"))?;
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
        Ok(())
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
            self.fetch_window(self.position)?;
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

/// Sequential HTTP ByteSource for transcoded streams (e.g. MP3 bandwidth-saver mode).
/// When the server supports `timeOffset`, seeking is executed at the control plane by
/// cancelling this stream and opening a fresh one at `?timeOffset=<sec>`.
pub struct TranscodeHttpByteSource {
    bytes: Vec<u8>,
    pos: usize,
    capability: SeekCapability,
}

impl TranscodeHttpByteSource {
    pub fn from_initial_chunk(bytes: Vec<u8>, supports_time_offset: bool) -> Self {
        let capability = if supports_time_offset {
            SeekCapability::TranscodeOffset
        } else {
            SeekCapability::BufferedOnly { max_seekable_ms: 0 }
        };
        Self {
            bytes,
            pos: 0,
            capability,
        }
    }
}

impl Read for TranscodeHttpByteSource {
    fn read(&mut self, dst: &mut [u8]) -> io::Result<usize> {
        let avail = self.bytes.len().saturating_sub(self.pos);
        let n = avail.min(dst.len());
        dst[..n].copy_from_slice(&self.bytes[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

impl Seek for TranscodeHttpByteSource {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let target: i128 = match pos {
            SeekFrom::Start(n) => n as i128,
            SeekFrom::Current(delta) => self.pos as i128 + delta as i128,
            SeekFrom::End(delta) => self.bytes.len() as i128 + delta as i128,
        };
        if target < 0 || target as usize > self.bytes.len() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "transcode seek outside buffered window — use timeOffset restart",
            ));
        }
        self.pos = target as usize;
        Ok(self.pos as u64)
    }
}

impl ByteSource for TranscodeHttpByteSource {
    fn byte_len(&self) -> Option<u64> {
        None
    }

    fn buffered_frontier_bytes(&self) -> u64 {
        self.bytes.len() as u64
    }

    fn seek_capability(&self) -> SeekCapability {
        self.capability
    }
}
