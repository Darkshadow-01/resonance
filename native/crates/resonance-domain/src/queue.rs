use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

/// Canonical queue stored as `base_ids + shuffle_seed + cursor`.
/// Syncing a shuffled 5,000-track queue across devices only sends one `u64` seed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueState {
    pub base_ids: Vec<String>,
    pub shuffle_enabled: bool,
    pub shuffle_seed: u64,
    /// Cursor index within the *effective* playback order.
    pub cursor: usize,
    pub repeat_mode: RepeatMode,
    pub version: u64,
}

impl Default for QueueState {
    fn default() -> Self {
        Self {
            base_ids: Vec::new(),
            shuffle_enabled: false,
            shuffle_seed: 0,
            cursor: 0,
            repeat_mode: RepeatMode::Off,
            version: 0,
        }
    }
}

impl QueueState {
    pub fn effective_order(&self) -> Vec<usize> {
        let len = self.base_ids.len();
        let mut order: Vec<usize> = (0..len).collect();
        if !self.shuffle_enabled || len <= 1 {
            return order;
        }
        // Deterministic xorshift64* Fisher-Yates shuffle anchored on the current track.
        let mut state = self.shuffle_seed.max(1);
        for i in (1..len).rev() {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            let r = state.wrapping_mul(0x2545_F491_4F6C_DD1D);
            let j = (r as usize) % (i + 1);
            order.swap(i, j);
        }
        order
    }

    pub fn current_track_id(&self) -> Option<&str> {
        if self.base_ids.is_empty() {
            return None;
        }
        let order = self.effective_order();
        let base_idx = *order.get(self.cursor)?;
        self.base_ids.get(base_idx).map(String::as_str)
    }

    pub fn peek_next_track_id(&self) -> Option<&str> {
        if self.base_ids.is_empty() {
            return None;
        }
        let order = self.effective_order();
        let next_cursor = match self.repeat_mode {
            RepeatMode::One => self.cursor,
            RepeatMode::All => (self.cursor + 1) % order.len(),
            RepeatMode::Off => {
                if self.cursor + 1 >= order.len() {
                    return None;
                }
                self.cursor + 1
            }
        };
        let base_idx = *order.get(next_cursor)?;
        self.base_ids.get(base_idx).map(String::as_str)
    }

    pub fn set_queue(&mut self, ids: Vec<String>, start_index: usize) {
        self.base_ids = ids;
        self.shuffle_enabled = false;
        self.cursor = if self.base_ids.is_empty() {
            0
        } else {
            start_index.min(self.base_ids.len() - 1)
        };
        self.version += 1;
    }

    pub fn toggle_shuffle(&mut self, new_seed: u64) {
        let active_id = self.current_track_id().map(ToOwned::to_owned);
        self.shuffle_enabled = !self.shuffle_enabled;
        if self.shuffle_enabled {
            self.shuffle_seed = new_seed.max(1);
        }
        if let Some(id) = active_id {
            let order = self.effective_order();
            if let Some(pos) = order
                .iter()
                .position(|&idx| self.base_ids.get(idx).map(String::as_str) == Some(id.as_str()))
            {
                self.cursor = pos;
            }
        }
        self.version += 1;
    }

    pub fn advance_next(&mut self) -> Option<&str> {
        if self.base_ids.is_empty() {
            return None;
        }
        match self.repeat_mode {
            RepeatMode::One => {}
            RepeatMode::All => {
                self.cursor = (self.cursor + 1) % self.base_ids.len();
            }
            RepeatMode::Off => {
                if self.cursor + 1 >= self.base_ids.len() {
                    return None;
                }
                self.cursor += 1;
            }
        }
        self.version += 1;
        self.current_track_id()
    }

    pub fn step_previous(&mut self) -> Option<&str> {
        if self.base_ids.is_empty() {
            return None;
        }
        if self.cursor > 0 {
            self.cursor -= 1;
        } else if self.repeat_mode == RepeatMode::All {
            self.cursor = self.base_ids.len() - 1;
        }
        self.version += 1;
        self.current_track_id()
    }

    pub fn remove_at(&mut self, effective_index: usize) {
        let order = self.effective_order();
        let Some(&base_idx) = order.get(effective_index) else {
            return;
        };
        self.base_ids.remove(base_idx);
        if self.base_ids.is_empty() {
            self.cursor = 0;
        } else if effective_index < self.cursor || self.cursor >= self.base_ids.len() {
            self.cursor = self.cursor.saturating_sub(1).min(self.base_ids.len() - 1);
        }
        self.version += 1;
    }

    pub fn cycle_repeat(&mut self) {
        self.repeat_mode = match self.repeat_mode {
            RepeatMode::Off => RepeatMode::All,
            RepeatMode::All => RepeatMode::One,
            RepeatMode::One => RepeatMode::Off,
        };
        self.version += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shuffle_is_deterministic_across_devices() {
        let mut a = QueueState::default();
        a.set_queue((0..50).map(|i| format!("t-{i}")).collect(), 3);
        a.toggle_shuffle(0xDEAD_BEEF_CAFE_BABE);

        let mut b = QueueState::default();
        b.set_queue((0..50).map(|i| format!("t-{i}")).collect(), 3);
        b.toggle_shuffle(0xDEAD_BEEF_CAFE_BABE);

        assert_eq!(a.effective_order(), b.effective_order());
        assert_eq!(a.current_track_id(), Some("t-3"));
        assert_eq!(b.current_track_id(), Some("t-3"));
    }
}
