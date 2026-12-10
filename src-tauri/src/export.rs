//! CSV export of the commit ledger.
//!
//! This is the "raw data" counterpart to the share image: every fetched
//! commit with the fields people usually want in a spreadsheet.

use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::error::AppResult;

/// One row per fetched commit, newest first.
///
/// The file starts with a UTF-8 BOM so Excel on Windows reads Japanese
/// messages as UTF-8 instead of guessing the system code page.
pub fn commits_csv(conn: &Connection) -> AppResult<String> {
    let mut stmt = conn.prepare(
        "SELECT c.authored_at, r.full_name, c.sha, c.message, c.branch, c.rewardable
           FROM commits AS c JOIN repositories AS r ON r.id = c.repository_id
          ORDER BY c.authored_at DESC, c.sha",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, Option<String>>(3)?,
            row.get::<_, Option<String>>(4)?,
            row.get::<_, i64>(5)?,
        ))
    })?;

    let mut out = String::from("\u{feff}authored_at,repository,sha,message,branch,rewardable\n");
    for row in rows {
        let (ts, repository, sha, message, branch, rewardable) = row?;
        let fields = [
            iso8601(ts),
            repository,
            sha,
            message.unwrap_or_default(),
            branch.unwrap_or_default(),
            (rewardable != 0).to_string(),
        ];
        out.push_str(
            &fields
                .iter()
                .map(|field| quote(field))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
    }
    Ok(out)
}

/// Writes `commits-YYYYMMDD-HHMMSS.csv` into `dir`.
pub fn write(conn: &Connection, dir: &Path, now: i64) -> AppResult<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let stamp = chrono::DateTime::from_timestamp(now, 0)
        .unwrap_or_default()
        .format("%Y%m%d-%H%M%S");
    let path = dir.join(format!("commits-{stamp}.csv"));
    let csv = commits_csv(conn)?;
    std::fs::write(&path, csv)?;
    Ok(path)
}

fn iso8601(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .unwrap_or_default()
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// RFC 4180: quote when the field contains a delimiter, quote or newline.
fn quote(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seeded() -> Connection {
        let conn = crate::db::open_memory().expect("memory db");
        conn.execute(
            "INSERT INTO repositories (id, account_id, full_name, owner, name, added_at)
             VALUES (1, 'me', 'me/village', 'me', 'village', 1765000000)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO commits (repository_id, sha, authored_at, message, branch, rewardable)
             VALUES (1, 'abc', 1765000000, 'fix: \"quoted\", commas', 'main', 1)",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn exports_a_header_and_escaped_rows() {
        let csv = commits_csv(&seeded()).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with("authored_at,repository,sha,message,branch,rewardable"));
        assert!(lines[1].contains("\"fix: \"\"quoted\"\", commas\""));
        assert!(lines[1].starts_with("2025-12-06T"));
        assert!(lines[1].ends_with(",main,true"));
    }

    #[test]
    fn writes_a_timestamped_file() {
        let stamp = chrono::DateTime::from_timestamp(1765000000, 0)
            .unwrap()
            .format("%Y%m%d-%H%M%S")
            .to_string();
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("export-test-{}", std::process::id()));
        let path = write(&seeded(), &dir, 1765000000).unwrap();
        assert!(path.ends_with(format!("commits-{stamp}.csv")));
        let body = std::fs::read_to_string(&path).unwrap();
        assert!(body.starts_with('\u{feff}'));
        assert!(body.contains("me/village"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
