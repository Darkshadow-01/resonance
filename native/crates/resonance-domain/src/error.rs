use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorCode {
    Auth,
    Network,
    NotFound,
    UnsupportedCodec,
    AudioOutput,
    Storage,
    InvalidState,
    Cancelled,
    Conflict,
    Unknown,
}

#[derive(Debug, Error, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[error("{message}")]
pub struct AppError {
    pub code: ErrorCode,
    /// Safe, redacted, user-displayable message. Never includes secrets or raw tokens.
    pub message: String,
    pub retryable: bool,
}

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>, retryable: bool) -> Self {
        Self {
            code,
            message: message.into(),
            retryable,
        }
    }
}

pub type AppResult<T> = Result<T, AppError>;
