use resonance_domain::{AppError, AppResult, AudioCodec, ErrorCode, SeekCapability};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct SourceDescriptor {
    pub track_id: String,
    pub codec: AudioCodec,
    pub duration_ms: u64,
    pub sample_rate_hz: u32,
    pub channels: u16,
    pub seek_capability: SeekCapability,
    pub is_local: bool,
}

/// Abstract byte reader injected by `resonance-sync` (for range-HTTP/transcode)
/// or opened directly from disk (for offline files).
pub trait ByteSource: Read + Seek + Send + Sync + 'static {
    fn byte_len(&self) -> Option<u64>;
    fn buffered_frontier_bytes(&self) -> u64;
    fn seek_capability(&self) -> SeekCapability;
}

pub struct LocalFileSource {
    file: File,
    len: u64,
}

impl LocalFileSource {
    pub fn open(path: &Path) -> AppResult<Self> {
        let file = File::open(path)
            .map_err(|e| AppError::new(ErrorCode::Storage, format!("open failed: {e}"), false))?;
        let len = file
            .metadata()
            .map_err(|e| AppError::new(ErrorCode::Storage, format!("stat failed: {e}"), false))?
            .len();
        Ok(Self { file, len })
    }
}

impl Read for LocalFileSource {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.file.read(buf)
    }
}

impl Seek for LocalFileSource {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.file.seek(pos)
    }
}

impl ByteSource for LocalFileSource {
    fn byte_len(&self) -> Option<u64> {
        Some(self.len)
    }

    fn buffered_frontier_bytes(&self) -> u64 {
        self.len
    }

    fn seek_capability(&self) -> SeekCapability {
        SeekCapability::ExactLocal
    }
}
