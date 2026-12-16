//! MPRIS (`org.mpris.MediaPlayer2.Resonance`) — Linux desktop media integration.
//!
//! Two primitives cross the process boundary, both narrow and validated:
//!
//! * `report_playback_state` (invoke, JS → Rust): the frontend pushes the
//!   current playback snapshot — on every transition and ~1×/s while playing
//!   (that tick is also what keeps MPRIS `Position` fresh). Rust owns the
//!   D-Bus object; the webview never touches the session bus.
//! * `media-command` (event, Rust → JS): GNOME media keys, the KDE media
//!   applet and `playerctl` call into our MPRIS methods; each call is
//!   translated to a typed [`MediaCommand`] event the webview applies to the
//!   player store. The event carries no paths, no shell, no free-form API.
//!
//! Artwork: external MPRIS clients cannot resolve the webview-only `cover://`
//! scheme, so `resolve_art_url` maps a cached cover to a `file://` URL (they
//! run as the same user) and passes `http(s):`/`data:` through untouched.
//! Covers not yet on disk are simply omitted; the next position tick re-resolves.
//!
//! No session bus (CI container, headless box): `Server::new` fails, we log
//! once, `server` stays `None`, every command still succeeds — degraded, not
//! broken.
//!
//! Global shortcuts are deliberately NOT registered (ticket 21 deferral):
//! `global-hotkey` is X11-only (Wayland is broken upstream), GNOME and KDE
//! already route `XF86Audio*` keys to the active MPRIS player — which is us —
//! and an app-level grab would double-fire (toggle cancels the toggle).

use serde::Deserialize;
use std::path::Path;
use tauri::{AppHandle, State};

use crate::cover_cache::{safe_cover_path, CoverCache};
use crate::error::AppResult;

#[cfg(target_os = "linux")]
use mpris_server::{
    zbus::{self, fdo},
    LoopStatus, Metadata, PlaybackRate, PlaybackStatus, PlayerInterface, Property, RootInterface,
    Server, Signal, Time, TrackId, Volume,
};
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
use serde::Serialize;
#[cfg(target_os = "linux")]
use std::sync::{Arc, PoisonError, RwLock};
#[cfg(any(target_os = "windows", target_os = "macos"))]
use std::sync::{Mutex, PoisonError};
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
use std::time::Duration;
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
use tauri::Emitter;
#[cfg(target_os = "windows")]
use tauri::Manager;

/// Event the webview listens on for desktop-initiated media commands.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
pub const MEDIA_EVENT: &str = "media-command";

#[cfg(target_os = "linux")]
const IDENTITY: &str = "Resonance";
#[cfg(target_os = "linux")]
const DESKTOP_ENTRY: &str = "resonance";
/// Suffix of the well-known bus name: `org.mpris.MediaPlayer2.Resonance`.
#[cfg(target_os = "linux")]
const BUS_NAME_SUFFIX: &str = "Resonance";
/// Cap on session-bus connect so a wedged `DBUS_SESSION_BUS_ADDRESS` (e.g. a
/// stale `tcp:` host) can never stall startup for the TCP timeout.
#[cfg(target_os = "linux")]
const SERVER_INIT_TIMEOUT: Duration = Duration::from_secs(3);

/// Playback status as reported by the frontend (lowercase MPRIS vocabulary).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ReportStatus {
    Playing,
    Paused,
    #[default]
    Stopped,
}

/// Repeat mode in the frontend's vocabulary (`off | all | one`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
use serde::Serialize;

/// One playback snapshot from the webview. Internal (Rust) shape — the command
/// takes flat camelCase invoke args and builds this; it never crosses IPC.
/// Defaults mirror the command's `unwrap_or` values (unknown → true, volume → 1).
#[cfg_attr(
    not(any(target_os = "linux", target_os = "windows", target_os = "macos")),
    allow(dead_code)
)]
#[derive(Debug)]
pub struct PlaybackReport {
    status: ReportStatus,
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    duration_ms: u64,
    position_ms: u64,
    /// Raw cover URL as the webview knows it (`cover://…`, `https://…`, …);
    /// resolved to an externally fetchable URL by [`resolve_art_url`].
    cover_url: Option<String>,
    volume: f64,
    shuffle: bool,
    repeat: RepeatMode,
    track_id: Option<String>,
    has_next: bool,
    has_previous: bool,
    /// True when the frontend just applied a seek (its own or one we forwarded);
    /// emitted as the MPRIS `Seeked` signal.
    seeked: bool,
}

impl Default for PlaybackReport {
    fn default() -> Self {
        Self {
            status: ReportStatus::default(),
            title: None,
            artist: None,
            album: None,
            duration_ms: 0,
            position_ms: 0,
            cover_url: None,
            volume: 1.0,
            shuffle: false,
            repeat: RepeatMode::default(),
            track_id: None,
            has_next: true,
            has_previous: true,
            seeked: false,
        }
    }
}

/// Map a cover URL the webview understands to one an external MPRIS client can
/// fetch. `cover://` exists only inside our webview, so a *cached* cover
/// becomes `file://<CoverCache path>` (clients run as the same user);
/// `http(s):`/`data:` pass through; anything else (or not yet cached) → `None`.
fn resolve_art_url(cover_url: Option<&str>, covers_dir: &Path) -> Option<String> {
    let raw = cover_url?.trim();
    if raw.is_empty() {
        return None;
    }
    if raw.starts_with("https://") || raw.starts_with("http://") || raw.starts_with("data:") {
        return Some(raw.to_string());
    }
    // cover://localhost/<id>?size=N  (Windows form http://cover.localhost/<id> matches too)
    let rest = raw
        .strip_prefix("cover://")
        .or_else(|| raw.strip_prefix("http://cover.localhost/"))
        .or_else(|| raw.strip_prefix("https://cover.localhost/"))?;
    let (encoded_id, query) = if raw.starts_with("cover://") {
        let (p, _) = rest.split_once('?').unwrap_or((rest, ""));
        let (_, encoded_id) = p.split_once('/')?;
        let query = rest.split_once('?').map(|(_, q)| q).unwrap_or("");
        (encoded_id, query)
    } else {
        rest.split_once('?').unwrap_or((rest, ""))
    };
    let id = urlencoding::decode(encoded_id).ok()?.into_owned();
    let size = query
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| *k == "size")
        .map(|(_, v)| v.to_string())
        .unwrap_or_else(|| "300".to_string());
    let size = urlencoding::decode(&size).ok()?.into_owned();
    // Rejects traversal / bogus sizes — same function CoverCache writes with.
    let path = safe_cover_path(covers_dir, &id, &size).ok()?;
    if !path.is_file() {
        return None;
    }
    Some(file_url(&path))
}

/// `file://` URL with each path segment percent-encoded (`file:///a/b%20c`).
fn file_url(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    let trimmed = s.strip_prefix('/').unwrap_or(&s);
    let encoded: Vec<String> = trimmed
        .split('/')
        .enumerate()
        .map(|(idx, seg)| {
            if idx == 0
                && seg.len() == 2
                && seg.as_bytes()[0].is_ascii_alphabetic()
                && seg.as_bytes()[1] == b':'
            {
                seg.to_string()
            } else {
                urlencoding::encode(seg).into_owned()
            }
        })
        .collect();
    format!("file:///{}", encoded.join("/"))
}

// ─────────────────────────────────────────────────────────────────────────────
// Linux: the MPRIS object itself.
// ─────────────────────────────────────────────────────────────────────────────

/// Mirror of the last reported snapshot, shared between the Tauri command
/// (writer) and the D-Bus interface impls (readers).
#[cfg(target_os = "linux")]
#[derive(Debug, Clone, PartialEq)]
struct PlaybackState {
    status: PlaybackStatus,
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    duration_ms: i64,
    position_ms: i64,
    art_url: Option<String>,
    volume: f64,
    shuffle: bool,
    loop_status: LoopStatus,
    track_id: Option<String>,
    has_next: bool,
    has_previous: bool,
}

#[cfg(target_os = "linux")]
impl Default for PlaybackState {
    fn default() -> Self {
        Self {
            status: PlaybackStatus::Stopped,
            title: None,
            artist: None,
            album: None,
            duration_ms: 0,
            position_ms: 0,
            art_url: None,
            volume: 1.0,
            shuffle: false,
            loop_status: LoopStatus::None,
            track_id: None,
            has_next: true,     // MPRIS: unknown → true
            has_previous: true, // …
        }
    }
}

#[cfg(target_os = "linux")]
impl PlaybackState {
    fn from_report(r: PlaybackReport) -> Self {
        let duration = r.duration_ms.min(i64::MAX as u64) as i64;
        let mut position = r.position_ms.min(i64::MAX as u64) as i64;
        if duration > 0 && position > duration {
            position = duration;
        }
        Self {
            status: match r.status {
                ReportStatus::Playing => PlaybackStatus::Playing,
                ReportStatus::Paused => PlaybackStatus::Paused,
                ReportStatus::Stopped => PlaybackStatus::Stopped,
            },
            title: non_empty(r.title),
            artist: non_empty(r.artist),
            album: non_empty(r.album),
            duration_ms: duration,
            position_ms: position,
            art_url: non_empty(r.cover_url),
            volume: clamp_volume(r.volume),
            shuffle: r.shuffle,
            loop_status: match r.repeat {
                RepeatMode::Off => LoopStatus::None,
                RepeatMode::All => LoopStatus::Playlist,
                RepeatMode::One => LoopStatus::Track,
            },
            track_id: non_empty(r.track_id),
            has_next: r.has_next,
            has_previous: r.has_previous,
        }
    }

    fn has_track(&self) -> bool {
        self.title.is_some() || self.track_id.is_some()
    }

    fn can_seek(&self) -> bool {
        self.duration_ms > 0
    }

    /// Stable MPRIS object path for the current track. Sanitized to
    /// `[A-Za-z0-9_]` (digits get a `_` prefix so the segment can't start
    /// with one) — guarantees a valid `TrackId` with no fallible parsing.
    fn track_path(&self) -> String {
        const BASE: &str = "/org/mpris/MediaPlayer2/track/";
        let raw = self.track_id.as_deref().unwrap_or("");
        let mut cleaned: String = raw
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .take(64)
            .collect();
        if cleaned.is_empty() {
            cleaned.push_str("unknown");
        } else if cleaned.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            cleaned.insert(0, '_');
        }
        format!("{BASE}{cleaned}")
    }

    fn to_metadata(&self) -> Metadata {
        if !self.has_track() {
            return Metadata::default();
        }
        let mut builder = Metadata::builder()
            .trackid(TrackId::try_from(self.track_path()).unwrap_or(TrackId::NO_TRACK))
            .title(self.title.clone().unwrap_or_default());
        if let Some(artist) = &self.artist {
            builder = builder.artist(std::iter::once(artist.clone()));
        }
        if let Some(album) = &self.album {
            builder = builder.album(album.clone());
        }
        if self.duration_ms > 0 {
            builder = builder.length(Time::from_millis(self.duration_ms.saturating_mul(1000)));
        }
        if let Some(art) = &self.art_url {
            builder = builder.art_url(art.clone());
        }
        builder.build()
    }
}

/// Clamp/repair a reported volume: finite, within the MPRIS `[0.0, 1.0]` range.
#[cfg(target_os = "linux")]
fn clamp_volume(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        1.0
    }
}

#[cfg(target_os = "linux")]
fn non_empty(s: Option<String>) -> Option<String> {
    s.filter(|v| !v.trim().is_empty())
}

/// What a relative `Seek` should do: move to a position, or (past the end of
/// an *unknown*-length-safe known duration) behave like `Next`.
#[cfg(target_os = "linux")]
enum SeekOutcome {
    Position(i64),
    Next,
}

#[cfg(target_os = "linux")]
fn seek_target(position_ms: i64, offset_ms: i64, duration_ms: i64) -> SeekOutcome {
    let target = position_ms.saturating_add(offset_ms);
    if target < 0 {
        return SeekOutcome::Position(0);
    }
    if duration_ms > 0 && target > duration_ms {
        return SeekOutcome::Next;
    }
    SeekOutcome::Position(target)
}

/// Validate an absolute `SetPosition`: the track must still be current
/// (clients pass back the `mpris:trackid` we published — stale calls after a
/// track change are ignored) and the position must fit the duration.
/// Returns the position to seek to, or `None` to ignore the call.
#[cfg(target_os = "linux")]
fn set_position_target(state: &PlaybackState, track_id: &str, position_ms: i64) -> Option<i64> {
    if state.track_path() != track_id {
        return None;
    }
    let pos = position_ms.max(0);
    if state.duration_ms > 0 && pos > state.duration_ms {
        return None;
    }
    Some(pos)
}

/// Properties whose value changed between two snapshots. `Position` is
/// deliberately absent — MPRIS derives it from the clock between `Seeked`
/// signals (spec); emitting it every tick would spam clients.
#[cfg(target_os = "linux")]
fn diff(old: &PlaybackState, new: &PlaybackState) -> Vec<Property> {
    let mut out = Vec::new();
    if old.status != new.status {
        out.push(Property::PlaybackStatus(new.status));
    }
    let old_meta = old.to_metadata();
    let new_meta = new.to_metadata();
    if old_meta != new_meta {
        out.push(Property::Metadata(new_meta));
    }
    if old.volume != new.volume {
        out.push(Property::Volume(new.volume));
    }
    if old.shuffle != new.shuffle {
        out.push(Property::Shuffle(new.shuffle));
    }
    if old.loop_status != new.loop_status {
        out.push(Property::LoopStatus(new.loop_status));
    }
    if old.has_next != new.has_next {
        out.push(Property::CanGoNext(new.has_next));
    }
    if old.has_previous != new.has_previous {
        out.push(Property::CanGoPrevious(new.has_previous));
    }
    if old.has_track() != new.has_track() {
        out.push(Property::CanPlay(new.has_track()));
        out.push(Property::CanPause(new.has_track()));
    }
    if old.can_seek() != new.can_seek() {
        out.push(Property::CanSeek(new.can_seek()));
    }
    out
}

/// Commands the desktop side can ask of the webview. Flat, tagged, camelCase —
/// shared by Linux MPRIS, Windows SMTC, and macOS Now Playing controls.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MediaCommand {
    Play,
    Pause,
    PlayPause,
    Stop,
    Next,
    Previous,
    Seek { offset_ms: i64 },
    SetPosition { position_ms: i64 },
    SetVolume { volume: f64 },
    SetShuffle { shuffle: bool },
    SetRepeat { repeat: RepeatMode },
    OpenUri { uri: String },
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn is_supported_uri(uri: &str) -> bool {
    uri.starts_with("http://") || uri.starts_with("https://")
}

/// Shared implementation behind the D-Bus interface traits: reads the snapshot,
/// forwards desktop commands to the webview as `media-command` events.
#[cfg(target_os = "linux")]
struct MprisImpl {
    shared: Arc<RwLock<PlaybackState>>,
    app: AppHandle,
}

#[cfg(target_os = "linux")]
impl MprisImpl {
    fn snapshot(&self) -> PlaybackState {
        self.shared
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// No await while a lock guard is live; emit only after releasing.
    fn send(&self, command: MediaCommand) {
        if let Err(err) = self.app.emit(MEDIA_EVENT, command) {
            tracing::warn!(%err, "mpris: failed to emit media-command");
        }
    }
}

#[cfg(target_os = "linux")]
impl RootInterface for MprisImpl {
    async fn raise(&self) -> fdo::Result<()> {
        Ok(()) // CanRaise = false — desktop shells should not call this
    }

    async fn quit(&self) -> fdo::Result<()> {
        Ok(()) // CanQuit = false
    }

    async fn can_quit(&self) -> fdo::Result<bool> {
        Ok(false)
    }

    async fn fullscreen(&self) -> fdo::Result<bool> {
        Ok(false)
    }

    async fn set_fullscreen(&self, _fullscreen: bool) -> zbus::Result<()> {
        Ok(())
    }

    async fn can_set_fullscreen(&self) -> fdo::Result<bool> {
        Ok(false)
    }

    async fn can_raise(&self) -> fdo::Result<bool> {
        Ok(false)
    }

    async fn has_track_list(&self) -> fdo::Result<bool> {
        Ok(false)
    }

    async fn identity(&self) -> fdo::Result<String> {
        Ok(IDENTITY.to_string())
    }

    async fn desktop_entry(&self) -> fdo::Result<String> {
        Ok(DESKTOP_ENTRY.to_string())
    }

    async fn supported_uri_schemes(&self) -> fdo::Result<Vec<String>> {
        Ok(vec!["http".to_string(), "https".to_string()])
    }

    async fn supported_mime_types(&self) -> fdo::Result<Vec<String>> {
        Ok(vec![
            "audio/mpeg".to_string(),
            "audio/mp4".to_string(),
            "audio/flac".to_string(),
            "audio/ogg".to_string(),
            "audio/x-wav".to_string(),
        ])
    }
}

#[cfg(target_os = "linux")]
impl PlayerInterface for MprisImpl {
    async fn next(&self) -> fdo::Result<()> {
        self.send(MediaCommand::Next);
        Ok(())
    }

    async fn previous(&self) -> fdo::Result<()> {
        self.send(MediaCommand::Previous);
        Ok(())
    }

    async fn pause(&self) -> fdo::Result<()> {
        self.send(MediaCommand::Pause);
        Ok(())
    }

    async fn play_pause(&self) -> fdo::Result<()> {
        self.send(MediaCommand::PlayPause);
        Ok(())
    }

    async fn stop(&self) -> fdo::Result<()> {
        self.send(MediaCommand::Stop);
        Ok(())
    }

    async fn play(&self) -> fdo::Result<()> {
        self.send(MediaCommand::Play);
        Ok(())
    }

    async fn seek(&self, offset: Time) -> fdo::Result<()> {
        let state = self.snapshot();
        match seek_target(state.position_ms, offset.as_millis(), state.duration_ms) {
            SeekOutcome::Position(position_ms) => {
                self.send(MediaCommand::SetPosition { position_ms })
            }
            SeekOutcome::Next => self.send(MediaCommand::Next),
        }
        Ok(())
    }

    async fn set_position(&self, track_id: TrackId, position: Time) -> fdo::Result<()> {
        let state = self.snapshot();
        if let Some(position_ms) =
            set_position_target(&state, &track_id.to_string(), position.as_millis())
        {
            self.send(MediaCommand::SetPosition { position_ms });
        }
        Ok(())
    }

    async fn open_uri(&self, uri: String) -> fdo::Result<()> {
        if is_supported_uri(&uri) {
            self.send(MediaCommand::OpenUri { uri });
        }
        Ok(())
    }

    async fn playback_status(&self) -> fdo::Result<PlaybackStatus> {
        Ok(self.snapshot().status)
    }

    async fn loop_status(&self) -> fdo::Result<LoopStatus> {
        Ok(self.snapshot().loop_status)
    }

    async fn set_loop_status(&self, loop_status: LoopStatus) -> zbus::Result<()> {
        // Local echo so a `Get` right after `Set` agrees; the frontend's next
        // report either confirms it or corrects us via `diff`.
        self.shared
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .loop_status = loop_status;
        let repeat = match loop_status {
            LoopStatus::None => RepeatMode::Off,
            LoopStatus::Playlist => RepeatMode::All,
            LoopStatus::Track => RepeatMode::One,
        };
        self.send(MediaCommand::SetRepeat { repeat });
        Ok(())
    }

    async fn rate(&self) -> fdo::Result<PlaybackRate> {
        Ok(1.0)
    }

    async fn set_rate(&self, rate: PlaybackRate) -> zbus::Result<()> {
        // MinimumRate == MaximumRate == 1.0 tells clients not to bother; any
        // other value is ignored rather than honoured (we don't resample audio).
        let _ = rate;
        Ok(())
    }

    async fn shuffle(&self) -> fdo::Result<bool> {
        Ok(self.snapshot().shuffle)
    }

    async fn set_shuffle(&self, shuffle: bool) -> zbus::Result<()> {
        self.shared
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .shuffle = shuffle;
        self.send(MediaCommand::SetShuffle { shuffle });
        Ok(())
    }

    async fn metadata(&self) -> fdo::Result<Metadata> {
        Ok(self.snapshot().to_metadata())
    }

    async fn volume(&self) -> fdo::Result<Volume> {
        Ok(self.snapshot().volume)
    }

    async fn set_volume(&self, volume: Volume) -> zbus::Result<()> {
        let volume = clamp_volume(volume);
        self.shared
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .volume = volume;
        self.send(MediaCommand::SetVolume { volume });
        Ok(())
    }

    async fn position(&self) -> fdo::Result<Time> {
        Ok(Time::from_millis(self.snapshot().position_ms))
    }

    async fn minimum_rate(&self) -> fdo::Result<PlaybackRate> {
        Ok(1.0)
    }

    async fn maximum_rate(&self) -> fdo::Result<PlaybackRate> {
        Ok(1.0)
    }

    async fn can_go_next(&self) -> fdo::Result<bool> {
        Ok(self.snapshot().has_next)
    }

    async fn can_go_previous(&self) -> fdo::Result<bool> {
        Ok(self.snapshot().has_previous)
    }

    async fn can_play(&self) -> fdo::Result<bool> {
        Ok(self.snapshot().has_track())
    }

    async fn can_pause(&self) -> fdo::Result<bool> {
        Ok(self.snapshot().has_track())
    }

    async fn can_seek(&self) -> fdo::Result<bool> {
        Ok(self.snapshot().can_seek())
    }

    async fn can_control(&self) -> fdo::Result<bool> {
        Ok(true)
    }
}

/// Managed state: the shared snapshot plus (when a session bus existed) the
/// live `Server`. Without a bus both are inert and everything still works.
#[cfg(target_os = "linux")]
pub struct MprisHandle {
    shared: Arc<RwLock<PlaybackState>>,
    server: Option<Server<MprisImpl>>,
}

#[cfg(target_os = "linux")]
impl MprisHandle {
    pub fn init(app: &AppHandle) -> Self {
        let shared = Arc::new(RwLock::new(PlaybackState::default()));
        let imp = MprisImpl {
            shared: Arc::clone(&shared),
            app: app.clone(),
        };
        // Session-bus connect can hang on a stale address (tcp: black hole);
        // bound it so startup can never stall. Failure is non-fatal.
        let server = tauri::async_runtime::block_on(async {
            tokio::time::timeout(SERVER_INIT_TIMEOUT, Server::new(BUS_NAME_SUFFIX, imp))
                .await
                .unwrap_or_else(|_| Err(zbus::Error::Address("MPRIS init timed out".into())))
        });
        Self::from_result(shared, server)
    }

    /// Seam between `Server::new` and the handle: logs once on failure and
    /// degrades to `server = None` instead of panicking (CI, headless, name
    /// already taken by a second instance).
    fn from_result(
        shared: Arc<RwLock<PlaybackState>>,
        server: zbus::Result<Server<MprisImpl>>,
    ) -> Self {
        let server = match server {
            Ok(server) => Some(server),
            Err(err) => {
                tracing::warn!(
                    %err,
                    "MPRIS unavailable — desktop media keys will not control Resonance"
                );
                None
            }
        };
        Self { shared, server }
    }

    /// Apply a frontend snapshot: update the mirror, then announce only what
    /// actually changed (`PropertiesChanged`) plus `Seeked` when asked to.
    pub async fn apply(&self, report: PlaybackReport) {
        let seeked = report.seeked;
        let (props, position) = {
            let mut guard = self.shared.write().unwrap_or_else(PoisonError::into_inner);
            let old = guard.clone();
            *guard = PlaybackState::from_report(report);
            let props = diff(&old, &guard);
            (props, guard.position_ms)
        };
        let Some(server) = &self.server else {
            return;
        };
        if !props.is_empty() {
            if let Err(err) = server.properties_changed(props).await {
                tracing::warn!(%err, "mpris: PropertiesChanged emission failed");
            }
        }
        if seeked {
            if let Err(err) = server
                .emit(Signal::Seeked {
                    position: Time::from_millis(position),
                })
                .await
            {
                tracing::warn!(%err, "mpris: Seeked emission failed");
            }
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Windows & macOS: native SMTC / MPNowPlayingInfoCenter via souvlaki.
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(any(target_os = "windows", target_os = "macos"))]
#[derive(Debug, Clone, PartialEq, Eq)]
struct MetadataFingerprint {
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    art_url: Option<String>,
    duration_ms: u64,
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn desktop_non_empty(s: Option<String>) -> Option<String> {
    s.and_then(|v| {
        let trimmed = v.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn map_souvlaki_event(event: souvlaki::MediaControlEvent) -> Option<MediaCommand> {
    const STEP_SEEK_MS: i64 = 10_000;
    match event {
        souvlaki::MediaControlEvent::Play => Some(MediaCommand::Play),
        souvlaki::MediaControlEvent::Pause => Some(MediaCommand::Pause),
        souvlaki::MediaControlEvent::Toggle => Some(MediaCommand::PlayPause),
        souvlaki::MediaControlEvent::Stop => Some(MediaCommand::Stop),
        souvlaki::MediaControlEvent::Next => Some(MediaCommand::Next),
        souvlaki::MediaControlEvent::Previous => Some(MediaCommand::Previous),
        souvlaki::MediaControlEvent::Seek(direction) => {
            let offset_ms = match direction {
                souvlaki::SeekDirection::Forward => STEP_SEEK_MS,
                souvlaki::SeekDirection::Backward => -STEP_SEEK_MS,
            };
            Some(MediaCommand::Seek { offset_ms })
        }
        souvlaki::MediaControlEvent::SeekBy(direction, delta) => {
            let mag = i64::try_from(delta.as_millis()).unwrap_or(i64::MAX);
            let offset_ms = match direction {
                souvlaki::SeekDirection::Forward => mag,
                souvlaki::SeekDirection::Backward => -mag,
            };
            Some(MediaCommand::Seek { offset_ms })
        }
        souvlaki::MediaControlEvent::SetPosition(pos) => Some(MediaCommand::SetPosition {
            position_ms: i64::try_from(pos.0.as_millis()).unwrap_or(i64::MAX),
        }),
        souvlaki::MediaControlEvent::SetVolume(volume) => Some(MediaCommand::SetVolume {
            volume: if volume.is_finite() {
                volume.clamp(0.0, 1.0)
            } else {
                1.0
            },
        }),
        souvlaki::MediaControlEvent::OpenUri(uri) if is_supported_uri(&uri) => {
            Some(MediaCommand::OpenUri { uri })
        }
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn windows_hwnd(app: &AppHandle) -> Option<*mut std::ffi::c_void> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let window = app.get_webview_window("main")?;
    let handle = window.window_handle().ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get() as *mut std::ffi::c_void),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
fn windows_hwnd(_app: &AppHandle) -> Option<*mut std::ffi::c_void> {
    None
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
struct DesktopMediaBridge {
    controls: souvlaki::MediaControls,
    last_metadata: Option<MetadataFingerprint>,
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub struct MprisHandle {
    bridge: Option<Mutex<DesktopMediaBridge>>,
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
impl MprisHandle {
    pub fn init(app: &AppHandle) -> Self {
        let hwnd = windows_hwnd(app);
        #[cfg(target_os = "windows")]
        if hwnd.is_none() {
            tracing::warn!("Windows SMTC skipped — main window HWND unavailable at startup");
            return Self { bridge: None };
        }

        let config = souvlaki::PlatformConfig {
            dbus_name: "resonance",
            display_name: "Resonance",
            hwnd,
        };
        let mut controls = match souvlaki::MediaControls::new(config) {
            Ok(c) => c,
            Err(err) => {
                tracing::warn!(?err, "OS media controls unavailable — running degraded");
                return Self { bridge: None };
            }
        };

        let emitter = app.clone();
        if let Err(err) = controls.attach(move |event| {
            if let Some(command) = map_souvlaki_event(event) {
                if let Err(emit_err) = emitter.emit(MEDIA_EVENT, command) {
                    tracing::warn!(%emit_err, "os_media: failed to emit media-command");
                }
            }
        }) {
            tracing::warn!(?err, "OS media attach failed — running degraded");
            return Self { bridge: None };
        }

        Self {
            bridge: Some(Mutex::new(DesktopMediaBridge {
                controls,
                last_metadata: None,
            })),
        }
    }

    pub async fn apply(&self, report: PlaybackReport) {
        let Some(bridge) = &self.bridge else {
            return;
        };
        let mut guard = bridge.lock().unwrap_or_else(PoisonError::into_inner);
        let title = desktop_non_empty(report.title);
        let artist = desktop_non_empty(report.artist);
        let album = desktop_non_empty(report.album);
        let art_url = desktop_non_empty(report.cover_url);
        let duration_ms = report.duration_ms;
        let position_ms = if duration_ms > 0 && report.position_ms > duration_ms {
            duration_ms
        } else {
            report.position_ms
        };

        let fingerprint = MetadataFingerprint {
            title: title.clone(),
            artist: artist.clone(),
            album: album.clone(),
            art_url: art_url.clone(),
            duration_ms,
        };

        if guard.last_metadata.as_ref() != Some(&fingerprint) {
            let meta = souvlaki::MediaMetadata {
                title: fingerprint.title.as_deref(),
                artist: fingerprint.artist.as_deref(),
                album: fingerprint.album.as_deref(),
                cover_url: fingerprint.art_url.as_deref(),
                duration: (duration_ms > 0).then(|| Duration::from_millis(duration_ms)),
            };
            if let Err(err) = guard.controls.set_metadata(meta) {
                tracing::warn!(?err, "os_media: set_metadata failed");
            }
            guard.last_metadata = Some(fingerprint);
        }

        let progress = Some(souvlaki::MediaPosition(Duration::from_millis(position_ms)));
        let playback = match report.status {
            ReportStatus::Playing => souvlaki::MediaPlayback::Playing { progress },
            ReportStatus::Paused => souvlaki::MediaPlayback::Paused { progress },
            ReportStatus::Stopped => souvlaki::MediaPlayback::Stopped,
        };
        if let Err(err) = guard.controls.set_playback(playback) {
            tracing::warn!(?err, "os_media: set_playback failed");
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Mobile / other targets: same command signature, inert body.
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
pub struct MprisHandle;

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
impl MprisHandle {
    pub fn init(app: &AppHandle) -> Self {
        let _ = app;
        Self
    }

    pub async fn apply(&self, report: PlaybackReport) {
        let _ = report;
    }
}

/// Frontend → backend: the only invoke MPRIS adds. Optional keys may be
/// omitted entirely (Tauri deserializes missing `Option` args as `None`);
/// `status` is required and validated at the boundary (unknown value → the
/// invoke is rejected, never partially applied).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn report_playback_state(
    mpris: State<'_, MprisHandle>,
    covers: State<'_, CoverCache>,
    status: ReportStatus,
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    duration_ms: Option<u64>,
    position_ms: Option<u64>,
    cover_url: Option<String>,
    volume: Option<f64>,
    shuffle: Option<bool>,
    repeat: Option<RepeatMode>,
    track_id: Option<String>,
    has_next: Option<bool>,
    has_previous: Option<bool>,
    seeked: Option<bool>,
) -> AppResult<()> {
    let report = PlaybackReport {
        status,
        title,
        artist,
        album,
        duration_ms: duration_ms.unwrap_or(0),
        position_ms: position_ms.unwrap_or(0),
        cover_url: resolve_art_url(cover_url.as_deref(), covers.covers_dir()),
        volume: volume.unwrap_or(1.0),
        shuffle: shuffle.unwrap_or(false),
        repeat: repeat.unwrap_or(RepeatMode::Off),
        track_id,
        has_next: has_next.unwrap_or(true),
        has_previous: has_previous.unwrap_or(true),
        seeked: seeked.unwrap_or(false),
    };
    mpris.apply(report).await;
    Ok(())
}

// Status/repeat enums and the cover-URL mapper are exercised on every OS; the
// D-Bus state machine only exists on Linux, so its tests gate with it.
#[cfg(all(test, target_os = "linux"))]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn report_status_deserializes_lowercase_only() {
        assert_eq!(
            serde_json::from_str::<ReportStatus>("\"playing\"").unwrap(),
            ReportStatus::Playing
        );
        assert_eq!(
            serde_json::from_str::<ReportStatus>("\"paused\"").unwrap(),
            ReportStatus::Paused
        );
        assert_eq!(
            serde_json::from_str::<ReportStatus>("\"stopped\"").unwrap(),
            ReportStatus::Stopped
        );
        assert!(serde_json::from_str::<ReportStatus>("\"Playing\"").is_err());
        assert!(serde_json::from_str::<ReportStatus>("\"buffering\"").is_err());
    }

    #[test]
    fn repeat_mode_serializes_to_frontend_vocabulary() {
        assert_eq!(
            serde_json::to_value(RepeatMode::Off).unwrap(),
            serde_json::json!("off")
        );
        assert_eq!(
            serde_json::to_value(RepeatMode::All).unwrap(),
            serde_json::json!("all")
        );
        assert_eq!(
            serde_json::to_value(RepeatMode::One).unwrap(),
            serde_json::json!("one")
        );
        assert!(serde_json::from_str::<RepeatMode>("\"none\"").is_err());
    }

    #[test]
    fn media_command_json_contract() {
        assert_eq!(
            serde_json::to_value(MediaCommand::PlayPause).unwrap(),
            serde_json::json!({"action": "playPause"})
        );
        assert_eq!(
            serde_json::to_value(MediaCommand::Seek { offset_ms: -15_000 }).unwrap(),
            serde_json::json!({"action": "seek", "offsetMs": -15_000})
        );
        assert_eq!(
            serde_json::to_value(MediaCommand::SetPosition {
                position_ms: 42_000
            })
            .unwrap(),
            serde_json::json!({"action": "setPosition", "positionMs": 42_000})
        );
        assert_eq!(
            serde_json::to_value(MediaCommand::SetVolume { volume: 0.5 }).unwrap(),
            serde_json::json!({"action": "setVolume", "volume": 0.5})
        );
        assert_eq!(
            serde_json::to_value(MediaCommand::SetRepeat {
                repeat: RepeatMode::One
            })
            .unwrap(),
            serde_json::json!({"action": "setRepeat", "repeat": "one"})
        );
        assert_eq!(
            serde_json::to_value(MediaCommand::OpenUri {
                uri: "https://example.com/x".into()
            })
            .unwrap(),
            serde_json::json!({"action": "openUri", "uri": "https://example.com/x"})
        );
    }

    #[test]
    fn clamp_volume_bounds_and_nan() {
        assert_eq!(clamp_volume(0.5), 0.5);
        assert_eq!(clamp_volume(-3.0), 0.0);
        assert_eq!(clamp_volume(9.0), 1.0);
        assert_eq!(clamp_volume(f64::NAN), 1.0);
    }

    #[test]
    fn from_report_maps_status_repeat_and_clamps_position() {
        let state = PlaybackState::from_report(PlaybackReport {
            status: ReportStatus::Playing,
            title: Some("Song".into()),
            duration_ms: 100_000,
            position_ms: 500_000, // past the end → clamped
            volume: 7.0,          // → 1.0
            repeat: RepeatMode::One,
            ..Default::default()
        });
        assert_eq!(state.status, PlaybackStatus::Playing);
        assert_eq!(state.loop_status, LoopStatus::Track);
        assert_eq!(state.duration_ms, 100_000);
        assert_eq!(state.position_ms, 100_000);
        assert_eq!(state.volume, 1.0);
        assert!(state.has_track());
        assert!(state.can_seek());
        // Empty strings count as "no track info", not as a blank title.
        let blank = PlaybackState::from_report(PlaybackReport {
            title: Some("   ".into()),
            ..Default::default()
        });
        assert!(!blank.has_track());
        assert_eq!(blank.status, PlaybackStatus::Stopped);
        assert_eq!(blank.loop_status, LoopStatus::None);
        assert!(blank.has_next && blank.has_previous);
    }

    #[test]
    fn metadata_carries_all_published_fields() {
        let state = PlaybackState {
            title: Some("Never Gonna".into()),
            artist: Some("Rick Astley".into()),
            album: Some("Whenever You Need Somebody".into()),
            duration_ms: 213_000,
            art_url: Some("file:///tmp/cover.jpg".into()),
            track_id: Some("1234".into()),
            ..Default::default()
        };
        let meta = state.to_metadata();
        assert_eq!(meta.title(), Some("Never Gonna"));
        assert_eq!(meta.artist(), Some(vec!["Rick Astley".to_string()]));
        assert_eq!(meta.album(), Some("Whenever You Need Somebody"));
        assert_eq!(meta.length().map(|t| t.as_millis()), Some(213_000 * 1000));
        assert_eq!(meta.art_url().as_deref(), Some("file:///tmp/cover.jpg"));
        assert_eq!(
            meta.trackid().map(|t| t.to_string()),
            Some("/org/mpris/MediaPlayer2/track/_1234".to_string())
        );
    }

    #[test]
    fn metadata_empty_without_a_track() {
        let meta = PlaybackState::default().to_metadata();
        assert!(meta.title().is_none());
        assert!(meta.artist().is_none());
        assert!(meta.trackid().is_none());
        assert!(meta.length().is_none());
    }

    #[test]
    fn track_path_sanitizes_to_a_valid_object_path() {
        let path_of = |track_id: Option<&str>| {
            PlaybackState {
                track_id: track_id.map(str::to_string),
                ..Default::default()
            }
            .track_path()
        };
        assert_eq!(path_of(Some("1234")), "/org/mpris/MediaPlayer2/track/_1234");
        // D-Bus path elements only allow [A-Za-z0-9_]: '-' is dropped.
        assert_eq!(
            path_of(Some("abc-DEF_9")),
            "/org/mpris/MediaPlayer2/track/abcDEF_9"
        );
        assert_eq!(
            path_of(Some("../..//evil")),
            "/org/mpris/MediaPlayer2/track/evil"
        );
        assert_eq!(path_of(None), "/org/mpris/MediaPlayer2/track/unknown");
        // Result is always parseable as a TrackId.
        assert!(TrackId::try_from(path_of(Some("1234"))).is_ok());
    }

    #[test]
    fn seek_target_within_negative_and_past_end() {
        assert!(matches!(
            seek_target(10_000, 5_000, 60_000),
            SeekOutcome::Position(15_000)
        ));
        assert!(matches!(
            seek_target(10_000, -50_000, 60_000),
            SeekOutcome::Position(0)
        ));
        assert!(matches!(
            seek_target(55_000, 10_000, 60_000),
            SeekOutcome::Next
        ));
        // Unknown duration: never "next", just land on the target.
        assert!(matches!(
            seek_target(10_000, 5_000, 0),
            SeekOutcome::Position(15_000)
        ));
    }

    #[test]
    fn set_position_validation_stale_and_out_of_range() {
        let state = PlaybackState {
            duration_ms: 60_000,
            track_id: Some("42".into()),
            ..Default::default()
        };
        let current = state.track_path();
        // Current track, in range → accept.
        assert_eq!(set_position_target(&state, &current, 30_000), Some(30_000));
        // Stale track id (song already changed) → ignore.
        assert_eq!(
            set_position_target(&state, "/org/mpris/MediaPlayer2/track/_41", 30_000),
            None
        );
        // Past the end → ignore.
        assert_eq!(set_position_target(&state, &current, 90_000), None);
        // Negative → clamp to 0.
        assert_eq!(set_position_target(&state, &current, -5), Some(0));
    }

    #[test]
    fn diff_reports_only_changed_properties() {
        let old = PlaybackState::default();
        assert!(diff(&old, &old).is_empty());

        let mut new = old.clone();
        new.status = PlaybackStatus::Playing;
        assert_eq!(
            diff(&old, &new),
            vec![Property::PlaybackStatus(PlaybackStatus::Playing)]
        );

        let mut new = old.clone();
        new.volume = 0.25;
        assert_eq!(diff(&old, &new), vec![Property::Volume(0.25)]);

        let mut new = old.clone();
        new.title = Some("T".into());
        let props = diff(&old, &new);
        // Metadata + the capability flags that depend on "a track exists".
        assert!(props.iter().any(|p| matches!(p, Property::Metadata(_))));
        assert!(props.iter().any(|p| matches!(p, Property::CanPlay(true))));
        assert!(props.iter().any(|p| matches!(p, Property::CanPause(true))));
    }

    #[test]
    fn diff_never_emits_position_property() {
        let old = PlaybackState::default();
        let mut new = old.clone();
        new.position_ms = 12_345;
        assert!(diff(&old, &new).is_empty());
    }

    #[test]
    fn resolve_art_url_passes_through_fetchable_schemes() {
        assert_eq!(
            resolve_art_url(Some("https://example.com/a.jpg"), Path::new("/tmp")),
            Some("https://example.com/a.jpg".to_string())
        );
        assert_eq!(
            resolve_art_url(Some("http://example.com/a.jpg"), Path::new("/tmp")),
            Some("http://example.com/a.jpg".to_string())
        );
        assert_eq!(
            resolve_art_url(Some("data:image/png;base64,AAAA"), Path::new("/tmp")),
            Some("data:image/png;base64,AAAA".to_string())
        );
        assert_eq!(resolve_art_url(None, Path::new("/tmp")), None);
        assert_eq!(resolve_art_url(Some("  "), Path::new("/tmp")), None);
        // A non-webfetchable scheme we don't map → omitted, not leaked raw.
        assert_eq!(
            resolve_art_url(Some("file:///etc/passwd"), Path::new("/tmp")),
            None
        );
    }

    #[test]
    fn resolve_art_url_maps_cached_cover_to_file_url() {
        let dir = std::env::temp_dir().join(format!("resonance-mpris-art-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("abc_300.img"), b"jpg").unwrap();

        let url = resolve_art_url(Some("cover://localhost/abc?size=300"), &dir);
        assert_eq!(url, Some(format!("file://{}/abc_300.img", dir.display())));

        // Not cached yet → omitted (the next tick re-resolves).
        assert_eq!(
            resolve_art_url(Some("cover://localhost/missing?size=300"), &dir),
            None
        );
        // Traversal in the id is rejected by safe_cover_path.
        assert_eq!(
            resolve_art_url(Some("cover://localhost/..%2Fx?size=300"), &dir),
            None
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn file_url_percent_encodes_segments() {
        assert_eq!(
            file_url(Path::new("/tmp/a dir/b c.img")),
            "file:///tmp/a%20dir/b%20c.img"
        );
    }

    #[test]
    fn degraded_server_keeps_commands_working() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let shared = Arc::new(RwLock::new(PlaybackState::default()));
        let handle = MprisHandle::from_result(
            Arc::clone(&shared),
            Err(zbus::Error::Address("unix:path=/nonexistent".into())),
        );
        assert!(handle.server.is_none());

        runtime.block_on(handle.apply(PlaybackReport {
            status: ReportStatus::Playing,
            title: Some("Song".into()),
            position_ms: 1_000,
            ..Default::default()
        }));

        // The mirror still updates — desktop queries would see consistent state.
        let state = shared.read().unwrap();
        assert_eq!(state.status, PlaybackStatus::Playing);
        assert_eq!(state.position_ms, 1_000);
    }
}

#[cfg(all(test, any(target_os = "windows", target_os = "macos")))]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod desktop_media_tests {
    use super::*;

    #[test]
    fn souvlaki_events_map_to_shared_media_commands() {
        assert_eq!(
            map_souvlaki_event(souvlaki::MediaControlEvent::Play),
            Some(MediaCommand::Play)
        );
        assert_eq!(
            map_souvlaki_event(souvlaki::MediaControlEvent::Toggle),
            Some(MediaCommand::PlayPause)
        );
        assert_eq!(
            map_souvlaki_event(souvlaki::MediaControlEvent::SeekBy(
                souvlaki::SeekDirection::Backward,
                Duration::from_secs(15)
            )),
            Some(MediaCommand::Seek { offset_ms: -15_000 })
        );
        assert_eq!(
            map_souvlaki_event(souvlaki::MediaControlEvent::SetPosition(
                souvlaki::MediaPosition(Duration::from_secs(42))
            )),
            Some(MediaCommand::SetPosition {
                position_ms: 42_000
            })
        );
        assert_eq!(
            map_souvlaki_event(souvlaki::MediaControlEvent::OpenUri(
                "file:///etc/passwd".into()
            )),
            None
        );
    }
}
