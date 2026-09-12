use crate::error::AppResult;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub struct RateLimitState {
    pub attempts: Mutex<u32>,
    pub lockout_until: Mutex<Option<Instant>>,
}

impl Default for RateLimitState {
    fn default() -> Self {
        Self::new()
    }
}

impl RateLimitState {
    pub fn new() -> Self {
        Self {
            attempts: Mutex::new(0),
            lockout_until: Mutex::new(None),
        }
    }

    pub fn check(&self) -> AppResult<()> {
        let mut lockout = self.lockout_until.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(until) = *lockout {
            if Instant::now() < until {
                return Err(crate::error::AppError::Authentication(
                    "Too many failed attempts. Try again later.".into(),
                ));
            } else {
                *lockout = None;
                let mut attempts = self.attempts.lock().unwrap_or_else(|e| e.into_inner());
                *attempts = 0;
            }
        }
        Ok(())
    }

    pub fn record_failure(&self) {
        let mut attempts = self.attempts.lock().unwrap_or_else(|e| e.into_inner());
        *attempts += 1;
        if *attempts >= 3 {
            let mut lockout = self.lockout_until.lock().unwrap_or_else(|e| e.into_inner());
            *lockout = Some(Instant::now() + Duration::from_secs(30));
        }
    }

    pub fn record_success(&self) {
        let mut attempts = self.attempts.lock().unwrap_or_else(|e| e.into_inner());
        *attempts = 0;
        let mut lockout = self.lockout_until.lock().unwrap_or_else(|e| e.into_inner());
        *lockout = None;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn fresh_state_allows_access() {
        let rl = RateLimitState::new();
        assert!(rl.check().is_ok());
    }

    #[test]
    fn two_failures_still_allow_access() {
        let rl = RateLimitState::new();
        rl.record_failure();
        rl.record_failure();
        assert!(rl.check().is_ok());
    }

    #[test]
    fn three_failures_triggers_lockout() {
        let rl = RateLimitState::new();
        rl.record_failure();
        rl.record_failure();
        rl.record_failure();
        let result = rl.check();
        assert!(result.is_err());
        match result.unwrap_err() {
            crate::error::AppError::Authentication(msg) => {
                assert!(msg.contains("Too many failed attempts"));
            }
            other => panic!("Expected Authentication error, got {:?}", other),
        }
    }

    #[test]
    fn fourth_failure_still_lockout() {
        let rl = RateLimitState::new();
        for _ in 0..4 {
            rl.record_failure();
        }
        assert!(rl.check().is_err());
    }

    #[test]
    fn success_resets_counter() {
        let rl = RateLimitState::new();
        rl.record_failure();
        rl.record_failure();
        rl.record_success();
        // Counter reset to 0, two more failures allowed
        rl.record_failure();
        rl.record_failure();
        assert!(rl.check().is_ok());
    }

    #[test]
    fn success_during_lockout_clears_lockout() {
        let rl = RateLimitState::new();
        rl.record_failure();
        rl.record_failure();
        rl.record_failure();
        assert!(rl.check().is_err());
        rl.record_success();
        assert!(rl.check().is_ok());
    }

    #[test]
    fn reset_after_lockout_expires() {
        let rl = RateLimitState::new();
        // Trigger lockout
        for _ in 0..3 {
            rl.record_failure();
        }
        assert!(rl.check().is_err());
        // Manually expire the lockout by setting it to the past
        {
            let mut lockout = rl.lockout_until.lock().unwrap();
            *lockout = Some(Instant::now() - Duration::from_secs(1));
        }
        assert!(rl.check().is_ok());
        // Attempts should be reset
        let attempts = *rl.attempts.lock().unwrap();
        assert_eq!(attempts, 0);
    }

    #[test]
    fn concurrent_access_does_not_panic() {
        use std::sync::Arc;
        use std::thread;

        let rl = Arc::new(RateLimitState::new());
        let mut handles = vec![];

        for _ in 0..10 {
            let rl = Arc::clone(&rl);
            handles.push(thread::spawn(move || {
                for _ in 0..5 {
                    let _ = rl.check();
                    rl.record_failure();
                    rl.record_success();
                }
            }));
        }

        for h in handles {
            h.join().unwrap();
        }
        // After all threads, success was last so state should be clean
        assert!(rl.check().is_ok());
    }

    #[test]
    fn default_matches_new() {
        let rl = RateLimitState::default();
        assert!(rl.check().is_ok());
    }
}
