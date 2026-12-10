//! Villager relationships: a small, derived layer of flavour on top of the
//! existing career data.
//!
//! Nothing here is stored. Two active villagers who look after the same
//! repository gradually become acquaintances, then friends, as their levels and
//! recent activity grow. That keeps the feature cheap with many agents (pairs
//! are computed from the agents already loaded for the village view, capped per
//! repository) and keeps the numbers honest: no AI-to-AI communication is
//! implied.

use std::collections::HashMap;

use rusqlite::{params, Connection};
use serde::Serialize;

use crate::error::AppResult;
use crate::views::AgentView;

/// At most this many villagers from one repository take part. A repository with
/// dozens of agents must not turn the view into a quadratic problem.
pub const MAX_GROUP: usize = 8;
/// At most this many relationships are shipped to the frontend.
pub const MAX_RELATIONS: usize = 24;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RelationView {
    pub a_id: i64,
    pub a_name: String,
    pub b_id: i64,
    pub b_name: String,
    /// Full name of the repository both villagers look after.
    pub repository: String,
    /// 0..=100.
    pub affinity: i64,
    /// acquaintance / friends / close.
    pub tier: String,
    /// One short line of flavour, chosen from the tier.
    pub event: String,
}

/// Affinity from the two villagers' levels and decayed activity.
pub fn affinity(level_a: i64, level_b: i64, activity_a: f64, activity_b: f64) -> i64 {
    let levels = (level_a + level_b - 2).max(0);
    let activity = (activity_a + activity_b).clamp(0.0, 40.0);
    (18 + levels * 4 + (activity * 0.8) as i64).min(100)
}

pub fn tier(affinity: i64) -> &'static str {
    if affinity >= 70 {
        "close"
    } else if affinity >= 40 {
        "friends"
    } else {
        "acquaintance"
    }
}

pub fn event_for(tier: &str) -> &'static str {
    match tier {
        "close" => "いつも同じ机で作業している",
        "friends" => "作業を分担して助け合っている",
        _ => "顔を合わせるようになった",
    }
}

/// Relationships between the given villagers, newest affinity first.
///
/// Retired villagers and villagers without a repository are left out: they are
/// no longer working alongside anyone.
pub fn for_agents(
    conn: &Connection,
    account_id: &str,
    agents: &[AgentView],
) -> AppResult<Vec<RelationView>> {
    let mut groups: HashMap<i64, Vec<&AgentView>> = HashMap::new();
    for agent in agents {
        if agent.retired_at != 0 {
            continue;
        }
        if let Some(repo) = agent.repository_id {
            groups.entry(repo).or_default().push(agent);
        }
    }
    let mut stmt = conn.prepare(
        "SELECT id, full_name FROM repositories WHERE account_id = ?1",
    )?;
    let names: HashMap<i64, String> = stmt
        .query_map(params![account_id], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<_, _>>()?;

    let mut out = Vec::new();
    for (repo_id, mut group) in groups {
        let Some(repository) = names.get(&repo_id) else {
            continue;
        };
        if group.len() < 2 {
            continue;
        }
        group.sort_by_key(|agent| agent.id);
        group.truncate(MAX_GROUP);
        for i in 0..group.len() {
            for j in (i + 1)..group.len() {
                let (a, b) = (group[i], group[j]);
                let score = affinity(a.level, b.level, a.activity, b.activity);
                let tier = tier(score);
                out.push(RelationView {
                    a_id: a.id,
                    a_name: a.name.clone(),
                    b_id: b.id,
                    b_name: b.name.clone(),
                    repository: repository.clone(),
                    affinity: score,
                    tier: tier.to_string(),
                    event: event_for(tier).to_string(),
                });
            }
        }
    }
    out.sort_by(|x, y| {
        y.affinity
            .cmp(&x.affinity)
            .then_with(|| x.a_id.cmp(&y.a_id))
            .then_with(|| x.b_id.cmp(&y.b_id))
    });
    out.truncate(MAX_RELATIONS);
    Ok(out)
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
            "INSERT INTO repositories
               (account_id, owner, name, full_name, private, selected, pushed_at, added_at)
             VALUES ('a', 'tonbiattack', 'commit-village', 'tonbiattack/commit-village',
                     0, 1, 0, 0)",
            [],
        )
        .unwrap();
        conn
    }

    fn agent(conn: &Connection, name: &str, level: i64, activity: f64, retired: i64) {
        conn.execute(
            "INSERT INTO villager_agents
               (account_id, name, status, repository_id, activity, level, retired_at, created_at)
             VALUES ('a', ?1, 'idle', 1, ?2, ?3, ?4, 0)",
            params![name, activity, level, retired],
        )
        .unwrap();
    }

    #[test]
    fn affinity_grows_with_level_and_activity() {
        assert_eq!(affinity(1, 1, 0.0, 0.0), 18);
        assert!(affinity(5, 5, 2.0, 2.0) > affinity(1, 1, 0.0, 0.0));
        assert_eq!(affinity(20, 20, 40.0, 40.0), 100);
    }

    #[test]
    fn tiers_are_stable() {
        assert_eq!(tier(18), "acquaintance");
        assert_eq!(tier(40), "friends");
        assert_eq!(tier(70), "close");
        assert!(event_for("close").contains("同じ机"));
    }

    #[test]
    fn villagers_on_the_same_repository_become_acquainted() {
        let conn = setup();
        agent(&conn, "Claude", 3, 1.0, 0);
        agent(&conn, "Codex", 4, 2.0, 0);
        let agents = crate::views::agents(&conn, "a").unwrap();
        let relations = for_agents(&conn, "a", &agents).unwrap();
        assert_eq!(relations.len(), 1);
        assert_eq!(relations[0].a_name, "Claude");
        assert_eq!(relations[0].b_name, "Codex");
        assert_eq!(relations[0].repository, "tonbiattack/commit-village");
        assert_eq!(relations[0].tier, "friends");
    }

    #[test]
    fn retired_villagers_and_lone_villagers_are_left_out() {
        let conn = setup();
        agent(&conn, "Claude", 3, 1.0, 0);
        agent(&conn, "Codex", 4, 2.0, 10);
        let agents = crate::views::agents(&conn, "a").unwrap();
        assert!(for_agents(&conn, "a", &agents).unwrap().is_empty());
    }
}
