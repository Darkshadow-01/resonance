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
    fn order_for(len: usize, shuffle_enabled: bool, seed: u64) -> Vec<usize> {
        let mut order: Vec<usize> = (0..len).collect();
        if !shuffle_enabled || len <= 1 {
            return order;
        }
        // Deterministic xorshift64* Fisher-Yates shuffle anchored on the current track.
        let mut state = seed.max(1);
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

    pub fn effective_order(&self) -> Vec<usize> {
        Self::order_for(self.base_ids.len(), self.shuffle_enabled, self.shuffle_seed)
    }

    /// Rewrites the canonical slots so the resulting effective order is exactly `ids`,
    /// while keeping the shuffle seed/enabled flag unchanged.
    fn apply_effective_ids(&mut self, ids: Vec<String>) {
        let order = Self::order_for(ids.len(), self.shuffle_enabled, self.shuffle_seed);
        let mut base = vec![String::new(); ids.len()];
        for (id, slot) in ids.into_iter().zip(order) {
            if let Some(target) = base.get_mut(slot) {
                *target = id;
            }
        }
        self.base_ids = base;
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

    /// Next track after an arbitrary track in the current effective order.
    /// Used for gapless preloading when decode has advanced ahead of the playhead.
    pub fn next_track_id_after(&self, track_id: &str) -> Option<&str> {
        if self.base_ids.is_empty() {
            return None;
        }
        let order = self.effective_order();
        let pos = order
            .iter()
            .position(|&idx| self.base_ids.get(idx).map(String::as_str) == Some(track_id))?;
        let next_pos = match self.repeat_mode {
            RepeatMode::One => pos,
            RepeatMode::All => (pos + 1) % order.len(),
            RepeatMode::Off => {
                if pos + 1 >= order.len() {
                    return None;
                }
                pos + 1
            }
        };
        let base_idx = *order.get(next_pos)?;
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

    /// Removes the item at an index in the effective playback order.
    /// Returns false when the index is out of range.
    pub fn remove_at(&mut self, effective_index: usize) -> bool {
        let order = self.effective_order();
        if effective_index >= order.len() {
            return false;
        }
        let current = self.current_track_id().map(ToOwned::to_owned);
        let mut desired: Vec<String> = order
            .iter()
            .filter_map(|&idx| self.base_ids.get(idx).cloned())
            .collect();
        desired.remove(effective_index);

        if desired.is_empty() {
            self.base_ids.clear();
            self.cursor = 0;
        } else {
            self.apply_effective_ids(desired);
            self.cursor = if effective_index < self.cursor {
                (self.cursor - 1).min(self.base_ids.len() - 1)
            } else {
                self.cursor.min(self.base_ids.len() - 1)
            };
            if let Some(active) = current {
                let order = self.effective_order();
                if let Some(pos) = order.iter().position(|&idx| {
                    self.base_ids.get(idx).map(String::as_str) == Some(active.as_str())
                }) {
                    self.cursor = pos;
                }
            }
        }
        self.version += 1;
        true
    }

    /// Moves an item between indices in the effective playback order.
    /// The current track stays active and its cursor follows it.
    pub fn move_item(&mut self, from_effective: usize, to_effective: usize) -> bool {
        let len = self.base_ids.len();
        if from_effective >= len || to_effective >= len || from_effective == to_effective {
            return false;
        }
        let current = self.current_track_id().map(ToOwned::to_owned);
        let order = self.effective_order();
        let mut desired: Vec<String> = order
            .iter()
            .filter_map(|&idx| self.base_ids.get(idx).cloned())
            .collect();
        let moved = desired.remove(from_effective);
        desired.insert(to_effective, moved);
        self.apply_effective_ids(desired);
        if let Some(active) = current {
            let order = self.effective_order();
            if let Some(pos) = order.iter().position(|&idx| {
                self.base_ids.get(idx).map(String::as_str) == Some(active.as_str())
            }) {
                self.cursor = pos;
            }
        } else {
            self.cursor = self.cursor.min(len.saturating_sub(1));
        }
        self.version += 1;
        true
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
