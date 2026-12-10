//! Pull-request numbers recovered from commit messages.
//!
//! GitHub squash merges end with `(#123)`, and merge commits say
//! `Merge pull request #123 from ...`. Both give a stable link back to the PR
//! without an extra API call.

use rusqlite::{params, Connection};

use crate::error::AppResult;

/// Extracts a PR number from a commit message.
///
/// Only the two unambiguous patterns are accepted; a bare `#123` is usually
/// an issue reference, not the PR that carried the commit.
pub fn parse(message: &str) -> Option<i64> {
    let bytes = message.as_bytes();
    // `... (#123)` at or near the end of the subject line.
    if let Some(open) = message.rfind("(#") {
        if let Some(number) = digits_until(bytes, open + 2, b')') {
            return Some(number);
        }
    }
    // `Merge pull request #123 from ...`
    if let Some(at) = message.find("Merge pull request #") {
        if let Some(number) = digits_until(bytes, at + "Merge pull request #".len(), b' ') {
            return Some(number);
        }
    }
    None
}

fn digits_until(bytes: &[u8], start: usize, end: u8) -> Option<i64> {
    let mut value: i64 = 0;
    let mut seen = false;
    for &byte in bytes.iter().skip(start) {
        if byte == end {
            return if seen { Some(value) } else { None };
        }
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?.checked_add((byte - b'0') as i64)?;
        seen = true;
    }
    None
}

/// A PR link shaped for the village view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedPull {
    pub number: i64,
    pub message: String,
    pub authored_at: i64,
}

/// The newest commits in `repository_id` that mention a PR.
pub fn recent_for(
    conn: &Connection,
    repository_id: i64,
    limit: usize,
) -> AppResult<Vec<LinkedPull>> {
    let mut stmt = conn.prepare(
        "SELECT pr_number, COALESCE(message, ''), authored_at
           FROM commits
          WHERE repository_id = ?1 AND pr_number IS NOT NULL
          ORDER BY authored_at DESC
          LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![repository_id, limit as i64], |row| {
        Ok(LinkedPull {
            number: row.get(0)?,
            message: row.get(1)?,
            authored_at: row.get(2)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Fills `pr_number` for rows stored before the column existed.
pub fn backfill(conn: &Connection) -> AppResult<()> {
    let mut stmt = conn.prepare(
        "SELECT repository_id, sha, COALESCE(message, '') FROM commits WHERE pr_number IS NULL",
    )?;
    let rows: Vec<(i64, String, String)> = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<Result<_, _>>()?;
    for (repository_id, sha, message) in rows {
        if let Some(number) = parse(&message) {
            conn.execute(
                "UPDATE commits SET pr_number = ?1 WHERE repository_id = ?2 AND sha = ?3",
                params![number, repository_id, sha],
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_squash_and_merge_messages() {
        assert_eq!(parse("feat: add quests (#44)"), Some(44));
        assert_eq!(parse("Merge pull request #123 from me/branch"), Some(123));
        assert_eq!(parse("fix: bug (#9)\n\nbody"), Some(9));
    }

    #[test]
    fn ignores_plain_issue_references() {
        assert_eq!(parse("refs #12"), None);
        assert_eq!(parse("Revert \"feat: x (#3)\""), Some(3));
        assert_eq!(parse("no numbers here"), None);
    }

    #[test]
    fn backfill_and_recent_links() {
        let conn = crate::db::open_memory().expect("memory db");
        conn.execute(
            "INSERT INTO repositories (id, account_id, owner, name, full_name, added_at)
             VALUES (1, 'me', 'me', 'village', 'me/village', 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO commits (repository_id, sha, authored_at, message, branch, rewardable)
             VALUES (1, 'a', 100, 'feat: one (#1)', 'main', 1),
                    (1, 'b', 200, 'fix: no link', 'main', 1)",
            [],
        )
        .unwrap();
        backfill(&conn).unwrap();
        let links = recent_for(&conn, 1, 5).unwrap();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].number, 1);
    }
}
