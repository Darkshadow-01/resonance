use crate::error::AppResult;
use crate::subsonic_client::AuthConfig;
use std::sync::Mutex;

pub struct AuthState {
    inner: Mutex<Option<AuthConfig>>,
}

#[allow(clippy::new_without_default)]
impl AuthState {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(None),
        }
    }

    pub fn get(&self) -> AppResult<AuthConfig> {
        self.inner
            .lock()
            .map_err(|e| crate::error::AppError::System(e.to_string()))?
            .clone()
            .ok_or_else(|| crate::error::AppError::Authentication("Not authenticated".into()))
    }

    pub fn set(&self, auth: AuthConfig) -> AppResult<()> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|e| crate::error::AppError::System(e.to_string()))?;
        *inner = Some(auth);
        Ok(())
    }
}
