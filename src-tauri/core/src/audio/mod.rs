//! The native audio core (ADR-0005).
//!
//! One Rust engine for desktop and Android, behind the existing `AudioController`
//! seam, replacing the webview `<audio>` element and `tauri-plugin-native-audio-api`.
//! Planned layout, and where each part stands:
//!
//! | Module     | Role                                              | Status        |
//! | ---------- | ------------------------------------------------- | ------------- |
//! | `dsp`      | EQ, ReplayGain, crossfade, the gapless rule       | **done (19a)**; EQ + ReplayGain wired into the chain in 19f-c2-a |
//! | `decode`   | symphonia — FLAC/ALAC/MP3/AAC/Vorbis/WAV + seek    | **done (19b/c)** |
//! | `source`   | range-fetch byte layer, block cache, ring buffer  | **done (19c)**; HTTP fetcher is `subsonic_source` (19f-b) |
//! | `output`   | cpal — ALSA/PipeWire on Linux, AAudio on Android  | **done (19d)** |
//! | `resample` | rubato, device-rate matching                      | **done (19e)** |
//! | `mix`      | channel-count policy — mono/stereo, surround refused | **done (19f-a)** |
//! | `engine`   | the chain, the threads, the device, the transport  | **done (19f-c)**; both gain planes and the gapless seam (19f-c2-a/b-1), crossfade in 19f-c2-b-2 |
//!
//! **Why the DSP went first.** ADR-0005 names it as the part that is pure and
//! unit-testable, and it is the only part that needs no device, no network, no
//! thread and no new dependency — so it cannot be blocked by a missing crate or a
//! headless CI box, and it is where the competitive difference actually lives
//! (`docs/competitive/README.md` A2: every serious Navidrome client ships EQ and
//! ReplayGain, and that is the axis we are measured on).
//!
//! **What is in here now.** Eight modules, layered so that only the outside two
//! touch the world: `dsp` is arithmetic on samples, `resample` changes their rate,
//! `mix` changes how many there are, `decode` turns bytes into samples, `source`
//! gets bytes from a transport, `output` puts samples on a device, `engine` joins
//! them and owns the threads. They do not know
//! about the app — no `AppError`, no toast strings, no Subsonic URLs — because the
//! engine that owns them (ADR-0005's `RustAudioController`, 19f) is what knows a
//! track from a queue and a credential from a device. That boundary is also why the
//! module list is short: anything that wanted a `reqwest::Client` or a Tauri handle
//! was left out on purpose and named here instead — `source` is a trait for exactly
//! that reason, and its HTTP implementation lives outside this module, in
//! `crate::subsonic_source` (19f-b), where the app's credentials and hardened client
//! already are.

pub mod decode;
pub mod dsp;
pub mod engine;
pub mod mix;
pub mod output;
pub mod resample;
pub mod source;
