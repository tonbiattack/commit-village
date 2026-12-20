//! Local event inbox for AI agents.
//!
//! DeepSeek Harness and other tools cannot call into the desktop app, so the
//! app watches a small file instead: every line in `<data dir>/agent-events.jsonl`
//! is one JSON object describing an agent's state. The village applies the new
//! lines on the scheduler tick, so an agent that reports `working` is shown at
//! its desk without the user touching the app.
//!
//! Nothing here listens on a socket, and nothing is sent anywhere: the file is
//! local, plain text and fully under the user's control.

use std::fs;
use std::path::Path;

use rusqlite::{params, Connection};

use crate::error::AppResult;
use crate::now_ts;

pub const EVENT_FILE: &str = "agent-events.jsonl";
/// A `working` agent that stops sending events for this long is put to rest.
pub const AGENT_TIMEOUT_SECS: i64 = 15 * 60;
/// Safety valve: never apply more than this many lines in one tick.
pub const MAX_EVENTS_PER_TICK: usize = 500;
/// Activity halves after this many seconds without events.
pub const ACTIVITY_HALF_LIFE_SECS: f64 = 600.0;
/// Upper bound for the activity score shown in the UI.
pub const ACTIVITY_CAP: f64 = 12.0;
/// Upper bound for one event's token count. Larger values are clamped so a
/// buggy adapter cannot overflow the totals.
pub const TOKEN_CAP: i64 = 10_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentEvent {
    pub id: String,
    pub agent: String,
    pub repository: Option<String>,
    pub status: String,
    pub at: i64,
    /// Optional token usage. Adapters that do not report usage leave this at 0.
    pub tokens: i64,
    /// Session/process identity so two sessions with the same tool name can be
    /// shown as two villagers. Empty when the adapter does not send one.
    pub instance: String,
}

/// Accepts the English state names plus the Japanese labels used by the UI.
pub fn normalize_status(raw: &str) -> Option<&'static str> {
    match raw.trim().to_lowercase().as_str() {
        "working" | "作業中" | "active" | "running" => Some("working"),
        "idle" | "待機" | "待機中" | "waiting" => Some("idle"),
        "resting" | "休憩" | "休憩中" | "rest" => Some("resting"),
        _ => None,
    }
}

/// Parses one JSON line. The `at` timestamp is optional and defaults to now.
pub fn parse_line(line: &str) -> Result<AgentEvent, String> {
    let value: serde_json::Value = serde_json::from_str(line.trim())
        .map_err(|error| format!("JSON として読めません: {error}"))?;
    let text = |key: &str| {
        value
            .get(key)
            .and_then(|item| item.as_str())
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_string)
    };
    let id = text("id").ok_or("id がありません")?;
    let agent = text("agent").ok_or("agent がありません")?;
    let status = text("status")
        .and_then(|raw| normalize_status(&raw).map(str::to_string))
        .ok_or("status は working / idle / resting のいずれかにしてください")?;
    let repository = text("repository");
    // `session` / `sessionId` are accepted as aliases so existing adapters
    // that already know their session id can opt in without a new field name.
    let instance = text("instance")
        .or_else(|| text("session"))
        .or_else(|| text("sessionId"))
        .map(|raw| raw.chars().take(120).collect::<String>())
        .unwrap_or_default();
    let tokens = parse_tokens(&value);
    let at = value
        .get("at")
        .and_then(|item| item.as_i64())
        .filter(|item| *item > 0)
        .unwrap_or_else(now_ts);
    Ok(AgentEvent {
        id,
        agent,
        repository,
        status,
        at,
        tokens,
        instance,
    })
}

/// Reads an optional token count.
///
/// Accepts a plain number or an object with the fields common AI CLIs report
/// (`input`, `output`, `cacheRead`, `cacheWrite`, and their snake_case forms).
/// Anything unrecognised counts as zero, so old payloads keep working.
fn parse_tokens(value: &serde_json::Value) -> i64 {
    let number = |item: &serde_json::Value| {
        item.as_i64()
            .or_else(|| item.as_f64().map(|number| number as i64))
            .filter(|number| *number >= 0)
    };
    let usage = match value.get("tokens") {
        Some(usage) => usage,
        None => return 0,
    };
    if let Some(single) = number(usage) {
        return single.min(TOKEN_CAP);
    }
    let Some(object) = usage.as_object() else {
        return 0;
    };
    let total = [
        "input",
        "output",
        "cacheRead",
        "cacheWrite",
        "cache_read",
        "cache_write",
        "cache_read_input_tokens",
        "cache_creation_input_tokens",
    ]
    .iter()
    .filter_map(|key| object.get(*key))
    .filter_map(number)
    .fold(0i64, i64::saturating_add);
    total.min(TOKEN_CAP)
}

/// Recent-event intensity: 1 point per event, halving every 10 quiet minutes.
pub fn next_activity(previous: f64, last_event_at: i64, now: i64) -> f64 {
    let elapsed = (now - last_event_at).max(0) as f64;
    let decayed = previous.max(0.0) * 0.5f64.powf(elapsed / ACTIVITY_HALF_LIFE_SECS);
    (decayed + 1.0).min(ACTIVITY_CAP)
}

/// Finds the villager row an event belongs to.
///
/// A non-empty `instance` is an identity on its own, so two sessions of the
/// same tool become two villagers. Events without an instance keep the legacy
/// name-based behaviour. A legacy row (empty instance) is adopted by the first
/// instance event that names the same agent, which preserves existing data
/// when adapters start sending session ids.
fn find_existing(
    conn: &Connection,
    account: &str,
    event: &AgentEvent,
) -> AppResult<Option<(i64, f64, i64, String)>> {
    let instance = event.instance.trim();
    let mut existing: Option<(i64, f64, i64, String)> = None;
    if !instance.is_empty() {
        existing = conn
            .query_row(
                "SELECT id, activity, last_event_at, status FROM villager_agents
                 WHERE account_id = ?1 AND instance_key = ?2
                 ORDER BY id LIMIT 1",
                params![account, instance],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .ok();
    }
    if existing.is_some() {
        return Ok(existing);
    }

    let legacy: Vec<(i64, f64, i64, String)> = {
        let mut stmt = conn.prepare(
            "SELECT id, activity, last_event_at, status FROM villager_agents
             WHERE account_id = ?1 AND name = ?2 COLLATE NOCASE
               AND (instance_key = '' OR instance_key IS NULL)
             ORDER BY id",
        )?;
        let rows = stmt.query_map(params![account, event.agent], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    if instance.is_empty() {
        if let Some(row) = legacy.into_iter().next() {
            return Ok(Some(row));
        }
        // Older adapters that never sent an instance keep matching a single
        // existing villager with the same name.
        let all: Vec<(i64, f64, i64, String)> = {
            let mut stmt = conn.prepare(
                "SELECT id, activity, last_event_at, status FROM villager_agents
                 WHERE account_id = ?1 AND name = ?2 COLLATE NOCASE
                 ORDER BY id",
            )?;
            let rows = stmt.query_map(params![account, event.agent], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        return Ok(if all.len() == 1 {
            all.into_iter().next()
        } else {
            None
        });
    }
    if legacy.len() == 1 {
        let row = legacy.into_iter().next().unwrap();
        conn.execute(
            "UPDATE villager_agents SET instance_key = ?1 WHERE id = ?2",
            params![instance, row.0],
        )?;
        existing = Some(row);
    }
    Ok(existing)
}

/// Applies one event. Returns `false` when the id was already applied.
pub fn apply(conn: &Connection, account: &str, event: &AgentEvent, now: i64) -> AppResult<bool> {
    let seen: i64 = conn.query_row(
        "SELECT COUNT(*) FROM agent_events_applied WHERE id = ?1",
        params![event.id],
        |row| row.get(0),
    )?;
    if seen > 0 {
        return Ok(false);
    }

    let repository_id: Option<i64> = match event.repository.as_deref() {
        Some(name) => conn
            .query_row(
                "SELECT id FROM repositories WHERE account_id = ?1 AND full_name = ?2 COLLATE NOCASE",
                params![account, name],
                |row| row.get(0),
            )
            .ok(),
        None => None,
    };
    let existing = find_existing(conn, account, event)?;
    if let Some((_, _, last, _)) = &existing {
        // Events can arrive slightly out of order from parallel hooks. Older
        // news must not overwrite a newer state or reset the activity clock.
        if *last > 0 && event.at < *last {
            conn.execute(
                "INSERT OR IGNORE INTO agent_events_applied (id, applied_at) VALUES (?1, ?2)",
                params![event.id, now],
            )?;
            return Ok(false);
        }
    }
    let activity = existing
        .as_ref()
        .map(|(_, previous, last, _)| next_activity(*previous, *last, now))
        .unwrap_or(1.0);
    let mut recorded: Option<(i64, String)> = None;
    match existing {
        Some((agent_id, _, _, previous_status)) => {
            if previous_status != event.status || event.tokens > 0 {
                recorded = Some((agent_id, event.status.clone()));
            }
            conn.execute(
                "UPDATE villager_agents
                 SET status = ?1, last_seen_at = ?2,
                     repository_id = COALESCE(?3, repository_id),
                     activity = ?5, last_event_at = ?2
                 WHERE id = ?4",
                params![event.status, now, repository_id, agent_id, activity],
            )?;
        }
        None => {
            conn.execute(
                "INSERT INTO villager_agents
                     (account_id, name, status, repository_id, created_at, last_seen_at, activity, last_event_at, instance_key)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5, 1.0, ?5, ?6)",
                params![account, event.agent, event.status, repository_id, now, event.instance],
            )?;
            let agent_id = conn.last_insert_rowid();
            crate::agent_stats::record(conn, account, agent_id, &event.status, now, event.tokens)?;
        }
    }
    if let Some((agent_id, status)) = recorded {
        crate::agent_stats::record(conn, account, agent_id, &status, now, event.tokens)?;
    }
    conn.execute(
        "INSERT OR IGNORE INTO agent_events_applied (id, applied_at) VALUES (?1, ?2)",
        params![event.id, now],
    )?;
    Ok(true)
}

/// Reads the inbox and applies every valid line. Processed lines are cleared so
/// the file cannot grow forever; a crash before the clear is safe because the
/// applied-id table makes a replay a no-op.
pub fn poll(conn: &Connection, account: &str, data_dir: &Path, now: i64) -> AppResult<usize> {
    let path = data_dir.join(EVENT_FILE);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error.into()),
    };
    let mut lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    if lines.len() > MAX_EVENTS_PER_TICK {
        lines = lines.split_off(lines.len() - MAX_EVENTS_PER_TICK);
    }
    let mut applied = 0;
    for line in lines {
        if let Ok(event) = parse_line(line) {
            if apply(conn, account, &event, now)? {
                applied += 1;
            }
        }
    }
    let _ = fs::remove_file(&path);
    Ok(applied)
}

/// Puts `working` agents to rest when their events went quiet.
pub fn expire(conn: &Connection, account: &str, now: i64) -> AppResult<usize> {
    let cutoff = now - AGENT_TIMEOUT_SECS;
    let changed = conn.execute(
        "UPDATE villager_agents SET status = 'idle'
         WHERE account_id = ?1 AND status = 'working'
           AND last_seen_at > 0 AND last_seen_at < ?2",
        params![account, cutoff],
    )?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn conn() -> Connection {
        let conn = db::open_memory().unwrap();
        conn.execute(
            "INSERT INTO accounts (id, login, created_at) VALUES ('1', 'tester', 0)",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn activity_decays_and_is_capped() {
        assert!((next_activity(0.0, 0, 1_000) - 1.0).abs() < f64::EPSILON);
        // One half-life of quiet halves the previous score before the new point.
        let grown = next_activity(1.0, 1_000, 1_600);
        assert!((grown - 1.5).abs() < 1e-9, "got {grown}");
        assert!((next_activity(ACTIVITY_CAP, 1_000, 1_000) - ACTIVITY_CAP).abs() < f64::EPSILON);
        // Clock skew (an event dated in the past) must not decay below zero.
        assert!((next_activity(2.0, 5_000, 1_000) - 3.0).abs() < 1e-9);
    }

    #[test]
    fn apply_accumulates_activity_for_the_same_agent() {
        let conn = conn();
        let event = |id: &str, at: i64| AgentEvent {
            id: id.to_string(),
            agent: "DSH".to_string(),
            repository: None,
            status: "working".to_string(),
            at,
            tokens: 0,
            instance: String::new(),
        };
        assert!(apply(&conn, "1", &event("e1", 1_000), 1_000).unwrap());
        assert!(apply(&conn, "1", &event("e2", 1_600), 1_600).unwrap());
        let (activity, last): (f64, i64) = conn
            .query_row(
                "SELECT activity, last_event_at FROM villager_agents WHERE name = 'DSH'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert!((activity - 1.5).abs() < 1e-9, "got {activity}");
        assert_eq!(last, 1_600);
    }

    #[test]
    fn token_usage_is_read_in_several_shapes() {
        let plain =
            parse_line(r#"{"id":"t1","agent":"A","status":"working","tokens":1234}"#).unwrap();
        assert_eq!(plain.tokens, 1234);

        let object = parse_line(
            r#"{"id":"t2","agent":"A","status":"working","tokens":{"input":100,"output":50,"cacheRead":10}}"#,
        )
        .unwrap();
        assert_eq!(object.tokens, 160);

        // Negative and non-numeric counts are ignored rather than trusted.
        let negative =
            parse_line(r#"{"id":"t3","agent":"A","status":"working","tokens":-5}"#).unwrap();
        assert_eq!(negative.tokens, 0);
        let text =
            parse_line(r#"{"id":"t4","agent":"A","status":"working","tokens":"lots"}"#).unwrap();
        assert_eq!(text.tokens, 0);

        // Old payloads without the field keep working.
        let missing = parse_line(r#"{"id":"t5","agent":"A","status":"working"}"#).unwrap();
        assert_eq!(missing.tokens, 0);

        let huge =
            parse_line(r#"{"id":"t6","agent":"A","status":"working","tokens":999999999999}"#)
                .unwrap();
        assert_eq!(huge.tokens, TOKEN_CAP);
    }

    #[test]
    fn tokens_accumulate_without_a_status_change() {
        let conn = conn();
        let first = crate::now_ts();
        let one =
            parse_line(r#"{"id":"a","agent":"DSH","status":"working","tokens":1200}"#).unwrap();
        let two = parse_line(
            r#"{"id":"b","agent":"DSH","status":"working","tokens":{"input":300,"output":100}}"#,
        )
        .unwrap();
        assert!(apply(&conn, "1", &one, first).unwrap());
        assert!(apply(&conn, "1", &two, first).unwrap());
        let stats = crate::agent_stats::stats_for(&conn, "1").unwrap();
        assert_eq!(stats.len(), 1);
        assert_eq!(stats[0].tokens_today, 1_600);
        assert_eq!(stats[0].tokens_week, 1_600);
    }

    #[test]
    fn statuses_accept_english_and_japanese() {
        assert_eq!(normalize_status("Working"), Some("working"));
        assert_eq!(normalize_status("作業中"), Some("working"));
        assert_eq!(normalize_status("休憩中"), Some("resting"));
        assert_eq!(normalize_status("idle"), Some("idle"));
        assert_eq!(normalize_status("unknown"), None);
    }

    #[test]
    fn parses_valid_and_rejects_invalid_lines() {
        let event =
            parse_line(r#"{"id":"e1","agent":"Claude","status":"作業中","repository":"a/b"}"#)
                .unwrap();
        assert_eq!(event.status, "working");
        assert_eq!(event.repository.as_deref(), Some("a/b"));
        assert!(parse_line("not json").is_err());
        assert!(parse_line(r#"{"agent":"Claude","status":"idle"}"#).is_err());
        assert!(parse_line(r#"{"id":"e1","agent":"Claude","status":"sleeping"}"#).is_err());
    }

    #[test]
    fn apply_creates_then_updates_and_dedupes() {
        let conn = conn();
        let first = parse_line(r#"{"id":"e1","agent":"Claude","status":"working"}"#).unwrap();
        assert!(apply(&conn, "1", &first, 100).unwrap());
        // Replaying the same id must not duplicate the agent.
        assert!(!apply(&conn, "1", &first, 100).unwrap());
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM villager_agents", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);

        let second = parse_line(r#"{"id":"e2","agent":"claude","status":"resting"}"#).unwrap();
        assert!(apply(&conn, "1", &second, 200).unwrap());
        let (status, seen): (String, i64) = conn
            .query_row(
                "SELECT status, last_seen_at FROM villager_agents",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(status, "resting");
        assert_eq!(seen, 200);
    }

    #[test]
    fn stale_working_agents_fall_asleep() {
        let conn = conn();
        let event = parse_line(r#"{"id":"e1","agent":"Claude","status":"working"}"#).unwrap();
        apply(&conn, "1", &event, 1_000).unwrap();
        assert_eq!(
            expire(&conn, "1", 1_000 + AGENT_TIMEOUT_SECS - 1).unwrap(),
            0
        );
        assert_eq!(
            expire(&conn, "1", 1_000 + AGENT_TIMEOUT_SECS + 1).unwrap(),
            1
        );
        let status: String = conn
            .query_row("SELECT status FROM villager_agents", [], |row| row.get(0))
            .unwrap();
        assert_eq!(status, "idle");
    }

    #[test]
    fn poll_reads_the_inbox_and_clears_it() {
        let conn = conn();
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("cv-events-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(EVENT_FILE),
            "{\"id\":\"e1\",\"agent\":\"Claude\",\"status\":\"working\"}\n{broken\n",
        )
        .unwrap();
        assert_eq!(poll(&conn, "1", &dir, 100).unwrap(), 1);
        assert_eq!(poll(&conn, "1", &dir, 200).unwrap(), 0);
        assert!(!dir.join(EVENT_FILE).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn instance_event(id: &str, instance: &str, status: &str, at: i64) -> AgentEvent {
        AgentEvent {
            id: id.to_string(),
            agent: "Claude".to_string(),
            repository: None,
            status: status.to_string(),
            at,
            tokens: 0,
            instance: instance.to_string(),
        }
    }

    #[test]
    fn same_named_sessions_become_separate_agents() {
        let conn = conn();
        apply(&conn, "1", &instance_event("e1", "s1", "working", 1_000), 1_000).unwrap();
        apply(&conn, "1", &instance_event("e2", "s2", "resting", 1_001), 1_001).unwrap();
        let rows: Vec<(String, String, String)> = {
            let mut stmt = conn
                .prepare("SELECT name, instance_key, status FROM villager_agents ORDER BY instance_key")
                .unwrap();
            let rows = stmt
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
                .unwrap();
            rows.collect::<Result<Vec<_>, _>>().unwrap()
        };
        assert_eq!(
            rows,
            vec![
                ("Claude".to_string(), "s1".to_string(), "working".to_string()),
                ("Claude".to_string(), "s2".to_string(), "resting".to_string()),
            ]
        );
    }

    #[test]
    fn legacy_agent_is_adopted_by_the_first_instance() {
        let conn = conn();
        let legacy = parse_line(r#"{"id":"e1","agent":"Claude","status":"working","at":1000}"#).unwrap();
        apply(&conn, "1", &legacy, 1_000).unwrap();
        apply(&conn, "1", &instance_event("e2", "s1", "idle", 1_010), 1_010).unwrap();
        let rows: Vec<(i64, String, String)> = {
            let mut stmt = conn
                .prepare("SELECT COUNT(*) OVER (), instance_key, status FROM villager_agents")
                .unwrap();
            let rows = stmt
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
                .unwrap();
            rows.collect::<Result<Vec<_>, _>>().unwrap()
        };
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, 1);
        assert_eq!(rows[0].1, "s1");
        assert_eq!(rows[0].2, "idle");
    }

    #[test]
    fn older_events_do_not_overwrite_newer_state() {
        let conn = conn();
        apply(&conn, "1", &instance_event("e2", "s1", "working", 2_000), 2_000).unwrap();
        // An event that was written earlier but arrives late.
        assert!(!apply(&conn, "1", &instance_event("e1", "s1", "idle", 1_000), 2_010).unwrap());
        let (status, last): (String, i64) = conn
            .query_row("SELECT status, last_event_at FROM villager_agents", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(status, "working");
        assert_eq!(last, 2_000);
    }

    #[test]
    fn instance_aliases_are_accepted() {
        for field in ["instance", "session", "sessionId"] {
            let line = format!(
                r#"{{"id":"x","agent":"Claude","status":"working","{field}":"abc"}}"#
            );
            assert_eq!(parse_line(&line).unwrap().instance, "abc");
        }
    }
}
