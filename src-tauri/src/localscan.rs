//! Finds Git repositories on disk and matches them to GitHub repositories.
//!
//! The scan only reads `.git/config`; it never runs `git` and never writes to
//! the scanned folders.

use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::error::AppResult;

/// A folder that looks like a Git checkout with a GitHub remote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalRepo {
    pub path: String,
    pub remote: String,
    pub full_name: String,
}

/// Directories that are large and never contain the user's own checkouts.
const SKIP: [&str; 8] = [
    ".git",
    "node_modules",
    "target",
    "AppData",
    ".cargo",
    ".rustup",
    "Library",
    "dist",
];

/// Walks `root` up to `depth` levels and collects GitHub checkouts.
pub fn scan(root: &Path, depth: usize) -> Vec<LocalRepo> {
    let mut out = Vec::new();
    walk(root, depth, &mut out);
    out.sort_by(|a, b| a.full_name.cmp(&b.full_name).then(a.path.cmp(&b.path)));
    out.dedup_by(|a, b| a.path == b.path);
    out
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<LocalRepo>) {
    if out.len() >= 500 {
        return;
    }
    if dir.join(".git").is_dir() {
        if let Some(repo) = read_repo(dir) {
            out.push(repo);
        }
        // Nested checkouts (submodules aside) are not worth descending into.
        return;
    }
    if depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || SKIP.contains(&name.as_str()) {
            continue;
        }
        walk(&path, depth - 1, out);
    }
}

fn read_repo(dir: &Path) -> Option<LocalRepo> {
    let config = std::fs::read_to_string(dir.join(".git").join("config")).ok()?;
    let remote = origin_url(&config)?;
    let full_name = parse_remote(&remote)?;
    Some(LocalRepo {
        path: dir.to_string_lossy().into_owned(),
        remote,
        full_name,
    })
}

/// The `url =` value of the `[remote "origin"]` section.
fn origin_url(config: &str) -> Option<String> {
    let mut in_origin = false;
    for line in config.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_origin = line == "[remote \"origin\"]";
            continue;
        }
        if in_origin {
            if let Some(url) = line.strip_prefix("url") {
                let url = url.trim_start().strip_prefix('=')?.trim();
                if !url.is_empty() {
                    return Some(url.to_owned());
                }
            }
        }
    }
    None
}

/// `owner/name` from the usual GitHub remote forms.
pub fn parse_remote(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches('/');
    const PREFIXES: [&str; 5] = [
        "git@github.com:",
        "ssh://git@github.com/",
        "https://github.com/",
        "http://github.com/",
        "git://github.com/",
    ];
    let rest = PREFIXES
        .iter()
        .find_map(|prefix| url.strip_prefix(prefix))?;
    let rest = rest.trim_end_matches(".git");
    let mut parts = rest.split('/');
    let owner = parts.next()?;
    let name = parts.next()?;
    if owner.is_empty() || name.is_empty() || parts.next().is_some() {
        return None;
    }
    Some(format!("{owner}/{name}"))
}

/// Matches scanned folders against the account's repositories.
pub fn matched(
    conn: &Connection,
    account_id: &str,
    repos: &[LocalRepo],
) -> AppResult<Vec<(i64, bool)>> {
    let mut stmt = conn
        .prepare("SELECT id, lower(full_name), selected FROM repositories WHERE account_id = ?1")?;
    let rows: Vec<(i64, String, bool)> = stmt
        .query_map([account_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)? == 1,
            ))
        })?
        .collect::<Result<_, _>>()?;
    Ok(repos
        .iter()
        .map(|repo| {
            let key = repo.full_name.to_lowercase();
            rows.iter()
                .find(|(_, name, _)| *name == key)
                .map(|(id, _, selected)| (*id, *selected))
                .unwrap_or((-1, false))
        })
        .collect())
}

pub fn default_root() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_usual_remote_forms() {
        assert_eq!(
            parse_remote("https://github.com/me/village.git"),
            Some("me/village".into())
        );
        assert_eq!(
            parse_remote("git@github.com:me/village.git"),
            Some("me/village".into())
        );
        assert_eq!(
            parse_remote("ssh://git@github.com/me/village"),
            Some("me/village".into())
        );
        assert_eq!(parse_remote("https://gitlab.com/me/village.git"), None);
    }

    #[test]
    fn reads_origin_from_config() {
        let config = "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = git@github.com:me/village.git\n\tfetch = +refs/heads/*\n";
        assert_eq!(
            origin_url(config).as_deref(),
            Some("git@github.com:me/village.git")
        );
    }

    #[test]
    fn scans_a_small_tree() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("scan-test-{}", std::process::id()));
        let repo = root.join("projects").join("village");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::write(
            repo.join(".git").join("config"),
            "[remote \"origin\"]\n\turl = https://github.com/me/village.git\n",
        )
        .unwrap();
        std::fs::create_dir_all(
            root.join("projects")
                .join("node_modules")
                .join("x")
                .join(".git"),
        )
        .unwrap();
        let found = scan(&root, 3);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].full_name, "me/village");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
