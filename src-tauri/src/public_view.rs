//! A read-only, shareable projection of the village.
//!
//! The snapshot is meant to be published: it never contains tokens, local
//! paths or the identity of private repositories. Private repositories become
//! a generic label, and the account name is hidden unless the user opts in
//! with the `public_show_name` setting.

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::error::AppResult;
use crate::settings::Settings;

pub const VERSION: u32 = 1;
/// Placeholder used instead of a private repository name.
pub const HIDDEN: &str = "非公開リポジトリ";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicHouse {
    pub name: String,
    pub level: i64,
    pub commits: i64,
    pub kind: String,
    pub private: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicTotals {
    pub commits: i64,
    pub buildings: i64,
    pub levels: i64,
    pub pr_merges: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicSnapshot {
    pub version: u32,
    pub generated_at: i64,
    /// Display name for the owner, or a generic label when hidden.
    pub who: String,
    pub season: String,
    pub gold: i64,
    pub totals: PublicTotals,
    pub houses: Vec<PublicHouse>,
}

pub fn build(conn: &Connection, account_id: &str, now: i64) -> AppResult<PublicSnapshot> {
    let settings = Settings::load(conn)?;
    let mask_private = settings.bool("mask_private");
    let show_name = settings.bool("public_show_name");
    let login: Option<String> = conn
        .query_row(
            "SELECT login FROM accounts WHERE id = ?1",
            params![account_id],
            |row| row.get(0),
        )
        .ok();
    let who = if show_name {
        login.unwrap_or_else(|| "ある開発者".to_string())
    } else {
        "ある開発者".to_string()
    };
    let season = crate::seasons::season(crate::seasons::resolve(
        settings.raw("season"),
        crate::seasons::month_of(now),
    ))
    .label
    .to_string();
    let gold: i64 = conn
        .query_row(
            "SELECT COALESCE((SELECT gold FROM wallet WHERE account_id = ?1), 0)",
            params![account_id],
            |row| row.get(0),
        )
        .unwrap_or(0);

    let mut stmt = conn.prepare(
        "SELECT r.name, b.level, b.rewarded_commits, COALESCE(k.kind, 'house'), r.full_name, r.private
         FROM buildings b
         JOIN repositories r ON r.id = b.repository_id
         LEFT JOIN building_kinds k ON k.repository_id = b.repository_id
         ORDER BY b.level DESC, b.rewarded_commits DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, i64>(5)? != 0,
        ))
    })?;
    let mut houses = Vec::new();
    for row in rows {
        let (name, level, commits, kind, full_name, private) = row?;
        let hidden = private && mask_private;
        houses.push(PublicHouse {
            name: if hidden { HIDDEN.to_string() } else { name },
            level,
            commits,
            kind,
            private: hidden,
        });
        let _ = full_name;
    }
    let totals = PublicTotals {
        commits: houses.iter().map(|house| house.commits).sum(),
        buildings: houses.len() as i64,
        levels: houses.iter().map(|house| house.level).sum(),
        pr_merges: conn
            .query_row(
                "SELECT COUNT(*) FROM commits WHERE pr_number IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0),
    };
    Ok(PublicSnapshot {
        version: VERSION,
        generated_at: now,
        who,
        season,
        gold,
        totals,
        houses,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connection() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        conn.execute(
            "INSERT INTO accounts (id, login, created_at) VALUES ('me', 'tonbiattack', 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO repositories (id, account_id, owner, name, full_name, private, added_at)
             VALUES (1, 'me', 'tonbiattack', 'public-repo', 'tonbiattack/public-repo', 0, 0),
                    (2, 'me', 'tonbiattack', 'secret-repo', 'tonbiattack/secret-repo', 1, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO buildings (repository_id, level, rewarded_commits)
             VALUES (1, 3, 120),
                    (2, 5, 900)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO building_kinds (repository_id, kind) VALUES (2, 'tower')",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn private_names_are_hidden_by_default() {
        let conn = connection();
        let snapshot = build(&conn, "me", 1_800_000_000).unwrap();
        assert_eq!(snapshot.who, "ある開発者");
        assert_eq!(snapshot.houses.len(), 2);
        let secret = snapshot
            .houses
            .iter()
            .find(|house| house.level == 5)
            .unwrap();
        assert_eq!(secret.name, HIDDEN);
        assert!(secret.private);
        assert!(snapshot
            .houses
            .iter()
            .any(|house| house.name == "public-repo"));
        let json = serde_json::to_string(&snapshot).unwrap();
        assert!(!json.contains("secret-repo"), "private name leaked: {json}");
        assert!(!json.contains("token"));
    }

    #[test]
    fn opting_in_shows_the_account_and_repository_names() {
        let conn = connection();
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('public_show_name', '1')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('mask_private', '0')",
            [],
        )
        .unwrap();
        let snapshot = build(&conn, "me", 1_800_000_000).unwrap();
        assert_eq!(snapshot.who, "tonbiattack");
        assert!(snapshot
            .houses
            .iter()
            .any(|house| house.name == "secret-repo"));
    }

    #[test]
    fn totals_are_derived_from_houses() {
        let conn = connection();
        let snapshot = build(&conn, "me", 1_800_000_000).unwrap();
        assert_eq!(snapshot.totals.commits, 1_020);
        assert_eq!(snapshot.totals.buildings, 2);
        assert_eq!(snapshot.totals.levels, 8);
    }
}
