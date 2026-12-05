//! The Tauri adapter for the Subsonic token derivation.
//!
//! The derivation itself is protocol logic and lives in the core
//! (`resonance_core::token`); this file is the command signature.

use crate::error::AppResult;

pub use resonance_core::token::TokenDerivation;

/// Derive the Subsonic authentication token `md5(password + salt)` in Rust so
/// the raw password never has to be hashed in webview JS (a compromised npm
/// dependency in the renderer could otherwise capture it in plaintext).
///
/// Semantics follow the official spec (https://docs.subsonic.org/pages/api.jsp,
/// "Authentication" section): concatenate password + salt, UTF-8 encode, MD5,
/// lowercase 32-char hex.
#[tauri::command]
pub fn derive_subsonic_token(password: String, salt: String) -> AppResult<TokenDerivation> {
    resonance_core::token::derive_subsonic_token(password, salt)
}
