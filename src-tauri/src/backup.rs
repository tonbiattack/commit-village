//! Daily, local-only database backups. `VACUUM INTO` produces a consistent
//! single-file copy without blocking the app or needing the SQLite backup API.

use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::db;
use crate::error::AppResult;
use crate::settings::Settings;

/// How many daily files are kept. Older files are removed after a successful
/// backup so the folder stays small.
pub const KEEP: usize = 7;
pub const KEY_LAST: &str = "backup_last_date";

/// `backup_dir` overrides the default `<data dir>/backups` when set.
pub fn directory(settings: &Settings, data_dir: &Path) -> PathBuf {
    let custom = settings.raw("backup_dir");
    let custom = custom.trim();
    if custom.is_empty() {
        data_dir.join("backups")
    } else {
        PathBuf::from(custom)
    }
}

/// Creates today's backup unless one already exists (or the feature is off).
/// `force` is used by the "今すぐバックアップ" button.
pub fn run(
    conn: &Connection,
    data_dir: &Path,
    now: i64,
    force: bool,
) -> AppResult<Option<PathBuf>> {
    let settings = Settings::load(conn)?;
    if settings.raw("backup_enabled") == "false" && !force {
        return Ok(None);
    }
    let today = crate::views::local_day(now);
    let directory = directory(&settings, data_dir);
    std::fs::create_dir_all(&directory)?;
    let target = directory.join(format!("commit-village-{today}.db"));
    if target.exists() && !force {
        // The scheduler checks every few seconds; only record the date when it
        // actually changes so an existing backup causes no needless WAL writes.
        if db::get_setting(conn, KEY_LAST)?.as_deref() != Some(today.as_str()) {
            db::set_setting(conn, KEY_LAST, &today)?;
        }
        return Ok(Some(target));
    }
    if target.exists() {
        std::fs::remove_file(&target)?;
    }
    // VACUUM INTO refuses to overwrite, so the file was removed above.
    conn.execute("VACUUM INTO ?1", [target.to_string_lossy().to_string()])?;
    db::set_setting(conn, KEY_LAST, &today)?;
    prune(&directory)?;
    Ok(Some(target))
}

/// Keeps the newest `KEEP` backups. Files are named with the local date, so a
/// lexical sort is also a chronological sort.
pub fn prune(directory: &Path) -> AppResult<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = match std::fs::read_dir(directory) {
        Ok(entries) => entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .map(|name| name.starts_with("commit-village-") && name.ends_with(".db"))
                    .unwrap_or(false)
            })
            .collect(),
        Err(_) => return Ok(Vec::new()),
    };
    files.sort();
    let mut removed = Vec::new();
    if files.len() > KEEP {
        for path in files.drain(..files.len() - KEEP) {
            if std::fs::remove_file(&path).is_ok() {
                removed.push(path);
            }
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        // `%TEMP%` is not writable for some sandboxed test runners, so tests
        // stay inside the crate's own target directory.
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!(
                "backup-test-{name}-{}-{}",
                std::process::id(),
                crate::now_ts()
            ));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn one_backup_per_day_and_forced_runs_overwrite() {
        let dir = temp_dir("daily");
        let conn = db::open_memory().unwrap();
        let now = 1_790_000_000;
        let first = run(&conn, &dir, now, false).unwrap().expect("backup");
        assert!(first.exists());
        let second = run(&conn, &dir, now, false).unwrap().expect("same file");
        assert_eq!(first, second);
        let forced = run(&conn, &dir, now, true).unwrap().expect("forced");
        assert_eq!(first, forced);
        let files = std::fs::read_dir(&dir).unwrap().count();
        assert_eq!(files, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn disabled_backups_do_nothing() {
        let dir = temp_dir("disabled");
        let conn = db::open_memory().unwrap();
        db::set_setting(&conn, "backup_enabled", "false").unwrap();
        assert!(run(&conn, &dir, 1_790_000_000, false).unwrap().is_none());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn existing_backup_does_not_rewrite_settings_every_tick() {
        let dir = temp_dir("tick");
        let conn = db::open_memory().unwrap();
        let now = 1_790_000_000;
        let today = crate::views::local_day(now);
        run(&conn, &dir, now, false).unwrap().expect("backup");
        assert_eq!(
            db::get_setting(&conn, KEY_LAST).unwrap().as_deref(),
            Some(today.as_str())
        );
        let before = conn.total_changes();
        for _ in 0..5 {
            run(&conn, &dir, now, false).unwrap();
        }
        assert_eq!(conn.total_changes(), before, "no settings writes when unchanged");

        // A missing or stale date still gets recorded.
        conn.execute("DELETE FROM settings WHERE key = ?1", [KEY_LAST])
            .unwrap();
        run(&conn, &dir, now, false).unwrap();
        assert_eq!(
            db::get_setting(&conn, KEY_LAST).unwrap().as_deref(),
            Some(today.as_str())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_keeps_the_newest_seven() {
        let dir = temp_dir("prune");
        for day in 1..=9 {
            std::fs::write(dir.join(format!("commit-village-2026-01-0{day}.db")), b"x").unwrap();
        }
        std::fs::write(dir.join("keep-me.txt"), b"x").unwrap();
        let removed = prune(&dir).unwrap();
        assert_eq!(removed.len(), 2);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 8); // 7 db + keep-me.txt
        let _ = std::fs::remove_dir_all(&dir);
    }
}
