//! Occasional village events.
//!
//! The village is mostly a quiet place: it reacts to real GitHub activity, but
//! between two syncs nothing happens. This module adds a small, slow rhythm of
//! visits -- a travelling merchant, an old chest, a passing traveller or a
//! short festival -- that the user can enjoy without having to watch the
//! village constantly.
//!
//! Design notes:
//!
//! - Only one event is active at a time. It lives for eight minutes and the
//!   next one appears roughly one to two hours later, so the village stays
//!   calm and the event does not turn into a clicker.
//! - At most six events start in any rolling 24 hours.
//! - The event kind and reward are derived from the account id and a spawn
//!   counter, so the same account sees the same sequence when the database is
//!   restored; there is no server-side state.
//! - Missing an event is harmless: it simply expires. Claiming is optional
//!   and never required to keep anything running.
//! - A claim is recorded in `village_events.resolved_at` inside a transaction,
//!   so restarting the app cannot pay the same event twice.
//! - Events only start while the app is running. That keeps the model honest:
//!   no reward is granted for time the user did not spend in the village, and
//!   the next launch simply resumes the normal rhythm.

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::error::AppError;
use crate::error::AppResult;
use crate::settings::Settings;

/// The event types, their labels and the short line shown in the event card.
const KINDS: [(&str, &str, &str, i64); 4] = [
    (
        "merchant",
        "旅の商人",
        "旅の商人が立ち寄り、村の産物を買い取っていった。",
        150,
    ),
    (
        "chest",
        "古びた宝箱",
        "広場の隅で古びた宝箱を見つけた。中には金貨が入っていた。",
        200,
    ),
    (
        "traveler",
        "旅人",
        "旅人が村の噂を聞きに立ち寄り、しばらく休んでいった。",
        100,
    ),
    (
        "festival",
        "小さな祭り",
        "村人たちが広場で小さな祭りを開き、村がにぎわった。",
        120,
    ),
];

/// Delay before the very first event after a fresh install.
const FIRST_DELAY_SECS: i64 = 10 * 60;
/// Minimum and maximum gap between two events.
const MIN_GAP_SECS: i64 = 70 * 60;
const MAX_GAP_SECS: i64 = 130 * 60;
/// How long an event stays claimable.
const LIFETIME_SECS: i64 = 8 * 60;
/// Hard cap per rolling 24 hours.
const MAX_PER_DAY: i64 = 6;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RandomEventView {
    pub id: i64,
    pub kind: String,
    pub label: String,
    pub message: String,
    pub reward_gold: i64,
    pub spawned_at: i64,
    pub expires_at: i64,
    pub remaining_seconds: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaimResult {
    pub kind: String,
    pub label: String,
    /// Gold actually paid by this call. Zero when the event was already
    /// claimed or had expired.
    pub gold: i64,
    /// True when this call found an earlier claim; the UI can stay quiet.
    pub already: bool,
    /// True when the event expired before the user could reach it.
    pub expired: bool,
}

/// Returns the claimable event for the account, if any. Expired rows are
/// ignored; `tick` turns them into history.
pub fn active(conn: &Connection, account_id: &str, now: i64) -> AppResult<Vec<RandomEventView>> {
    let event = conn
        .query_row(
            "SELECT id, kind, reward_gold, spawned_at, expires_at
             FROM village_events
             WHERE account_id = ?1 AND resolved_at IS NULL AND expires_at > ?2
             ORDER BY id DESC LIMIT 1",
            params![account_id, now],
            |row| {
                let kind: String = row.get(1)?;
                let reward_gold: i64 = row.get(2)?;
                let spawned_at: i64 = row.get(3)?;
                let expires_at: i64 = row.get(4)?;
                let (label, message) = describe(&kind);
                Ok(RandomEventView {
                    id: row.get(0)?,
                    kind,
                    label,
                    message,
                    reward_gold,
                    spawned_at,
                    expires_at,
                    remaining_seconds: (expires_at - now).max(0),
                })
            },
        )
        .optional()?;
    Ok(event.into_iter().collect())
}

/// Advances the event clock. Returns true when something visible changed, so
/// the scheduler can publish a new state to the UI.
pub fn tick(conn: &Connection, account_id: &str, now: i64) -> AppResult<bool> {
    let changed = expire(conn, account_id, now)?;
    if !Settings::load(conn)?.bool("events_enabled") {
        return Ok(changed);
    }
    if !active(conn, account_id, now)?.is_empty() {
        return Ok(changed);
    }

    let state = event_state(conn, account_id)?;
    let Some((spawn_count, next_spawn_at)) = state else {
        // First run: wait a little before the first visitor so the village
        // does not feel busy immediately after onboarding.
        save_event_state(conn, account_id, 0, now + FIRST_DELAY_SECS)?;
        return Ok(changed);
    };
    if now < next_spawn_at {
        return Ok(changed);
    }

    let recent: i64 = conn.query_row(
        "SELECT COUNT(*) FROM village_events WHERE account_id = ?1 AND spawned_at > ?2",
        params![account_id, now - 86_400],
        |row| row.get(0),
    )?;
    if recent >= MAX_PER_DAY {
        // Try again later instead of stacking events at midnight.
        save_event_state(conn, account_id, spawn_count, now + 60 * 60)?;
        return Ok(changed);
    }

    let seed = seed_for(account_id, spawn_count);
    let kind_index = pick(seed, 0, KINDS.len() as u64) as usize;
    let buildings: i64 = conn.query_row(
        "SELECT COUNT(*) FROM buildings b
         JOIN repositories r ON r.id = b.repository_id
         WHERE r.account_id = ?1",
        params![account_id],
        |row| row.get(0),
    )?;
    // Rewards grow slowly with the village but stay small compared to the
    // regular commit income, so an event never replaces real activity.
    let base = (10 + buildings * 3).clamp(10, 90);
    let multiplier = KINDS[kind_index].3;
    let reward = (base * multiplier / 100).max(1);
    let expires_at = now + LIFETIME_SECS;
    conn.execute(
        "INSERT INTO village_events
             (account_id, kind, spawned_at, expires_at, reward_gold)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![account_id, KINDS[kind_index].0, now, expires_at, reward],
    )?;
    let gap = MIN_GAP_SECS + pick(seed, 1, (MAX_GAP_SECS - MIN_GAP_SECS) as u64) as i64;
    save_event_state(conn, account_id, spawn_count + 1, now + gap)?;
    Ok(true)
}

/// Claims one event. Idempotent: a second call reports `already` and pays
/// nothing.
pub fn claim(conn: &Connection, account_id: &str, id: i64, now: i64) -> AppResult<ClaimResult> {
    let tx = conn.unchecked_transaction()?;
    let row = tx
        .query_row(
            "SELECT kind, reward_gold, expires_at, resolved_at
             FROM village_events WHERE id = ?1 AND account_id = ?2",
            params![id, account_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                ))
            },
        )
        .optional()?;
    let Some((kind, reward_gold, expires_at, resolved_at)) = row else {
        return Err(AppError::msg("そのイベントは見つかりませんでした"));
    };
    let (label, _) = describe(&kind);
    if resolved_at.is_some() {
        return Ok(ClaimResult {
            kind,
            label,
            gold: 0,
            already: true,
            expired: false,
        });
    }
    if expires_at <= now {
        tx.execute(
            "UPDATE village_events SET resolved_at = ?2, outcome = 'missed' WHERE id = ?1",
            params![id, now],
        )?;
        tx.commit()?;
        return Ok(ClaimResult {
            kind,
            label,
            gold: 0,
            already: false,
            expired: true,
        });
    }
    let changed = tx.execute(
        "UPDATE village_events SET resolved_at = ?2, outcome = 'claimed'
         WHERE id = ?1 AND resolved_at IS NULL",
        params![id, now],
    )?;
    if changed == 0 {
        // Another caller won the race; report it as already claimed.
        return Ok(ClaimResult {
            kind,
            label,
            gold: 0,
            already: true,
            expired: false,
        });
    }
    tx.execute(
        "INSERT OR IGNORE INTO wallet (account_id, gold, last_tick_at, last_tick_rate)
         VALUES (?1, 0, ?2, 0)",
        params![account_id, now],
    )?;
    tx.execute(
        "UPDATE wallet SET gold = gold + ?1 WHERE account_id = ?2",
        params![reward_gold, account_id],
    )?;
    tx.commit()?;
    Ok(ClaimResult {
        kind,
        label,
        gold: reward_gold,
        already: false,
        expired: false,
    })
}

fn expire(conn: &Connection, account_id: &str, now: i64) -> AppResult<bool> {
    let changed = conn.execute(
        "UPDATE village_events SET resolved_at = ?2, outcome = 'missed'
         WHERE account_id = ?1 AND resolved_at IS NULL AND expires_at <= ?2",
        params![account_id, now],
    )?;
    Ok(changed > 0)
}

fn event_state(conn: &Connection, account_id: &str) -> AppResult<Option<(i64, i64)>> {
    Ok(conn
        .query_row(
            "SELECT spawn_count, next_spawn_at FROM event_state WHERE account_id = ?1",
            params![account_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?)
}

fn save_event_state(
    conn: &Connection,
    account_id: &str,
    spawn_count: i64,
    next_spawn_at: i64,
) -> AppResult<()> {
    conn.execute(
        "INSERT INTO event_state (account_id, spawn_count, next_spawn_at)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(account_id) DO UPDATE SET
             spawn_count = excluded.spawn_count,
             next_spawn_at = excluded.next_spawn_at",
        params![account_id, spawn_count, next_spawn_at],
    )?;
    Ok(())
}

fn describe(kind: &str) -> (String, String) {
    KINDS
        .iter()
        .find(|entry| entry.0 == kind)
        .map(|entry| (entry.1.to_string(), entry.2.to_string()))
        .unwrap_or_else(|| {
            (
                "村のできごと".to_string(),
                "村に小さなできごとがあった。".to_string(),
            )
        })
}

/// Deterministic per-account pseudo random value. `salt` selects a different
/// dimension (kind, gap, ...) of the same event.
fn seed_for(account_id: &str, spawn_count: i64) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325 ^ spawn_count as u64;
    for byte in account_id.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    hash
}

fn pick(seed: u64, salt: u64, modulo: u64) -> u64 {
    let mut value = seed ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    value ^= value >> 30;
    value = value.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value ^= value >> 27;
    value = value.wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^= value >> 31;
    value % modulo.max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;

    fn connection() -> Connection {
        let conn = open_memory().expect("memory db");
        conn.execute(
            "INSERT INTO accounts (id, login, created_at) VALUES ('1', 'tester', 0)",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn first_tick_schedules_instead_of_spawning() {
        let conn = connection();
        let now = 1_000_000;
        assert!(!tick(&conn, "1", now).unwrap());
        assert!(active(&conn, "1", now).unwrap().is_empty());
    }

    #[test]
    fn spawns_one_event_and_keeps_only_one_active() {
        let conn = connection();
        let now = 1_000_000;
        tick(&conn, "1", now).unwrap();
        assert!(tick(&conn, "1", now + FIRST_DELAY_SECS + 1).unwrap());
        let events = active(&conn, "1", now + FIRST_DELAY_SECS + 2).unwrap();
        assert_eq!(events.len(), 1);
        assert!(events[0].reward_gold > 0);
        // A second tick while the event is still active must not stack.
        assert!(!tick(&conn, "1", now + FIRST_DELAY_SECS + 3).unwrap());
        assert_eq!(
            active(&conn, "1", now + FIRST_DELAY_SECS + 4)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn claim_pays_once() {
        let conn = connection();
        let now = 1_000_000;
        tick(&conn, "1", now).unwrap();
        tick(&conn, "1", now + FIRST_DELAY_SECS + 1).unwrap();
        let event = active(&conn, "1", now + FIRST_DELAY_SECS + 2).unwrap()[0].clone();
        let first = claim(&conn, "1", event.id, now + FIRST_DELAY_SECS + 3).unwrap();
        assert!(!first.already);
        assert_eq!(first.gold, event.reward_gold);
        let gold: i64 = conn
            .query_row(
                "SELECT gold FROM wallet WHERE account_id = '1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(gold, event.reward_gold);
        let second = claim(&conn, "1", event.id, now + FIRST_DELAY_SECS + 4).unwrap();
        assert!(second.already);
        assert_eq!(second.gold, 0);
        let gold: i64 = conn
            .query_row(
                "SELECT gold FROM wallet WHERE account_id = '1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(gold, event.reward_gold);
    }

    #[test]
    fn expired_event_cannot_be_claimed() {
        let conn = connection();
        let now = 1_000_000;
        tick(&conn, "1", now).unwrap();
        tick(&conn, "1", now + FIRST_DELAY_SECS + 1).unwrap();
        let event = active(&conn, "1", now + FIRST_DELAY_SECS + 2).unwrap()[0].clone();
        let late = event.expires_at + 1;
        let result = claim(&conn, "1", event.id, late).unwrap();
        assert!(result.expired);
        assert_eq!(result.gold, 0);
    }

    #[test]
    fn daily_cap_stops_spawns() {
        let conn = connection();
        let now = 1_000_000;
        tick(&conn, "1", now).unwrap();
        save_event_state(&conn, "1", 0, now).unwrap();
        for index in 0..MAX_PER_DAY {
            let at = now + index * 60;
            tick(&conn, "1", at).unwrap();
            let event = active(&conn, "1", at).unwrap();
            assert_eq!(event.len(), 1, "event {index} should spawn");
            claim(&conn, "1", event[0].id, at + 1).unwrap();
            // Shorten the gap so the next tick can spawn again.
            save_event_state(&conn, "1", index + 1, at).unwrap();
        }
        assert!(!tick(&conn, "1", now + 3600).unwrap());
        assert!(active(&conn, "1", now + 3600).unwrap().is_empty());
    }

    #[test]
    fn events_can_be_disabled() {
        let conn = connection();
        crate::db::set_setting(&conn, "events_enabled", "false").unwrap();
        let now = 1_000_000;
        tick(&conn, "1", now).unwrap();
        assert!(!tick(&conn, "1", now + FIRST_DELAY_SECS + 1).unwrap());
        assert!(active(&conn, "1", now + FIRST_DELAY_SECS + 2)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn kind_sequence_is_deterministic() {
        let first: Vec<u64> = (0..12)
            .map(|count| pick(seed_for("tester", count), 0, 4))
            .collect();
        let second: Vec<u64> = (0..12)
            .map(|count| pick(seed_for("tester", count), 0, 4))
            .collect();
        assert_eq!(first, second);
    }
}
