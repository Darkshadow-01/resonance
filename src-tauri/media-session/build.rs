//! No commands yet, and the empty list is deliberate: 19f-e-1 is the module and its
//! declarations only. 19f-e-2 adds the transport surface (play/pause/seek/next/prev and
//! the queue) together with the `Player` adapter that answers it.
//!
//! The list still has to be declared, because this build script is also the half that
//! publishes `android_library_path` to the app's build — see `Cargo.toml`. Without it
//! the Kotlin module is never discovered, so "no commands" is not the same as "no
//! build script".
const COMMANDS: &[&str] = &[];

fn main() {
    tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .build();
}
