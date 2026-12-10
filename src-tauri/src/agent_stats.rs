//! Per-agent activity statistics for the 活動量 panel.
//!
//! History is a flat list of status changes. Durations are derived by pairing a
//! `working` row with the next row for the same agent, capped so that an agent
//! that never reports again does not accumulate hours.

use rusqlite::{params, Connection};
use serde::Serialize;

use crate::error::AppResult;
use crate::now_ts;

/// A single status change.
#[derive(Debug, Clone, PartialEq)]
pub struct Activity {
    pub status: String,
    pub at: i64,
    /// Optional tokens reported with the event.
    pub tokens: i64,
}

/// One agent's summary for the panel.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentStatView {
    pub agent_id: i64,
    pub name: String,
    pub status: String,
    /// Number of `working` transitions since local midnight.
    pub sessions_today: i64,
    /// `working` → not working transitions in the last 7 days.
    pub completions_week: i64,
    /// Seconds counted as working today, this week and this month.
    pub active_today: i64,
    pub active_week: i64,
    /// Tokens reported today and in the last seven days. Adapters that do not
    /// report usage leave both at zero.
    pub tokens_today: i64,
    pub tokens_week: i64,
    /// Last 7 days of working seconds, oldest first.
    pub busy: Vec<i64>,
}

const DAY: i64 = 86_400;
/// A working interval longer than this is treated as "no further reports".
const MAX_GAP: i64 = 1_800;

/// Inserts one status change. Empty names are ignored by the caller.
pub fn record(
    conn: &Connection,
    account_id: &str,
    agent_id: i64,
    status: &str,
    at: i64,
    tokens: i64,
) -> AppResult<()> {
    conn.execute(
        "INSERT INTO agent_activity (account_id, agent_id, status, at, tokens)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![account_id, agent_id, status, at, tokens.max(0)],
    )?;
    // Careers are cosmetic: experience moves the villager's level, never the
    // economy. Retired villagers keep their row, so this also works for them.
    crate::villagers::award(conn, account_id, agent_id, crate::villagers::XP_PER_EVENT, at)?;
    Ok(())
}

/// Local midnight for the current instant.
pub fn day_start(now: i64) -> i64 {
    use chrono::{Local, TimeZone};
    let local = Local.timestamp_opt(now, 0).single();
    match local {
        Some(at) => at
            .date_naive()
            .and_hms_opt(0, 0, 0)
            .and_then(|midnight| midnight.and_local_timezone(Local).single())
            .map(|midnight| midnight.timestamp())
            .unwrap_or(now - now.rem_euclid(DAY)),
        None => now - now.rem_euclid(DAY),
    }
}

fn intervals(rows: &[Activity], now: i64) -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        if row.status != "working" {
            continue;
        }
        let end = rows
            .get(index + 1)
            .map(|next| next.at.min(now))
            .unwrap_or(now);
        if end > row.at {
            out.push((row.at, (end - row.at).min(MAX_GAP)));
        }
    }
    out
}

fn overlap(start: i64, seconds: i64, window_start: i64, window_end: i64) -> i64 {
    let from = start.max(window_start);
    let to = (start + seconds).min(window_end);
    (to - from).max(0)
}

fn sum_window(intervals: &[(i64, i64)], from: i64, to: i64) -> i64 {
    intervals
        .iter()
        .map(|(start, seconds)| overlap(*start, *seconds, from, to))
        .sum()
}

/// Summarises one agent from its ordered history.
pub fn summarize(
    agent_id: i64,
    name: &str,
    status: &str,
    rows: &[Activity],
    now: i64,
    today_start: i64,
) -> AgentStatView {
    let spans = intervals(rows, now);
    let week_start = today_start - 6 * DAY;
    let sessions_today = rows
        .iter()
        .filter(|row| row.status == "working" && row.at >= today_start)
        .count() as i64;
    let completions_week = rows
        .windows(2)
        .filter(|pair| {
            pair[0].status == "working" && pair[1].status != "working" && pair[1].at >= week_start
        })
        .count() as i64;
    let busy = (0..7)
        .map(|day| {
            let from = today_start - (6 - day) * DAY;
            sum_window(&spans, from, from + DAY)
        })
        .collect();
    let tokens_today = rows
        .iter()
        .filter(|row| row.at >= today_start)
        .map(|row| row.tokens)
        .fold(0i64, i64::saturating_add);
    let tokens_week = rows
        .iter()
        .filter(|row| row.at >= week_start)
        .map(|row| row.tokens)
        .fold(0i64, i64::saturating_add);
    AgentStatView {
        agent_id,
        name: name.to_string(),
        status: status.to_string(),
        sessions_today,
        completions_week,
        active_today: sum_window(&spans, today_start, now),
        active_week: sum_window(&spans, week_start, now),
        tokens_today,
        tokens_week,
        busy,
    }
}

/// Loads every agent plus its history for the account.
pub fn stats_for(conn: &Connection, account_id: &str) -> AppResult<Vec<AgentStatView>> {
    let now = now_ts();
    let today = day_start(now);
    let mut agents = conn.prepare(
        "SELECT id, name, status FROM villager_agents WHERE account_id = ?1 ORDER BY id",
    )?;
    let rows = agents.query_map(params![account_id], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    let mut history = conn.prepare(
        "SELECT agent_id, status, at, tokens FROM agent_activity
         WHERE account_id = ?1 ORDER BY agent_id, at",
    )?;
    let events = history.query_map(params![account_id], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            Activity {
                status: row.get(1)?,
                at: row.get(2)?,
                tokens: row.get(3)?,
            },
        ))
    })?;
    let mut by_agent: std::collections::HashMap<i64, Vec<Activity>> =
        std::collections::HashMap::new();
    for event in events {
        let (agent_id, activity) = event?;
        by_agent.entry(agent_id).or_default().push(activity);
    }
    let mut out = Vec::new();
    for agent in rows {
        let (id, name, status) = agent?;
        let history = by_agent.remove(&id).unwrap_or_default();
        out.push(summarize(id, &name, &status, &history, now, today));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn rows(items: &[(&str, i64)]) -> Vec<Activity> {
        items
            .iter()
            .map(|(status, at)| Activity {
                status: (*status).to_string(),
                at: *at,
                tokens: 0,
            })
            .collect()
    }

    #[test]
    fn working_intervals_are_capped_and_counted() {
        let now = 1_700_000_000;
        let today = now - 3_600;
        let stat = summarize(
            1,
            "Claude",
            "idle",
            &rows(&[("working", now - 1_800), ("idle", now - 600)]),
            now,
            today,
        );
        assert_eq!(stat.sessions_today, 1);
        assert_eq!(stat.active_today, 1_200);
        assert_eq!(stat.completions_week, 1);
    }

    #[test]
    fn an_open_interval_is_capped() {
        let now = 1_700_000_000;
        let stat = summarize(
            1,
            "Codex",
            "working",
            &rows(&[("working", now - 7_200)]),
            now,
            now - DAY,
        );
        assert_eq!(stat.active_today, MAX_GAP);
        assert_eq!(stat.completions_week, 0);
    }

    #[test]
    fn history_seven_days_is_oldest_first() {
        let now = 1_700_000_000;
        let today = day_start(now);
        let stat = summarize(
            1,
            "Claude",
            "idle",
            &rows(&[
                ("working", today - 2 * DAY),
                ("idle", today - 2 * DAY + 300),
                ("working", today),
                ("idle", today + 60),
            ]),
            now.max(today + 120),
            today,
        );
        assert_eq!(stat.busy.len(), 7);
        assert_eq!(stat.busy[4], 300);
        assert_eq!(stat.busy[6], 60);
        assert_eq!(stat.sessions_today, 1);
    }

    #[test]
    fn token_totals_respect_the_windows() {
        let now = 1_700_000_000;
        let today = day_start(now);
        let rows = vec![
            Activity {
                status: "working".to_string(),
                at: today - 2 * DAY,
                tokens: 400,
            },
            Activity {
                status: "idle".to_string(),
                at: today - 2 * DAY + 60,
                tokens: 0,
            },
            Activity {
                status: "working".to_string(),
                at: today + 10,
                tokens: 1_000,
            },
            Activity {
                status: "idle".to_string(),
                at: today + 70,
                tokens: 500,
            },
            Activity {
                status: "idle".to_string(),
                at: today - 9 * DAY,
                tokens: 9_999,
            },
        ];
        let stat = summarize(1, "Claude", "idle", &rows, now, today);
        assert_eq!(stat.tokens_today, 1_500);
        assert_eq!(stat.tokens_week, 1_900);
    }

    #[test]
    fn recorded_rows_round_trip() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        conn.execute(
            "INSERT INTO accounts (id, login, created_at) VALUES ('1', 'me', 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO villager_agents (account_id, name, status, created_at) VALUES ('1', 'Claude', 'idle', 0)",
            [],
        )
        .unwrap();
        let id = conn.last_insert_rowid();
        record(&conn, "1", id, "working", 100, 1_200).unwrap();
        record(&conn, "1", id, "idle", 160, 60).unwrap();
        let stats = stats_for(&conn, "1").unwrap();
        assert_eq!(stats.len(), 1);
        assert_eq!(stats[0].name, "Claude");
    }
}
