//! ADR-0006's Android side, as a Tauri plugin so its Kotlin module travels with the app.
//!
//! **19f-e-1 is the module and its declarations**: the Kotlin library module, the
//! `androidx.media3:media3-session` dependency, the manifest's service declaration and
//! the four permissions. Nothing here does anything yet — no commands, no session, no
//! lifecycle — and the step is claimed by building the APK and reading its *packaged*
//! manifest, not by a device run.
//!
//! The Rust half of the bridge arrives in 19f-e-2: that is where a `Player` adapter over
//! the engine mirrors `PlaybackState`/`MediaMetadata` up and forwards transport down, and
//! where this plugin gets the commands that call it.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::Runtime;

/// Registers the plugin with the app. The Android module is pulled in by the build
/// script's metadata rather than by this call, so an unregistered plugin would still be
/// compiled into the APK — registering it is what makes it a plugin.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("media-session").build()
}
