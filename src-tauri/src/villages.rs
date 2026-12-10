//! Villages group repositories into separate views.
//!
//! One account owns one or more villages. A village is a named set of
//! repositories; switching the active village changes which houses, levels and
//! agents the strip shows. Commits, gold and history stay account-wide, so a
//! repository can never be rewarded twice by belonging to two villages.

use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{AppError, AppResult};
use crate::views::VillageView;

pub const DEFAULT_NAME: &str = "わが村";
pub const MAX_NAME_CHARS: usize = 40;

fn clean_name(name: &str) -> AppResult<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::msg("村の名前を入力してください"));
    }
    let chars = name.chars().count();
    if chars > MAX_NAME_CHARS {
        return Err(AppError::msg(format!(
            "村の名前は {MAX_NAME_CHARS} 文字以内にしてください"
        )));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err(AppError::msg("村の名前に制御文字は使えません"));
    }
    Ok(name.to_string())
}

/// Creates the default village for an account that has none and returns it.
pub fn ensure(conn: &Connection, account: &str, now: i64) -> AppResult<i64> {
    if let Ok(id) = conn.query_row(
        "SELECT id FROM villages WHERE account_id = ?1 AND active = 1 LIMIT 1",
        params![account],
        |row| row.get(0),
    ) {
        return Ok(id);
    }
    if let Ok(id) = conn.query_row(
        "SELECT id FROM villages WHERE account_id = ?1 ORDER BY id LIMIT 1",
        params![account],
        |row| row.get(0),
    ) {
        set_active(conn, account, id)?;
        return Ok(id);
    }
    let id = create(conn, account, DEFAULT_NAME, now)?;
    attach_all(conn, account, id)?;
    set_active(conn, account, id)?;
    Ok(id)
}

fn attach_all(conn: &Connection, account: &str, village: i64) -> AppResult<()> {
    conn.execute(
        "INSERT OR IGNORE INTO village_repositories (village_id, repository_id)
         SELECT ?1, id FROM repositories WHERE account_id = ?2",
        params![village, account],
    )?;
    Ok(())
}

pub fn list(conn: &Connection, account: &str) -> AppResult<Vec<VillageView>> {
    let mut stmt = conn.prepare(
        "SELECT v.id, v.name, v.active,
                (SELECT COUNT(*) FROM village_repositories vr WHERE vr.village_id = v.id)
         FROM villages v WHERE v.account_id = ?1 ORDER BY v.id",
    )?;
    let rows = stmt.query_map(params![account], |row| {
        Ok(VillageView {
            id: row.get(0)?,
            name: row.get(1)?,
            repo_count: row.get(3)?,
            active: row.get::<_, i64>(2)? != 0,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn create(conn: &Connection, account: &str, name: &str, now: i64) -> AppResult<i64> {
    let name = clean_name(name)?;
    conn.execute(
        "INSERT INTO villages (account_id, name, created_at, active) VALUES (?1, ?2, ?3, 0)",
        params![account, name, now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn rename(conn: &Connection, account: &str, id: i64, name: &str) -> AppResult<()> {
    let name = clean_name(name)?;
    let changed = conn.execute(
        "UPDATE villages SET name = ?1 WHERE id = ?2 AND account_id = ?3",
        params![name, id, account],
    )?;
    if changed == 0 {
        return Err(AppError::msg("村が見つかりません"));
    }
    Ok(())
}

/// Deletes a village and moves its repositories to the remaining village.
pub fn delete(conn: &Connection, account: &str, id: i64) -> AppResult<i64> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM villages WHERE account_id = ?1",
        params![account],
        |row| row.get(0),
    )?;
    if count <= 1 {
        return Err(AppError::msg("最後の村は削除できません"));
    }
    let was_active: i64 = conn.query_row(
        "SELECT active FROM villages WHERE id = ?1 AND account_id = ?2",
        params![id, account],
        |row| row.get(0),
    )?;
    let fallback: i64 = conn.query_row(
        "SELECT id FROM villages WHERE account_id = ?1 AND id <> ?2 ORDER BY id LIMIT 1",
        params![account, id],
        |row| row.get(0),
    )?;
    conn.execute(
        "INSERT OR IGNORE INTO village_repositories (village_id, repository_id)
         SELECT ?1, repository_id FROM village_repositories WHERE village_id = ?2",
        params![fallback, id],
    )?;
    conn.execute(
        "DELETE FROM village_repositories WHERE village_id = ?1",
        params![id],
    )?;
    conn.execute(
        "DELETE FROM villages WHERE id = ?1 AND account_id = ?2",
        params![id, account],
    )?;
    if was_active != 0 {
        set_active(conn, account, fallback)?;
    }
    Ok(fallback)
}

pub fn set_active(conn: &Connection, account: &str, id: i64) -> AppResult<()> {
    let exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM villages WHERE id = ?1 AND account_id = ?2",
        params![id, account],
        |row| row.get(0),
    )?;
    if exists == 0 {
        return Err(AppError::msg("村が見つかりません"));
    }
    conn.execute(
        "UPDATE villages SET active = CASE WHEN id = ?1 THEN 1 ELSE 0 END WHERE account_id = ?2",
        params![id, account],
    )?;
    Ok(())
}

/// One city-wide specialization per village. Changing it is free and instant,
/// so trying another style never costs progress; only the effects differ.
pub const SPECIALIZATIONS: &[&str] = &["none", "industry", "academy", "commerce", "ai"];

pub fn valid_specialization(value: &str) -> bool {
    SPECIALIZATIONS.contains(&value)
}

/// Specialization of the active village. Missing rows default to "none".
pub fn specialization(conn: &Connection, account: &str) -> AppResult<String> {
    let value: Option<String> = conn
        .query_row(
            "SELECT specialization FROM villages
             WHERE account_id = ?1 AND active = 1 ORDER BY id LIMIT 1",
            params![account],
            |row| row.get(0),
        )
        .optional()?;
    Ok(value.unwrap_or_else(|| "none".to_string()))
}

pub fn set_specialization(conn: &Connection, account: &str, value: &str) -> AppResult<()> {
    if !valid_specialization(value) {
        return Err(AppError::msg("その都市の方針は選べません"));
    }
    let changed = conn.execute(
        "UPDATE villages SET specialization = ?1 WHERE account_id = ?2 AND active = 1",
        params![value, account],
    )?;
    if changed == 0 {
        return Err(AppError::msg("村が見つかりません"));
    }
    Ok(())
}

/// Percentages are small on purpose: a specialization shapes play without
/// making any single style the only viable one.
pub fn gold_percent(spec: &str) -> i64 {
    match spec {
        "industry" => 115,
        "academy" => 90,
        "commerce" => 95,
        "ai" => 95,
        _ => 100,
    }
}

pub fn xp_percent(spec: &str) -> i64 {
    match spec {
        "academy" => 120,
        "industry" => 90,
        "commerce" => 95,
        _ => 100,
    }
}

pub fn decoration_percent(spec: &str) -> i64 {
    match spec {
        "commerce" => 85,
        _ => 100,
    }
}

pub fn expedition_percent(spec: &str) -> i64 {
    match spec {
        "ai" => 125,
        _ => 100,
    }
}

#[cfg(test)]
pub fn active_id(conn: &Connection, account: &str) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT id FROM villages WHERE account_id = ?1 AND active = 1 LIMIT 1",
        params![account],
        |row| row.get(0),
    )?)
}

/// Repository ids currently inside a village.
pub fn repo_ids(conn: &Connection, village: i64) -> AppResult<Vec<i64>> {
    let mut stmt =
        conn.prepare("SELECT repository_id FROM village_repositories WHERE village_id = ?1")?;
    let rows = stmt.query_map(params![village], |row| row.get(0))?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// Replaces a village's repository set. A repository lives in exactly one
/// village, so ids listed here are removed from the others.
pub fn set_repos(
    conn: &Connection,
    account: &str,
    village: i64,
    repo_ids: &[i64],
) -> AppResult<()> {
    let owned: i64 = conn.query_row(
        "SELECT COUNT(*) FROM villages WHERE id = ?1 AND account_id = ?2",
        params![village, account],
        |row| row.get(0),
    )?;
    if owned == 0 {
        return Err(AppError::msg("村が見つかりません"));
    }
    for id in repo_ids {
        let valid: i64 = conn.query_row(
            "SELECT COUNT(*) FROM repositories WHERE id = ?1 AND account_id = ?2",
            params![id, account],
            |row| row.get(0),
        )?;
        if valid == 0 {
            return Err(AppError::msg("リポジトリが見つかりません"));
        }
    }
    // Moving a repository here takes it out of any other village.
    for id in repo_ids {
        conn.execute(
            "DELETE FROM village_repositories WHERE repository_id = ?1 AND village_id <> ?2",
            params![id, village],
        )?;
    }
    conn.execute(
        "DELETE FROM village_repositories WHERE village_id = ?1",
        params![village],
    )?;
    for id in repo_ids {
        conn.execute(
            "INSERT OR IGNORE INTO village_repositories (village_id, repository_id) VALUES (?1, ?2)",
            params![village, id],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn conn() -> Connection {
        let conn = db::open_memory().unwrap();
        conn.execute(
            "INSERT INTO accounts (id, login, created_at) VALUES ('a', 'tester', 0)",
            [],
        )
        .unwrap();
        for (id, name) in [(1, "one"), (2, "two")] {
            conn.execute(
                "INSERT INTO repositories (id, account_id, owner, name, full_name, selected, available, added_at)
                 VALUES (?1, 'a', 'o', ?2, ?3, 1, 1, 0)",
                params![id, name, format!("o/{name}")],
            )
            .unwrap();
        }
        conn
    }

    #[test]
    fn ensures_a_default_village_with_every_repository() {
        let conn = conn();
        let id = ensure(&conn, "a", 10).unwrap();
        assert_eq!(active_id(&conn, "a").unwrap(), id);
        let mut ids = repo_ids(&conn, id).unwrap();
        ids.sort();
        assert_eq!(ids, vec![1, 2]);
        // Calling again is idempotent.
        assert_eq!(ensure(&conn, "a", 20).unwrap(), id);
    }

    #[test]
    fn creates_renames_and_switches() {
        let conn = conn();
        let first = ensure(&conn, "a", 1).unwrap();
        let second = create(&conn, "a", "  別荘  ", 2).unwrap();
        assert_eq!(list(&conn, "a").unwrap()[1].name, "別荘");
        rename(&conn, "a", second, "離れ").unwrap();
        set_active(&conn, "a", second).unwrap();
        assert_eq!(active_id(&conn, "a").unwrap(), second);
        assert!(list(&conn, "a")
            .unwrap()
            .iter()
            .any(|v| v.id == first && !v.active));
        assert!(create(&conn, "a", "   ", 3).is_err());
        assert!(rename(&conn, "a", 999, "x").is_err());
    }

    #[test]
    fn repositories_belong_to_exactly_one_village() {
        let conn = conn();
        let first = ensure(&conn, "a", 1).unwrap();
        let second = create(&conn, "a", "b", 2).unwrap();
        set_repos(&conn, "a", second, &[1, 2]).unwrap();
        assert!(repo_ids(&conn, first).unwrap().is_empty());
        // Moving one repository back removes it from the other village.
        set_repos(&conn, "a", first, &[1]).unwrap();
        assert_eq!(repo_ids(&conn, first).unwrap(), vec![1]);
        assert_eq!(repo_ids(&conn, second).unwrap(), vec![2]);
        assert!(set_repos(&conn, "a", second, &[999]).is_err());
    }

    #[test]
    fn deleting_moves_repositories_and_keeps_one_village() {        let conn = conn();
        let first = ensure(&conn, "a", 1).unwrap();
        let second = create(&conn, "a", "b", 2).unwrap();
        set_repos(&conn, "a", second, &[2]).unwrap();
        set_active(&conn, "a", second).unwrap();
        let fallback = delete(&conn, "a", second).unwrap();
        assert_eq!(fallback, first);
        assert_eq!(active_id(&conn, "a").unwrap(), first);
        let mut ids = repo_ids(&conn, first).unwrap();
        ids.sort();
        assert_eq!(ids, vec![1, 2]);
        assert!(delete(&conn, "a", first).is_err());
    }

    #[test]
    fn specialization_defaults_and_persists_per_village() {
        let conn = conn();
        let first = ensure(&conn, "a", 1).unwrap();
        assert_eq!(specialization(&conn, "a").unwrap(), "none");
        set_specialization(&conn, "a", "industry").unwrap();
        assert_eq!(specialization(&conn, "a").unwrap(), "industry");
        // Each village keeps its own choice.
        let second = create(&conn, "a", "b", 2).unwrap();
        set_active(&conn, "a", second).unwrap();
        assert_eq!(specialization(&conn, "a").unwrap(), "none");
        set_active(&conn, "a", first).unwrap();
        assert_eq!(specialization(&conn, "a").unwrap(), "industry");
        assert!(set_specialization(&conn, "a", "space").is_err());
        assert!(set_specialization(&conn, "nobody", "ai").is_err());
    }

    #[test]
    fn specialization_percentages_stay_small() {
        assert_eq!(gold_percent("none"), 100);
        assert_eq!(gold_percent("industry"), 115);
        assert!(gold_percent("academy") < 100);
        assert!(xp_percent("academy") > 100);
        assert!(decoration_percent("commerce") < 100);
        assert!(expedition_percent("ai") > 100);
        for spec in SPECIALIZATIONS {
            assert!((85..=125).contains(&gold_percent(spec)));
            assert!((85..=125).contains(&xp_percent(spec)));
        }
    }
}
