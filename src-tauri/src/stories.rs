//! 開発活動を村の「年代記」として残す。
//!
//! GitHub の出来事は報酬と建物の成長に変換されるが、数字だけでは何が起きた
//! のか振り返りにくい。このモジュールは、新しく加わったリポジトリ（開拓）、
//! マージされた PR（完成式）、公開されたリリース（祭り）、明示的なバグ修正
//! ラベルが付いた Issue（バグ退治）を短い物語として保存する。
//!
//! 設計上の約束:
//!
//! - コミットのような高頻度の出来事は物語にしない。村の年代記が数分で埋まる
//!   のを避けるため。
//! - 同じ種類・同じリポジトリの物語が短時間に続いた場合は1行にまとめ、件数
//!   だけを増やす。取り込み直後やバックフィルで通知・演出が溢れない。
//! - バグ修正は Issue のラベルが明示的に bug / bugfix / バグ などを含む場合
//!   だけ記録する。タイトルからの推測はしない。
//! - 保存するのはタイトルと短い説明だけ。本文やコードは保存しない。

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::error::AppResult;

/// 同じ種類・同じリポジトリの物語をまとめる時間窓（秒）。
pub const AGGREGATE_WINDOW: i64 = 600;

const BUG_LABELS: [&str; 7] = [
    "bug",
    "bugfix",
    "bug fix",
    "fix",
    "バグ",
    "バグ修正",
    "不具合",
];

/// ラベル名がバグ修正を明示しているか。大文字小文字と前後の空白は無視する。
pub fn is_bugfix_label(name: &str) -> bool {
    let normalized = name.trim().to_lowercase();
    BUG_LABELS.contains(&normalized.as_str())
}

/// 保存済みの年代記1件。
#[derive(Debug, Clone, Serialize)]
pub struct StoryView {
    pub id: i64,
    pub kind: String,
    pub title: String,
    pub detail: Option<String>,
    pub count: i64,
    pub first_at: i64,
    pub last_at: i64,
    pub repository: Option<String>,
}

/// 年代記に1件追加する。同じ種類・リポジトリの直近の物語があれば、
/// 新しい行を作らず件数と時刻だけを更新する。
pub fn record(
    conn: &Connection,
    account_id: &str,
    repository_id: Option<i64>,
    kind: &str,
    title: &str,
    detail: &str,
    now: i64,
) -> AppResult<()> {
    let recent: Option<i64> = conn
        .query_row(
            "SELECT id FROM village_stories
             WHERE account_id = ?1
               AND kind = ?2
               AND COALESCE(repository_id, 0) = COALESCE(?3, 0)
               AND last_at >= ?4
             ORDER BY last_at DESC
             LIMIT 1",
            params![account_id, kind, repository_id, now - AGGREGATE_WINDOW],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = recent {
        conn.execute(
            "UPDATE village_stories
             SET count = count + 1, last_at = ?1, detail = ?2
             WHERE id = ?3",
            params![now, detail, id],
        )?;
        return Ok(());
    }
    conn.execute(
        "INSERT INTO village_stories
            (account_id, repository_id, kind, title, detail, count, first_at, last_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?6)",
        params![account_id, repository_id, kind, title, detail, now],
    )?;
    Ok(())
}

/// 直近の年代記を新しい順に返す。
pub fn list(conn: &Connection, account_id: &str, limit: i64) -> AppResult<Vec<StoryView>> {
    let mut statement = conn.prepare(
        "SELECT s.id, s.kind, s.title, s.detail, s.count, s.first_at, s.last_at, r.full_name
         FROM village_stories s
         LEFT JOIN repositories r ON r.id = s.repository_id
         WHERE s.account_id = ?1
         ORDER BY s.last_at DESC, s.id DESC
         LIMIT ?2",
    )?;
    let rows = statement.query_map(params![account_id, limit.max(1)], |row| {
        Ok(StoryView {
            id: row.get(0)?,
            kind: row.get(1)?,
            title: row.get(2)?,
            detail: row.get(3)?,
            count: row.get(4)?,
            first_at: row.get(5)?,
            last_at: row.get(6)?,
            repository: row.get(7)?,
        })
    })?;
    let mut stories = Vec::new();
    for row in rows {
        stories.push(row?);
    }
    Ok(stories)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn conn() -> Connection {
        let conn = db::open_memory().expect("memory db");
        db::ensure_account(&conn, "octo", None, None).expect("account");
        conn
    }

    #[test]
    fn stories_are_listed_newest_first() {
        let conn = conn();
        record(&conn, "octo", None, "settle", "開拓", "repo-a", 100).unwrap();
        record(
            &conn,
            "octo",
            Some(1),
            "completion",
            "完成式",
            "PR #1",
            200,
        )
        .unwrap();
        let stories = list(&conn, "octo", 10).unwrap();
        assert_eq!(stories.len(), 2);
        assert_eq!(stories[0].kind, "completion");
        assert_eq!(stories[1].kind, "settle");
    }

    #[test]
    fn a_burst_of_same_kind_is_aggregated() {
        let conn = conn();
        for i in 0..5 {
            record(
                &conn,
                "octo",
                Some(1),
                "completion",
                "完成式",
                &format!("PR #{i}"),
                1000 + i * 10,
            )
            .unwrap();
        }
        let stories = list(&conn, "octo", 10).unwrap();
        assert_eq!(stories.len(), 1);
        assert_eq!(stories[0].count, 5);
        assert_eq!(stories[0].first_at, 1000);
        assert_eq!(stories[0].last_at, 1040);
        assert_eq!(stories[0].detail.as_deref(), Some("PR #4"));
    }

    #[test]
    fn the_same_kind_outside_the_window_starts_a_new_story() {
        let conn = conn();
        record(&conn, "octo", Some(1), "release", "祭り", "v1", 0).unwrap();
        record(
            &conn,
            "octo",
            Some(1),
            "release",
            "祭り",
            "v2",
            AGGREGATE_WINDOW + 1,
        )
        .unwrap();
        assert_eq!(list(&conn, "octo", 10).unwrap().len(), 2);
    }

    #[test]
    fn different_repositories_do_not_merge() {
        let conn = conn();
        record(&conn, "octo", Some(1), "completion", "完成式", "a", 0).unwrap();
        record(&conn, "octo", Some(2), "completion", "完成式", "b", 1).unwrap();
        assert_eq!(list(&conn, "octo", 10).unwrap().len(), 2);
    }

    #[test]
    fn bug_labels_must_be_explicit() {
        assert!(is_bugfix_label("bug"));
        assert!(is_bugfix_label("Bug"));
        assert!(is_bugfix_label(" バグ "));
        assert!(is_bugfix_label("bugfix"));
        assert!(is_bugfix_label("バグ修正"));
        assert!(!is_bugfix_label("debug"));
        assert!(!is_bugfix_label("buggy idea"));
        assert!(!is_bugfix_label("enhancement"));
    }
}
