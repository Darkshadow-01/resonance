//! What to play.
//!
//! The webview addresses a track with a `stream://localhost/<id>` URL, because
//! a webview may not be shown a credential. A native shell has no such
//! problem and no such URL: it has an id.
//!
//! So the core takes the id — plus the two options the player can set — and
//! the shell turns whatever its player addresses into one of these. The
//! validation lives here rather than in the shell, because "what may a track
//! id be" is a rule about the server, not about HTTP.

/// The longest a track id may be.
pub const MAX_TRACK_ID_LEN: usize = 128;

/// The highest `maxBitRate` that means anything; above it is garbage in.
pub const MAX_BIT_RATE_LIMIT: u32 = 1_000_000;

/// Preferred transcode target codec when streaming capped or fallback audio.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TranscodeFormat {
    #[default]
    Mp3,
    Opus,
}

impl TranscodeFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::Opus => "opus",
        }
    }

    pub fn from_param(raw: Option<&str>) -> Self {
        match raw {
            Some(v) if v.eq_ignore_ascii_case("opus") => Self::Opus,
            _ => Self::Mp3,
        }
    }
}

/// A track to play, and how.
///
/// Built once, by whoever knows the track — the shell's parser, or a native
/// shell's own list — and handed to the engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackHandle {
    /// The server's id for the track.
    pub id: String,
    /// kbps; `0` means "original quality", no cap.
    pub max_bit_rate: u32,
    /// The playback fallback: the engine could not decode the stored file, so
    /// the same track is re-requested as a decodable transcode (`format=mp3|opus`).
    /// The fallback wins at mint time over `max_bit_rate`.
    pub transcode: bool,
    /// Target transcode codec when `max_bit_rate > 0` or `transcode` is true.
    pub transcode_format: TranscodeFormat,
}

impl TrackHandle {
    /// A handle, checked.
    ///
    /// The id's shape is the same rule the cover path applies to a cover id
    /// (`safe_cover_path`): no path separators, no traversal, no NUL, and a
    /// length bound, so an id can never become part of a URL or a filename.
    pub fn new(
        id: impl Into<String>,
        max_bit_rate: u32,
        transcode: bool,
    ) -> Result<Self, TrackError> {
        Self::with_format(id, max_bit_rate, transcode, TranscodeFormat::Mp3)
    }

    /// A checked handle with an explicit target transcode codec.
    pub fn with_format(
        id: impl Into<String>,
        max_bit_rate: u32,
        transcode: bool,
        transcode_format: TranscodeFormat,
    ) -> Result<Self, TrackError> {
        let id = id.into();
        if !valid_track_id(&id) {
            return Err(TrackError::InvalidId);
        }
        if max_bit_rate > MAX_BIT_RATE_LIMIT {
            return Err(TrackError::InvalidBitrate);
        }
        Ok(Self {
            id,
            max_bit_rate,
            transcode,
            transcode_format,
        })
    }
}

/// Why a track could not be addressed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackError {
    /// The id is empty, too long, or carries a path separator, a traversal
    /// or a NUL.
    InvalidId,
    /// The bitrate is above the limit that means anything.
    InvalidBitrate,
}

impl std::fmt::Display for TrackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TrackError::InvalidId => write!(f, "invalid track id"),
            TrackError::InvalidBitrate => write!(f, "invalid maxBitRate"),
        }
    }
}

impl std::error::Error for TrackError {}

/// The shape a track id may have.
fn valid_track_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_TRACK_ID_LEN
        && !id.contains('/')
        && !id.contains('\\')
        && !id.contains("..")
        && !id.contains('\0')
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_id_is_fine() {
        let handle = TrackHandle::new("tr-1", 0, false).unwrap();
        assert_eq!(handle.id, "tr-1");
        assert_eq!(handle.max_bit_rate, 0);
        assert!(!handle.transcode);
    }

    #[test]
    fn an_id_that_could_become_a_path_is_refused() {
        // The rule is the cover path's: an id must never escape into a URL or
        // a filename.
        for id in ["", "a/b", "a\\b", "..", "a..b", "a\0b"] {
            assert_eq!(
                TrackHandle::new(id, 0, false).unwrap_err(),
                TrackError::InvalidId,
                "{id:?} must be refused"
            );
        }
        assert_eq!(
            TrackHandle::new("x".repeat(MAX_TRACK_ID_LEN + 1), 0, false).unwrap_err(),
            TrackError::InvalidId
        );
        assert!(TrackHandle::new("x".repeat(MAX_TRACK_ID_LEN), 0, false).is_ok());
    }

    #[test]
    fn a_bitrate_above_the_limit_is_refused() {
        assert_eq!(
            TrackHandle::new("tr-1", MAX_BIT_RATE_LIMIT + 1, false).unwrap_err(),
            TrackError::InvalidBitrate
        );
        assert!(TrackHandle::new("tr-1", MAX_BIT_RATE_LIMIT, false).is_ok());
    }
}
