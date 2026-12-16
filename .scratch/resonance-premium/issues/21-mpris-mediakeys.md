    # 21 — MPRIS + global media keys (Linux)

    Type: task
    Status: resolved
    Priority: P1
    Owner: engineering-desktop-app-engineer
    Blocked by: -

    ## Problem

    No MPRIS, no global shortcuts (`grep mpris src-tauri` → 0).

    ## Files to change

    `src-tauri/Cargo.toml`, `src-tauri/src/mpris.rs` (new), `src-tauri/src/lib.rs`, capabilities

    ## Implementation approach

    Add `mpris` crate (or zbus impl) exposing Playback/Player/TrackList props: play/pause/next/previous/seek/volume(metadata: title, artist, album, art url via cover://), PlaybackStatus. Wire commands to player events emitted to backend. Global shortcuts via `global-shortcut` plugin or document deferral. Graceful no-op when session bus unavailable. Minimal Tauri permissions.

    ## Acceptance criteria

    - MPRIS org.mpris.MediaPlayer2.* responds
- metadata/artwork correct
- media keys work on GNOME
- graceful when unsupported

    ## Tests required

    Rust unit: property serialization + state mapping. Manual procedure documented for GNOME/KDE verification.

    ## CI gate

    cargo test + cargo clippy

    ## Evidence required

    test names; manual verification procedure + result
