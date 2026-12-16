//! The shell's side of playback.
//!
//! The window writes commands; a worker thread carries them to the core's
//! player and brings the answer back. Two rules hold here:
//!
//!   * the window never blocks on the network — loading a track fetches
//!     bytes, and a window that freezes while it does is a broken window;
//!   * the shell never decides what plays next — it asks the core's player,
//!     which owns the queue and the rules over it.
//!
//! This is the whole of the shell's playback knowledge, which is the point:
//! the rules live in `resonance_core::player`, and this file only carries
//! messages.

use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;

use resonance_core::audio::engine::Engine;
use resonance_core::core::Core;
use resonance_core::player::{Player, PlayerSnapshot};
use resonance_core::ReplayGainMode;

/// What the shell asks the player to do.
///
/// The commands are the shell's whole vocabulary for playback.
#[derive(Debug, Clone)]
pub enum Command {
    /// Play an album from the library.
    PlayAlbum(String),
    /// Move to the next track in the queue.
    PlayNext,
    /// Pause, or resume.
    TogglePlay,
}

/// The shell's playback machinery.
pub struct Playback {
    player: Arc<Player>,
    commands: Sender<Command>,
    answers: Receiver<Result<(), String>>,
}

impl Playback {
    /// Open the output device and start the player.
    pub fn start(core: Arc<Core>, runtime: &tokio::runtime::Handle) -> Result<Self, String> {
        let engine = Engine::start(runtime.clone()).map_err(|e| format!("No audio output: {e}"))?;
        let player = Arc::new(Player::new(core, Arc::new(engine)));

        let (commands, command_rx) = std::sync::mpsc::channel::<Command>();
        let (answers, answer_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        let worker = Arc::clone(&player);
        std::thread::Builder::new()
            .name("resonance-playback".to_string())
            .spawn(move || {
                while let Ok(command) = command_rx.recv() {
                    let outcome = match command {
                        Command::PlayAlbum(id) => worker.play_album(&id),
                        Command::PlayNext => worker.play_next(),
                        Command::TogglePlay => {
                            worker.toggle();
                            Ok(())
                        }
                    };
                    if answers.send(outcome.map_err(|e| e.to_string())).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| format!("The player would not start: {e}"))?;

        Ok(Self {
            player,
            commands,
            answers: answer_rx,
        })
    }

    /// Ask the player to do something, without waiting for it.
    pub fn send(&self, command: Command) {
        // A closed channel means the worker has gone; the caller finds out
        // through the missing answer, not through a panic here.
        let _ = self.commands.send(command);
    }

    /// Take an answer, if one has arrived.
    pub fn take_answer(&self) -> Option<Result<(), String>> {
        self.answers.try_recv().ok()
    }

    /// What the player is doing, right now.
    pub fn snapshot(&self) -> PlayerSnapshot {
        self.player.snapshot()
    }

    /// Read the engine's state into the snapshot.
    pub fn poll(&self) {
        self.player.poll();
    }

    /// Choose which ReplayGain tags to normalise with.
    ///
    /// The mode is the listener's preference; the rule that applies it is the
    /// core's. It takes effect on the next track.
    pub fn set_replay_gain_mode(&self, mode: ReplayGainMode) {
        self.player.set_replay_gain_mode(mode);
    }
}
