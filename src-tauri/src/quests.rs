use chrono::{DateTime, Datelike, Duration, Local, TimeZone};
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{AppError, AppResult};

/// One concrete goal. Targets are intentionally small: the quest should be a
/// nudge towards normal work, never a reason to write commits for the sake of it.
#[derive(Debug, Clone, Copy)]
pub struct QuestDef {
    pub id: &'static str,
    pub title: &'static str,
    pub period: Period,
    /// Activity event kind counted by this quest.
    pub kind: &'static str,
    pub target: i64,
    pub reward: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Daily,
    Weekly,
}

pub const QUESTS: &[QuestDef] = &[
    QuestDef {
        id: "daily_commits",
        title: "今日のコミットを3つ積む",
        period: Period::Daily,
        kind: "commit",
        target: 3,
        reward: 40,
    },
    QuestDef {
        id: "daily_merge",
        title: "今日PRを1つマージする",
        period: Period::Daily,
        kind: "pr_merge",
        target: 1,
        reward: 60,
    },
    QuestDef {
        id: "weekly_commits",
        title: "今週10コミット積む",
        period: Period::Weekly,
        kind: "commit",
        target: 10,
        reward: 160,
    },
    QuestDef {
        id: "weekly_issues",
        title: "今週Issueを1つ閉じる",
        period: Period::Weekly,
        kind: "issue_closed",
        target: 1,
        reward: 120,
    },
];

impl Period {
    /// Local period key: `2026-12-10` for a day, `2026-W50` for a week.
    pub fn key(self, now: i64) -> String {
        let local = local_datetime(now);
        match self {
            Period::Daily => local.format("%Y-%m-%d").to_string(),
            Period::Weekly => {
                let week = local.iso_week();
                format!("{}-W{:02}", week.year(), week.week())
            }
        }
    }

    /// First instant of the period in the user's local time zone.
    pub fn start(self, now: i64) -> i64 {
        let local = local_datetime(now);
        let date = local.date_naive();
        let start = match self {
            Period::Daily => date.and_hms_opt(0, 0, 0).expect("midnight"),
            Period::Weekly => {
                let days = i64::from(date.weekday().num_days_from_monday());
                (date - Duration::days(days))
                    .and_hms_opt(0, 0, 0)
                    .expect("midnight")
            }
        };
        Local
            .from_local_datetime(&start)
            .earliest()
            .map(|value| value.timestamp())
            .unwrap_or(now)
    }

    pub fn label(self) -> &'static str {
        match self {
            Period::Daily => "デイリー",
            Period::Weekly => "ウィークリー",
        }
    }
}

fn local_datetime(now: i64) -> DateTime<Local> {
    Local
        .timestamp_opt(now, 0)
        .single()
        .unwrap_or_else(Local::now)
}

pub fn find(id: &str) -> Option<&'static QuestDef> {
    QUESTS.iter().find(|quest| quest.id == id)
}

/// How many matching events happened inside the current period.
pub fn progress(conn: &Connection, account_id: &str, def: &QuestDef, now: i64) -> AppResult<i64> {
    let start = def.period.start(now);
    let count: i64 = conn.query_row(
        "SELECT COUNT(*)
         FROM activity_events e
         JOIN repositories r ON r.id = e.repository_id
         WHERE r.account_id = ?1 AND e.kind = ?2 AND e.occurred_at >= ?3 AND e.occurred_at <= ?4",
        params![account_id, def.kind, start, now],
        |row| row.get(0),
    )?;
    Ok(count)
}

pub fn claimed(conn: &Connection, account_id: &str, id: &str, period_key: &str) -> AppResult<bool> {
    let found: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM quest_claims
             WHERE account_id = ?1 AND quest_id = ?2 AND period_key = ?3",
            params![account_id, id, period_key],
            |row| row.get(0),
        )
        .optional()?;
    Ok(found.is_some())
}

/// Awards the reward once per period. Returns the claimed reward in gold.
pub fn claim(conn: &Connection, account_id: &str, id: &str, now: i64) -> AppResult<i64> {
    let def = find(id).ok_or_else(|| AppError::msg("そのクエストは存在しません"))?;
    if progress(conn, account_id, def, now)? < def.target {
        return Err(AppError::msg("まだ達成していません"));
    }
    let key = def.period.key(now);
    let inserted = conn.execute(
        "INSERT OR IGNORE INTO quest_claims (account_id, quest_id, period_key, claimed_at, reward)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![account_id, def.id, key, now, def.reward],
    )?;
    if inserted == 0 {
        return Err(AppError::msg("この期間の報酬は受け取り済みです"));
    }
    conn.execute(
        "UPDATE wallet SET gold = gold + ?1 WHERE account_id = ?2",
        params![def.reward, account_id],
    )?;
    Ok(def.reward)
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
        conn.execute(
            "INSERT INTO wallet (account_id, gold, last_tick_at, last_tick_rate)
             VALUES ('1', 0, 0, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO repositories (id, account_id, owner, name, full_name, selected, added_at)
             VALUES (10, '1', 'tester', 'repo', 'tester/repo', 1, 0)",
            [],
        )
        .unwrap();
        conn
    }

    fn event(conn: &Connection, key: &str, kind: &str, at: i64) {
        conn.execute(
            "INSERT INTO activity_events (event_key, kind, repository_id, occurred_at, gold)
             VALUES (?1, ?2, 10, ?3, 0)",
            params![key, kind, at],
        )
        .unwrap();
    }

    fn gold(conn: &Connection) -> i64 {
        conn.query_row("SELECT gold FROM wallet", [], |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn key_and_start_follow_local_periods() {
        let now = Local::now().timestamp();
        let day = Period::Daily.key(now);
        assert_eq!(day.len(), 10, "YYYY-MM-DD: {day}");
        assert!(Period::Weekly.key(now).contains("-W"));
        let start = Period::Daily.start(now);
        assert!(start <= now);
        assert!(now - start < 26 * 60 * 60);
        let week_start = Period::Weekly.start(now);
        assert_eq!(week_start % 60, 0);
        assert!(week_start <= start);
    }

    #[test]
    fn progress_counts_only_the_current_period_and_kind() {
        let conn = conn();
        let now = Local::now().timestamp();
        let today = Period::Daily.start(now) + 60;
        event(&conn, "a", "commit", today);
        event(&conn, "b", "commit", today + 60);
        event(&conn, "c", "commit", Period::Daily.start(now) - 60);
        event(&conn, "d", "pr_merge", today);
        let def = find("daily_commits").unwrap();
        assert_eq!(progress(&conn, "1", def, now).unwrap(), 2);
        let merge = find("daily_merge").unwrap();
        assert_eq!(progress(&conn, "1", merge, now).unwrap(), 1);
    }

    #[test]
    fn claim_needs_progress_and_pays_once_per_period() {
        let conn = conn();
        let now = Local::now().timestamp();
        let def = find("daily_commits").unwrap();
        assert!(claim(&conn, "1", def.id, now).is_err(), "not reached yet");
        let today = Period::Daily.start(now) + 60;
        for index in 0..3 {
            event(&conn, &format!("e{index}"), "commit", today + index);
        }
        assert_eq!(claim(&conn, "1", def.id, now).unwrap(), 40);
        assert_eq!(gold(&conn), 40);
        assert!(claim(&conn, "1", def.id, now).is_err(), "already claimed");
        assert_eq!(gold(&conn), 40);
        // The next day is a new period and can be claimed again.
        let tomorrow = now + 24 * 60 * 60;
        let key = Period::Daily.key(tomorrow);
        assert_ne!(key, Period::Daily.key(now));
    }

    #[test]
    fn unknown_quest_is_rejected() {
        let conn = conn();
        assert!(claim(&conn, "1", "nope", Local::now().timestamp()).is_err());
    }
}
