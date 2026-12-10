use std::path::{Path, PathBuf};
use std::process::Command;

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::game;
use crate::settings::Settings;

/// Upper bound of commits inspected per poll. A single poll only needs the
/// newest commits; anything older is picked up by the next GitHub sync.
const HEAD_LIMIT: usize = 50;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalRepoView {
    pub id: i64,
    pub path: String,
    pub repository_id: Option<i64>,
    pub repository: Option<String>,
    pub enabled: bool,
    pub last_checked_at: i64,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LocalRepo {
    pub id: i64,
    pub path: String,
    pub repository_id: Option<i64>,
    pub last_sha: Option<String>,
    pub last_checked_at: i64,
}

#[derive(Debug, Clone)]
struct HeadCommit {
    sha: String,
    at: i64,
    parents: usize,
    subject: String,
}

pub fn list(conn: &Connection) -> AppResult<Vec<LocalRepoView>> {
    let mut stmt = conn.prepare(
        "SELECT l.id, l.path, l.repository_id, r.full_name, l.enabled, l.last_checked_at, l.last_error
         FROM local_repos l LEFT JOIN repositories r ON r.id = l.repository_id
         ORDER BY l.id",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok(LocalRepoView {
                id: row.get(0)?,
                path: row.get(1)?,
                repository_id: row.get(2)?,
                repository: row.get(3)?,
                enabled: row.get::<_, i64>(4)? != 0,
                last_checked_at: row.get(5)?,
                last_error: row.get(6)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn add(conn: &Connection, path: &str, repository_id: Option<i64>, now: i64) -> AppResult<i64> {
    let root = repo_root(path)?;
    if let Some(id) = repository_id {
        ensure_repository(conn, id)?;
    }
    let exists: Option<i64> = conn
        .query_row(
            "SELECT id FROM local_repos WHERE path = ?1",
            params![root.to_string_lossy()],
            |row| row.get(0),
        )
        .optional()?;
    if exists.is_some() {
        return Err(AppError::msg("このフォルダはすでに監視しています"));
    }
    let head = head_commits(&root, 1)?;
    let last_sha = head.first().map(|c| c.sha.clone());
    conn.execute(
        "INSERT INTO local_repos (path, repository_id, enabled, last_sha, last_checked_at, last_error)
         VALUES (?1, ?2, 1, ?3, ?4, NULL)",
        params![root.to_string_lossy(), repository_id, last_sha, now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn remove(conn: &Connection, id: i64) -> AppResult<()> {
    conn.execute("DELETE FROM local_repos WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn set_enabled(conn: &Connection, id: i64, enabled: bool) -> AppResult<()> {
    let changed = conn.execute(
        "UPDATE local_repos SET enabled = ?1 WHERE id = ?2",
        params![i64::from(enabled), id],
    )?;
    if changed == 0 {
        return Err(AppError::msg("監視対象が見つかりません"));
    }
    Ok(())
}

pub fn set_repository(conn: &Connection, id: i64, repository_id: Option<i64>) -> AppResult<()> {
    if let Some(repo) = repository_id {
        ensure_repository(conn, repo)?;
    }
    let changed = conn.execute(
        "UPDATE local_repos SET repository_id = ?1, last_error = NULL WHERE id = ?2",
        params![repository_id, id],
    )?;
    if changed == 0 {
        return Err(AppError::msg("監視対象が見つかりません"));
    }
    Ok(())
}

/// Polls every enabled local repository once. Returns the number of commits
/// that were newly rewarded. Unassigned repositories are watched but do not
/// pay out: there is no repository row to attach the commit to.
pub fn poll(
    conn: &Connection,
    account_id: &str,
    now: i64,
    settings: &Settings,
) -> AppResult<usize> {
    let repos = enabled(conn)?;
    if repos.is_empty() {
        return Ok(0);
    }
    let specialization = crate::villages::specialization(conn, account_id)?;
    let rewards = game::scale_rewards(game::Rewards::from_settings(settings), &specialization);
    let mut awarded = 0;
    for repo in repos {
        match poll_repo(conn, account_id, &repo, &rewards, now) {
            Ok(count) => awarded += count,
            Err(error) => {
                conn.execute(
                    "UPDATE local_repos SET last_checked_at = ?1, last_error = ?2 WHERE id = ?3",
                    params![now, error.to_string(), repo.id],
                )?;
            }
        }
    }
    Ok(awarded)
}

fn enabled(conn: &Connection) -> AppResult<Vec<LocalRepo>> {
    let mut stmt = conn.prepare(
        "SELECT id, path, repository_id, last_sha, last_checked_at
         FROM local_repos WHERE enabled = 1 ORDER BY id",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok(LocalRepo {
                id: row.get(0)?,
                path: row.get(1)?,
                repository_id: row.get(2)?,
                last_sha: row.get(3)?,
                last_checked_at: row.get(4)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn poll_repo(
    conn: &Connection,
    account_id: &str,
    repo: &LocalRepo,
    rewards: &game::Rewards,
    now: i64,
) -> AppResult<usize> {
    let root = PathBuf::from(&repo.path);
    let head = head_commits(&root, HEAD_LIMIT)?;
    let Some(latest) = head.first() else {
        mark_checked(conn, repo.id, None, now, None)?;
        return Ok(0);
    };

    let mut pending: Vec<HeadCommit> = Vec::new();
    // The first poll is a baseline: record HEAD without paying out history.
    if let Some(last) = repo.last_sha.as_deref() {
        if let Some(position) = head.iter().position(|commit| commit.sha == last) {
            pending.extend(head[..position].iter().cloned());
        } else {
            // History was rewritten (rebase, amend, force push). Reward only
            // commits authored after the previous check; anything older has
            // already been accounted for or was never visible.
            pending.extend(
                head.iter()
                    .filter(|commit| commit.at > repo.last_checked_at)
                    .cloned(),
            );
        }
    }
    pending.reverse();

    let branch = current_branch(&root);
    let mut rewarded = 0;
    for commit in pending {
        let Some(repository_id) = repo.repository_id else {
            continue;
        };
        let inserted = conn.execute(
            "INSERT OR IGNORE INTO commits
                (repository_id, sha, author_login, author_name, authored_at, message, parents, branch, rewardable)
             VALUES (?1, ?2, NULL, NULL, ?3, ?4, ?5, ?6, ?7)",
            params![
                repository_id,
                commit.sha,
                commit.at,
                commit.subject,
                commit.parents as i64,
                branch.as_deref(),
                if commit.parents <= 1 { 1 } else { 0 }
            ],
        )?;
        if inserted == 0 || commit.parents > 1 {
            // Already known from GitHub (or a merge commit): never pay twice.
            continue;
        }
        let key = format!("commit:{}:{}", repository_id, commit.sha);
        if game::record_event(
            conn,
            account_id,
            repository_id,
            &key,
            "commit",
            commit.at,
            rewards.commit,
            Some(&commit.subject),
            None,
            now,
        )? {
            rewarded += 1;
        }
    }
    mark_checked(conn, repo.id, Some(&latest.sha), now, None)?;
    Ok(rewarded)
}

fn mark_checked(
    conn: &Connection,
    id: i64,
    sha: Option<&str>,
    now: i64,
    error: Option<&str>,
) -> AppResult<()> {
    conn.execute(
        "UPDATE local_repos SET last_sha = COALESCE(?1, last_sha), last_checked_at = ?2, last_error = ?3 WHERE id = ?4",
        params![sha, now, error, id],
    )?;
    Ok(())
}

fn ensure_repository(conn: &Connection, repository_id: i64) -> AppResult<()> {
    let exists: Option<i64> = conn
        .query_row(
            "SELECT id FROM repositories WHERE id = ?1",
            params![repository_id],
            |row| row.get(0),
        )
        .optional()?;
    if exists.is_none() {
        return Err(AppError::msg("割り当てるリポジトリが見つかりません"));
    }
    Ok(())
}

fn repo_root(path: &str) -> AppResult<PathBuf> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(AppError::msg("フォルダを入力してください"));
    }
    let dir = Path::new(trimmed);
    if !dir.is_dir() {
        return Err(AppError::msg("フォルダが見つかりません"));
    }
    let output = git(dir, &["rev-parse", "--show-toplevel"])
        .map_err(|_| AppError::msg("Git リポジトリではありません（.git が見つかりません）"))?;
    let root = output.trim();
    if root.is_empty() {
        return Err(AppError::msg("Git リポジトリではありません"));
    }
    Ok(PathBuf::from(root))
}

fn head_commits(dir: &Path, limit: usize) -> AppResult<Vec<HeadCommit>> {
    let format = "--format=%H%x1f%ct%x1f%P%x1f%s";
    let limit_arg = format!("-n{limit}");
    let output = git(dir, &["log", "--no-color", format, &limit_arg])?;
    let mut commits = Vec::new();
    for line in output.lines() {
        let mut parts = line.split('\u{1f}');
        let (Some(sha), Some(at), Some(parents), Some(subject)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let Ok(at) = at.parse::<i64>() else {
            continue;
        };
        commits.push(HeadCommit {
            sha: sha.to_string(),
            at,
            parents: parents.split_whitespace().count(),
            subject: subject.chars().take(160).collect(),
        });
    }
    Ok(commits)
}

fn current_branch(dir: &Path) -> Option<String> {
    let output = git(dir, &["rev-parse", "--abbrev-ref", "HEAD"]).ok()?;
    let branch = output.trim();
    if branch.is_empty() || branch == "HEAD" {
        None
    } else {
        Some(branch.to_string())
    }
}

fn git(dir: &Path, args: &[&str]) -> AppResult<String> {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            AppError::msg("git が見つかりません。Git for Windows をインストールしてください")
        } else {
            AppError::msg(format!("git を実行できませんでした: {error}"))
        }
    })?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        let detail = detail.lines().next().unwrap_or("").trim();
        return Err(AppError::msg(format!("git エラー: {detail}")));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use std::fs;
    use std::process::Command as StdCommand;

    /// The sandboxed test binary cannot write to %TEMP%, so scratch repos
    /// live under the crate's target directory instead.
    fn scratch_dir() -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("local-git-tests");
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn temp_repo(name: &str) -> PathBuf {
        let path = scratch_dir().join(format!("local-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        let run = |args: &[&str]| {
            let status = StdCommand::new("git")
                .arg("-C")
                .arg(&path)
                .args(args)
                .status()
                .unwrap();
            assert!(status.success(), "git {args:?} failed");
        };
        run(&["init", "-q"]);
        run(&["config", "user.email", "test@example.com"]);
        run(&["config", "user.name", "Test"]);
        fs::write(path.join("a.txt"), "1").unwrap();
        run(&["add", "."]);
        run(&["commit", "-q", "-m", "first"]);
        path
    }

    fn commit(path: &Path, message: &str) {
        let file = path.join("a.txt");
        let previous = fs::read_to_string(&file).unwrap_or_default();
        fs::write(&file, previous + "x").unwrap();
        for args in [&["add", "."][..], &["commit", "-q", "-m", message][..]] {
            let status = StdCommand::new("git")
                .arg("-C")
                .arg(path)
                .args(args)
                .status()
                .unwrap();
            assert!(status.success());
        }
    }

    fn connection() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();
        conn.execute(
            "INSERT INTO repositories (id, account_id, owner, name, full_name, added_at)
             VALUES (7, 'me', 'me', 'repo', 'me/repo', 0)",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn new_local_commits_are_rewarded_once() {
        let path = temp_repo("once");
        let conn = connection();
        let settings = Settings::load(&conn).unwrap();
        let now = 1_700_000_000;
        let id = add(&conn, path.to_str().unwrap(), Some(7), now).unwrap();
        // Baseline poll must not pay out the existing history.
        assert_eq!(poll(&conn, "me", now, &settings).unwrap(), 0);
        commit(&path, "second");
        assert_eq!(poll(&conn, "me", now + 10, &settings).unwrap(), 1);
        // A second poll sees no new commit.
        assert_eq!(poll(&conn, "me", now + 20, &settings).unwrap(), 0);
        // Simulating the later GitHub sync: the commit row already exists, so
        // the sync's own INSERT OR IGNORE cannot reward it again.
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM commits WHERE repository_id = 7",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
        remove(&conn, id).unwrap();
        let _ = fs::remove_dir_all(&path);
    }

    #[test]
    fn unassigned_repositories_do_not_reward() {
        let path = temp_repo("unassigned");
        let conn = connection();
        let settings = Settings::load(&conn).unwrap();
        let now = 1_700_000_000;
        add(&conn, path.to_str().unwrap(), None, now).unwrap();
        poll(&conn, "me", now, &settings).unwrap();
        commit(&path, "second");
        assert_eq!(poll(&conn, "me", now + 10, &settings).unwrap(), 0);
        let gold: i64 = conn
            .query_row("SELECT COALESCE(SUM(gold), 0) FROM wallet", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(gold, 0);
        let _ = fs::remove_dir_all(&path);
    }

    #[test]
    fn rejects_paths_that_are_not_folders() {
        let path = scratch_dir().join(format!("plain-{}.txt", std::process::id()));
        fs::write(&path, "not a folder").unwrap();
        let conn = connection();
        let error = add(&conn, path.to_str().unwrap(), None, 0).unwrap_err();
        assert!(
            error.to_string().contains("フォルダが見つかりません"),
            "{error}"
        );
        let _ = fs::remove_file(&path);
    }
}
