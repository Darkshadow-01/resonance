use crate::auth::AuthState;
use crate::error::{AppError, AppResult};
use crate::subsonic_client::{JukeboxAction, JukeboxApiClient, SubsonicClient};
use serde::Serialize;
use tauri::State;

#[derive(Serialize, Debug, Clone)]
pub struct JukeboxTrackDto {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: i32,
    pub cover_art: Option<String>,
    pub bit_rate: Option<i32>,
    pub suffix: Option<String>,
    pub sampling_rate: Option<i32>,
    pub bit_depth: Option<i32>,
    pub channel_count: Option<i32>,
}

#[derive(Serialize, Debug, Clone)]
pub struct JukeboxStatusDto {
    pub current_index: Option<i32>,
    pub playing: bool,
    pub gain: f64,
    pub position_secs: Option<i32>,
    pub has_entries: bool,
    pub entries: Vec<JukeboxTrackDto>,
}

/// Validate and normalize raw IPC invoke parameters into a typed core [`JukeboxAction`].
pub fn parse_jukebox_action(
    action: &str,
    index: Option<usize>,
    offset: Option<u32>,
    gain: Option<f64>,
    song_ids: Option<Vec<String>>,
) -> AppResult<JukeboxAction> {
    match action {
        "get" => Ok(JukeboxAction::Get),
        "status" => Ok(JukeboxAction::Status),
        "start" => Ok(JukeboxAction::Start),
        "stop" => Ok(JukeboxAction::Stop),
        "clear" => Ok(JukeboxAction::Clear),
        "shuffle" => Ok(JukeboxAction::Shuffle),
        "setGain" => {
            let value = gain.ok_or_else(|| {
                AppError::Network("jukeboxControl failed: missing gain parameter.".into())
            })?;
            if !value.is_finite() {
                return Err(AppError::Network(
                    "jukeboxControl failed: invalid gain parameter.".into(),
                ));
            }
            Ok(JukeboxAction::SetGain {
                gain: value.clamp(0.0, 1.0),
            })
        }
        "skip" => {
            let idx = index.ok_or_else(|| {
                AppError::Network("jukeboxControl failed: missing index parameter.".into())
            })?;
            Ok(JukeboxAction::Skip { index: idx, offset })
        }
        "remove" => {
            let idx = index.ok_or_else(|| {
                AppError::Network("jukeboxControl failed: missing index parameter.".into())
            })?;
            Ok(JukeboxAction::Remove { index: idx })
        }
        "add" => Ok(JukeboxAction::Add {
            song_ids: song_ids.unwrap_or_default(),
        }),
        "set" => Ok(JukeboxAction::Set {
            song_ids: song_ids.unwrap_or_default(),
        }),
        _ => Err(AppError::Network(
            "jukeboxControl failed: unsupported jukebox action.".into(),
        )),
    }
}

/// Control the Subsonic server's built-in Jukebox output (`jukeboxControl`).
#[tauri::command]
pub async fn jukebox_control(
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
    action: String,
    index: Option<usize>,
    offset: Option<u32>,
    gain: Option<f64>,
    song_ids: Option<Vec<String>>,
) -> AppResult<JukeboxStatusDto> {
    let auth = auth_state.get()?;
    let parsed = parse_jukebox_action(&action, index, offset, gain, song_ids)?;
    let status = client.jukebox_control(&auth, &parsed).await?;
    let entries = status
        .entries
        .into_iter()
        .map(|s| JukeboxTrackDto {
            id: s.id,
            title: s.title,
            artist: s.artist.unwrap_or_default(),
            album: s.album.unwrap_or_default(),
            duration: s.duration.unwrap_or(0),
            cover_art: s.cover_art,
            bit_rate: s.bit_rate,
            suffix: s.suffix,
            sampling_rate: s.sampling_rate,
            bit_depth: s.bit_depth,
            channel_count: s.channel_count,
        })
        .collect();
    Ok(JukeboxStatusDto {
        current_index: status.current_index,
        playing: status.playing,
        gain: status.gain,
        position_secs: status.position_secs,
        has_entries: status.has_entries,
        entries,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn parse_jukebox_action_validates_params() {
        assert_eq!(
            parse_jukebox_action("get", None, None, None, None).unwrap(),
            JukeboxAction::Get
        );
        assert_eq!(
            parse_jukebox_action("skip", Some(2), Some(10), None, None).unwrap(),
            JukeboxAction::Skip {
                index: 2,
                offset: Some(10)
            }
        );
        assert_eq!(
            parse_jukebox_action("setGain", None, None, Some(2.5), None).unwrap(),
            JukeboxAction::SetGain { gain: 1.0 }
        );
        assert!(parse_jukebox_action("skip", None, None, None, None).is_err());
        assert!(parse_jukebox_action("setGain", None, None, Some(f64::NAN), None).is_err());
        assert!(parse_jukebox_action("destroy", None, None, None, None).is_err());
    }
}
