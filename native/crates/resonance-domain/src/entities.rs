use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ServerId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TrackId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AlbumId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ArtistId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlaylistId(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioCodec {
    Flac,
    Alac,
    Wav,
    Aac,
    Mp3,
    OggVorbis,
    Opus,
    Unknown,
}

impl AudioCodec {
    pub fn from_suffix(suffix: &str) -> Self {
        match suffix.to_ascii_lowercase().as_str() {
            "flac" => Self::Flac,
            "alac" => Self::Alac,
            "wav" | "wave" => Self::Wav,
            "m4a" | "aac" => Self::Aac,
            "mp3" => Self::Mp3,
            "ogg" | "oga" => Self::OggVorbis,
            "opus" => Self::Opus,
            _ => Self::Unknown,
        }
    }

    pub fn is_lossless(self) -> bool {
        matches!(self, Self::Flac | Self::Alac | Self::Wav)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum StreamQualityMode {
    /// Default: stream original container/codec untouched.
    #[default]
    Original,
    /// Optional bandwidth-saving transcode mode (MP3 at target kbps).
    Mp3Transcode { max_bitrate_kbps: u16 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayGainMetadata {
    pub track_gain_db: Option<f32>,
    pub track_peak: Option<f32>,
    pub album_gain_db: Option<f32>,
    pub album_peak: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub server_id: String,
    pub title: String,
    pub artist: String,
    pub artist_id: Option<String>,
    pub album: String,
    pub album_id: Option<String>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub year: Option<i32>,
    pub genre: Option<String>,
    pub duration_ms: u64,
    pub cover_art_id: Option<String>,
    pub codec: AudioCodec,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate_hz: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    pub file_size_bytes: Option<u64>,
    /// Server-provided SHA-256 when available; verified before a download is promoted.
    pub checksum_sha256: Option<String>,
    pub starred_at_ms: Option<i64>,
    pub rating: Option<u8>,
    pub replay_gain: ReplayGainMetadata,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Album {
    pub id: String,
    pub server_id: String,
    pub name: String,
    pub artist: String,
    pub artist_id: Option<String>,
    pub year: Option<i32>,
    pub genre: Option<String>,
    pub track_count: u32,
    pub duration_ms: u64,
    pub cover_art_id: Option<String>,
    pub starred_at_ms: Option<i64>,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artist {
    pub id: String,
    pub server_id: String,
    pub name: String,
    pub album_count: u32,
    pub cover_art_id: Option<String>,
    pub starred_at_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: String,
    pub server_id: String,
    pub name: String,
    pub comment: Option<String>,
    pub owner: Option<String>,
    pub track_count: u32,
    pub duration_ms: u64,
    pub cover_art_id: Option<String>,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PinKind {
    Track,
    Album,
    Playlist,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputRouteSignature {
    /// e.g. "bt", "usb", "wired", "speaker", "airplay", "carplay"
    pub transport: String,
    /// Stable device identifier when exposed by OS (never contains secrets).
    pub device_key: String,
    /// Human-readable name for UI display.
    pub display_name: String,
    pub max_sample_rate_hz: u32,
}

/// Keyset cursor for O(log N) library pagination without giant heap allocations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageCursor {
    pub sort_value: String,
    pub tie_breaker_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<PageCursor>,
    pub total_estimate: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServerCapabilities {
    BasicSubsonic,
    OpenSubsonic,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedCapabilities {
    pub open_subsonic: bool,
    pub song_lyrics: bool,
    pub transcode_offset: bool,
    pub form_post: bool,
    pub play_queue_by_index: bool,
}
