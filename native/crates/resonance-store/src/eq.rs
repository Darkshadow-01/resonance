use crate::db::map_db_err;
use resonance_domain::{
    AppError, AppResult, EqBand, EqMode, EqProfile, ErrorCode, OutputRule, ReplayGainMode,
};
use rusqlite::{params, Connection};

fn storage_err(message: String) -> AppError {
    AppError::new(ErrorCode::Storage, message, false)
}

fn mode_from_store(mode: &str) -> AppResult<EqMode> {
    match mode {
        "simple" => Ok(EqMode::Simple),
        "parametric" => Ok(EqMode::Parametric),
        _ => Err(storage_err(format!("unknown EQ mode '{mode}'"))),
    }
}

fn replay_gain_from_store(mode: Option<String>) -> AppResult<Option<ReplayGainMode>> {
    match mode.as_deref() {
        None => Ok(None),
        Some("off") => Ok(Some(ReplayGainMode::Off)),
        Some("track") => Ok(Some(ReplayGainMode::Track)),
        Some("album") => Ok(Some(ReplayGainMode::Album)),
        Some(other) => Err(storage_err(format!(
            "unknown output rule replay gain mode '{other}'"
        ))),
    }
}

pub fn save_eq_profile(conn: &Connection, profile: &EqProfile) -> AppResult<()> {
    let bands_json = serde_json::to_string(&profile.bands)
        .map_err(|err| storage_err(format!("unable to serialize EQ bands: {err}")))?;
    let mode = match profile.mode {
        EqMode::Simple => "simple",
        EqMode::Parametric => "parametric",
    };
    conn.execute(
        "INSERT INTO eq_profiles (id, name, mode, enabled, auto_preamp, preamp_db, bands_json, updated_hlc)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(id) DO UPDATE SET
           name=excluded.name, mode=excluded.mode, enabled=excluded.enabled,
           auto_preamp=excluded.auto_preamp, preamp_db=excluded.preamp_db,
           bands_json=excluded.bands_json, updated_hlc=excluded.updated_hlc",
        params![
            profile.id,
            profile.name,
            mode,
            i32::from(profile.enabled),
            i32::from(profile.auto_preamp),
            f64::from(profile.preamp_db),
            bands_json,
            profile.updated_hlc as i64
        ],
    )
    .map_err(map_db_err)?;
    Ok(())
}

pub fn save_output_rule(conn: &Connection, rule: &OutputRule) -> AppResult<()> {
    let rg = rule.replay_gain_mode.map(|m| match m {
        ReplayGainMode::Off => "off",
        ReplayGainMode::Track => "track",
        ReplayGainMode::Album => "album",
    });
    conn.execute(
        "INSERT INTO output_rules (id, transport_pattern, device_pattern, eq_profile_id, replay_gain_mode, updated_hlc)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(id) DO UPDATE SET
           transport_pattern=excluded.transport_pattern,
           device_pattern=excluded.device_pattern,
           eq_profile_id=excluded.eq_profile_id,
           replay_gain_mode=excluded.replay_gain_mode,
           updated_hlc=excluded.updated_hlc",
        params![
            rule.id,
            rule.transport_pattern,
            rule.device_pattern,
            rule.eq_profile_id,
            rg,
            rule.updated_hlc as i64
        ],
    )
    .map_err(map_db_err)?;
    Ok(())
}

pub fn load_eq_profiles(conn: &Connection) -> AppResult<Vec<EqProfile>> {
    let mut stmt = conn
        .prepare_cached(
            "SELECT id, name, mode, enabled, auto_preamp, preamp_db, bands_json, updated_hlc
             FROM eq_profiles ORDER BY updated_hlc ASC, id ASC",
        )
        .map_err(map_db_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)? != 0,
                row.get::<_, i64>(4)? != 0,
                row.get::<_, f64>(5)? as f32,
                row.get::<_, String>(6)?,
                row.get::<_, i64>(7)?.max(0) as u64,
            ))
        })
        .map_err(map_db_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(map_db_err)?;
    let mut profiles = Vec::with_capacity(rows.len());
    for (id, name, mode, enabled, auto_preamp, preamp_db, bands_json, updated_hlc) in rows {
        let bands: Vec<EqBand> = serde_json::from_str(&bands_json)
            .map_err(|err| storage_err(format!("invalid EQ bands for '{id}': {err}")))?;
        profiles.push(EqProfile {
            id,
            name,
            mode: mode_from_store(&mode)?,
            enabled,
            auto_preamp,
            preamp_db,
            bands,
            updated_hlc,
        });
    }
    Ok(profiles)
}

pub fn load_output_rules(conn: &Connection) -> AppResult<Vec<OutputRule>> {
    let mut stmt = conn
        .prepare_cached(
            "SELECT id, transport_pattern, device_pattern, eq_profile_id, replay_gain_mode, updated_hlc
             FROM output_rules ORDER BY updated_hlc ASC, id ASC",
        )
        .map_err(map_db_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, i64>(5)?.max(0) as u64,
            ))
        })
        .map_err(map_db_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(map_db_err)?;
    let mut rules = Vec::with_capacity(rows.len());
    for (id, transport_pattern, device_pattern, eq_profile_id, replay_gain_mode, updated_hlc) in
        rows
    {
        rules.push(OutputRule {
            id,
            transport_pattern,
            device_pattern,
            eq_profile_id,
            replay_gain_mode: replay_gain_from_store(replay_gain_mode)?,
            updated_hlc,
        });
    }
    Ok(rules)
}
