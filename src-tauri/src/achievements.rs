//! Achievements and the daily visit bonus.
//!
//! Achievements exist to put a visible goal in front of the player and to
//! reward the first steps immediately. They are evaluated from data that is
//! already stored locally, so unlocking never costs a network request and can
//! never be lost by clearing a cache. Each unlock is written to the
//! `achievements` table exactly once, which also makes the gold payout
//! idempotent across restarts.

use std::collections::BTreeMap;

use chrono::{Local, NaiveDate, TimeZone};
use rusqlite::{params, Connection};
use serde::Serialize;

use crate::error::AppResult;

pub struct AchievementDef {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub target: i64,
    pub reward: i64,
}

/// Ordered from the first-minute goals to long-term ones. The ordering is
/// also the display order in the panel: closest goals first.
pub const ACHIEVEMENTS: &[AchievementDef] = &[
    AchievementDef {
        id: "first-step",
        name: "はじめの一歩",
        description: "最初のコミットが村に届く",
        target: 1,
        reward: 50,
    },
    AchievementDef {
        id: "commits-10",
        name: "習慣のはじまり",
        description: "報酬対象のコミットを10回積む",
        target: 10,
        reward: 100,
    },
    AchievementDef {
        id: "buildings-3",
        name: "小さな集落",
        description: "3つのリポジトリが建物になる",
        target: 3,
        reward: 150,
    },
    AchievementDef {
        id: "pr-10",
        name: "マージの達人",
        description: "PRを10回マージする",
        target: 10,
        reward: 250,
    },
    AchievementDef {
        id: "issues-10",
        name: "Issueハンター",
        description: "Issueを10件クローズする",
        target: 10,
        reward: 250,
    },
    AchievementDef {
        id: "commits-100",
        name: "100コミット",
        description: "報酬対象のコミットを100回積む",
        target: 100,
        reward: 300,
    },
    AchievementDef {
        id: "languages-4",
        name: "多言語の村",
        description: "4つの言語のリポジトリを持つ",
        target: 4,
        reward: 300,
    },
    AchievementDef {
        id: "streak-7",
        name: "七日連続",
        description: "7日連続で活動する",
        target: 7,
        reward: 500,
    },
    AchievementDef {
        id: "buildings-6",
        name: "にぎやかな村",
        description: "6つのリポジトリが建物になる",
        target: 6,
        reward: 400,
    },
    AchievementDef {
        id: "decorations-4",
        name: "村の装い",
        description: "装飾を4つ設置する",
        target: 4,
        reward: 400,
    },
    AchievementDef {
        id: "release-3",
        name: "出荷の喜び",
        description: "リリースを3回出す",
        target: 3,
        reward: 400,
    },
    AchievementDef {
        id: "commits-1000",
        name: "1000コミット",
        description: "報酬対象のコミットを1000回積む",
        target: 1000,
        reward: 1000,
    },
    AchievementDef {
        id: "commits-5000",
        name: "5000コミット",
        description: "報酬対象のコミットを5000回積む",
        target: 5000,
        reward: 3000,
    },
    AchievementDef {
        id: "streak-30",
        name: "三十日連続",
        description: "30日連続で活動する",
        target: 30,
        reward: 1500,
    },
    AchievementDef {
        id: "buildings-10",
        name: "都市の入り口",
        description: "10のリポジトリが建物になる",
        target: 10,
        reward: 800,
    },
    AchievementDef {
        id: "commits-50",
        name: "50コミット",
        description: "報酬対象のコミットを50回積む",
        target: 50,
        reward: 200,
    },
    AchievementDef {
        id: "commits-500",
        name: "500コミット",
        description: "報酬対象のコミットを500回積む",
        target: 500,
        reward: 600,
    },
    AchievementDef {
        id: "commits-2500",
        name: "2500コミット",
        description: "報酬対象のコミットを2500回積む",
        target: 2500,
        reward: 2000,
    },
    AchievementDef {
        id: "commits-10000",
        name: "10000コミット",
        description: "報酬対象のコミットを10000回積む",
        target: 10000,
        reward: 5000,
    },
    AchievementDef {
        id: "buildings-15",
        name: "広がる村",
        description: "15のリポジトリが建物になる",
        target: 15,
        reward: 1200,
    },
    AchievementDef {
        id: "buildings-20",
        name: "いくつもの家",
        description: "20のリポジトリが建物になる",
        target: 20,
        reward: 2000,
    },
    AchievementDef {
        id: "pr-50",
        name: "マージの職人",
        description: "PRを50回マージする",
        target: 50,
        reward: 800,
    },
    AchievementDef {
        id: "issues-50",
        name: "Issueの掃除屋",
        description: "Issueを50件クローズする",
        target: 50,
        reward: 800,
    },
    AchievementDef {
        id: "release-10",
        name: "リリースの常連",
        description: "リリースを10回出す",
        target: 10,
        reward: 900,
    },
    AchievementDef {
        id: "languages-6",
        name: "六つの言葉",
        description: "6つの言語のリポジトリを持つ",
        target: 6,
        reward: 600,
    },
    AchievementDef {
        id: "decorations-7",
        name: "村じゅうの装い",
        description: "装飾を7つ設置する",
        target: 7,
        reward: 800,
    },
    AchievementDef {
        id: "streak-14",
        name: "十四日連続",
        description: "14日連続で活動する",
        target: 14,
        reward: 800,
    },
    AchievementDef {
        id: "streak-100",
        name: "百日連続",
        description: "100日連続で活動する",
        target: 100,
        reward: 3000,
    },
    AchievementDef {
        id: "villages-3",
        name: "三つの村",
        description: "村を3つ持つ",
        target: 3,
        reward: 700,
    },
    AchievementDef {
        id: "agents-3",
        name: "村人の輪",
        description: "AIエージェントを3人登録する",
        target: 3,
        reward: 500,
    },
    AchievementDef {
        id: "rare-4",
        name: "旅人を迎える",
        description: "レア村人を4人集める",
        target: 4,
        reward: 1000,
    },
    AchievementDef {
        id: "rare-8",
        name: "村人図鑑の完成",
        description: "8人のレア村人をすべて集める",
        target: 8,
        reward: 3000,
    },
    AchievementDef {
        id: "prestige-1",
        name: "生まれ変わり",
        description: "一度転生して名声を得る",
        target: 1,
        reward: 2000,
    },
    AchievementDef {
        id: "facilities-6",
        name: "施設の充実",
        description: "記念施設の強化を合計6レベル行う",
        target: 6,
        reward: 1200,
    },
    AchievementDef {
        id: "quests-10",
        name: "約束を守る人",
        description: "クエストの報酬を10回受け取る",
        target: 10,
        reward: 600,
    },
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AchievementView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub target: i64,
    pub progress: i64,
    pub reward: i64,
    pub unlocked: bool,
    pub unlocked_at: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyBonus {
    /// Gold actually added by this call. Zero when today was already claimed.
    pub gold: i64,
    pub streak: i64,
    pub already_claimed: bool,
}

#[derive(Debug, Default)]
struct Metrics {
    rewarded_commits: i64,
    buildings: i64,
    pr_merges: i64,
    issues_closed: i64,
    releases: i64,
    languages: i64,
    decorations: i64,
    longest_streak: i64,
    villages: i64,
    agents: i64,
    rare: i64,
    prestige: i64,
    facility_levels: i64,
    quests_claimed: i64,
}

fn metrics(conn: &Connection, account_id: &str) -> AppResult<Metrics> {
    let rewarded_commits: i64 = conn.query_row(
        "SELECT COALESCE(SUM(b.rewarded_commits), 0)
         FROM buildings b JOIN repositories r ON r.id = b.repository_id
         WHERE r.account_id = ?1 AND r.selected = 1",
        params![account_id],
        |row| row.get(0),
    )?;
    let buildings: i64 = conn.query_row(
        "SELECT COUNT(*) FROM buildings b JOIN repositories r ON r.id = b.repository_id
         WHERE r.account_id = ?1 AND r.selected = 1",
        params![account_id],
        |row| row.get(0),
    )?;
    let event_count = |kind: &str| -> AppResult<i64> {
        Ok(conn.query_row(
            "SELECT COUNT(*) FROM activity_events e
             JOIN repositories r ON r.id = e.repository_id
             WHERE r.account_id = ?1 AND r.selected = 1 AND e.kind = ?2",
            params![account_id, kind],
            |row| row.get(0),
        )?)
    };
    let languages: i64 = conn.query_row(
        "SELECT COUNT(DISTINCT r.language) FROM repositories r
         WHERE r.account_id = ?1 AND r.selected = 1
           AND r.language IS NOT NULL AND r.language <> ''",
        params![account_id],
        |row| row.get(0),
    )?;
    let decorations: i64 = conn.query_row(
        "SELECT COUNT(*) FROM decorations WHERE account_id = ?1",
        params![account_id],
        |row| row.get(0),
    )?;
    let count = |sql: &str| -> AppResult<i64> {
        Ok(conn.query_row(sql, params![account_id], |row| row.get(0))?)
    };
    let villages = count("SELECT COUNT(*) FROM villages WHERE account_id = ?1")?;
    let agents = count("SELECT COUNT(*) FROM villager_agents WHERE account_id = ?1")?;
    let rare = count("SELECT COUNT(*) FROM rare_villagers WHERE account_id = ?1")?;
    let facility_levels =
        count("SELECT COALESCE(SUM(level), 0) FROM facility_upgrades WHERE account_id = ?1")?;
    let quests_claimed = count("SELECT COUNT(*) FROM quest_claims WHERE account_id = ?1")?;
    let prestige = crate::db::get_setting(conn, "prestige_count")?
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);

    let mut days: BTreeMap<NaiveDate, ()> = BTreeMap::new();
    let mut stmt = conn.prepare(
        "SELECT c.authored_at FROM commits c
         JOIN repositories r ON r.id = c.repository_id
         WHERE r.account_id = ?1 AND r.selected = 1
         UNION
         SELECT e.occurred_at FROM activity_events e
         JOIN repositories r ON r.id = e.repository_id
         WHERE r.account_id = ?1 AND r.selected = 1",
    )?;
    for row in stmt.query_map(params![account_id], |row| row.get::<_, i64>(0))? {
        if let Some(date) = local_date(row?) {
            days.insert(date, ());
        }
    }
    let mut longest = 0i64;
    let mut run = 0i64;
    let mut previous: Option<NaiveDate> = None;
    for date in days.keys() {
        run = match previous {
            Some(prev) if date.signed_duration_since(prev).num_days() == 1 => run + 1,
            _ => 1,
        };
        longest = longest.max(run);
        previous = Some(*date);
    }

    Ok(Metrics {
        rewarded_commits,
        buildings,
        pr_merges: event_count("pr_merge")?,
        issues_closed: event_count("issue_closed")?,
        releases: event_count("release")?,
        languages,
        decorations,
        longest_streak: longest,
        villages,
        agents,
        rare,
        prestige,
        facility_levels,
        quests_claimed,
    })
}

fn local_date(timestamp: i64) -> Option<NaiveDate> {
    Local
        .timestamp_opt(timestamp, 0)
        .single()
        .map(|local| local.date_naive())
}

fn progress_for(def: &AchievementDef, metrics: &Metrics) -> i64 {
    match def.id {
        "first-step" | "commits-10" | "commits-100" | "commits-1000" | "commits-50"
        | "commits-500" | "commits-2500" | "commits-10000" => metrics.rewarded_commits,
        "buildings-3" | "buildings-6" | "buildings-15" | "buildings-20" => metrics.buildings,
        "pr-10" | "pr-50" => metrics.pr_merges,
        "issues-10" | "issues-50" => metrics.issues_closed,
        "release-3" | "release-10" => metrics.releases,
        "languages-4" | "languages-6" => metrics.languages,
        "decorations-4" | "decorations-7" => metrics.decorations,
        "streak-7" | "streak-14" | "streak-100" => metrics.longest_streak,
        "villages-3" => metrics.villages,
        "agents-3" => metrics.agents,
        "rare-4" | "rare-8" => metrics.rare,
        "prestige-1" => metrics.prestige,
        "facilities-6" => metrics.facility_levels,
        "quests-10" => metrics.quests_claimed,
        _ => 0,
    }
    .min(1_000_000)
}

/// Evaluates every achievement, awards newly reached ones, and returns the
/// full catalog with progress for the panel.
pub fn refresh(conn: &Connection, account_id: &str, now: i64) -> AppResult<Vec<AchievementView>> {
    let metrics = metrics(conn, account_id)?;
    let mut unlocked: BTreeMap<String, i64> = BTreeMap::new();
    let mut stmt =
        conn.prepare("SELECT achievement_id, unlocked_at FROM achievements WHERE account_id = ?1")?;
    for row in stmt.query_map(params![account_id], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })? {
        let (id, at) = row?;
        unlocked.insert(id, at);
    }

    let tx = conn.unchecked_transaction()?;
    let mut views = Vec::with_capacity(ACHIEVEMENTS.len());
    for def in ACHIEVEMENTS {
        let progress = progress_for(def, &metrics);
        let existing = unlocked.get(def.id).copied();
        let unlocked_at = if let Some(at) = existing {
            Some(at)
        } else if progress >= def.target {
            tx.execute(
                "INSERT INTO achievements (account_id, achievement_id, unlocked_at)
                 VALUES (?1, ?2, ?3)",
                params![account_id, def.id, now],
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO wallet (account_id, gold, last_tick_at, last_tick_rate)
                 VALUES (?1, 0, ?2, 0)",
                params![account_id, now],
            )?;
            tx.execute(
                "UPDATE wallet SET gold = gold + ?1 WHERE account_id = ?2",
                params![def.reward, account_id],
            )?;
            Some(now)
        } else {
            None
        };
        views.push(AchievementView {
            id: def.id.to_string(),
            name: def.name.to_string(),
            description: def.description.to_string(),
            target: def.target,
            progress,
            reward: def.reward,
            unlocked: unlocked_at.is_some(),
            unlocked_at,
        });
    }
    tx.commit()?;
    Ok(views)
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn parse_day(value: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()
}

/// Awards a welcome-back bonus once per local day. The streak grows while the
/// app is opened on consecutive days and resets after a missed day; the
/// payout grows for the first week and then stays at seven days' worth.
pub fn claim_daily_bonus(conn: &Connection, account_id: &str, now: i64) -> AppResult<DailyBonus> {
    let today = today();
    let last_day =
        crate::db::get_setting(conn, "last_visit_day")?.and_then(|value| parse_day(&value));
    let streak: i64 = crate::db::get_setting(conn, "visit_streak")?
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);

    if last_day == Some(today) {
        return Ok(DailyBonus {
            gold: 0,
            streak: streak.max(1),
            already_claimed: true,
        });
    }

    let next_streak = match last_day {
        Some(day) if today.signed_duration_since(day).num_days() == 1 => streak + 1,
        _ => 1,
    };
    let gold = 25 * next_streak.min(7);

    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT OR IGNORE INTO wallet (account_id, gold, last_tick_at, last_tick_rate)
         VALUES (?1, 0, ?2, 0)",
        params![account_id, now],
    )?;
    tx.execute(
        "UPDATE wallet SET gold = gold + ?1 WHERE account_id = ?2",
        params![gold, account_id],
    )?;
    tx.execute(
        "INSERT INTO settings (key, value) VALUES ('last_visit_day', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![today.format("%Y-%m-%d").to_string()],
    )?;
    tx.execute(
        "INSERT INTO settings (key, value) VALUES ('visit_streak', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![next_streak.to_string()],
    )?;
    tx.commit()?;

    Ok(DailyBonus {
        gold,
        streak: next_streak,
        already_claimed: false,
    })
}

/// Gold multiplier contributed by decorations. Each decoration is a small
/// permanent upgrade so buying one feels like making future work easier.
pub fn decoration_multiplier(owned: i64) -> f64 {
    1.0 + 0.05 * owned.clamp(0, 7) as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn seed(conn: &Connection) -> AppResult<()> {
        conn.execute(
            "INSERT INTO accounts (id, login, name, avatar_url, created_at)
             VALUES ('u', 'u', 'U', NULL, 0)",
            [],
        )?;
        db::set_setting(conn, "active_account", "u")?;
        conn.execute(
            "INSERT INTO repositories
                (id, account_id, owner, name, full_name, language, private, default_branch,
                 html_url, pushed_at, selected, available, added_at)
             VALUES (1, 'u', 'u', 'r', 'u/r', 'Rust', 0, 'main', NULL, 0, 1, 1, 0)",
            [],
        )?;
        conn.execute(
            "INSERT INTO buildings (repository_id, language, level, rewarded_commits, last_growth_at)
             VALUES (1, 'Rust', 1, 3, 0)",
            [],
        )?;
        conn.execute(
            "INSERT INTO wallet (account_id, gold, last_tick_at, last_tick_rate)
             VALUES ('u', 0, 0, 0)",
            [],
        )?;
        Ok(())
    }

    #[test]
    fn unlocks_once_and_pays_once() -> AppResult<()> {
        let conn = db::open_memory()?;
        seed(&conn)?;
        let first = refresh(&conn, "u", 100)?;
        let step = first.iter().find(|a| a.id == "first-step").unwrap();
        assert!(step.unlocked);
        let gold: i64 =
            conn.query_row("SELECT gold FROM wallet WHERE account_id = 'u'", [], |r| {
                r.get(0)
            })?;
        assert_eq!(gold, 50);

        let second = refresh(&conn, "u", 200)?;
        assert!(
            second
                .iter()
                .find(|a| a.id == "first-step")
                .unwrap()
                .unlocked
        );
        let gold_after: i64 =
            conn.query_row("SELECT gold FROM wallet WHERE account_id = 'u'", [], |r| {
                r.get(0)
            })?;
        assert_eq!(gold_after, 50, "achievement reward must not repeat");
        Ok(())
    }

    #[test]
    fn locked_achievements_report_progress() -> AppResult<()> {
        let conn = db::open_memory()?;
        seed(&conn)?;
        let catalog = refresh(&conn, "u", 100)?;
        let hundred = catalog.iter().find(|a| a.id == "commits-100").unwrap();
        assert!(!hundred.unlocked);
        assert_eq!(hundred.progress, 3);
        Ok(())
    }

    #[test]
    fn daily_bonus_is_once_per_day_and_grows() -> AppResult<()> {
        let conn = db::open_memory()?;
        seed(&conn)?;
        let first = claim_daily_bonus(&conn, "u", 1_700_000_000)?;
        assert_eq!(first.streak, 1);
        assert_eq!(first.gold, 25);
        let again = claim_daily_bonus(&conn, "u", 1_700_000_000 + 60)?;
        assert!(again.already_claimed);
        assert_eq!(again.gold, 0);
        Ok(())
    }

    #[test]
    fn decoration_bonus_is_capped() {
        assert!((decoration_multiplier(0) - 1.0).abs() < f64::EPSILON);
        assert!((decoration_multiplier(2) - 1.10).abs() < f64::EPSILON);
        assert!((decoration_multiplier(99) - 1.35).abs() < f64::EPSILON);
    }

    #[test]
    fn streak_counts_consecutive_local_days() -> AppResult<()> {
        let conn = db::open_memory()?;
        seed(&conn)?;
        // Three consecutive days ending today (local time), plus one gap.
        let now = Local::now().timestamp();
        for offset in 0..3 {
            conn.execute(
                "INSERT INTO commits (repository_id, sha, author_login, author_name,
                                      authored_at, message, parents, branch, rewardable)
                 VALUES (1, ?1, 'u', 'U', ?2, 'm', 1, 'main', 1)",
                params![format!("sha{offset}"), now - offset * 86_400],
            )?;
        }
        let catalog = refresh(&conn, "u", now)?;
        let streak = catalog.iter().find(|a| a.id == "streak-7").unwrap();
        assert!(streak.progress >= 3, "progress {}", streak.progress);
        Ok(())
    }

    #[test]
    fn catalog_stays_large_and_unique() {
        let mut ids = std::collections::BTreeSet::new();
        for def in ACHIEVEMENTS {
            assert!(ids.insert(def.id), "duplicate achievement id {}", def.id);
            assert!(def.target > 0 && def.reward > 0 && !def.name.is_empty());
        }
        assert!(
            ACHIEVEMENTS.len() >= 30,
            "expected at least 30 achievements, got {}",
            ACHIEVEMENTS.len()
        );
    }

    #[test]
    fn collection_metrics_drive_new_achievements() -> AppResult<()> {
        let conn = db::open_memory()?;
        seed(&conn)?;
        conn.execute(
            "INSERT INTO villages (account_id, name, created_at) VALUES ('u', 'v', 0)",
            [],
        )?;
        conn.execute(
            "INSERT INTO villager_agents (account_id, name, status, created_at)
             VALUES ('u', 'a', 'idle', 0)",
            [],
        )?;
        conn.execute(
            "INSERT OR IGNORE INTO rare_villagers (account_id, villager_id, unlocked_at, source)
             VALUES ('u', 'traveler', 0, 'test')",
            [],
        )?;
        conn.execute(
            "INSERT INTO quest_claims (account_id, quest_id, period_key, claimed_at, reward)
             VALUES ('u', 'daily_commits', '2026-12-10', 0, 40)",
            [],
        )?;
        db::set_setting(&conn, "prestige_count", "1")?;
        let catalog = refresh(&conn, "u", 100)?;
        let progress = |id: &str| catalog.iter().find(|a| a.id == id).unwrap().progress;
        assert_eq!(progress("villages-3"), 1);
        assert_eq!(progress("agents-3"), 1);
        assert_eq!(progress("rare-4"), 1);
        assert_eq!(progress("quests-10"), 1);
        assert_eq!(progress("prestige-1"), 1);
        Ok(())
    }
}
