//! The native desktop shell — the first one.
//!
//! Everything this window shows comes from `resonance-core`: the servers from
//! the OS keychain, the library from the local SQLite store, the search from
//! the same FTS5 query the webview uses. The shell's own job is the pixels.
//!
//! It is deliberately small. A shell that grew domain logic would be the
//! drift ADR-0011 exists to prevent, so this file holds three things and no
//! more: a view model, a set of commands, and a layout.
//!
//! ```text
//! cargo run -p resonance-desktop
//! ```

mod playback;

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;
use resonance_core::core::{Core, CorePaths};
use resonance_core::credentials::{CredentialStore, StoredServer};
use resonance_core::queries::{AlbumRow, SearchResultsPage};
use resonance_core::ReplayGainMode;
use resonance_keychain::KeychainStore;

use playback::{Command, Playback};

/// What the window is showing right now.
enum View {
    /// No server has been chosen yet, or none is stored.
    Servers,
    /// A server is chosen and its library is on screen.
    Library,
}

struct App {
    core: Arc<Core>,
    store: KeychainStore,
    runtime: tokio::runtime::Runtime,
    /// Which ReplayGain tags to normalise with — the listener's preference.
    replay_gain_mode: ReplayGainMode,

    /// The playback machinery, once the output device is open.
    playback: Option<Playback>,

    view: View,
    servers: Vec<StoredServer>,
    selected: Option<String>,

    /// The connect form.
    server_url: String,
    username: String,
    password: String,

    albums: Vec<AlbumRow>,
    search: String,
    results: Option<SearchResultsPage>,

    status: String,
    error: Option<String>,
    busy: bool,
}

impl App {
    fn new(
        core: Arc<Core>,
        store: KeychainStore,
        runtime: tokio::runtime::Runtime,
        replay_gain_mode: ReplayGainMode,
    ) -> Self {
        let mut app = Self {
            core,
            store,
            runtime,
            replay_gain_mode,
            playback: None,
            view: View::Servers,
            servers: Vec::new(),
            selected: None,
            server_url: String::new(),
            username: String::new(),
            password: String::new(),
            albums: Vec::new(),
            search: String::new(),
            results: None,
            status: "Starting…".into(),
            error: None,
            busy: false,
        };
        app.reload_servers();
        // One stored server is the common case: open it rather than asking
        // again on every launch.
        if app.servers.len() == 1 {
            let id = app.servers[0].id.clone();
            app.open_server(&id);
        }
        app
    }

    /// Read the keychain: the servers the user has already logged into.
    fn reload_servers(&mut self) {
        match self.store.list() {
            Ok(servers) => {
                self.servers = servers;
                if self.servers.is_empty() {
                    self.view = View::Servers;
                    self.status = "No server yet — connect one to begin.".into();
                } else {
                    self.status = format!("{} server(s) in the keychain.", self.servers.len());
                }
            }
            Err(e) => {
                self.error = Some(format!("The keychain could not be read: {e}"));
            }
        }
    }

    /// Adopt a stored server: restore its credentials, scope the store to it,
    /// and load the library.
    fn open_server(&mut self, id: &str) {
        self.busy = true;
        let restored = self.core.restore(&self.store, id);
        self.busy = false;
        match restored {
            Ok(auth) => {
                self.selected = Some(id.to_string());
                self.view = View::Library;
                self.status = format!("Connected to {}", auth.server_url);
                self.load_albums();
            }
            Err(e) => self.error = Some(format!("Could not restore that server: {e}")),
        }
    }

    /// Sync, then read the library back.
    fn load_albums(&mut self) {
        self.busy = true;
        let synced = self.runtime.block_on(self.core.sync_all());
        let albums = self.runtime.block_on(self.core.albums(Some(200), Some(0)));
        self.busy = false;
        if let Err(e) = synced {
            self.error = Some(format!("Sync failed: {e}"));
        }
        match albums {
            Ok(albums) => {
                self.albums = albums;
                self.status = format!("{} albums.", self.albums.len());
            }
            Err(e) => self.error = Some(format!("Could not read the library: {e}")),
        }
    }

    /// Log in and remember the credentials.
    fn connect(&mut self) {
        if self.server_url.trim().is_empty() || self.username.trim().is_empty() {
            self.error = Some("A server URL and a username are needed.".into());
            return;
        }
        self.busy = true;
        let url = self.server_url.trim().to_string();
        let user = self.username.trim().to_string();
        let password = self.password.clone();
        let store = self.store.clone();
        let core = self.core.clone();
        let outcome = self.runtime.block_on(async move {
            core.connect_and_store(&store, &url, &user, &password, false)
                .await
        });
        self.busy = false;
        match outcome {
            Ok(stored) => {
                self.password.clear();
                self.error = None;
                self.reload_servers();
                self.open_server(&stored.id);
            }
            Err(e) => self.error = Some(format!("Could not sign in: {e}")),
        }
    }

    fn run_search(&mut self) {
        if self.search.trim().is_empty() {
            self.results = None;
            return;
        }
        let query = self.search.clone();
        self.results = self
            .runtime
            .block_on(self.core.search(&query, Some(30), Some(0)))
            .ok();
    }

    /// Open the output device, once, and start the player.
    ///
    /// The engine is the core's, and so is the device behind it — the shell
    /// only asks for sound. The worker thread behind it is what keeps the
    /// window responsive: loading a track fetches bytes over the network, and
    /// a window that freezes while it does is a broken window.
    fn ensure_player(&mut self) -> bool {
        if self.playback.is_some() {
            return true;
        }
        match Playback::start(self.core.clone(), &self.runtime.handle().clone()) {
            Ok(playback) => {
                // The mode is the listener's; the rule that applies it is the
                // core's. The player is the only thing that needs to know.
                playback.set_replay_gain_mode(self.replay_gain_mode);
                self.playback = Some(playback);
                true
            }
            Err(message) => {
                self.error = Some(message);
                false
            }
        }
    }

    /// Ask the player to do something, without waiting for it.
    fn send(&mut self, command: Command) {
        if !self.ensure_player() {
            return;
        }
        self.busy = true;
        if let Some(playback) = &self.playback {
            playback.send(command);
        }
    }

    /// Take whatever the player has finished, so the window can say so.
    fn collect_answers(&mut self) {
        let Some(playback) = &self.playback else {
            return;
        };
        while let Some(outcome) = playback.take_answer() {
            self.busy = false;
            match outcome {
                Ok(()) => {
                    self.error = None;
                    if let Some(track) = playback.snapshot().now_playing {
                        self.status = format!("Playing \u{201c}{}\u{201d}.", track.title);
                    }
                }
                Err(message) => self.error = Some(message),
            }
        }
    }
}

fn main() -> eframe::Result {
    let replay_gain_mode = replay_gain_mode_from_args(std::env::args().skip(1));
    // The database and the covers live where the app already keeps them, so
    // both shells read the same library: the core never resolves a path, and
    // the shell resolves it the way the app's identifier does.
    let data_dir = std::env::var("RESONANCE_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| xdg_dir("XDG_DATA_HOME", ".local/share").join(APP_IDENTIFIER));
    std::fs::create_dir_all(&data_dir).ok();

    let core = Core::open(CorePaths::new(data_dir.join("resonance.sqlite")))
        .map_err(|e| eframe::Error::AppCreation(Box::new(std::io::Error::other(e.to_string()))))?;

    let runtime = tokio::runtime::Runtime::new()
        .map_err(|e| eframe::Error::AppCreation(Box::new(std::io::Error::other(e.to_string()))))?;

    // The windowless mode exists so the shell can be driven by a script —
    // a smoke test, a CI job, a bug report's reproduction — and it drives the
    // *same* playback path the window does, so what it proves is what the
    // window does.
    if let Some(request) = Headless::from_args(std::env::args().skip(1)) {
        return match request.run(core, &runtime, replay_gain_mode) {
            Ok(()) => Ok(()),
            Err(message) => Err(eframe::Error::AppCreation(Box::new(std::io::Error::other(
                message,
            )))),
        };
    }

    let native_options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 760.0])
            .with_title("Resonance"),
        ..Default::default()
    };

    eframe::run_native(
        "Resonance",
        native_options,
        Box::new(|cc| {
            cc.egui_ctx.set_style_of(egui::Theme::Dark, style());
            Ok(Box::new(App::new(
                core.clone(),
                KeychainStore::shared(),
                runtime,
                replay_gain_mode,
            )))
        }),
    )
}

/// Which ReplayGain tags to normalise with — the listener's preference.
///
/// The default is the same one the webview ships with: the track's own tags.
fn replay_gain_mode_from_args(args: impl Iterator<Item = String>) -> ReplayGainMode {
    let args: Vec<String> = args.collect();
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--replay-gain" {
            match args.get(index + 1).map(String::as_str) {
                Some("off") => return ReplayGainMode::Off,
                Some("album") => return ReplayGainMode::Album,
                Some("track") => return ReplayGainMode::Track,
                _ => {}
            }
        }
        index += 1;
    }
    ReplayGainMode::default()
}

/// A windowless run: sign in to the stored server, play an album, and report
/// what is playing as it plays.
struct Headless {
    /// The album to play, or the first one in the library.
    album: Option<String>,
    /// How long to play before exiting.
    seconds: u64,
}

impl Headless {
    /// Read the arguments, if this is a windowless run at all.
    ///
    /// `--play` takes an *optional* album id — the next argument, unless it
    /// is another flag — and `--seconds` says how long to play for.
    fn from_args(args: impl Iterator<Item = String>) -> Option<Self> {
        let args: Vec<String> = args.collect();
        if !args.iter().any(|a| a == "--play") {
            return None;
        }
        let mut album = None;
        let mut seconds = 10u64;
        let mut index = 0;
        while index < args.len() {
            match args[index].as_str() {
                "--play" => {
                    // The album id is the next argument, unless that is
                    // another flag: `--play --seconds 10` plays the first
                    // album for ten seconds.
                    if let Some(next) = args.get(index + 1) {
                        if !next.starts_with("--") {
                            album = Some(next.clone());
                            index += 1;
                        }
                    }
                }
                "--seconds" => {
                    seconds = args
                        .get(index + 1)
                        .and_then(|value| value.parse().ok())
                        .unwrap_or(seconds);
                    index += 1;
                }
                _ => {}
            }
            index += 1;
        }
        Some(Self { album, seconds })
    }

    /// The run itself.
    fn run(
        &self,
        core: Arc<Core>,
        runtime: &tokio::runtime::Runtime,
        replay_gain_mode: ReplayGainMode,
    ) -> Result<(), String> {
        let store = KeychainStore::shared();
        let servers = store.list().map_err(|e| e.to_string())?;
        let server = servers
            .first()
            .ok_or("No server is stored — sign in with the window first.")?;
        let auth = core
            .restore(&store, &server.id)
            .map_err(|e| format!("Could not restore the server: {e}"))?;
        println!("server: {}", auth.server_url);

        // A failed sync is worth saying, but it is not fatal: the library is
        // already in the local store, and the point of this mode is to reach
        // the player.
        if let Err(e) = runtime.block_on(core.sync_all()) {
            println!("sync failed: {e}");
        }
        let albums = runtime
            .block_on(core.albums(Some(200), Some(0)))
            .map_err(|e| format!("The library could not be read: {e}"))?;
        println!("library: {} albums", albums.len());
        for album in &albums {
            println!("  {}  —  {}", album.name, album.artist);
        }

        let album_id = match &self.album {
            Some(id) => id.clone(),
            None => albums
                .first()
                .map(|album| album.id.clone())
                .ok_or("The library is empty.")?,
        };

        // What the core sees, so a failure says which of the two it was.
        println!(
            "scope: {}",
            core.db()
                .active_server_id()
                .map_err(|e| format!("The scope could not be read: {e}"))?
        );
        let tracks = runtime
            .block_on(core.tracks_for_album(&album_id))
            .map_err(|e| format!("The album could not be read: {e}"))?;
        println!("album {album_id} has {} tracks", tracks.len());

        let playback = Playback::start(core, &runtime.handle().clone())?;
        playback.set_replay_gain_mode(replay_gain_mode);
        // The very same command the window sends when its Play button is
        // pressed.
        playback.send(Command::PlayAlbum(album_id));

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(self.seconds);
        let mut last = String::new();
        while std::time::Instant::now() < deadline {
            if let Some(Err(message)) = playback.take_answer() {
                return Err(message);
            }
            playback.poll();
            let snapshot = playback.snapshot();
            if let Some(message) = &snapshot.error {
                // The core's fixed copy for the cause — never the failure's
                // own text.
                let line = format!("playback failed: {message}");
                if line != last {
                    println!("{line}");
                    last = line;
                }
            }
            if let Some(track) = &snapshot.now_playing {
                let gain = match snapshot.gain_db {
                    Some(gain) => format!("  [ReplayGain {gain:+.1} dB]"),
                    None => String::new(),
                };
                let line = format!(
                    "playing \u{201c}{}\u{201d} — {:.1}s / {:.1}s{}",
                    track.title,
                    snapshot.position,
                    snapshot.duration.unwrap_or(0.0),
                    gain
                );
                if line != last {
                    println!("{line}");
                    last = line;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        Ok(())
    }
}

/// The app's bundle identifier — the same one `tauri.conf.json` uses, so the
/// native shell and the webview app share one library.
const APP_IDENTIFIER: &str = "com.darkshadow.resonance";

/// An XDG directory, with the fallback the specification names.
fn xdg_dir(variable: &str, fallback: &str) -> PathBuf {
    if let Ok(value) = std::env::var(variable) {
        if !value.is_empty() {
            return PathBuf::from(value);
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(fallback)
}

/// The app's own palette: the warm charcoal of `design-tokens.css`, with the
/// tube amber as the one accent.
fn style() -> egui::Style {
    let mut style = egui::Style::default();
    style.visuals.panel_fill = egui::Color32::from_rgb(0x14, 0x12, 0x10);
    style.visuals.window_fill = egui::Color32::from_rgb(0x1c, 0x1a, 0x17);
    style.visuals.extreme_bg_color = egui::Color32::from_rgb(0x14, 0x12, 0x10);
    style.visuals.faint_bg_color = egui::Color32::from_rgb(0x25, 0x22, 0x20);
    style.visuals.widgets.inactive.weak_bg_fill = egui::Color32::from_rgb(0x25, 0x22, 0x20);
    style.visuals.widgets.hovered.weak_bg_fill = egui::Color32::from_rgb(0x2e, 0x2a, 0x26);
    style.visuals.widgets.active.weak_bg_fill = egui::Color32::from_rgb(0x37, 0x32, 0x29);
    style.visuals.selection.bg_fill =
        egui::Color32::from_rgb(0xe8, 0xa4, 0x3a).gamma_multiply(0.28);
    style.visuals.hyperlink_color = egui::Color32::from_rgb(0xe8, 0xa4, 0x3a);
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Resonance")
                        .size(18.0)
                        .strong()
                        .color(egui::Color32::from_rgb(0xf0, 0xed, 0xe8)),
                );
                ui.separator();
                ui.label(
                    egui::RichText::new(&self.status)
                        .color(egui::Color32::from_rgb(0x8f, 0x8a, 0x85)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.busy {
                        ui.spinner();
                    }
                    if !matches!(self.view, View::Servers) {
                        if ui
                            .button("Servers")
                            .on_hover_text("Choose another server")
                            .clicked()
                        {
                            self.view = View::Servers;
                            self.albums.clear();
                            self.results = None;
                        }
                    }
                });
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(error) = self.error.clone() {
                ui.colored_label(
                    egui::Color32::from_rgb(0xe0, 0x7a, 0x5f),
                    format!("  {error}"),
                );
                ui.add_space(6.0);
            }

            match self.view {
                View::Servers => self.servers_panel(ui),
                View::Library => self.library_panel(ui),
            }
        });

        // The now-playing bar, and the player's state read back into it.
        self.collect_answers();
        if let Some(playback) = &self.playback {
            playback.poll();
        }
        egui::Panel::bottom("now-playing").show(ui, |ui| {
            self.now_playing_panel(ui);
        });
        // The window has to keep asking while anything is in flight: the
        // position only moves if the frame is redrawn, and an answer that is
        // never collected would leave the buttons disabled for good.
        let playing = self
            .playback
            .as_ref()
            .map(|playback| playback.snapshot().playing)
            .unwrap_or(false);
        if playing || self.busy {
            ui.ctx().request_repaint();
        }
    }
}

impl App {
    /// The sign-in screen: the servers in the keychain, and the form for a new
    /// one.
    fn servers_panel(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("servers")
            .default_size(320.0)
            .show(ui, |ui| {
                ui.heading("Servers");
                ui.label(
                    egui::RichText::new("Credentials live in the OS keychain, never in a file.")
                        .small()
                        .color(egui::Color32::from_rgb(0x8f, 0x8a, 0x85)),
                );
                ui.add_space(8.0);
                for server in self.servers.clone() {
                    let selected = self.selected.as_deref() == Some(server.id.as_str());
                    let text = format!("{}\n{}", server.username, server.server_url);
                    if ui
                        .selectable_label(selected, text)
                        .on_hover_text("Open this server")
                        .clicked()
                    {
                        self.open_server(&server.id);
                    }
                }
            });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("Connect to your server");
            ui.label(
                egui::RichText::new(
                    "Resonance talks to the Subsonic server you already run. Your password is used once to derive a token, and is never stored.",
                )
                .color(egui::Color32::from_rgb(0x9a, 0x94, 0x90)),
            );
            ui.add_space(12.0);

            egui::Grid::new("connect").num_columns(2).spacing([8.0, 8.0]).show(ui, |ui| {
                ui.label("Server");
                ui.add(
                    egui::TextEdit::singleline(&mut self.server_url)
                        .hint_text("http://localhost:4533")
                        .desired_width(320.0),
                );
                ui.label("Username");
                ui.add(
                    egui::TextEdit::singleline(&mut self.username)
                        .hint_text("you")
                        .desired_width(320.0),
                );
                ui.label("Password");
                ui.add(
                    egui::TextEdit::singleline(&mut self.password)
                        .hint_text("…")
                        .desired_width(320.0)
                        .password(true),
                );
                ui.end_row();
            });

            ui.add_space(10.0);
            let connected = ui
                .add_enabled(!self.busy, egui::Button::new("Connect"))
                .on_hover_text("Sign in and remember this server")
                .clicked();
            if connected {
                self.connect();
            }
        });
    }

    /// The library: a search box over the real FTS5 index, and the albums.
    fn library_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Search artists, albums and tracks")
                    .desired_width(360.0),
            );
            if response.changed() {
                self.run_search();
            }
            if ui.button("Refresh").on_hover_text("Sync again").clicked() {
                self.load_albums();
            }
            if ui
                .button("Sync")
                .on_hover_text("Fetch the library again")
                .clicked()
            {
                self.load_albums();
            }
        });
        ui.add_space(8.0);

        if let Some(results) = self.results.clone() {
            let mut sections = Vec::new();
            if !results.artists.is_empty() {
                sections.push(("Artists", results.artists.len()));
            }
            if !results.albums.is_empty() {
                sections.push(("Albums", results.albums.len()));
            }
            if !results.tracks.is_empty() {
                sections.push(("Tracks", results.tracks.len()));
            }
            if sections.is_empty() {
                ui.label("Nothing matched.");
                return;
            }
            for (name, count) in sections {
                ui.label(
                    egui::RichText::new(format!("{name} ({count})"))
                        .strong()
                        .color(egui::Color32::from_rgb(0xe8, 0xa4, 0x3a)),
                );
            }
            ui.add_space(4.0);
            for artist in &results.artists {
                ui.label(format!(
                    "{}  ·  {}",
                    artist.name,
                    artist.album_count.unwrap_or(0)
                ));
            }
            for album in &results.albums {
                ui.label(format!("{}  ·  {}", album.name, album.artist));
            }
            for track in &results.tracks {
                ui.label(format!(
                    "{}  ·  {}",
                    track.title,
                    track.artist.as_deref().unwrap_or("")
                ));
            }
            return;
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            let albums = self.albums.clone();
            // Equal columns, so a long album name wraps inside its column
            // instead of squeezing the grid.
            ui.columns(3, |columns| {
                for (index, album) in albums.iter().enumerate() {
                    let column = index % columns.len();
                    columns[column].vertical(|ui| {
                        ui.label(
                            egui::RichText::new(&album.name)
                                .strong()
                                .color(egui::Color32::from_rgb(0xf0, 0xed, 0xe8)),
                        );
                        ui.label(
                            egui::RichText::new(&album.artist)
                                .small()
                                .color(egui::Color32::from_rgb(0x9a, 0x94, 0x90)),
                        );
                        ui.add_space(4.0);
                        if ui
                            .add_enabled(!self.busy, egui::Button::new("Play"))
                            .on_hover_text("Play this album")
                            .clicked()
                        {
                            self.send(Command::PlayAlbum(album.id.clone()));
                        }
                    });
                }
            });
        });
    }

    /// The now-playing bar: what is playing, how far in, and the controls.
    fn now_playing_panel(&mut self, ui: &mut egui::Ui) {
        let Some(playback) = self.playback.as_ref() else {
            return;
        };
        let snapshot = playback.snapshot();
        // A failure the core handled — an outage, a track that cannot be
        // played — is reported in the **fixed copy** for its cause. The
        // failure's own text never reaches the screen: a server string is
        // not something to show a listener.
        if let Some(message) = &snapshot.error {
            ui.colored_label(
                egui::Color32::from_rgb(0xe0, 0x7a, 0x5f),
                format!("  {message}"),
            );
        }
        let Some(track) = snapshot.now_playing.clone() else {
            return;
        };
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(&track.title)
                    .strong()
                    .color(egui::Color32::from_rgb(0xf0, 0xed, 0xe8)),
            );
            if !track.artist.is_empty() {
                ui.label(
                    egui::RichText::new(&track.artist)
                        .small()
                        .color(egui::Color32::from_rgb(0x9a, 0x94, 0x90)),
                );
            }
            ui.label(
                egui::RichText::new(format!(
                    "{:.0}s / {:.0}s",
                    snapshot.position,
                    snapshot.duration.unwrap_or(0.0)
                ))
                .small()
                .color(egui::Color32::from_rgb(0x8f, 0x8a, 0x85)),
            );
            if let Some(gain) = snapshot.gain_db {
                ui.label(
                    egui::RichText::new(format!("ReplayGain {gain:+.1} dB"))
                        .small()
                        .color(egui::Color32::from_rgb(0x8f, 0x8a, 0x85)),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Next").on_hover_text("The next track").clicked() {
                    self.send(Command::PlayNext);
                }
                let label = if snapshot.playing { "Pause" } else { "Play" };
                if ui.button(label).clicked() {
                    self.send(Command::TogglePlay);
                }
            });
        });
    }
}
