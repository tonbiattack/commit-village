use rusqlite::{params, Connection};
use serde::Serialize;

use crate::error::AppResult;
use crate::settings::Settings;

/// How loud a villager's arrival is. Only affects presentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rarity {
    Common,
    Rare,
    Legendary,
}

impl Rarity {
    pub fn as_str(self) -> &'static str {
        match self {
            Rarity::Common => "common",
            Rarity::Rare => "rare",
            Rarity::Legendary => "legendary",
        }
    }
}

/// What makes a villager join the village.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unlock {
    Commits(i64),
    Level(i64),
    Achievements(i64),
    Prestige,
    DailyDraw,
}

pub struct Villager {
    pub id: &'static str,
    pub name: &'static str,
    pub rarity: Rarity,
    pub hint: &'static str,
    pub unlock: Unlock,
}

/// The eight villagers of the collection. Milestone villagers are
/// deterministic, so a re-sync can never roll them twice; the draw pool is
/// seeded by account and local day, which makes the same day idempotent too.
pub const ROSTER: &[Villager] = &[
    Villager {
        id: "monban",
        name: "門番",
        rarity: Rarity::Common,
        hint: "通算 500 コミット",
        unlock: Unlock::Commits(500),
    },
    Villager {
        id: "shotenin",
        name: "旅の書店員",
        rarity: Rarity::Rare,
        hint: "通算 1,000 コミット",
        unlock: Unlock::Commits(1_000),
    },
    Villager {
        id: "kajiya",
        name: "鍛冶屋の弟子",
        rarity: Rarity::Rare,
        hint: "いずれかの建物が Lv10",
        unlock: Unlock::Level(10),
    },
    Villager {
        id: "utahime",
        name: "吟遊詩人",
        rarity: Rarity::Rare,
        hint: "実績を 5 個達成",
        unlock: Unlock::Achievements(5),
    },
    Villager {
        id: "hoshimi",
        name: "星読みの少女",
        rarity: Rarity::Rare,
        hint: "実績を 12 個達成",
        unlock: Unlock::Achievements(12),
    },
    Villager {
        id: "kenja",
        name: "転生の賢者",
        rarity: Rarity::Legendary,
        hint: "1 回転生する",
        unlock: Unlock::Prestige,
    },
    Villager {
        id: "mori-no-neko",
        name: "森の猫",
        rarity: Rarity::Common,
        hint: "同期するとときどき現れる",
        unlock: Unlock::DailyDraw,
    },
    Villager {
        id: "kaze-no-tabibito",
        name: "風の旅人",
        rarity: Rarity::Legendary,
        hint: "同期するとまれに現れる",
        unlock: Unlock::DailyDraw,
    },
];

const DRAW_POOL: &[&str] = &["mori-no-neko", "kaze-no-tabibito"];
const DRAW_PER_MILLE: u32 = 30;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RareView {
    pub id: String,
    pub name: String,
    pub rarity: String,
    pub hint: String,
    pub unlocked_at: Option<i64>,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Stats {
    pub commits: i64,
    pub level: i64,
    pub achievements: i64,
    pub prestige: i64,
}

pub fn draw_for(account_id: &str, day: &str) -> Option<&'static str> {
    let mut hash: u32 = 2_166_136_261;
    for byte in account_id.bytes().chain(day.bytes()) {
        hash ^= byte as u32;
        hash = hash.wrapping_mul(16_777_619);
    }
    if hash % 1_000 >= DRAW_PER_MILLE {
        return None;
    }
    Some(DRAW_POOL[(hash / 1_000) as usize % DRAW_POOL.len()])
}

fn matches(villager: &Villager, stats: &Stats, draw: Option<&str>) -> bool {
    match villager.unlock {
        Unlock::Commits(target) => stats.commits >= target,
        Unlock::Level(target) => stats.level >= target,
        Unlock::Achievements(target) => stats.achievements >= target,
        Unlock::Prestige => stats.prestige >= 1,
        Unlock::DailyDraw => draw == Some(villager.id),
    }
}

fn source(villager: &Villager) -> &'static str {
    match villager.unlock {
        Unlock::DailyDraw => "draw",
        _ => "milestone",
    }
}

pub fn stats(conn: &Connection, account_id: &str) -> AppResult<Stats> {
    let settings = Settings::load(conn)?;
    let level = conn.query_row(
        "SELECT COALESCE(MAX(b.level), 0) FROM buildings b
         JOIN repositories r ON r.id = b.repository_id
         WHERE r.account_id = ?1",
        params![account_id],
        |row| row.get(0),
    )?;
    let achievements = conn.query_row(
        "SELECT COUNT(*) FROM achievements WHERE account_id = ?1",
        params![account_id],
        |row| row.get(0),
    )?;
    Ok(Stats {
        commits: crate::game::total_commits(conn, account_id)?,
        level,
        achievements,
        prestige: settings.i64("prestige_count"),
    })
}

/// Unlocks every villager whose condition holds and returns the newly
/// unlocked ids. Repeated calls are safe: the unlock table is keyed by
/// account and villager.
pub fn evaluate(conn: &Connection, account_id: &str, now: i64) -> AppResult<Vec<String>> {
    let stats = stats(conn, account_id)?;
    let day = crate::views::local_day(now);
    let draw = draw_for(account_id, &day);
    let mut newly = Vec::new();
    for villager in ROSTER {
        if !matches(villager, &stats, draw) {
            continue;
        }
        let inserted = conn.execute(
            "INSERT OR IGNORE INTO rare_villagers (account_id, villager_id, unlocked_at, source)
             VALUES (?1, ?2, ?3, ?4)",
            params![account_id, villager.id, now, source(villager)],
        )?;
        if inserted > 0 {
            newly.push(villager.id.to_string());
        }
    }
    Ok(newly)
}

pub fn collection(conn: &Connection, account_id: &str) -> AppResult<Vec<RareView>> {
    let mut stmt = conn.prepare(
        "SELECT villager_id, unlocked_at, source FROM rare_villagers WHERE account_id = ?1",
    )?;
    let mut unlocked = std::collections::BTreeMap::new();
    let rows = stmt.query_map(params![account_id], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    for row in rows {
        let (id, at, source) = row?;
        unlocked.insert(id, (at, source));
    }
    Ok(ROSTER
        .iter()
        .map(|villager| {
            let hit = unlocked.get(villager.id);
            RareView {
                id: villager.id.to_string(),
                name: villager.name.to_string(),
                rarity: villager.rarity.as_str().to_string(),
                hint: villager.hint.to_string(),
                unlocked_at: hit.map(|(at, _)| *at),
                source: hit.map(|(_, source)| source.clone()),
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn milestone_thresholds_are_exact() {
        let monban = ROSTER.iter().find(|v| v.id == "monban").unwrap();
        let shotenin = ROSTER.iter().find(|v| v.id == "shotenin").unwrap();
        let near = Stats {
            commits: 499,
            ..Default::default()
        };
        assert!(!matches(monban, &near, None));
        assert!(!matches(shotenin, &near, None));
        let reached = Stats {
            commits: 500,
            ..Default::default()
        };
        assert!(matches(monban, &reached, None));
        assert!(!matches(shotenin, &reached, None));
        let more = Stats {
            commits: 1_000,
            ..Default::default()
        };
        assert!(matches(shotenin, &more, None));

        let kajiya = ROSTER.iter().find(|v| v.id == "kajiya").unwrap();
        assert!(!matches(
            kajiya,
            &Stats {
                level: 9,
                ..Default::default()
            },
            None
        ));
        assert!(matches(
            kajiya,
            &Stats {
                level: 10,
                ..Default::default()
            },
            None
        ));

        let utahime = ROSTER.iter().find(|v| v.id == "utahime").unwrap();
        assert!(!matches(utahime, &Stats::default(), None));
        assert!(matches(
            utahime,
            &Stats {
                achievements: 5,
                ..Default::default()
            },
            None
        ));

        let kenja = ROSTER.iter().find(|v| v.id == "kenja").unwrap();
        assert!(!matches(kenja, &Stats::default(), None));
        assert!(matches(
            kenja,
            &Stats {
                prestige: 1,
                ..Default::default()
            },
            None
        ));
    }

    #[test]
    fn daily_draw_is_stable_per_account_and_day() {
        assert_eq!(
            draw_for("demo", "2026-12-10"),
            draw_for("demo", "2026-12-10")
        );
        let mut hits = 0;
        let mut seen = std::collections::HashSet::new();
        for offset in 0..2_000 {
            let day = format!("2026-day-{offset}");
            if let Some(id) = draw_for("demo", &day) {
                hits += 1;
                seen.insert(id);
            }
        }
        assert!(hits > 0, "2,000 days should contain at least one draw");
        assert!(hits < 2_000, "the draw must not fire every day");
        assert!(seen.iter().all(|id| DRAW_POOL.contains(id)));
    }

    #[test]
    fn evaluate_unlocks_once_and_survives_reload() {
        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!(
                "commit-village-rare-{}-{}",
                std::process::id(),
                crate::now_ts()
            ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rare.db");
        let now = 1_800_000_000;
        {
            let conn = db::open(&path).unwrap();
            db::ensure_account(&conn, "demo", Some("Demo"), None).unwrap();
            db::set_setting(&conn, "prestige_count", "1").unwrap();
            for id in ["a", "b", "c", "d", "e"] {
                conn.execute(
                    "INSERT INTO achievements (account_id, achievement_id, unlocked_at) VALUES ('demo', ?1, ?2)",
                    params![id, now],
                )
                .unwrap();
            }
            let first = evaluate(&conn, "demo", now).unwrap();
            assert!(first.contains(&"kenja".to_string()));
            assert!(first.contains(&"utahime".to_string()));
            assert!(evaluate(&conn, "demo", now).unwrap().is_empty());
        }
        {
            let conn = db::open(&path).unwrap();
            let collection = collection(&conn, "demo").unwrap();
            assert_eq!(collection.len(), ROSTER.len());
            let kenja = collection.iter().find(|v| v.id == "kenja").unwrap();
            assert!(kenja.unlocked_at.is_some());
            assert_eq!(kenja.source.as_deref(), Some("milestone"));
            let locked = collection.iter().find(|v| v.id == "monban").unwrap();
            assert!(locked.unlocked_at.is_none());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
