//! Self-contained demo dataset.
//!
//! The demo uses a real (in-memory) database and the same reward rules as a
//! synced account, so the UI can be evaluated without a GitHub token and
//! without network access.

use rusqlite::{params, Connection};

use crate::error::AppResult;
use crate::game::{self, Rewards};
use crate::settings::Settings;

struct RepoSpec {
    name: &'static str,
    language: &'static str,
    commits: i64,
    private: bool,
}

const REPOS: &[RepoSpec] = &[
    RepoSpec {
        name: "commit-village",
        language: "TypeScript",
        commits: 1650,
        private: false,
    },
    RepoSpec {
        name: "lantern-api",
        language: "Go",
        commits: 980,
        private: false,
    },
    RepoSpec {
        name: "field-notes",
        language: "Python",
        commits: 720,
        private: false,
    },
    RepoSpec {
        name: "draft-studio",
        language: "TypeScript",
        commits: 430,
        private: false,
    },
    RepoSpec {
        name: "tile-engine",
        language: "Rust",
        commits: 260,
        private: false,
    },
    RepoSpec {
        name: "shop-scripts",
        language: "JavaScript",
        commits: 190,
        private: false,
    },
    RepoSpec {
        name: "private-notes",
        language: "C#",
        commits: 120,
        private: true,
    },
    RepoSpec {
        name: "shell-tools",
        language: "Shell",
        commits: 60,
        private: false,
    },
];

const AUTHORS: [&str; 6] = [
    "mika",
    "daisuke",
    "yui",
    "copilot[bot]",
    "dependabot[bot]",
    "taku",
];

const MESSAGES: [&str; 10] = [
    "村の描画を調整",
    "同期の再試行を追加",
    "設定画面の文言を修正",
    "SQLiteのインデックスを追加",
    "レート制限のテストを追加",
    "建物のレベル計算を整理",
    "トレイメニューを追加",
    "READMEを更新",
    "依存関係を更新",
    "小さなリファクタ",
];

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound.max(1) as u64) as usize
    }

    fn sha(&mut self) -> String {
        let mut out = String::with_capacity(40);
        for _ in 0..20 {
            out.push_str(&format!("{:02x}", (self.next() >> 33) as u8));
        }
        out
    }
}

pub fn connection() -> AppResult<Connection> {
    connection_at(crate::now_ts())
}

pub fn connection_at(now: i64) -> AppResult<Connection> {
    let mut conn = crate::db::open_memory()?;
    seed(&mut conn, now)?;
    Ok(conn)
}

/// Populates a database with 365 days of fictional activity.
pub fn seed(conn: &mut Connection, now: i64) -> AppResult<()> {
    crate::db::ensure_account(conn, "demo", Some("デモユーザー"), None)?;
    let settings = Settings::load(conn)?;
    let rewards = Rewards::from_settings(&settings);
    let day_start = now - now.rem_euclid(86_400);
    let seconds_today = (now - day_start).max(60);
    let tx = conn.unchecked_transaction()?;
    let mut rng = Rng::new(0x5eed_1234);

    for (index, spec) in REPOS.iter().enumerate() {
        let repo_id = index as i64 + 1;
        let full_name = format!("demo/{}", spec.name);
        tx.execute(
            "INSERT INTO repositories
                (id, account_id, owner, name, full_name, language, private, default_branch,
                 html_url, pushed_at, selected, available, added_at)
             VALUES (?1, 'demo', 'demo', ?2, ?3, ?4, ?5, 'main', NULL, ?6, 1, 1, ?7)",
            params![
                repo_id,
                spec.name,
                full_name,
                spec.language,
                spec.private as i64,
                now,
                now
            ],
        )?;
        game::ensure_building(&tx, repo_id, Some(spec.language))?;

        let mut written = 0i64;
        for (day_offset, count) in distribution(spec.commits).into_iter().enumerate() {
            for slot in 0..count {
                let ts = if day_offset == 0 {
                    let step = (seconds_today * (slot + 1) / (count + 1)).max(30);
                    day_start + step.min(seconds_today - 30)
                } else {
                    let base = day_start - day_offset as i64 * 86_400;
                    base + (86_400 * (slot + 1) / (count + 1))
                };
                let sha = rng.sha();
                let is_merge = written % 29 == 28;
                let author = AUTHORS[rng.below(AUTHORS.len())];
                let message = MESSAGES[rng.below(MESSAGES.len())];
                tx.execute(
                    "INSERT OR IGNORE INTO commits
                        (repository_id, sha, author_login, author_name, authored_at, message,
                         parents, branch, rewardable)
                     VALUES (?1, ?2, ?3, ?3, ?4, ?5, ?6, 'main', ?7)",
                    params![
                        repo_id,
                        sha,
                        author,
                        ts,
                        message,
                        if is_merge { "a1,b2" } else { "c3" },
                        (!is_merge) as i64
                    ],
                )?;
                if !is_merge {
                    let key = format!("demo:commit:{repo_id}:{sha}");
                    game::record_event(
                        &tx,
                        "demo",
                        repo_id,
                        &key,
                        "commit",
                        ts,
                        rewards.commit,
                        Some(message),
                        None,
                        ts,
                    )?;
                }
                written += 1;
            }
        }

        seed_secondary_events(
            &tx,
            repo_id,
            spec.commits,
            now,
            day_start,
            &rewards,
            &mut rng,
        )?;
    }

    // One repository the user has not added yet: the strip shows "+1" in demo.
    tx.execute(
        "INSERT INTO repositories
            (id, account_id, owner, name, full_name, language, private, default_branch,
             html_url, pushed_at, selected, available, added_at)
         VALUES (99, 'demo', 'demo', 'fresh-start', 'demo/fresh-start', 'Zig', 0, 'main', NULL, ?1, 0, 1, ?2)",
        params![now - 5_400, now],
    )?;

    tx.commit()?;

    // A small, pre-owned decoration set lets the panel show both states.
    for id in ["lamp", "tree", "bench"] {
        let _ = game::buy_decoration(conn, "demo", id, now);
    }
    game::tick_production(conn, "demo", now)?;
    seed_history(conn, now)?;
    seed_agents(conn, now)?;
    conn.execute(
        "INSERT OR IGNORE INTO rare_villagers (account_id, villager_id, unlocked_at, source)
         VALUES ('demo', 'mori-no-neko', ?1, 'draw')",
        rusqlite::params![now - 2 * 86_400],
    )?;
    Ok(())
}

/// A short daily history so the growth chart and timelapse have something to show.
fn seed_history(conn: &Connection, now: i64) -> AppResult<()> {
    use chrono::{Local, TimeZone};

    let (seen, rewarded, buildings) = conn.query_row(
        "SELECT (SELECT COUNT(*) FROM commits),
                COALESCE(SUM(rewarded_commits), 0),
                COUNT(*) FROM buildings",
        [],
        |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
            ))
        },
    )?;
    let gold: i64 = conn.query_row(
        "SELECT COALESCE(gold, 0) FROM wallet WHERE account_id = 'demo'",
        [],
        |row| row.get(0),
    )?;
    let mut stmt =
        conn.prepare("SELECT repository_id, level FROM buildings ORDER BY repository_id")?;
    let levels = stmt
        .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;

    const FRAMES: i64 = 14;
    for index in 0..FRAMES {
        let ratio = (index + 1) as f64 / FRAMES as f64;
        let stamp = now - (FRAMES - 1 - index) * 86_400;
        let day = Local
            .timestamp_opt(stamp, 0)
            .single()
            .map(|dt| dt.date_naive().format("%Y-%m-%d").to_string())
            .unwrap_or_default();
        let frame_levels: Vec<(i64, i64)> = levels
            .iter()
            .map(|(id, level)| (*id, ((*level as f64) * ratio).floor() as i64))
            .collect();
        conn.execute(
            "INSERT OR REPLACE INTO snapshots
                (account_id, day, captured_at, commits_seen, commits_rewarded, gold, buildings, levels)
             VALUES ('demo', ?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                day,
                stamp,
                (seen as f64 * ratio).round() as i64,
                (rewarded as f64 * ratio).round() as i64,
                (gold as f64 * ratio).round() as i64,
                ((buildings as f64) * ratio).round() as i64,
                serde_json::to_string(&frame_levels).unwrap_or_else(|_| "[]".into())
            ],
        )?;
    }
    Ok(())
}
fn distribution(total: i64) -> Vec<i64> {
    let days = total.clamp(1, 365);
    let weight_sum: f64 = (0..days)
        .map(|day| 0.5 + 2.5 * (1.0 - day as f64 / days as f64))
        .sum();
    let mut counts: Vec<i64> = (0..days)
        .map(|day| {
            let weight = 0.5 + 2.5 * (1.0 - day as f64 / days as f64);
            ((total as f64 * weight / weight_sum).round() as i64).max(1)
        })
        .collect();
    let mut diff = total - counts.iter().sum::<i64>();
    let mut index = 0usize;
    while diff != 0 {
        let slot = index % counts.len();
        if diff > 0 {
            counts[slot] += 1;
            diff -= 1;
        } else if counts[slot] > 1 {
            counts[slot] -= 1;
            diff += 1;
        }
        index += 1;
    }
    counts
}

fn seed_secondary_events(
    conn: &Connection,
    repo_id: i64,
    commits: i64,
    now: i64,
    day_start: i64,
    rewards: &Rewards,
    rng: &mut Rng,
) -> AppResult<()> {
    let pulls = (commits / 180).max(1);
    for i in 0..pulls {
        let offset = (pulls - i - 1) * 360 / pulls.max(1);
        let ts = (day_start - offset * 86_400 + 3600 * (i % 8)).min(now - 60);
        let number = 100 + i;
        let key = format!("demo:pr:{repo_id}:{number}:merged");
        game::record_event(
            conn,
            "demo",
            repo_id,
            &key,
            "pr_merge",
            ts,
            rewards.pr_merge,
            Some("改善PRをマージ"),
            Some(number),
            ts,
        )?;
        crate::stories::record(
            conn,
            "demo",
            Some(repo_id),
            "completion",
            "完成式",
            &format!("PR #{number} 改善PRをマージ"),
            ts,
        )?;
    }

    let issues = (commits / 260).max(1);
    for i in 0..issues {
        let offset = (issues - i - 1) * 360 / issues.max(1) + 2;
        let ts = (day_start - offset * 86_400 + 7200).min(now - 60);
        let number = 200 + i;
        let key = format!("demo:issue:{repo_id}:{number}:closed");
        game::record_event(
            conn,
            "demo",
            repo_id,
            &key,
            "issue_closed",
            ts,
            rewards.issue_closed,
            Some("不具合を修正"),
            Some(number),
            ts,
        )?;
        crate::stories::record(
            conn,
            "demo",
            Some(repo_id),
            "bugfix",
            "バグ退治",
            &format!("#{number} 不具合を修正"),
            ts,
        )?;
    }

    let releases = (commits / 700).min(3);
    for i in 0..releases {
        let offset = 20 + i * 90;
        let ts = (day_start - offset * 86_400 + 10800).min(now - 60);
        let id = 1000 + repo_id * 10 + i;
        let key = format!("demo:release:{repo_id}:{id}");
        game::record_event(
            conn,
            "demo",
            repo_id,
            &key,
            "release",
            ts,
            rewards.release,
            Some(&format!("v0.{}.0", i + 1)),
            None,
            ts,
        )?;
        crate::stories::record(
            conn,
            "demo",
            Some(repo_id),
            "festival",
            "祭り",
            &format!("v0.{}.0 を公開", i + 1),
            ts,
        )?;
    }
    let _ = rng.below(1);
    Ok(())
}

/// Two named agents so the demo shows the feature without any setup.
fn seed_agents(conn: &Connection, now: i64) -> AppResult<()> {
    let mut stmt =
        conn.prepare("SELECT repository_id FROM buildings ORDER BY repository_id LIMIT 2")?;
    let ids: Vec<i64> = stmt
        .query_map([], |row| row.get::<_, i64>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    let first = ids.first().copied();
    let second = ids.get(1).copied().or(first);
    conn.execute(
        "INSERT INTO villager_agents
             (account_id, name, status, repository_id, created_at, last_seen_at, activity, last_event_at, instance_key)
         VALUES ('demo', 'Claude', 'working', ?1, ?3, ?3, 3.0, ?3, 'demo-claude'),
                ('demo', 'Codex', 'resting', ?2, ?3, ?4, 1.0, ?4, 'demo-codex')",
        params![first, second, now, now - 60],
    )?;
    let mut ids = conn.prepare("SELECT id FROM villager_agents ORDER BY id")?;
    let agent_ids: Vec<i64> = ids
        .query_map([], |row| row.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(&claude) = agent_ids.first() {
        let mut stmt = conn.prepare(
            "INSERT INTO agent_activity (account_id, agent_id, status, at) VALUES ('demo', ?1, ?2, ?3)",
        )?;
        for day in 0..7 {
            let start = now - (6 - day) * 86_400 - 3 * 3_600;
            stmt.execute(params![claude, "working", start])?;
            stmt.execute(params![claude, "idle", start + 2_400 + day * 120])?;
        }
    }
    if let Some(&codex) = agent_ids.get(1) {
        conn.execute(
            "INSERT INTO agent_activity (account_id, agent_id, status, at) VALUES ('demo', ?1, 'working', ?2)",
            params![codex, now - 900],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::{build_state, RuntimeSync};

    #[test]
    fn demo_seed_produces_a_playable_village() {
        let now = 1_800_000_000;
        let conn = connection_at(now).unwrap();
        let state = build_state(&conn, "demo", true, false, &RuntimeSync::default()).unwrap();
        assert_eq!(state.buildings.len(), REPOS.len());
        assert!(state.wallet.gold > 0);
        assert_eq!(state.agent_stats.len(), 2);
        assert!(state.stats.total > 3_000, "commits: {}", state.stats.total);
        assert!(state.stats.today > 0, "today: {}", state.stats.today);
        assert!(state.stats.pr_merges > 0);
        assert!(state.catalog.iter().any(|item| item.owned));
        assert!(state.totals.commits_seen > state.totals.commits_rewarded);
        assert!(state.buildings.iter().any(|b| b.level >= 3));
        assert_eq!(
            state.new_repositories.len(),
            1,
            "new repos: {}",
            state.new_repositories.len()
        );
        let history = crate::views::growth_history(&conn, "demo", 30).unwrap();
        assert_eq!(history.len(), 14, "history frames");
        assert!(history[13].buildings >= 1);
        assert!(!history[13].levels.is_empty());
    }

    #[test]
    fn demo_is_deterministic() {
        let conn_a = connection_at(1_800_000_000).unwrap();
        let conn_b = connection_at(1_800_000_000).unwrap();
        let a = build_state(&conn_a, "demo", true, false, &RuntimeSync::default()).unwrap();
        let b = build_state(&conn_b, "demo", true, false, &RuntimeSync::default()).unwrap();
        assert_eq!(a.totals.commits_seen, b.totals.commits_seen);
        assert_eq!(a.wallet.gold, b.wallet.gold);
    }
}
