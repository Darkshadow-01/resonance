//! Why a playback failed, and what to do about it.
//!
//! Every playback failure — the engine's, the server's, the webview's media
//! element's — arrives here and leaves as a **cause** and an **action**. The
//! cause is what the user is told (in fixed copy, because a server string is
//! attacker-controllable and must never reach a user-facing surface); the
//! action is what the player does (retry, try a transcode, hold the queue, or
//! skip the track).
//!
//! **The rule was in the webview** — in `playback_errors.ts`, with its tests
//! beside it — and the native shells had no rule at all: a failure in the
//! egui shell was a raw `AppError` string. So an outage skipped the track in
//! one shell and held the queue in the other, and the user saw whichever
//! wording the shell happened to have.
//!
//! # What the causes are
//!
//! | Cause        | What it means                                   | What happens          |
//! | ------------ | ----------------------------------------------- | --------------------- |
//! | `Unreachable`| the server is gone                              | retry once, then hold |
//! | `Missing`    | the track itself is not servable                | skip                  |
//! | `Reauth`     | the credentials were rejected                   | skip (and sign in)    |
//! | `Permission` | authenticated, but not allowed                  | skip                  |
//! | `Unsupported`| the bytes cannot be played                      | try a transcode, skip |
//! | `Transient`  | a dropped connection or a timeout                | retry once, then skip |
//! | `Unknown`    | nothing more specific could be determined       | retry once, then skip |
//!
//! An unrecognised failure is `Unknown` on purpose: the classifier must
//! never make a confident claim it cannot support.

use serde::{Deserialize, Serialize};

use crate::audio::engine::EngineError;
use crate::audio::source::SourceError;
use crate::error::AppError;

/// Why a playback failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlaybackCause {
    /// The server is gone (offline, refused, timed out on connect) — do not
    /// skip, do not lose the queue.
    Unreachable,
    /// The track itself is not servable (404, not found).
    Missing,
    /// The credentials were rejected — the user must sign in again; never
    /// retry.
    Reauth,
    /// Authenticated but not allowed (403, permission, trial over) — never
    /// retry.
    Permission,
    /// The bytes cannot be played (a decode error, an unsupported container)
    /// — never retry the same bytes.
    Unsupported,
    /// A dropped connection or a timeout — one automatic retry, then skip.
    Transient,
    /// Nothing more specific could be determined — one retry, generic copy.
    Unknown,
}

/// What the player does about a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackAction {
    /// Try the same track again, once.
    Retry,
    /// Try the same track again as a server transcode, once.
    RetryAsTranscode,
    /// Keep the queue where it is: the server is gone, and the listener will
    /// want the queue when it comes back.
    Hold,
    /// The track cannot be played: mark it skipped and move on.
    Skip,
}

/// What has already been tried for a track, and what the machine knows.
///
/// The *attempts* are the player's own state; the offline flag is the
/// machine's, and only the caller can know it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct PlaybackContext {
    /// A plain retry has already been tried for this track.
    pub retried: bool,
    /// A transcode retry has already been tried for this track.
    pub transcoded: bool,
    /// The machine has no network.
    pub offline: bool,
}

impl PlaybackCause {
    /// The product's wording for this cause.
    ///
    /// **Fixed per cause, never derived from the failure's own text.** A
    /// server string (attacker-controllable over plain HTTP, or over a MITM)
    /// must not reach a user-facing surface, so there is no way to compose
    /// this from the error.
    pub fn copy(&self) -> &'static str {
        match self {
            Self::Unreachable => "Server unreachable — will retry when online",
            Self::Missing => "Track unavailable on server",
            Self::Reauth => "Sign-in expired — sign in again",
            Self::Permission => "Not allowed on this server",
            Self::Unsupported => "This format isn't supported",
            Self::Transient => "Network hiccup — skipped for now",
            Self::Unknown => "Could not play this track",
        }
    }

    /// Whether a second attempt can plausibly succeed.
    ///
    /// Retrying something deterministic — a missing file, a bad codec, a
    /// rejected token — only delays the skip and doubles the noise, so only
    /// the causes whose next attempt can differ retry.
    pub fn is_retryable(&self) -> bool {
        matches!(self, Self::Unreachable | Self::Transient | Self::Unknown)
    }

    /// What to do about a failure of this cause.
    ///
    /// The order matters: a retryable cause retries **once**, and only then
    /// does it become terminal — `Unreachable` holds the queue, everything
    /// else skips the track.
    ///
    /// **A transcode retry needs a server.** There is nobody to transcode
    /// for us while the machine is offline, and the local copy is not an
    /// alternative — it is the very file that just failed to decode — so
    /// offline, an unplayable format is skipped rather than retried.
    pub fn action(&self, context: PlaybackContext) -> PlaybackAction {
        if self.is_retryable() && !context.retried {
            return PlaybackAction::Retry;
        }
        if *self == Self::Unsupported && !context.transcoded && !context.offline {
            return PlaybackAction::RetryAsTranscode;
        }
        match self {
            Self::Unreachable => PlaybackAction::Hold,
            _ => PlaybackAction::Skip,
        }
    }
}

/// A failure, as it arrives.
///
/// The structured shape is the core's own `AppError` on the wire; the bare
/// message is what the webview's media element and its plugin produce.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PlaybackFailure {
    /// The structured shape: a kind and a message.
    Structured {
        /// The error's kind — `Authentication`, `Playback`, `Network`, …
        #[serde(rename = "type")]
        kind: String,
        /// The error's message.
        message: String,
    },
    /// A bare message.
    Message(String),
}

impl PlaybackFailure {
    /// The message, whatever shape the failure arrived in.
    pub fn message(&self) -> &str {
        match self {
            Self::Structured { message, .. } => message,
            Self::Message(message) => message,
        }
    }

    /// The error's kind, when it arrived structured.
    pub fn kind(&self) -> Option<&str> {
        match self {
            Self::Structured { kind, .. } => Some(kind),
            Self::Message(_) => None,
        }
    }
}

/// Classify a failure.
///
/// `offline` is the *machine's* view of the network, which only the caller
/// can know: the core is not the browser.
///
/// The recognition order:
///
/// 1. The structured kind — `Authentication` is reauth, `Playback` is
///    unsupported. Those are the best signals, because they carry no text.
/// 2. The media element's codes — decode (3) and source-not-supported (4) are
///    deterministic; a network error (2) is an outage only while offline.
/// 3. Offline — any other failure while the machine has no network is
///    unreachable, whatever text it carried.
/// 4. The fixed client-authored strings: `check_status` rewrites every
///    Subsonic failure into `"<action> failed: <fixed msg>"`, `AppError`'s
///    `Display` is `"<Type> error: <msg>"`, and the HTTP mapping produces
///    "Connection failed" / "Request timed out" / "HTTP <status>".
/// 5. `Unknown` — an unrecognised failure must never make a confident
///    claim.
pub fn classify(failure: &PlaybackFailure, offline: bool) -> PlaybackCause {
    if failure.kind() == Some("Authentication") {
        return PlaybackCause::Reauth;
    }
    // The native engine names the stage structurally instead of relying on
    // its text: a `Playback` failure is a format this build cannot decode or
    // two it cannot join — deterministic, so retrying only delays the skip.
    // `Network` is deliberately *not* matched here: it says where it failed,
    // not whether another attempt could differ.
    if failure.kind() == Some("Playback") {
        return PlaybackCause::Unsupported;
    }

    let text = failure.message();

    // The digit is optional: a bare "Media error" (no code surfaced) still
    // came from the media element.
    let media = media_error_code(text);
    if let Some(code) = media {
        return match code {
            // MEDIA_ERR_DECODE, MEDIA_ERR_SRC_NOT_SUPPORTED.
            Some(3) | Some(4) => PlaybackCause::Unsupported,
            // MEDIA_ERR_NETWORK — an outage only while the machine is offline.
            Some(2) => {
                if offline {
                    PlaybackCause::Unreachable
                } else {
                    PlaybackCause::Transient
                }
            }
            // MEDIA_ERR_ABORTED, and a bare "Media error".
            _ => PlaybackCause::Transient,
        };
    }

    if offline {
        return PlaybackCause::Unreachable;
    }

    let lower = text.to_lowercase();
    if lower.contains("authentication error")
        || lower.contains("wrong username or password")
        || lower.contains("token authentication")
        || lower.contains("http 401")
    {
        return PlaybackCause::Reauth;
    }
    if lower.contains("not authorized")
        || lower.contains("http 403")
        || lower.contains("trial period")
    {
        return PlaybackCause::Permission;
    }
    if lower.contains("was not found") || lower.contains("not found") || lower.contains("http 404")
    {
        return PlaybackCause::Missing;
    }
    if contains_timeout(&lower) {
        return PlaybackCause::Transient;
    }
    // A bare "Network error: …" is deliberately NOT matched — without a more
    // specific inner cause it says nothing about recoverability.
    // The webview controller's probed outage string: the stream URL answered
    // nothing at all — an outage, not a format.
    if lower.contains("unreachable") {
        return PlaybackCause::Unreachable;
    }
    if lower.contains("connection failed")
        || lower.contains("could not connect")
        || lower.contains("econnrefused")
    {
        return PlaybackCause::Unreachable;
    }
    if lower.contains("unsupported codec")
        || lower.contains("unsupported format")
        || lower.contains("codec")
    {
        return PlaybackCause::Unsupported;
    }

    PlaybackCause::Unknown
}

/// Classify the engine's own failure.
///
/// **The engine's error kind is the best signal there is** — and the byte
/// layer now keeps it: a track that is gone (`404`) and a server that is
/// gone are different failures with different consequences, and flattening
/// them meant a listener's queue could be lost to an outage.
pub fn classify_engine_error(error: &EngineError) -> PlaybackCause {
    match error {
        // The server answered with its own error document: the status says
        // what went wrong.
        EngineError::Source(SourceError::Server { status, .. }) => match status {
            401 => PlaybackCause::Reauth,
            403 => PlaybackCause::Permission,
            404 => PlaybackCause::Missing,
            _ => PlaybackCause::Unknown,
        },
        // The request never arrived: the server is gone, or the network is.
        EngineError::Source(SourceError::Transport(_)) => PlaybackCause::Unreachable,
        // The server sent fewer bytes than it promised.
        EngineError::Source(SourceError::ShortRead { .. }) => PlaybackCause::Transient,
        // The bytes are not audio this build can play.
        EngineError::Decode(_) | EngineError::Mix(_) | EngineError::Resample(_) => {
            PlaybackCause::Unsupported
        }
        // The device, the thread, the seam: nothing about the track.
        EngineError::Output(_)
        | EngineError::Stopped
        | EngineError::NoCurrentTrack
        | EngineError::NotASeam
        | EngineError::Spawn(_) => PlaybackCause::Unknown,
    }
}

/// Classify the core's own typed failure.
///
/// The typed variants are the best signal there is: `Authentication` is a
/// reauth and `Playback` is a format this build cannot decode. `Network`
/// says *where* it failed, not whether another attempt could differ, so it
/// falls through to the message.
pub fn classify_error(error: &AppError) -> PlaybackCause {
    match error {
        AppError::Authentication(_) => PlaybackCause::Reauth,
        AppError::Playback(_) => PlaybackCause::Unsupported,
        other => classify(&PlaybackFailure::Message(other.to_string()), false),
    }
}

/// The media element's error code, if the text carries one.
///
/// "Media error 3" → `Some(3)`; a bare "Media error" → `None` (still the
/// media element, still transient); anything else → no code at all.
fn media_error_code(text: &str) -> Option<Option<u8>> {
    let lower = text.to_lowercase();
    let rest = lower.strip_prefix("media error")?;
    let rest = rest.trim_start();
    if rest.is_empty() {
        return Some(None);
    }
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return Some(None);
    }
    digits.parse::<u8>().ok().map(Some)
}

/// "timed out", "timeout", "time out" — the three spellings the HTTP layer
/// and the server produce.
fn contains_timeout(lower: &str) -> bool {
    lower.contains("timed out") || lower.contains("time out") || lower.contains("timeout")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    /// The cases from `src/lib/services/__tests__/playback_errors.test.ts`,
    /// which was the specification while the rule lived in the webview.
    fn message(text: &str) -> PlaybackFailure {
        PlaybackFailure::Message(text.to_string())
    }

    fn structured(kind: &str, text: &str) -> PlaybackFailure {
        PlaybackFailure::Structured {
            kind: kind.to_string(),
            message: text.to_string(),
        }
    }

    // --- the copy ---------------------------------------------------------

    #[test]
    fn the_copy_is_fixed_for_every_cause() {
        assert_eq!(
            PlaybackCause::Unreachable.copy(),
            "Server unreachable — will retry when online"
        );
        assert_eq!(PlaybackCause::Missing.copy(), "Track unavailable on server");
        assert_eq!(
            PlaybackCause::Reauth.copy(),
            "Sign-in expired — sign in again"
        );
        assert_eq!(
            PlaybackCause::Permission.copy(),
            "Not allowed on this server"
        );
        assert_eq!(
            PlaybackCause::Unsupported.copy(),
            "This format isn't supported"
        );
        assert_eq!(
            PlaybackCause::Transient.copy(),
            "Network hiccup — skipped for now"
        );
        assert_eq!(PlaybackCause::Unknown.copy(), "Could not play this track");
    }

    #[test]
    fn only_the_causes_that_can_differ_retry() {
        assert!(PlaybackCause::Unreachable.is_retryable());
        assert!(PlaybackCause::Transient.is_retryable());
        assert!(PlaybackCause::Unknown.is_retryable());
        assert!(!PlaybackCause::Missing.is_retryable());
        assert!(!PlaybackCause::Reauth.is_retryable());
        assert!(!PlaybackCause::Permission.is_retryable());
        assert!(!PlaybackCause::Unsupported.is_retryable());
    }

    // --- the actions ------------------------------------------------------

    fn context(retried: bool, transcoded: bool, offline: bool) -> PlaybackContext {
        PlaybackContext {
            retried,
            transcoded,
            offline,
        }
    }

    #[test]
    fn a_retryable_cause_retries_once_and_then_becomes_terminal() {
        assert_eq!(
            PlaybackCause::Transient.action(context(false, false, false)),
            PlaybackAction::Retry
        );
        assert_eq!(
            PlaybackCause::Transient.action(context(true, false, false)),
            PlaybackAction::Skip
        );
        // An outage holds the queue instead of skipping the track.
        assert_eq!(
            PlaybackCause::Unreachable.action(context(false, false, false)),
            PlaybackAction::Retry
        );
        assert_eq!(
            PlaybackCause::Unreachable.action(context(true, false, false)),
            PlaybackAction::Hold
        );
    }

    #[test]
    fn a_deterministic_cause_skips_without_retrying() {
        assert_eq!(
            PlaybackCause::Missing.action(context(false, false, false)),
            PlaybackAction::Skip
        );
        assert_eq!(
            PlaybackCause::Reauth.action(context(false, false, false)),
            PlaybackAction::Skip
        );
        assert_eq!(
            PlaybackCause::Permission.action(context(false, false, false)),
            PlaybackAction::Skip
        );
    }

    #[test]
    fn an_unplayable_format_tries_a_server_transcode_first() {
        assert_eq!(
            PlaybackCause::Unsupported.action(context(false, false, false)),
            PlaybackAction::RetryAsTranscode
        );
        assert_eq!(
            PlaybackCause::Unsupported.action(context(true, false, false)),
            PlaybackAction::RetryAsTranscode
        );
        assert_eq!(
            PlaybackCause::Unsupported.action(context(true, true, false)),
            PlaybackAction::Skip
        );
    }

    #[test]
    fn a_transcode_retry_needs_a_server() {
        // Offline there is nobody to transcode for us, and the local copy is
        // the very file that just failed — so the track is skipped.
        assert_eq!(
            PlaybackCause::Unsupported.action(context(false, false, true)),
            PlaybackAction::Skip
        );
    }

    // --- the classification -----------------------------------------------

    #[test]
    fn the_structured_kind_wins_over_any_text() {
        assert_eq!(
            classify(&structured("Authentication", "whatever"), false),
            PlaybackCause::Reauth
        );
        // Other structured kinds still fall through to the text rules.
        assert_eq!(
            classify(&structured("NotFound", "HTTP 404"), false),
            PlaybackCause::Missing
        );
    }

    #[test]
    fn the_engines_structured_kinds_are_read() {
        // `Playback` is a format this build cannot decode — deterministic, so
        // never retried, whatever the message says.
        assert_eq!(
            classify(&structured("Playback", "decode error: bad header"), false),
            PlaybackCause::Unsupported
        );
        // `Network` says *where* it failed, not whether another attempt could
        // differ, so it keeps falling through.
        assert_eq!(
            classify(&structured("Network", "audio fetch failed"), false),
            PlaybackCause::Unknown
        );
        // …and when the message does carry a cause, the text rules find it.
        assert_eq!(
            classify(
                &structured("Network", "audio fetch failed: HTTP 404"),
                false
            ),
            PlaybackCause::Missing
        );
    }

    #[test]
    fn the_media_element_codes_are_read() {
        assert_eq!(
            classify(&message("Media error 3"), false),
            PlaybackCause::Unsupported
        );
        assert_eq!(
            classify(&message("Media error 4"), false),
            PlaybackCause::Unsupported
        );
        assert_eq!(
            classify(&message("Media error 1"), false),
            PlaybackCause::Transient
        );
        assert_eq!(
            classify(&message("Media error"), false),
            PlaybackCause::Transient
        );
        assert_eq!(
            classify(&message("Media error 2"), false),
            PlaybackCause::Transient
        );
    }

    #[test]
    fn the_probed_outage_string_is_unreachable() {
        // The webview controller probes the stream URL on code 4 and reports
        // "Stream unreachable" when nothing answered — WebKitGTK maps server
        // outages onto the same code as a dead codec, and a format claim would
        // wrongly skip the track instead of holding the queue.
        assert_eq!(
            classify(&message("Stream unreachable"), false),
            PlaybackCause::Unreachable
        );
    }

    #[test]
    fn a_network_media_error_is_unreachable_only_while_offline() {
        assert_eq!(
            classify(&message("Media error 2"), true),
            PlaybackCause::Unreachable
        );
        assert_eq!(
            classify(&message("Media error 2"), false),
            PlaybackCause::Transient
        );
    }

    #[test]
    fn any_failure_while_offline_is_unreachable() {
        assert_eq!(
            classify(&message("something entirely unrecognised"), true),
            PlaybackCause::Unreachable
        );
        // …but a deterministic media code still wins over the offline rule.
        assert_eq!(
            classify(&message("Media error 3"), true),
            PlaybackCause::Unsupported
        );
    }

    #[test]
    fn the_fixed_client_strings_are_read() {
        let cases = [
            (
                "Authentication error: session rejected",
                PlaybackCause::Reauth,
            ),
            ("Wrong username or password", PlaybackCause::Reauth),
            ("token authentication failed", PlaybackCause::Reauth),
            ("HTTP 401 unauthorized", PlaybackCause::Reauth),
            (
                "User is not authorized for this resource",
                PlaybackCause::Permission,
            ),
            ("HTTP 403 forbidden", PlaybackCause::Permission),
            ("This trial period has ended", PlaybackCause::Permission),
            ("the file was not found", PlaybackCause::Missing),
            ("track not found", PlaybackCause::Missing),
            ("HTTP 404 gone", PlaybackCause::Missing),
            ("request timed out after 30s", PlaybackCause::Transient),
            ("operation timeout", PlaybackCause::Transient),
            (
                "Connection failed: connection reset",
                PlaybackCause::Unreachable,
            ),
            ("could not connect to host", PlaybackCause::Unreachable),
            ("ECONNREFUSED 127.0.0.1:4533", PlaybackCause::Unreachable),
            ("unsupported codec: flac", PlaybackCause::Unsupported),
            ("Unsupported format: mp4", PlaybackCause::Unsupported),
        ];
        for (text, cause) in cases {
            assert_eq!(classify(&message(text), false), cause, "for {text:?}");
        }
    }

    #[test]
    fn a_bare_network_error_claims_nothing() {
        assert_eq!(
            classify(&message("Network error"), false),
            PlaybackCause::Unknown
        );
        assert_eq!(
            classify(&message("Network error: something"), false),
            PlaybackCause::Unknown
        );
    }

    #[test]
    fn an_unrecognised_failure_is_unknown() {
        assert_eq!(classify(&message("???"), false), PlaybackCause::Unknown);
        assert_eq!(classify(&message("kaboom"), false), PlaybackCause::Unknown);
        assert_eq!(classify(&message(""), false), PlaybackCause::Unknown);
    }

    #[test]
    fn a_secret_in_the_message_does_not_change_the_cause() {
        // Secrets in the message are irrelevant to the cause — and never
        // exported.
        assert_eq!(
            classify(&message("HTTP 401 invalid token"), false),
            PlaybackCause::Reauth
        );
        assert_eq!(
            classify(&message("HTTP 404 for t=abc123&u=alice"), false),
            PlaybackCause::Missing
        );
    }

    #[test]
    fn every_cause_has_fixed_copy_that_is_never_the_raw_text() {
        for raw in [
            "Media error 4",
            "HTTP 403",
            "whatever the server said",
            "kaboom",
        ] {
            let cause = classify(&message(raw), false);
            let copy = cause.copy();
            assert!(!copy.is_empty());
            assert!(!copy.contains(raw), "the copy must not carry the raw text");
        }
    }

    #[test]
    fn the_core_own_errors_are_classified_by_their_kind() {
        assert_eq!(
            classify_error(&AppError::Authentication("no".into())),
            PlaybackCause::Reauth
        );
        assert_eq!(
            classify_error(&AppError::Playback("bad header".into())),
            PlaybackCause::Unsupported
        );
        // A network failure falls through to the message.
        assert_eq!(
            classify_error(&AppError::Network("HTTP 404 not found".into())),
            PlaybackCause::Missing
        );
    }
}
