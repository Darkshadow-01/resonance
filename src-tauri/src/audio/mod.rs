//! The native audio core (ADR-0005).
//!
//! One Rust engine for desktop and Android, behind the existing `AudioController`
//! seam, replacing the webview `<audio>` element and `tauri-plugin-native-audio-api`.
//! Planned layout, and where each part stands:
//!
//! | Module     | Role                                              | Status        |
//! | ---------- | ------------------------------------------------- | ------------- |
//! | `dsp`      | EQ, ReplayGain, crossfade, the gapless rule       | **this slice** |
//! | `decode`   | symphonia — FLAC/ALAC/MP3/AAC/Vorbis/Opus/WAV     | later         |
//! | `source`   | range requests, ring buffer, gapless prefetch     | later         |
//! | `output`   | cpal — ALSA/PipeWire on Linux, AAudio on Android  | later         |
//! | `resample` | rubato, device-rate matching                      | later         |
//!
//! **Why the DSP went first.** ADR-0005 names it as the part that is pure and
//! unit-testable, and it is the only part that needs no device, no network, no
//! thread and no new dependency — so it cannot be blocked by a missing crate or a
//! headless CI box, and it is where the competitive difference actually lives
//! (`docs/competitive/README.md` A2: every serious Navidrome client ships EQ and
//! ReplayGain, and that is the axis we are measured on).
//!
//! The engine that *calls* this lands in the next slices. Nothing here knows what
//! a device, a file or an HTTP response is: it takes samples and settings, and
//! returns samples.

pub mod decode;
pub mod dsp;
