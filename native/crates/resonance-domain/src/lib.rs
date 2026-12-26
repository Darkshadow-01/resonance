//! Pure domain model for Resonance.
//!
//! Zero IO, zero async runtime, zero platform drivers. Every rule that must stay
//! identical across iOS, iPadOS, macOS, tvOS, watchOS, and Android lives here.

pub mod entities;
pub mod eq;
pub mod error;
pub mod lyrics;
pub mod queue;
pub mod replaygain;
pub mod seek;

pub use entities::*;
pub use eq::*;
pub use error::{AppError, AppResult, ErrorCode};
pub use lyrics::*;
pub use queue::*;
pub use replaygain::*;
pub use seek::*;
