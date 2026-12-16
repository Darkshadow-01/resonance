const COMMANDS: &[&str] = &["sync_session", "clear_session", "update_widget"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .build();
}
