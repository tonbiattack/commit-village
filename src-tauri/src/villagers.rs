//! Villager careers: jobs, experience and history.
//!
//! Experience is a cosmetic record of how long an agent has been around the
//! village; it never changes gold, rewards or GitHub activity. A job is a
//! user-visible label with a small experience bonus for flavour, and retiring a
//! villager keeps the row and its history so the record survives.

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::error::AppResult;

/// Jobs a villager can take. Labels live in the frontend.
pub const JOBS: [&str; 3] = ["artisan", "scholar", "explorer"];
/// Experience granted for one recorded agent event.
pub const XP_PER_EVENT: i64 = 10;
/// Highest level a villager can reach.
pub const MAX_LEVEL: i64 = 20;
/// Experience points needed to go from `level` to `level + 1`.
pub fn xp_step(level: i64) -> i64 {
    60 * level * level
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: i64,
    /// created / job / renamed / retired / returned / level
    pub kind: String,
    pub detail: String,
    pub at: i64,
}

pub fn valid_job(job: &str) -> bool {
    JOBS.contains(&job)
}

/// Experience multiplier in percent for a job. Kept small: experience is a
/// pastime, not a second economy.
pub fn job_multiplier(job: &str) -> i64 {
    match job {
        "scholar" => 120,
        "explorer" => 110,
        _ => 100,
    }
}

/// Level reached with `xp`, starting at 1 and capped at [`MAX_LEVEL`].
pub fn level_for(xp: i64) -> i64 {
    let mut level = 1;
    while level < MAX_LEVEL && xp >= xp_step(level) {
        level += 1;
    }
    level
}

fn log(
    conn: &Connection,
    account_id: &str,
    agent_id: i64,
    kind: &str,
    detail: &str,
    at: i64,
) -> AppResult<()> {
    conn.execute(
        "INSERT INTO villager_history (account_id, agent_id, kind, detail, at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![account_id, agent_id, kind, detail, at],
    )?;
    Ok(())
}

/// Adds experience for one event. Does nothing when the villager is gone.
pub fn award(
    conn: &Connection,
    account_id: &str,
    agent_id: i64,
    base_xp: i64,
    at: i64,
) -> AppResult<()> {
    let row: Option<(String, i64, i64)> = conn
        .query_row(
            "SELECT job, xp, level FROM villager_agents WHERE id = ?1 AND account_id = ?2",
            params![agent_id, account_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((job, xp, level)) = row else {
        return Ok(());
    };
    let spec = crate::villages::specialization(conn, account_id)?;
    let gain = (base_xp
        * crate::villages::xp_percent(&spec)
        / 100
        * job_multiplier(&job)
        / 100)
        .max(0);
    let next_xp = xp.saturating_add(gain);
    let next_level = level_for(next_xp);
    conn.execute(
        "UPDATE villager_agents SET xp = ?3, level = ?4 WHERE id = ?1 AND account_id = ?2",
        params![agent_id, account_id, next_xp, next_level],
    )?;
    if next_level > level {
        log(
            conn,
            account_id,
            agent_id,
            "level",
            &format!("Lv{level} → Lv{next_level}"),
            at,
        )?;
    }
    Ok(())
}

pub fn set_job(
    conn: &Connection,
    account_id: &str,
    agent_id: i64,
    job: &str,
    at: i64,
) -> AppResult<()> {
    let changed = conn.execute(
        "UPDATE villager_agents SET job = ?3 WHERE id = ?1 AND account_id = ?2",
        params![agent_id, account_id, job],
    )?;
    if changed == 0 {
        return Err(crate::error::AppError::msg("その村人は見つかりません"));
    }
    log(conn, account_id, agent_id, "job", job, at)?;
    Ok(())
}

pub fn rename(
    conn: &Connection,
    account_id: &str,
    agent_id: i64,
    name: &str,
    at: i64,
) -> AppResult<()> {
    let previous: Option<String> = conn
        .query_row(
            "SELECT name FROM villager_agents WHERE id = ?1 AND account_id = ?2",
            params![agent_id, account_id],
            |row| row.get(0),
        )
        .optional()?;
    let Some(previous) = previous else {
        return Err(crate::error::AppError::msg("その村人は見つかりません"));
    };
    if previous == name {
        return Ok(());
    }
    conn.execute(
        "UPDATE villager_agents SET name = ?3 WHERE id = ?1 AND account_id = ?2",
        params![agent_id, account_id, name],
    )?;
    log(
        conn,
        account_id,
        agent_id,
        "renamed",
        &format!("{previous} → {name}"),
        at,
    )?;
    Ok(())
}

/// Marks a villager as retired. The row and its history stay.
pub fn retire(conn: &Connection, account_id: &str, agent_id: i64, at: i64) -> AppResult<()> {
    let changed = conn.execute(
        "UPDATE villager_agents SET retired_at = ?3
         WHERE id = ?1 AND account_id = ?2 AND retired_at = 0",
        params![agent_id, account_id, at],
    )?;
    if changed == 0 {
        return Err(crate::error::AppError::msg("その村人は見つかりません"));
    }
    log(conn, account_id, agent_id, "retired", "引退", at)?;
    Ok(())
}

/// Brings a retired villager back with the same experience and history.
pub fn unretire(conn: &Connection, account_id: &str, agent_id: i64, at: i64) -> AppResult<()> {
    let changed = conn.execute(
        "UPDATE villager_agents SET retired_at = 0
         WHERE id = ?1 AND account_id = ?2 AND retired_at <> 0",
        params![agent_id, account_id],
    )?;
    if changed == 0 {
        return Err(crate::error::AppError::msg("その村人は見つかりません"));
    }
    log(conn, account_id, agent_id, "returned", "復帰", at)?;
    Ok(())
}

pub fn log_created(conn: &Connection, account_id: &str, agent_id: i64, at: i64) -> AppResult<()> {
    log(conn, account_id, agent_id, "created", "村人になった", at)
}

pub fn history(conn: &Connection, account_id: &str, agent_id: i64) -> AppResult<Vec<HistoryEntry>> {
    let mut stmt = conn.prepare(
        "SELECT id, kind, detail, at FROM villager_history
         WHERE account_id = ?1 AND agent_id = ?2 ORDER BY id DESC LIMIT 20",
    )?;
    let rows = stmt.query_map(params![account_id, agent_id], |row| {
        Ok(HistoryEntry {
            id: row.get(0)?,
            kind: row.get(1)?,
            detail: row.get(2)?,
            at: row.get(3)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn setup() -> Connection {
        let conn = db::open_memory().unwrap();
        conn.execute(
            "INSERT INTO accounts (id, login, created_at) VALUES ('a', 'a', 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO villager_agents (account_id, name, status, created_at)
             VALUES ('a', 'Claude', 'idle', 0)",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn levels_follow_the_threshold_curve() {
        assert_eq!(level_for(0), 1);
        assert_eq!(level_for(59), 1);
        assert_eq!(level_for(60), 2);
        assert_eq!(level_for(239), 2);
        assert_eq!(level_for(240), 3);
        assert_eq!(level_for(1_000_000), MAX_LEVEL);
    }

    #[test]
    fn jobs_are_validated_and_scholars_learn_faster() {
        assert!(valid_job("artisan"));
        assert!(valid_job("scholar"));
        assert!(valid_job("explorer"));
        assert!(!valid_job("wizard"));
        assert_eq!(job_multiplier("scholar"), 120);
        assert_eq!(job_multiplier("explorer"), 110);
        assert_eq!(job_multiplier("artisan"), 100);
    }

    #[test]
    fn academy_specialization_boosts_xp() {
        let conn = setup();
        crate::villages::ensure(&conn, "a", 0).unwrap();
        crate::villages::set_specialization(&conn, "a", "academy").unwrap();
        award(&conn, "a", 1, 60, 10).unwrap();
        let xp: i64 = conn
            .query_row("SELECT xp FROM villager_agents WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(xp, 72);
    }

    #[test]
    fn awarding_xp_levels_up_and_logs_it() {
        let conn = setup();
        award(&conn, "a", 1, 60, 10).unwrap();
        let (xp, level): (i64, i64) = conn
            .query_row(
                "SELECT xp, level FROM villager_agents WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!((xp, level), (60, 2));
        let entries = history(&conn, "a", 1).unwrap();
        assert_eq!(entries[0].kind, "level");
    }

    #[test]
    fn retire_and_return_keep_experience() {
        let conn = setup();
        award(&conn, "a", 1, 60, 10).unwrap();
        retire(&conn, "a", 1, 20).unwrap();
        let retired: i64 = conn
            .query_row(
                "SELECT retired_at FROM villager_agents WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(retired, 20);
        unretire(&conn, "a", 1, 30).unwrap();
        let (retired, xp): (i64, i64) = conn
            .query_row(
                "SELECT retired_at, xp FROM villager_agents WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!((retired, xp), (0, 60));
        let kinds: Vec<String> = history(&conn, "a", 1)
            .unwrap()
            .into_iter()
            .map(|entry| entry.kind)
            .collect();
        assert!(kinds.contains(&"retired".to_string()));
        assert!(kinds.contains(&"returned".to_string()));
    }

    #[test]
    fn rename_records_both_names() {
        let conn = setup();
        rename(&conn, "a", 1, "Codex", 10).unwrap();
        let entries = history(&conn, "a", 1).unwrap();
        assert_eq!(entries[0].kind, "renamed");
        assert!(entries[0].detail.contains("Claude"));
        assert!(entries[0].detail.contains("Codex"));
    }
}
