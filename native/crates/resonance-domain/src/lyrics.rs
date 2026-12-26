use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricWord {
    pub start_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricLine {
    pub start_ms: Option<u64>,
    pub text: String,
    pub words: Vec<LyricWord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricDocument {
    pub language: Option<String>,
    pub synced: bool,
    pub lines: Vec<LyricLine>,
}

impl LyricDocument {
    /// O(log N) lookup for the active line index at `position_ms`.
    pub fn active_line_index(&self, position_ms: u64) -> Option<usize> {
        if !self.synced || self.lines.is_empty() {
            return None;
        }
        let idx = self
            .lines
            .partition_point(|line| line.start_ms.unwrap_or(u64::MAX) <= position_ms);
        if idx == 0 {
            None
        } else {
            Some(idx - 1)
        }
    }

    pub fn parse_lrc(raw: &str) -> Self {
        let mut lines = Vec::new();
        let mut has_timestamps = false;

        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some((ts_ms, rest)) = parse_leading_timestamp(trimmed) {
                has_timestamps = true;
                let (plain, words) = parse_word_tags(rest);
                lines.push(LyricLine {
                    start_ms: Some(ts_ms),
                    text: plain,
                    words,
                });
            } else if !trimmed.starts_with('[') {
                lines.push(LyricLine {
                    start_ms: None,
                    text: trimmed.to_string(),
                    words: Vec::new(),
                });
            }
        }

        if has_timestamps {
            lines.sort_by_key(|l| l.start_ms.unwrap_or(u64::MAX));
        }

        Self {
            language: None,
            synced: has_timestamps,
            lines,
        }
    }
}

fn parse_leading_timestamp(input: &str) -> Option<(u64, &str)> {
    let inner = input.strip_prefix('[')?;
    let end = inner.find(']')?;
    let ts = parse_mm_ss(&inner[..end])?;
    Some((ts, inner[end + 1..].trim()))
}

fn parse_mm_ss(tag: &str) -> Option<u64> {
    let (min_s, sec_s) = tag.split_once(':')?;
    let minutes: u64 = min_s.parse().ok()?;
    let (whole_s, frac_s) = match sec_s.split_once('.') {
        Some((w, f)) => (w, f),
        None => (sec_s, "0"),
    };
    let seconds: u64 = whole_s.parse().ok()?;
    let frac_ms: u64 = match frac_s.len() {
        0 => 0,
        1 => frac_s.parse::<u64>().ok()? * 100,
        2 => frac_s.parse::<u64>().ok()? * 10,
        _ => frac_s[..3].parse::<u64>().ok()?,
    };
    Some(minutes * 60_000 + seconds * 1_000 + frac_ms)
}

/// Parses enhanced LRC word tags like `<00:03.50>Warm <00:04.20>filament`.
fn parse_word_tags(input: &str) -> (String, Vec<LyricWord>) {
    if !input.contains('<') {
        return (input.to_string(), Vec::new());
    }
    let mut words = Vec::new();
    let mut plain = String::with_capacity(input.len());
    let mut rest = input;

    while let Some(lt) = rest.find('<') {
        let before = &rest[..lt];
        plain.push_str(before);
        let after_lt = &rest[lt + 1..];
        let Some(gt) = after_lt.find('>') else {
            plain.push('<');
            plain.push_str(after_lt);
            return (plain.trim().to_string(), words);
        };
        let maybe_ts = parse_mm_ss(&after_lt[..gt]);
        let tail = &after_lt[gt + 1..];
        let next_lt = tail.find('<').unwrap_or(tail.len());
        let chunk = &tail[..next_lt];
        plain.push_str(chunk);
        if let Some(start_ms) = maybe_ts {
            words.push(LyricWord {
                start_ms,
                text: chunk.to_string(),
            });
        }
        rest = &tail[next_lt..];
    }
    plain.push_str(rest);
    (plain.trim().to_string(), words)
}
