//! Sourcing: bytes from the network, samples in flight (ADR-0005).
//!
//! The decoder in [`super::decode`] reads through a [`symphonia`] `MediaSource`,
//! which is just `Read + Seek + Send + Sync`. This module supplies one that does
//! **not** need the whole file first: it asks a [`RangeFetcher`] for aligned
//! blocks and keeps the last few, so opening a 60 MB FLAC costs one block rather
//! than 60 MB, and the decoder's own seeks turn into HTTP range requests.
//!
//! Why the indirection. The fetcher is a trait rather than a `reqwest::Client`
//! call for two reasons that matter here: **the audio core stays testable without
//! a network** (the tests drive a `MemoryFetcher` and prove a tone decoded
//! through 4 KB range requests is byte-identical to the file path), and the real
//! fetcher must be the app's existing hardened client — `stream_protocol` mints
//! the authenticated URL and blocks cross-host redirects — rather than a second,
//! weaker HTTP path. Wiring that fetcher up needs the app's auth and runtime, so
//! it belongs with the controller (19f); what lands here is the byte layer it
//! will plug into, proven on its own.
//!
//! ## The ring buffer, and an honest compromise
//!
//! [`RingBuffer`] is the hand-off between a decode thread and the device
//! callback: producer pushes decoded frames, consumer drains them. The textbook
//! answer is a lock-free SPSC ring, but this crate **forbids `unsafe`**
//! (`[lints.rust] unsafe_code = "forbid"`), and hand-rolled lock-free code
//! without it is not possible. The options were therefore: add a `ringbuf`
//! dependency, or guard a plain ring with a mutex and give the callback a
//! `try_`-prefixed API that never blocks. The second is what is here: a mutex is
//! held only for the duration of a `memcpy`, the callback uses
//! [`RingBuffer::try_read`] and renders silence for whatever it could not get,
//! and the compromise is written down instead of hidden. Replacing it with a
//! real SPSC ring (or the `ringbuf` crate) is a ticketed improvement, not a
//! silent one.
//!
//! ## What is not here yet, and why
//!
//! Two pieces ADR-0005 lists against `source` land with the controller in 19f,
//! because both need something this module does not have:
//!
//! - **The `reqwest` implementation of [`RangeFetcher`].** It must mint its URL
//!   through the app's existing auth path and reuse `stream_protocol`'s hardened
//!   client (timeout, cross-host redirect blocking), and it must run on a thread
//!   that is allowed to block — all of which belong to whoever owns the tokio
//!   runtime and the credentials, not to a pure byte layer.
//! - **Prefetch of the next track.** Deciding what to prefetch *is* the gapless
//!   rule (consecutive album track? user skip? end of queue?), so it belongs next
//!   to the rule in [`super::dsp`], with a second decoder, not here.
//!
//! What this slice had to prove it proves with a memory fetcher and no network:
//! ranges are aligned and bounded, the cache is bounded, a truncated response is
//! an error and not an early end, and a tone read through 4 KB blocks decodes
//! byte-identically to the same tone read from a file.

use std::collections::VecDeque;
use std::fmt;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::Mutex;

use symphonia::core::io::MediaSource;

/// Block size for range requests. 64 KB is the same order as the buffers a
/// server and a TCP window are happy with: big enough that a sequential read
/// over an album track is a handful of requests, small enough that starting
/// playback does not wait for a megabyte.
pub const DEFAULT_BLOCK_BYTES: u64 = 64 * 1024;

/// How many blocks the cache holds. Eight keeps the decoder's common pattern
/// (read forward, occasionally re-read the header at the start) inside the cache
/// while bounding memory at `blocks × block_bytes` — 512 KB by default.
pub const DEFAULT_CACHE_BLOCKS: usize = 8;

/// Why sourcing failed.
///
/// Like [`super::decode::DecodeError`], deliberately not the app's `AppError`:
/// the audio core reports three things the engine acts on differently, and none
/// of them is "show the user a toast".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceError {
    /// The transport failed — connection refused, timeout, HTTP status.
    Transport(String),
    /// The server answered with its own error document instead of the track.
    ///
    /// Distinct from [`SourceError::Transport`]: the request succeeded and bytes
    /// arrived, but they are the server *talking about* the track rather than the
    /// track. It has to be classified before the decoder sees a byte, because
    /// symphonia cannot tell the difference — its probe swallows a failed read and
    /// any unrecognised bytes into the same `no suitable format reader found`
    /// error, which reads as a codec problem (ticket 60).
    Server {
        /// The HTTP status the server answered with.
        status: u16,
        /// The server's own message, when it published one.
        message: String,
    },
    /// The server returned fewer bytes than it promised for a range.
    ShortRead {
        /// Byte offset that was requested.
        start: u64,
        /// Bytes asked for.
        wanted: usize,
        /// Bytes actually received.
        got: usize,
    },
}

impl fmt::Display for SourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SourceError::Transport(msg) => write!(f, "audio fetch failed: {msg}"),
            SourceError::Server { status, message } => {
                write!(
                    f,
                    "the server answered HTTP {status} without audio: {message}"
                )
            }
            SourceError::ShortRead { start, wanted, got } => write!(
                f,
                "audio fetch returned {got} of {wanted} bytes at offset {start}"
            ),
        }
    }
}

impl std::error::Error for SourceError {}

impl From<SourceError> for io::Error {
    fn from(err: SourceError) -> Self {
        // Everything a fetcher can say is an I/O condition from the decoder's
        // point of view. `UnexpectedEof` is reserved for a genuine end of data —
        // a truncated response must not masquerade as a finished track.
        io::Error::other(err.to_string())
    }
}

/// Supplies byte ranges. Implemented by the app's HTTP client in production and
/// by an in-memory buffer in tests.
pub trait RangeFetcher: Send + Sync {
    /// Total length in bytes, if the transport knows it. `None` means "read until
    /// a short block" — an HTTP response without `Content-Length`.
    fn byte_len(&self) -> Option<u64>;

    /// Read `len` bytes starting at `start`.
    ///
    /// Implementations return **fewer bytes than asked only at the end of the
    /// data**, and never more than asked; anything else is
    /// [`SourceError::ShortRead`]. A range that starts at or past the end returns
    /// an empty vector.
    fn read_range(&self, start: u64, len: usize) -> Result<Vec<u8>, SourceError>;

    /// Resolve whatever the transport must know before the decoder reads a byte.
    ///
    /// An in-memory source already knows what it has and needs nothing. An HTTP
    /// one has to make its first request *here*, so that a response which is not
    /// the track — a server's error document — is reported as
    /// [`SourceError::Server`] instead of being handed to symphonia, whose probe
    /// turns both unsupported bytes and a failed read into the same
    /// `no suitable format reader found` error (ticket 60). Called from
    /// `Pipeline::open`, once per track; the default is "nothing to resolve" so
    /// only the fetchers that need it implement it.
    fn preflight(&self) -> Result<(), SourceError> {
        Ok(())
    }
}

/// A `MediaSource` over a [`RangeFetcher`], with an aligned block cache.
///
/// Reads are served from the cache when the block is present and fetched
/// otherwise, so the sequential read pattern of a decoder becomes one request
/// per block and a seek costs one request, not a re-download.
pub struct BlockSource<F: RangeFetcher> {
    fetcher: F,
    len: Option<u64>,
    block_bytes: u64,
    cache: Mutex<BlockCache>,
    position: u64,
}

struct BlockCache {
    /// Most recently used first. Small enough that a `Vec` beats a map here, and
    /// it keeps eviction obvious: pop the back.
    blocks: VecDeque<(u64, Vec<u8>)>,
    capacity: usize,
}

impl BlockCache {
    fn new(capacity: usize) -> Self {
        Self {
            blocks: VecDeque::new(),
            capacity: capacity.max(1),
        }
    }

    fn get(&mut self, index: u64) -> Option<&[u8]> {
        let position = self.blocks.iter().position(|(i, _)| *i == index)?;
        let hit = self.blocks.remove(position)?;
        self.blocks.push_front(hit);
        self.blocks.front().map(|(_, data)| data.as_slice())
    }

    fn insert(&mut self, index: u64, data: Vec<u8>) {
        self.blocks.push_front((index, data));
        while self.blocks.len() > self.capacity {
            self.blocks.pop_back();
        }
    }
}

impl<F: RangeFetcher> BlockSource<F> {
    /// Wrap a fetcher with the default block size and cache depth.
    pub fn new(fetcher: F) -> Self {
        Self::with_block_bytes(fetcher, DEFAULT_BLOCK_BYTES, DEFAULT_CACHE_BLOCKS)
    }

    /// Wrap a fetcher with explicit block size and cache depth.
    ///
    /// The tests use a block size far below the default so that a five-second
    /// fixture exercises many requests instead of one.
    pub fn with_block_bytes(fetcher: F, block_bytes: u64, cache_blocks: usize) -> Self {
        let len = fetcher.byte_len();
        Self {
            fetcher,
            len,
            block_bytes: block_bytes.max(1),
            cache: Mutex::new(BlockCache::new(cache_blocks)),
            position: 0,
        }
    }

    /// Current byte position.
    pub fn position(&self) -> u64 {
        self.position
    }

    /// Bytes fetched that were not already cached. Tests assert this to prove the
    /// cache does its job; it is also the number worth surfacing if we ever log
    /// playback network cost.
    pub fn cache_len(&self) -> usize {
        self.cache
            .lock()
            .map(|cache| cache.blocks.len())
            .unwrap_or_default()
    }

    /// Run `f` with the block containing `index`, fetching it if the cache does
    /// not already hold it.
    ///
    /// The fetch happens **outside** the cache lock: a network call must not
    /// serialise other readers, and the worst case of two readers racing for the
    /// same block is fetching it twice.
    fn with_block<R>(&self, index: u64, f: impl FnOnce(&[u8]) -> R) -> io::Result<R> {
        let mut cache = self
            .cache
            .lock()
            .map_err(|_| io::Error::other("audio block cache poisoned"))?;

        if let Some(data) = cache.get(index) {
            return Ok(f(data));
        }

        let start = index * self.block_bytes;
        let wanted = match self.len {
            Some(len) => len.saturating_sub(start).min(self.block_bytes) as usize,
            None => self.block_bytes as usize,
        };
        if wanted == 0 {
            return Ok(f(&[]));
        }

        drop(cache);
        let data = self.fetcher.read_range(start, wanted)?;

        // A short block is legitimate only at the end of the data. Anything else
        // is a truncated response, and reporting it as EOF would silently cut a
        // track short — the failure mode this check exists to prevent.
        let at_end = data.is_empty()
            || match self.len {
                Some(len) => start + data.len() as u64 >= len,
                None => data.len() < wanted,
            };
        if !at_end && data.len() < wanted {
            return Err(SourceError::ShortRead {
                start,
                wanted,
                got: data.len(),
            }
            .into());
        }

        let mut cache = self
            .cache
            .lock()
            .map_err(|_| io::Error::other("audio block cache poisoned"))?;
        cache.insert(index, data);
        let data = cache.get(index).unwrap_or(&[]);
        Ok(f(data))
    }
}

impl<F: RangeFetcher> Read for BlockSource<F> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }

        // Fill the caller's buffer the way a file does, crossing as many blocks
        // as it takes. A partial read per block would push the loop onto every
        // caller, and symphonia's packet reader asks for whole packets.
        let mut filled = 0usize;
        while filled < buf.len() {
            if let Some(len) = self.len {
                if self.position >= len {
                    break;
                }
            }

            let index = self.position / self.block_bytes;
            let offset = (self.position % self.block_bytes) as usize;
            let copied = self.with_block(index, |block| {
                if offset >= block.len() {
                    return 0;
                }
                let take = (block.len() - offset).min(buf.len() - filled);
                buf[filled..filled + take].copy_from_slice(&block[offset..offset + take]);
                take
            })?;

            if copied == 0 {
                // The end of the data, however it was declared.
                break;
            }
            self.position += copied as u64;
            filled += copied;
        }

        Ok(filled)
    }
}

impl<F: RangeFetcher> Seek for BlockSource<F> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let target = match pos {
            SeekFrom::Start(offset) => Some(offset as i128),
            SeekFrom::End(offset) => self.len.map(|len| len as i128 + offset as i128),
            SeekFrom::Current(offset) => Some(self.position as i128 + offset as i128),
        }
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "cannot seek relative to the end of a stream of unknown length",
            )
        })?;

        if target < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "cannot seek before the start of the stream",
            ));
        }

        // Seeking past the end is allowed and reads as EOF, exactly like a file.
        self.position = target as u64;
        Ok(self.position)
    }
}

impl<F: RangeFetcher> MediaSource for BlockSource<F> {
    fn is_seekable(&self) -> bool {
        // Always: a range request can reach any offset, and `byte_len` may be
        // unknown without that making seeks impossible.
        true
    }

    fn byte_len(&self) -> Option<u64> {
        self.len
    }
}

/// A [`RangeFetcher`] over a byte slice, with every request recorded.
///
/// Public because it is the honest way to test anything above this layer without
/// a network, and because a byte slice is also what a **downloaded** track has —
/// playing from the download cache should not have to pretend to be HTTP.
pub struct MemoryFetcher {
    bytes: Vec<u8>,
    /// `None` models an HTTP response with no `Content-Length`.
    len: Option<u64>,
    requests: Mutex<Vec<(u64, usize)>>,
}

impl MemoryFetcher {
    /// A fetcher whose length is known.
    pub fn new(bytes: Vec<u8>) -> Self {
        let len = bytes.len() as u64;
        Self {
            bytes,
            len: Some(len),
            requests: Mutex::new(Vec::new()),
        }
    }

    /// A fetcher that does not advertise a length, like a chunked response.
    pub fn without_length(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            len: None,
            requests: Mutex::new(Vec::new()),
        }
    }

    /// Every `(start, len)` this fetcher has been asked for, in order.
    pub fn requests(&self) -> Vec<(u64, usize)> {
        self.requests
            .lock()
            .map(|requests| requests.clone())
            .unwrap_or_default()
    }

    /// How many requests have been served.
    pub fn request_count(&self) -> usize {
        self.requests.lock().map(|r| r.len()).unwrap_or_default()
    }
}

impl RangeFetcher for MemoryFetcher {
    fn byte_len(&self) -> Option<u64> {
        self.len
    }

    fn read_range(&self, start: u64, len: usize) -> Result<Vec<u8>, SourceError> {
        self.requests
            .lock()
            .map_err(|_| SourceError::Transport("request log poisoned".to_string()))?
            .push((start, len));

        let start = start as usize;
        if start >= self.bytes.len() {
            return Ok(Vec::new());
        }
        let end = (start + len).min(self.bytes.len());
        Ok(self.bytes[start..end].to_vec())
    }
}

/// A bounded FIFO of `f32` samples shared between a decode thread and the device
/// callback.
///
/// One sample per slot (not per frame): the ring does not know what a channel is,
/// and interleaving is the caller's business.
pub struct RingBuffer {
    inner: Mutex<Ring>,
}

struct Ring {
    slots: Vec<f32>,
    /// Index of the next sample to read.
    head: usize,
    /// Number of samples currently held.
    len: usize,
}

impl RingBuffer {
    /// Create a ring holding `capacity` samples.
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            inner: Mutex::new(Ring {
                slots: vec![0.0; capacity],
                head: 0,
                len: 0,
            }),
        }
    }

    /// Total capacity in samples.
    pub fn capacity(&self) -> usize {
        self.inner.lock().map(|ring| ring.slots.len()).unwrap_or(0)
    }

    /// Samples currently readable.
    pub fn available(&self) -> usize {
        self.inner.lock().map(|ring| ring.len).unwrap_or(0)
    }

    /// Samples that can be written before the ring is full.
    pub fn free(&self) -> usize {
        self.inner
            .lock()
            .map(|ring| ring.slots.len() - ring.len)
            .unwrap_or(0)
    }

    /// Push samples, returning how many were written.
    ///
    /// Partial by design: a producer that fills the ring should block until the
    /// consumer drains it, and reporting the short write is what lets the caller
    /// decide that (rather than silently dropping audio).
    pub fn write(&self, samples: &[f32]) -> usize {
        match self.inner.lock() {
            Ok(mut ring) => ring.write(samples),
            Err(_) => 0,
        }
    }

    /// Drain up to `out.len()` samples, returning how many were read.
    pub fn read(&self, out: &mut [f32]) -> usize {
        match self.inner.lock() {
            Ok(mut ring) => ring.read(out),
            Err(_) => 0,
        }
    }

    /// Non-blocking drain for the audio callback: `None` means the lock was held
    /// and the callback should render silence rather than wait for it.
    pub fn try_read(&self, out: &mut [f32]) -> Option<usize> {
        match self.inner.try_lock() {
            Ok(mut ring) => Some(ring.read(out)),
            Err(std::sync::TryLockError::WouldBlock) => None,
            Err(std::sync::TryLockError::Poisoned(_)) => Some(0),
        }
    }

    /// Drop everything buffered — a seek or a track change must not play stale
    /// samples.
    pub fn clear(&self) {
        if let Ok(mut ring) = self.inner.lock() {
            ring.head = 0;
            ring.len = 0;
        }
    }
}

impl Ring {
    fn write(&mut self, samples: &[f32]) -> usize {
        let capacity = self.slots.len();
        let take = samples.len().min(capacity - self.len);
        for (index, sample) in samples[..take].iter().enumerate() {
            let slot = (self.head + self.len + index) % capacity;
            self.slots[slot] = *sample;
        }
        self.len += take;
        take
    }

    fn read(&mut self, out: &mut [f32]) -> usize {
        let capacity = self.slots.len();
        let take = out.len().min(self.len);
        for (index, slot) in out[..take].iter_mut().enumerate() {
            *slot = self.slots[(self.head + index) % capacity];
        }
        self.head = (self.head + take) % capacity;
        self.len -= take;
        take
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::audio::decode::TrackDecoder;

    /// A fetch that fails, to prove the transport path is an error and not a panic.
    struct FailingFetcher;

    impl RangeFetcher for FailingFetcher {
        fn byte_len(&self) -> Option<u64> {
            None
        }

        fn read_range(&self, _start: u64, _len: usize) -> Result<Vec<u8>, SourceError> {
            Err(SourceError::Transport("connection refused".to_string()))
        }
    }

    /// A fetcher that lies: it advertises a length but returns a short block in
    /// the middle of the data.
    struct TruncatingFetcher {
        bytes: Vec<u8>,
    }

    impl RangeFetcher for TruncatingFetcher {
        fn byte_len(&self) -> Option<u64> {
            Some(self.bytes.len() as u64)
        }

        fn read_range(&self, start: u64, len: usize) -> Result<Vec<u8>, SourceError> {
            let start = start as usize;
            if start >= self.bytes.len() {
                return Ok(Vec::new());
            }
            // Always return half of what was asked for, and never reach the end.
            let end = (start + len / 2 + 1).min(self.bytes.len() - 1);
            Ok(self.bytes[start..end].to_vec())
        }
    }

    fn fixture(name: &str) -> String {
        format!("{}/tests/fixtures/audio/{name}", env!("CARGO_MANIFEST_DIR"))
    }

    fn fixture_bytes(name: &str) -> Vec<u8> {
        std::fs::read(fixture(name)).unwrap_or_else(|err| panic!("read {name}: {err}"))
    }

    /// Decode a fixture out of an in-memory byte slice, through `BlockSource`.
    fn decode_through_blocks(name: &str, block_bytes: u64) -> Vec<f32> {
        let source =
            BlockSource::with_block_bytes(MemoryFetcher::new(fixture_bytes(name)), block_bytes, 8);
        let mut decoder = TrackDecoder::open(Box::new(source), Some("flac")).unwrap();
        let channels = decoder.channels().max(1);
        let mut out = vec![0.0f32; 1024 * channels];
        let mut samples = Vec::new();
        loop {
            let frames = decoder.decode_into(&mut out).unwrap();
            if frames == 0 {
                break;
            }
            samples.extend_from_slice(&out[..frames * channels]);
        }
        samples
    }

    // -----------------------------------------------------------------------
    // The byte layer: ranges, caching, EOF
    // -----------------------------------------------------------------------

    #[test]
    fn reading_advances_and_splits_into_aligned_blocks() {
        // One `read` larger than a block crosses block boundaries, and each block
        // it needed was fetched once, aligned, at no more than the block size.
        let bytes: Vec<u8> = (0..10_000u32).map(|i| (i % 251) as u8).collect();
        let fetcher = MemoryFetcher::new(bytes.clone());
        let mut source = BlockSource::with_block_bytes(fetcher, 1024, 8);

        let mut out = vec![0u8; 3000];
        assert_eq!(source.read(&mut out).unwrap(), 3000);
        assert_eq!(out, bytes[..3000]);
        assert_eq!(source.position(), 3000);

        let requests = source.fetcher.requests();
        assert_eq!(
            requests.len(),
            3,
            "3000 bytes spans blocks 0–2, one request each: {requests:?}"
        );
        for (block, (start, len)) in requests.iter().enumerate() {
            assert_eq!(*start, block as u64 * 1024, "unaligned request");
            assert_eq!(*len, 1024, "a mid-file block is always the full size");
        }
    }

    #[test]
    fn every_request_is_aligned_and_bounded_by_the_block_size() {
        let bytes: Vec<u8> = (0..10_000u32).map(|i| (i % 251) as u8).collect();
        let fetcher = MemoryFetcher::new(bytes);
        let mut source = BlockSource::with_block_bytes(fetcher, 1024, 8);

        let mut out = vec![0u8; 10_000];
        assert_eq!(source.read(&mut out).unwrap(), 10_000);

        let inner = &source.fetcher;
        let requests = inner.requests();
        assert_eq!(requests.len(), 10, "one request per block: {requests:?}");
        for (start, len) in requests {
            assert_eq!(start % 1024, 0, "unaligned request at {start}");
            assert!(len <= 1024, "oversized request: {len} bytes");
        }
    }

    #[test]
    fn a_repeated_read_is_served_from_the_cache() {
        let bytes: Vec<u8> = (0..8_000u32).map(|i| (i % 251) as u8).collect();
        let fetcher = MemoryFetcher::new(bytes);
        let mut source = BlockSource::with_block_bytes(fetcher, 1024, 8);

        let mut out = vec![0u8; 8_000];
        source.read_exact(&mut out).unwrap();
        let after_first_pass = source.fetcher.request_count();

        // Re-read the same 8 KB: the cache holds all of it, so no new requests.
        source.seek(SeekFrom::Start(0)).unwrap();
        let mut again = vec![0u8; 8_000];
        source.read_exact(&mut again).unwrap();

        assert_eq!(again, out);
        assert_eq!(
            source.fetcher.request_count(),
            after_first_pass,
            "a cached block must not be re-requested"
        );
    }

    #[test]
    fn the_cache_is_bounded() {
        let bytes: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
        let fetcher = MemoryFetcher::new(bytes);
        let mut source = BlockSource::with_block_bytes(fetcher, 1024, 4);

        let mut out = vec![0u8; 100_000];
        source.read_exact(&mut out).unwrap();

        assert_eq!(source.cache_len(), 4, "the cache must not grow unbounded");
    }

    #[test]
    fn seeking_reads_the_bytes_at_the_requested_offset() {
        let bytes: Vec<u8> = (0..50_000u32).map(|i| (i % 251) as u8).collect();
        let fetcher = MemoryFetcher::new(bytes.clone());
        let mut source = BlockSource::with_block_bytes(fetcher, 4096, 4);

        let mut out = vec![0u8; 512];

        // Forwards, backwards, and from the end — the decoder does all three.
        for target in [10_000u64, 4_096, 49_500, 0, 33_333] {
            assert_eq!(source.seek(SeekFrom::Start(target)).unwrap(), target);
            let want = (bytes.len() as u64 - target).min(512) as usize;
            assert_eq!(
                source.read(&mut out).unwrap(),
                want,
                "a read at {target} returns the bytes that are left ({want})"
            );
            assert_eq!(
                &out[..want],
                &bytes[target as usize..target as usize + want],
                "wrong bytes at offset {target}"
            );
        }

        // Relative seeks, both directions.
        source.seek(SeekFrom::Start(1_000)).unwrap();
        assert_eq!(source.seek(SeekFrom::Current(100)).unwrap(), 1_100);
        assert_eq!(source.seek(SeekFrom::Current(-600)).unwrap(), 500);
        assert_eq!(
            source.seek(SeekFrom::End(-512)).unwrap(),
            bytes.len() as u64 - 512
        );
    }

    #[test]
    fn reading_past_the_end_is_eof_and_never_requests_beyond_it() {
        let bytes: Vec<u8> = (0..3_000u32).map(|i| (i % 251) as u8).collect();
        let fetcher = MemoryFetcher::new(bytes.clone());
        let mut source = BlockSource::with_block_bytes(fetcher, 1024, 4);

        source.seek(SeekFrom::Start(2_500)).unwrap();
        let mut out = vec![0u8; 1024];
        assert_eq!(
            source.read(&mut out).unwrap(),
            500,
            "the tail is a short read"
        );
        assert_eq!(out[..500], bytes[2_500..]);

        assert_eq!(source.read(&mut out).unwrap(), 0, "then EOF");

        // A seek past the end reads as EOF too, and asks the server for nothing.
        let before = source.fetcher.request_count();
        source.seek(SeekFrom::Start(99_999)).unwrap();
        assert_eq!(source.read(&mut out).unwrap(), 0);
        assert_eq!(
            source.fetcher.request_count(),
            before,
            "a read past the end must not hit the network"
        );
    }

    #[test]
    fn a_stream_without_a_declared_length_reads_to_the_end() {
        // A chunked response has no Content-Length: the only end-of-data signal
        // is a short block.
        let bytes: Vec<u8> = (0..5_000u32).map(|i| (i % 251) as u8).collect();
        let fetcher = MemoryFetcher::without_length(bytes.clone());
        let mut source = BlockSource::with_block_bytes(fetcher, 1024, 4);

        assert_eq!(source.byte_len(), None);
        let mut collected = Vec::new();
        let mut out = vec![0u8; 1024];
        loop {
            let read = source.read(&mut out).unwrap();
            if read == 0 {
                break;
            }
            collected.extend_from_slice(&out[..read]);
        }
        assert_eq!(collected, bytes, "the whole body must arrive, in order");
    }

    #[test]
    fn seeking_relative_to_the_end_of_an_unknown_length_errors() {
        let fetcher = MemoryFetcher::without_length(vec![0u8; 100]);
        let mut source = BlockSource::new(fetcher);
        let err = source.seek(SeekFrom::End(-10)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);

        // Seeking before the start is refused rather than wrapping.
        assert_eq!(
            source.seek(SeekFrom::Current(-5)).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }

    #[test]
    fn a_failed_fetch_is_an_io_error_not_a_panic() {
        let mut source = BlockSource::new(FailingFetcher);
        let mut out = vec![0u8; 128];
        let err = source.read(&mut out).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Other);
        assert!(
            err.to_string().contains("connection refused"),
            "the transport reason must survive: {err}"
        );
    }

    #[test]
    fn a_short_response_mid_stream_is_an_error_not_a_quiet_end() {
        // The server promises 40 KB and returns half of every block. Reading to
        // the "end" must fail rather than hand the decoder a truncated track.
        let fetcher = TruncatingFetcher {
            bytes: vec![7u8; 40_000],
        };
        let mut source = BlockSource::with_block_bytes(fetcher, 4096, 4);

        let mut out = vec![0u8; 4096];
        let mut error = None;
        for _ in 0..16 {
            match source.read(&mut out) {
                Ok(0) => break,
                Ok(_) => {}
                Err(err) => {
                    error = Some(err);
                    break;
                }
            }
        }
        let error = error.expect("a truncated response must surface as an error");
        assert!(
            error.to_string().contains("of 4096 bytes"),
            "the short read must name the sizes: {error}"
        );
    }

    // -----------------------------------------------------------------------
    // The integration that matters: the byte layer is transparent
    // -----------------------------------------------------------------------

    #[test]
    fn a_tone_fetched_in_small_ranges_decodes_exactly_like_the_file() {
        // The whole point of `BlockSource`: the decoder must not be able to tell
        // it is reading over a network. FLAC is lossless, so "cannot tell" is
        // testable exactly — every sample must match the file path.
        let mut from_file =
            TrackDecoder::open_file(std::path::Path::new(&fixture("tone.flac"))).unwrap();
        let channels = from_file.channels().max(1);
        let mut out = vec![0.0f32; 512 * channels];
        let mut expected = Vec::new();
        loop {
            let frames = from_file.decode_into(&mut out).unwrap();
            if frames == 0 {
                break;
            }
            expected.extend_from_slice(&out[..frames * channels]);
        }

        // 4 KB blocks over a ~12 KB file: several requests, several cache misses.
        let actual = decode_through_blocks("tone.flac", 4096);
        assert_eq!(actual.len(), expected.len());
        assert_eq!(actual, expected);
    }

    // -----------------------------------------------------------------------
    // The ring buffer
    // -----------------------------------------------------------------------

    #[test]
    fn a_ring_round_trips_samples_in_order() {
        let ring = RingBuffer::new(16);
        assert_eq!(ring.capacity(), 16);
        assert_eq!(ring.available(), 0);
        assert_eq!(ring.free(), 16);

        assert_eq!(ring.write(&[1.0, 2.0, 3.0]), 3);
        assert_eq!(ring.available(), 3);
        assert_eq!(ring.free(), 13);

        let mut out = [0.0f32; 2];
        assert_eq!(ring.read(&mut out), 2);
        assert_eq!(out, [1.0, 2.0]);

        assert_eq!(ring.read(&mut out), 1);
        assert_eq!(out[0], 3.0, "the remainder follows in order");
        assert_eq!(ring.read(&mut out), 0, "an empty ring reads nothing");
    }

    #[test]
    fn a_full_ring_reports_the_short_write_instead_of_dropping_samples() {
        let ring = RingBuffer::new(4);
        assert_eq!(ring.write(&[1.0, 2.0, 3.0, 4.0, 5.0]), 4);
        assert_eq!(ring.free(), 0);
        assert_eq!(ring.write(&[9.0]), 0, "a full ring accepts nothing");

        let mut out = [0.0f32; 8];
        assert_eq!(ring.read(&mut out), 4);
        assert_eq!(out[..4], [1.0, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn the_ring_wraps_without_reordering() {
        let ring = RingBuffer::new(5);
        let mut out = [0.0f32; 4];

        // Churn the indices so the write cursor wraps several times.
        for round in 0..10 {
            let base = (round * 4) as f32;
            assert_eq!(ring.write(&[base, base + 1.0, base + 2.0, base + 3.0]), 4);
            assert_eq!(ring.read(&mut out), 4);
            assert_eq!(out, [base, base + 1.0, base + 2.0, base + 3.0]);
        }
    }

    #[test]
    fn clearing_drops_buffered_audio() {
        let ring = RingBuffer::new(8);
        ring.write(&[1.0, 2.0, 3.0]);
        ring.clear();
        assert_eq!(ring.available(), 0);
        let mut out = [0.0f32; 4];
        assert_eq!(ring.read(&mut out), 0);
        // …and the ring is reusable afterwards.
        assert_eq!(ring.write(&[4.0, 5.0]), 2);
        assert_eq!(ring.read(&mut out), 2);
        assert_eq!(out[..2], [4.0, 5.0]);
    }

    #[test]
    fn try_read_never_blocks_the_callback() {
        let ring = RingBuffer::new(8);
        ring.write(&[1.0, 2.0]);
        let mut out = [0.0f32; 4];
        assert_eq!(ring.try_read(&mut out), Some(2));
        assert_eq!(out[..2], [1.0, 2.0]);
    }

    #[test]
    fn a_producer_thread_and_a_consumer_see_every_sample_in_order() {
        // The real usage: one thread decodes and writes, another drains. Nothing
        // may be lost, duplicated or reordered.
        const TOTAL: usize = 20_000;
        let ring = std::sync::Arc::new(RingBuffer::new(256));

        let producer = {
            let ring = std::sync::Arc::clone(&ring);
            std::thread::spawn(move || {
                let mut written = 0usize;
                while written < TOTAL {
                    let chunk: Vec<f32> = (written..(written + 64).min(TOTAL))
                        .map(|i| i as f32)
                        .collect();
                    let pushed = ring.write(&chunk);
                    written += pushed;
                    if pushed < chunk.len() {
                        std::thread::yield_now();
                    }
                }
            })
        };

        let mut received = Vec::with_capacity(TOTAL);
        let mut out = [0.0f32; 32];
        while received.len() < TOTAL {
            let read = ring.read(&mut out);
            if read == 0 {
                std::thread::yield_now();
                continue;
            }
            received.extend_from_slice(&out[..read]);
        }
        producer.join().unwrap();

        let expected: Vec<f32> = (0..TOTAL).map(|i| i as f32).collect();
        assert_eq!(received, expected);
    }
}
