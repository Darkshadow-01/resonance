const COMMANDS: &[&str] = &["get_item", "set_item", "remove_item", "is_available"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .build();
}
