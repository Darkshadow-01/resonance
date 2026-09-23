use crate::auth::AuthState;
use crate::error::AppResult;
use crate::subsonic_client::{LyricsApiClient, StructuredLyrics, SubsonicClient};
use tauri::State;

/// Prefer synced lyrics, then main-lang, then first available.
pub fn pick_best_lyrics(entries: &[StructuredLyrics]) -> Option<&StructuredLyrics> {
    if entries.is_empty() {
        return None;
    }
    entries
        .iter()
        .find(|l| l.synced.unwrap_or(false))
        .or_else(|| entries.iter().find(|l| l.lang.as_deref() != Some("xxx")))
        .or(entries.first())
}

#[tauri::command]
pub async fn get_lyrics(
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
    song_id: String,
) -> AppResult<Vec<StructuredLyrics>> {
    let auth = auth_state.get()?;
    let entries = client.get_lyrics(&auth, &song_id).await?;
    Ok(entries)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn line(start: Option<i64>, value: &str) -> crate::subsonic_client::LyricsLine {
        crate::subsonic_client::LyricsLine {
            start,
            value: value.into(),
        }
    }

    #[test]
    fn empty_returns_none() {
        assert!(pick_best_lyrics(&[]).is_none());
    }

    #[test]
    fn prefers_synced() {
        let entries = vec![
            StructuredLyrics {
                synced: Some(false),
                lang: Some("eng".into()),
                line: vec![line(None, "plain")],
                ..Default::default()
            },
            StructuredLyrics {
                synced: Some(true),
                lang: Some("eng".into()),
                line: vec![line(Some(0), "synced")],
                ..Default::default()
            },
        ];
        let best = pick_best_lyrics(&entries).unwrap();
        assert!(best.synced.unwrap_or(false));
        assert_eq!(best.line[0].value, "synced");
    }

    #[test]
    fn falls_back_to_first_when_none_synced() {
        let entries = vec![StructuredLyrics {
            synced: Some(false),
            lang: Some("eng".into()),
            line: vec![line(None, "plain")],
            ..Default::default()
        }];
        let best = pick_best_lyrics(&entries).unwrap();
        assert_eq!(best.line[0].value, "plain");
    }

    #[test]
    fn skips_xxx_lang_when_possible() {
        let entries = vec![
            StructuredLyrics {
                synced: Some(false),
                lang: Some("xxx".into()),
                line: vec![line(None, "unknown-lang")],
                ..Default::default()
            },
            StructuredLyrics {
                synced: Some(false),
                lang: Some("eng".into()),
                line: vec![line(None, "eng-lang")],
                ..Default::default()
            },
        ];
        let best = pick_best_lyrics(&entries).unwrap();
        assert_eq!(best.line[0].value, "eng-lang");
    }
}
