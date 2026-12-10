//! One-off import of older commits.
//!
//! GitHub's commit list is fetched newest-first, so a repository that has been
//! active for years never reaches its early history through ordinary syncs.
//! A backfill walks back one bounded window per repository, records the commits
//! through the same dedupe keys as a sync, and stores its progress so the UI
//! can show how far it has gone and what it has paid out.

use std::collections::HashSet;

use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{AppError, AppResult};
use crate::game::{self, Rewards};
use crate::github::{self, GitHubApi, GithubCommit};
use crate::settings::Settings;

pub const DAY_SECS: i64 = 86_400;
/// Pages fetched per repository. 5 pages = at most 500 commits per run, which
/// keeps a 90 day window well inside the 5,000 request hourly limit.
pub const MAX_PAGES: usize = 5;
pub const CHOICES: [i64; 3] = [30, 90, 365];

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackfillView {
    pub status: String,
    pub total: usize,
    pub done: usize,
    pub commits: i64,
    pub rewarded: i64,
    pub gold: i64,
    pub days: i64,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub message: Option<String>,
}

impl Default for BackfillView {
    fn default() -> Self {
        Self {
            status: "idle".into(),
            total: 0,
            done: 0,
            commits: 0,
            rewarded: 0,
            gold: 0,
            days: 0,
            started_at: 0,
            finished_at: None,
            message: None,
        }
    }
}

pub fn choices_ok(days: i64) -> bool {
    CHOICES.contains(&days)
}

/// Returns `(start, end)` for a window that ends at `end` and spans `days`.
pub fn window(end: i64, days: i64) -> (i64, i64) {
    let end = end.max(1);
    (end - days.clamp(1, 3650) * DAY_SECS, end)
}

pub fn load(conn: &Connection, account: &str) -> AppResult<Option<BackfillView>> {
    Ok(conn
        .query_row(
            "SELECT status, total, done, commits, rewarded, gold, days,
                    started_at, finished_at, message
             FROM backfill_runs WHERE account_id = ?1",
            params![account],
            |row| {
                Ok(BackfillView {
                    status: row.get(0)?,
                    total: row.get::<_, i64>(1)?.max(0) as usize,
                    done: row.get::<_, i64>(2)?.max(0) as usize,
                    commits: row.get(3)?,
                    rewarded: row.get(4)?,
                    gold: row.get(5)?,
                    days: row.get(6)?,
                    started_at: row.get(7)?,
                    finished_at: row.get(8)?,
                    message: row.get(9)?,
                })
            },
        )
        .optional()?)
}

pub fn mark_running(
    conn: &Connection,
    account: &str,
    days: i64,
    total: usize,
    now: i64,
) -> AppResult<()> {
    conn.execute(
        "INSERT INTO backfill_runs
            (account_id, status, total, done, commits, rewarded, gold, days, started_at)
         VALUES (?1, 'running', ?2, 0, 0, 0, 0, ?3, ?4)
         ON CONFLICT(account_id) DO UPDATE SET
            status = 'running', total = excluded.total, done = 0, commits = 0,
            rewarded = 0, gold = 0, days = excluded.days,
            started_at = excluded.started_at, finished_at = NULL, message = NULL",
        params![account, total as i64, days, now],
    )?;
    Ok(())
}

pub fn bump(
    conn: &Connection,
    account: &str,
    done: i64,
    commits: i64,
    rewarded: i64,
    gold: i64,
) -> AppResult<()> {
    conn.execute(
        "UPDATE backfill_runs
         SET done = done + ?2, commits = commits + ?3,
             rewarded = rewarded + ?4, gold = gold + ?5
         WHERE account_id = ?1",
        params![account, done, commits, rewarded, gold],
    )?;
    Ok(())
}

pub fn finish(
    conn: &Connection,
    account: &str,
    status: &str,
    message: Option<&str>,
    now: i64,
) -> AppResult<()> {
    conn.execute(
        "UPDATE backfill_runs
         SET status = ?2, finished_at = ?3, message = COALESCE(?4, message)
         WHERE account_id = ?1",
        params![account, status, now, message],
    )?;
    Ok(())
}

/// Inserts commits and pays the ones that have never been paid. Returns
/// `(new commits, rewarded commits, gold)`.
pub fn ingest(
    conn: &Connection,
    account: &str,
    repository_id: i64,
    branch: &str,
    commits: &[GithubCommit],
    now: i64,
) -> AppResult<(i64, i64, i64)> {
    let specialization = crate::villages::specialization(conn, account)?;
    let rewards =
        crate::game::scale_rewards(Rewards::from_settings(&Settings::load(conn)?), &specialization);
    let mut seen: HashSet<String> = HashSet::new();
    let (mut count, mut rewarded, mut gold) = (0, 0, 0);
    for commit in commits {
        if !seen.insert(commit.sha.clone()) {
            continue;
        }
        let authored_at = commit
            .commit
            .author
            .date
            .as_deref()
            .and_then(github::parse_ts)
            .unwrap_or(now);
        let parents = commit.parents.len().max(1) as i64;
        let rewardable = parents <= 1;
        let full_message = commit.commit.message.lines().next().unwrap_or("").trim();
        let message = truncate(full_message, 160);
        let author_login = commit.author.as_ref().map(|user| user.login.clone());
        let author_name = commit.commit.author.name.clone();
        let inserted = conn.execute(
            "INSERT OR IGNORE INTO commits
                (repository_id, sha, author_login, author_name, authored_at, message, parents, branch, rewardable)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                repository_id,
                commit.sha,
                author_login,
                author_name,
                authored_at,
                message,
                parents,
                branch,
                if rewardable { 1 } else { 0 }
            ],
        )?;
        if inserted == 0 {
            continue;
        }
        count += 1;
        if !rewardable {
            continue;
        }
        let key = format!("commit:{repository_id}:{}", commit.sha);
        if game::record_event(
            conn,
            account,
            repository_id,
            &key,
            "commit",
            authored_at,
            rewards.commit,
            Some(&message),
            None,
            now,
        )? {
            rewarded += 1;
            gold += rewards.commit;
        }
    }
    Ok((count, rewarded, gold))
}

/// Imports one window per selected repository. `on_progress` runs after each
/// repository so the caller can refresh the UI.
pub fn run(
    conn: &Connection,
    api: &dyn GitHubApi,
    account: &str,
    days: i64,
    now: i64,
    on_progress: &mut dyn FnMut(),
) -> AppResult<()> {
    let repos = selected_repos(conn)?;
    mark_running(conn, account, days, repos.len(), now)?;
    on_progress();
    let mut failures = 0usize;
    for (id, owner, name, branch) in repos {
        let oldest: Option<i64> = conn.query_row(
            "SELECT MIN(authored_at) FROM commits WHERE repository_id = ?1",
            params![id],
            |row| row.get(0),
        )?;
        let (start, end) = window(oldest.unwrap_or(now), days);
        match api.commits_until(&owner, &name, &branch, start, end, MAX_PAGES) {
            Ok(commits) => {
                let (seen, rewarded, gold) = ingest(conn, account, id, &branch, &commits, now)?;
                bump(conn, account, 1, seen, rewarded, gold)?;
            }
            Err(AppError::RateLimited { reset_at }) => {
                let _ = reset_at;
                let message =
                    "レート制限に達しました。時間をおいて再試行してください。".to_string();
                finish(conn, account, "error", Some(&message), now)?;
                on_progress();
                return Err(AppError::rate_limited(reset_at));
            }
            Err(error) => {
                failures += 1;
                let message = format!("{owner}/{name}: {error}");
                bump(conn, account, 1, 0, 0, 0)?;
                finish(conn, account, "running", Some(&message), now)?;
            }
        }
        on_progress();
    }
    let message = if failures == 0 {
        None
    } else {
        Some(format!("{failures} リポジトリで取得に失敗しました"))
    };
    finish(conn, account, "done", message.as_deref(), now)?;
    on_progress();
    Ok(())
}

fn selected_repos(conn: &Connection) -> AppResult<Vec<(i64, String, String, String)>> {
    let mut stmt = conn.prepare(
        "SELECT id, owner, name, COALESCE(NULLIF(default_branch, ''), 'main')
         FROM repositories WHERE selected = 1 AND available = 1 ORDER BY id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn truncate(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }
    value.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn migrated() -> Connection {
        let conn = crate::db::open_memory().expect("db");
        crate::db::ensure_account(&conn, "demo", None, None).expect("account");
        conn
    }

    fn commit(sha: &str, days_ago: i64, now: i64) -> GithubCommit {
        serde_json::from_value(serde_json::json!({
            "sha": sha,
            "commit": {
                "message": "backfill",
                "author": { "name": "Dev", "date": chrono::DateTime::from_timestamp(now - days_ago * DAY_SECS, 0).unwrap().to_rfc3339_opts(chrono::SecondsFormat::Secs, true) }
            },
            "parents": [{ "sha": "parent" }]
        }))
        .expect("commit")
    }

    #[test]
    fn window_covers_the_requested_days_and_clamps() {
        let (start, end) = window(1_000_000_000, 90);
        assert_eq!(end, 1_000_000_000);
        assert_eq!(start, end - 90 * DAY_SECS);
        let (start, end) = window(0, 365);
        assert_eq!(end, 1);
        assert_eq!(start, 1 - 365 * DAY_SECS);
    }

    #[test]
    fn only_offered_ranges_are_accepted() {
        assert!(choices_ok(30));
        assert!(choices_ok(90));
        assert!(choices_ok(365));
        assert!(!choices_ok(7));
        assert!(!choices_ok(1000));
    }

    #[test]
    fn ingesting_the_same_commits_twice_pays_once() {
        let conn = migrated();
        let now = 1_700_000_000;
        let commits = vec![
            commit("a", 1, now),
            commit("b", 2, now),
            commit("a", 1, now),
        ];
        let first = ingest(&conn, "demo", 1, "main", &commits, now).expect("first");
        assert_eq!(first, (2, 2, 20));
        let second = ingest(&conn, "demo", 1, "main", &commits, now).expect("second");
        assert_eq!(second, (0, 0, 0));
        let stored: i64 = conn
            .query_row("SELECT COUNT(*) FROM commits", [], |row| row.get(0))
            .expect("count");
        assert_eq!(stored, 2);
    }

    #[test]
    fn a_run_stores_progress_and_finishes() {
        let conn = migrated();
        mark_running(&conn, "demo", 90, 2, 10).expect("mark");
        bump(&conn, "demo", 1, 3, 2, 20).expect("bump");
        finish(&conn, "demo", "done", Some("ok"), 20).expect("finish");
        let view = load(&conn, "demo").expect("load").expect("row");
        assert_eq!(view.status, "done");
        assert_eq!(view.total, 2);
        assert_eq!(view.done, 1);
        assert_eq!(view.commits, 3);
        assert_eq!(view.rewarded, 2);
        assert_eq!(view.gold, 20);
        assert_eq!(view.finished_at, Some(20));
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;
    use crate::db;
    use crate::github::GitHubHttp;

    /// Requires COMMIT_VILLAGE_LIVE_TOKEN with repo read access. Uses the
    /// project repository itself so the result is stable.
    #[test]
    #[ignore]
    fn live_backfill_fetches_and_rewards_real_commits() {
        let token = std::env::var("COMMIT_VILLAGE_LIVE_TOKEN")
            .expect("set COMMIT_VILLAGE_LIVE_TOKEN to a GitHub token with repo scope");
        let api = GitHubHttp::new(token).unwrap();
        let conn = db::open_memory().unwrap();
        db::ensure_account(&conn, "tonbiattack", None, None).unwrap();
        let repo = api.repo("tonbiattack", "commit-village").unwrap();
        crate::sync::upsert_repositories(&conn, "tonbiattack", std::slice::from_ref(&repo), 0)
            .unwrap();
        conn.execute("UPDATE repositories SET selected = 1, available = 1", [])
            .unwrap();

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let mut notified = 0;
        run(&conn, &api, "tonbiattack", 30, now, &mut || notified += 1).unwrap();

        let report = load(&conn, "tonbiattack").unwrap().expect("run row");
        assert_eq!(report.status, "done");
        assert_eq!(report.total, 1);
        assert_eq!(report.done, 1);
        assert!(report.commits > 0, "no commits in the last 30 days");
        assert!(report.rewarded > 0);
        assert!(report.gold > 0);
        assert!(notified > 0);
    }
}
