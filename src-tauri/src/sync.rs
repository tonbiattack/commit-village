use std::collections::HashSet;

use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{AppError, AppResult};
use crate::game::{self, Rewards};
use crate::github::{self, GitHubApi, GithubRepo};
use crate::settings::Settings;

#[derive(Debug, Clone)]
pub struct SyncOptions {
    pub include_branches: bool,
    pub max_branches: usize,
    pub initial_days: i64,
    pub max_pr_commits: usize,
    pub max_repos: usize,
}

impl SyncOptions {
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            include_branches: settings.bool("include_branches"),
            max_branches: settings.i64("max_branches").clamp(0, 100) as usize,
            initial_days: settings.i64("initial_days").clamp(1, 3650),
            max_pr_commits: settings.i64("max_pr_commits").clamp(0, 50) as usize,
            max_repos: settings.i64("max_repos_per_run").clamp(1, 200) as usize,
        }
    }
}

#[derive(Debug, Default, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub repositories: usize,
    pub skipped_repositories: usize,
    pub commits_seen: usize,
    pub commits_rewarded: i64,
    pub events_rewarded: i64,
    pub gold: i64,
    pub errors: Vec<String>,
    pub rate_limited: bool,
}

impl SyncReport {
    pub fn summary(&self) -> String {
        format!(
            "{}リポジトリ / 新規コミット{}件 / 報酬{}件 / +{}G",
            self.repositories, self.commits_seen, self.events_rewarded, self.gold
        )
    }
}

#[derive(Debug, Default)]
struct Ingested {
    commits_seen: usize,
    commits_rewarded: i64,
    events_rewarded: i64,
    gold: i64,
    warnings: Vec<String>,
}

struct RepoRow {
    id: i64,
    owner: String,
    name: String,
    full_name: String,
    default_branch: String,
    language: Option<String>,
    commits_since: Option<i64>,
    events_since: Option<i64>,
}

/// Synchronizes every selected repository, newest activity first. A failure in
/// one repository never discards data from another; the error is stored in
/// `sync_state` and reported, and the next run retries.
pub fn sync_account(
    conn: &Connection,
    api: &dyn GitHubApi,
    account_id: &str,
    opts: &SyncOptions,
    now: i64,
) -> AppResult<SyncReport> {
    let specialization = crate::villages::specialization(conn, account_id)?;
    let rewards =
        crate::game::scale_rewards(Rewards::from_settings(&Settings::load(conn)?), &specialization);
    let wallet_before: i64 = conn
        .query_row(
            "SELECT gold FROM wallet WHERE account_id = ?1",
            params![account_id],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(0);

    let total_selected: i64 = conn.query_row(
        "SELECT COUNT(*) FROM repositories WHERE account_id = ?1 AND selected = 1 AND available = 1",
        params![account_id],
        |row| row.get(0),
    )?;

    let repos = selected_repos(conn, account_id, opts.max_repos)?;
    if repos.is_empty() {
        return Err(AppError::msg(
            "同期対象のリポジトリがありません。設定からリポジトリを選択してください。",
        ));
    }

    let mut report = SyncReport {
        skipped_repositories: total_selected.saturating_sub(repos.len() as i64) as usize,
        ..Default::default()
    };

    for repo in repos {
        // Leave a small reserve instead of burning the last requests on a
        // run that will fail partway through.
        if let Some(rate) = api.rate_limit() {
            if rate.remaining >= 0 && rate.remaining < 10 {
                let message = format!(
                    "GitHub APIの残り回数が少ないため中断しました（残り {}）。次回の同期で続きを取得します。",
                    rate.remaining
                );
                report.errors.push(message.clone());
                record_error(conn, repo.id, &message, now)?;
                report.rate_limited = true;
                break;
            }
        }

        match sync_repo(conn, api, account_id, &repo, opts, &rewards, now) {
            Ok(ingested) => {
                report.repositories += 1;
                report.commits_seen += ingested.commits_seen;
                report.commits_rewarded += ingested.commits_rewarded;
                report.events_rewarded += ingested.events_rewarded;
                report.gold += ingested.gold;
                report.errors.extend(ingested.warnings);
            }
            Err(AppError::RateLimited { reset_at }) => {
                let message = format!(
                    "GitHub APIのレート制限に達しました。{} 以降に再試行してください。",
                    format_reset(reset_at)
                );
                record_error(conn, repo.id, &message, now)?;
                report.errors.push(message);
                report.rate_limited = true;
                break;
            }
            Err(error) => {
                let message = error.to_string();
                record_error(conn, repo.id, &message, now)?;
                report.errors.push(format!("{}: {message}", repo.full_name));
            }
        }
    }

    if report.repositories > 0 {
        crate::db::set_setting(conn, "last_sync_at", &now.to_string())?;
    }

    let wallet_after: i64 = conn
        .query_row(
            "SELECT gold FROM wallet WHERE account_id = ?1",
            params![account_id],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(0);
    report.gold = (wallet_after - wallet_before).max(0);
    Ok(report)
}

fn selected_repos(conn: &Connection, account_id: &str, limit: usize) -> AppResult<Vec<RepoRow>> {
    let mut stmt = conn.prepare(
        "SELECT r.id, r.owner, r.name, r.full_name, r.default_branch, r.language,
                s.commits_since, s.events_since
         FROM repositories r
         LEFT JOIN sync_state s ON s.repository_id = r.id
         WHERE r.account_id = ?1 AND r.selected = 1 AND r.available = 1
         ORDER BY COALESCE(r.pushed_at, 0) DESC, COALESCE(s.last_synced_at, 0) ASC
         LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![account_id, limit as i64], |row| {
        Ok(RepoRow {
            id: row.get(0)?,
            owner: row.get(1)?,
            name: row.get(2)?,
            full_name: row.get(3)?,
            default_branch: row.get(4)?,
            language: row.get(5)?,
            commits_since: row.get(6)?,
            events_since: row.get(7)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn sync_repo(
    conn: &Connection,
    api: &dyn GitHubApi,
    account_id: &str,
    repo: &RepoRow,
    opts: &SyncOptions,
    rewards: &Rewards,
    now: i64,
) -> AppResult<Ingested> {
    let meta = api.repo(&repo.owner, &repo.name)?;
    let default_branch = meta
        .default_branch
        .clone()
        .unwrap_or_else(|| repo.default_branch.clone());
    let initial = repo.commits_since.is_none() && repo.events_since.is_none();
    let commits_since = repo
        .commits_since
        .unwrap_or(now - opts.initial_days * 86_400);
    let events_since = repo
        .events_since
        .unwrap_or(now - opts.initial_days * 86_400);
    let commit_pages = if initial { 10 } else { 3 };

    let mut ingested = Ingested::default();
    let mut commits = api.commits(
        &repo.owner,
        &repo.name,
        &default_branch,
        commits_since,
        commit_pages,
    )?;

    // Remote work branches. Individual branch failures are non-fatal: a
    // deleted or protected branch must not block the repository.
    if opts.include_branches && opts.max_branches > 0 {
        match api.branches(&repo.owner, &repo.name) {
            Ok(branches) => {
                let mut seen: HashSet<String> = HashSet::new();
                seen.insert(default_branch.clone());
                let mut extra_branches: Vec<String> = Vec::new();
                for branch in branches {
                    if seen.insert(branch.name.clone()) {
                        extra_branches.push(branch.name);
                    }
                }
                for branch_name in extra_branches.into_iter().take(opts.max_branches) {
                    match api.commits(
                        &repo.owner,
                        &repo.name,
                        &branch_name,
                        commits_since,
                        if initial { 3 } else { 1 },
                    ) {
                        Ok(mut branch_commits) => commits.append(&mut branch_commits),
                        Err(AppError::RateLimited { reset_at }) => {
                            return Err(AppError::rate_limited(reset_at))
                        }
                        Err(error) => ingested.warnings.push(format!(
                            "{} のブランチ {} を取得できませんでした: {error}",
                            repo.full_name, branch_name
                        )),
                    }
                }
            }
            Err(AppError::RateLimited { reset_at }) => {
                return Err(AppError::rate_limited(reset_at))
            }
            Err(error) => ingested.warnings.push(format!(
                "{} のブランチ一覧を取得できませんでした: {error}",
                repo.full_name
            )),
        }
    }

    let pulls = match api.closed_pulls(&repo.owner, &repo.name, events_since) {
        Ok(pulls) => pulls,
        Err(AppError::RateLimited { reset_at }) => return Err(AppError::rate_limited(reset_at)),
        Err(error) => {
            ingested.warnings.push(format!(
                "{} のPRを取得できませんでした: {error}",
                repo.full_name
            ));
            Vec::new()
        }
    };

    // Commits that only exist on a fork branch reach this repository through
    // the PR commits endpoint. Capped so a single old PR cannot exhaust the
    // rate limit.
    for pull in pulls
        .iter()
        .filter(|p| p.merged_at.is_some())
        .take(opts.max_pr_commits)
    {
        match api.pull_commits(&repo.owner, &repo.name, pull.number) {
            Ok(mut extra) => {
                commits.append(&mut extra);
            }
            Err(AppError::RateLimited { reset_at }) => {
                return Err(AppError::rate_limited(reset_at))
            }
            Err(error) => ingested.warnings.push(format!(
                "{} #{} のPRコミットを取得できませんでした: {error}",
                repo.full_name, pull.number
            )),
        }
    }

    let issues = match api.closed_issues(&repo.owner, &repo.name, events_since) {
        Ok(issues) => issues,
        Err(AppError::RateLimited { reset_at }) => return Err(AppError::rate_limited(reset_at)),
        Err(error) => {
            ingested.warnings.push(format!(
                "{} のIssueを取得できませんでした: {error}",
                repo.full_name
            ));
            Vec::new()
        }
    };

    let releases = match api.releases(&repo.owner, &repo.name) {
        Ok(releases) => releases,
        Err(AppError::RateLimited { reset_at }) => return Err(AppError::rate_limited(reset_at)),
        Err(error) => {
            ingested.warnings.push(format!(
                "{} のリリースを取得できませんでした: {error}",
                repo.full_name
            ));
            Vec::new()
        }
    };

    let language = meta.language.clone().or_else(|| repo.language.clone());
    let tx = conn.unchecked_transaction()?;

    tx.execute(
        "UPDATE repositories
         SET language = ?1, default_branch = ?2, html_url = COALESCE(?3, html_url),
             pushed_at = ?4, available = 1
         WHERE id = ?5",
        params![
            language,
            default_branch,
            meta.html_url,
            meta.pushed_at.as_deref().and_then(github::parse_ts),
            repo.id
        ],
    )?;
    game::ensure_building(&tx, repo.id, language.as_deref())?;
    if let Some(lang) = &language {
        tx.execute(
            "UPDATE buildings SET language = ?1 WHERE repository_id = ?2",
            params![lang, repo.id],
        )?;
    }

    let mut seen_commits: HashSet<String> = HashSet::new();
    for commit in commits {
        if !seen_commits.insert(commit.sha.clone()) {
            continue;
        }
        let authored_at = commit
            .commit
            .author
            .date
            .as_deref()
            .and_then(github::parse_ts)
            .unwrap_or(now);
        let parents = commit.parents.len().max(1) as i64;
        let rewardable = parents <= 1;
        let full_message = commit.commit.message.lines().next().unwrap_or("").trim();
        let message = truncate(full_message, 160);
        let author_login = commit.author.as_ref().map(|user| user.login.clone());
        let author_name = commit.commit.author.name.clone();

        let pr_number = crate::prs::parse(&message);
        let inserted = tx.execute(
            "INSERT OR IGNORE INTO commits
                (repository_id, sha, author_login, author_name, authored_at, message, parents, branch, rewardable, pr_number)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                repo.id,
                commit.sha,
                author_login,
                author_name,
                authored_at,
                message,
                parents,
                default_branch,
                if rewardable { 1 } else { 0 },
                pr_number,
            ],
        )?;
        if inserted == 0 {
            continue;
        }
        ingested.commits_seen += 1;
        if !rewardable {
            // Merge commits are recorded but never rewarded. This is the
            // concrete definition for "実測SHA数と報酬対象数".
            continue;
        }
        let key = format!("commit:{}:{}", repo.id, commit.sha);
        if game::record_event(
            &tx,
            account_id,
            repo.id,
            &key,
            "commit",
            authored_at,
            rewards.commit,
            Some(&message),
            None,
            now,
        )? {
            ingested.commits_rewarded += 1;
            ingested.events_rewarded += 1;
            ingested.gold += rewards.commit;
        }
    }

    for pull in pulls {
        let Some(merged_at) = pull.merged_at.as_deref().and_then(github::parse_ts) else {
            continue;
        };
        if merged_at < events_since {
            continue;
        }
        let key = format!("pr:{}:{}:merged", repo.id, pull.number);
        if game::record_event(
            &tx,
            account_id,
            repo.id,
            &key,
            "pr_merge",
            merged_at,
            rewards.pr_merge,
            Some(&pull.title),
            Some(pull.number),
            now,
        )? {
            ingested.events_rewarded += 1;
            ingested.gold += rewards.pr_merge;
            crate::stories::record(
                &tx,
                account_id,
                Some(repo.id),
                "completion",
                "完成式",
                &format!("PR #{} {}", pull.number, pull.title),
                merged_at,
            )?;
        }
    }

    for issue in issues {
        if issue.pull_request.is_some() {
            continue; // never count a PR twice as an issue
        }
        let Some(closed_at) = issue.closed_at.as_deref().and_then(github::parse_ts) else {
            continue;
        };
        if closed_at < events_since {
            continue;
        }
        let key = format!("issue:{}:{}:closed", repo.id, issue.number);
        // A unique key means reopening and closing again cannot pay twice.
        if game::record_event(
            &tx,
            account_id,
            repo.id,
            &key,
            "issue_closed",
            closed_at,
            rewards.issue_closed,
            Some(&issue.title),
            Some(issue.number),
            now,
        )? {
            ingested.events_rewarded += 1;
            ingested.gold += rewards.issue_closed;
            // バグ修正はラベルが明示している場合だけ物語にする。タイトルから
            // 推測すると、ただの質問や提案まで修理として扱ってしまう。
            if issue
                .labels
                .iter()
                .any(|label| crate::stories::is_bugfix_label(&label.name))
            {
                crate::stories::record(
                    &tx,
                    account_id,
                    Some(repo.id),
                    "bugfix",
                    "バグ退治",
                    &format!("#{} {}", issue.number, issue.title),
                    closed_at,
                )?;
            }
        }
    }

    for release in releases {
        let Some(published_at) = release.published_at.as_deref().and_then(github::parse_ts) else {
            continue;
        };
        if published_at < events_since {
            continue;
        }
        let title = release
            .name
            .clone()
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| release.tag_name.clone());
        let key = format!("release:{}:{}", repo.id, release.id);
        if game::record_event(
            &tx,
            account_id,
            repo.id,
            &key,
            "release",
            published_at,
            rewards.release,
            Some(&title),
            None,
            now,
        )? {
            ingested.events_rewarded += 1;
            ingested.gold += rewards.release;
            crate::stories::record(
                &tx,
                account_id,
                Some(repo.id),
                "festival",
                "祭り",
                &title,
                published_at,
            )?;
        }
    }

    // Small overlap on the next run catches commits pushed while the previous
    // run was finishing. The unique keys absorb the overlap.
    let checkpoint = now - 3_600;
    tx.execute(
        "INSERT INTO sync_state
            (repository_id, last_synced_at, commits_since, events_since, last_error, error_at)
         VALUES (?1, ?2, ?3, ?3, NULL, NULL)
         ON CONFLICT(repository_id) DO UPDATE SET
            last_synced_at = excluded.last_synced_at,
            commits_since = excluded.commits_since,
            events_since = excluded.events_since,
            last_error = NULL,
            error_at = NULL",
        params![repo.id, now, checkpoint],
    )?;

    tx.commit()?;
    Ok(ingested)
}

fn record_error(conn: &Connection, repository_id: i64, message: &str, now: i64) -> AppResult<()> {
    conn.execute(
        "INSERT OR IGNORE INTO sync_state (repository_id) VALUES (?1)",
        params![repository_id],
    )?;
    conn.execute(
        "UPDATE sync_state SET last_error = ?1, error_at = ?2 WHERE repository_id = ?3",
        params![message, now, repository_id],
    )?;
    Ok(())
}

fn format_reset(reset_at: i64) -> String {
    chrono::DateTime::from_timestamp(reset_at, 0)
        .map(|instant| {
            instant
                .with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| reset_at.to_string())
}

fn truncate(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }
    let truncated: String = value.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{truncated}…")
}

/// Upserts the repository list from the API. Selection is preserved by ID, so
/// renamed repositories keep their building and history.
pub fn upsert_repositories(
    conn: &Connection,
    account_id: &str,
    repos: &[GithubRepo],
    now: i64,
) -> AppResult<()> {
    let tx = conn.unchecked_transaction()?;
    for repo in repos {
        let pushed_at = repo.pushed_at.as_deref().and_then(github::parse_ts);
        let known: i64 = tx.query_row(
            "SELECT COUNT(*) FROM repositories WHERE id = ?1",
            params![repo.id],
            |row| row.get(0),
        )?;
        tx.execute(
            "INSERT INTO repositories
                (id, account_id, owner, name, full_name, language, private, default_branch,
                 html_url, pushed_at, selected, available, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, 1, ?11)
             ON CONFLICT(id) DO UPDATE SET
                account_id = excluded.account_id,
                owner = excluded.owner,
                name = excluded.name,
                full_name = excluded.full_name,
                language = COALESCE(excluded.language, repositories.language),
                private = excluded.private,
                default_branch = excluded.default_branch,
                html_url = excluded.html_url,
                pushed_at = excluded.pushed_at,
                available = 1",
            params![
                repo.id,
                account_id,
                repo.owner.login,
                repo.name,
                repo.full_name,
                repo.language,
                repo.private as i64,
                repo.default_branch.clone().unwrap_or_else(|| "main".into()),
                repo.html_url,
                pushed_at,
                now
            ],
        )?;
        if known == 0 {
            crate::stories::record(&tx, account_id, None, "settle", "開拓", &repo.full_name, now)?;
        }
    }
    // Repositories that disappeared from the listing stay in the DB with
    // available=0; history and buildings are not deleted.
    tx.execute(
        "UPDATE repositories SET available = 0
         WHERE account_id = ?1 AND id NOT IN (SELECT value FROM json_each(?2))",
        params![
            account_id,
            serde_json::to_string(&repos.iter().map(|r| r.id).collect::<Vec<_>>())?
        ],
    )?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::github::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct MockApi {
        repos: Vec<GithubRepo>,
        branches: Vec<GithubBranch>,
        commits: HashMap<String, Vec<GithubCommit>>,
        pull_commits: HashMap<i64, Vec<GithubCommit>>,
        pulls: Vec<GithubPull>,
        issues: Vec<GithubIssue>,
        releases: Vec<GithubRelease>,
        fail: HashSet<String>,
        rate_limited: bool,
        rate: Option<RateLimit>,
    }

    impl GitHubApi for MockApi {
        fn viewer(&self) -> AppResult<GithubUser> {
            Ok(GithubUser {
                login: "octocat".into(),
                name: None,
                avatar_url: None,
            })
        }

        fn list_repos(&self) -> AppResult<Vec<GithubRepo>> {
            Ok(self.repos.clone())
        }

        fn repo(&self, owner: &str, name: &str) -> AppResult<GithubRepo> {
            if self.rate_limited {
                return Err(AppError::rate_limited(1_700_000_000));
            }
            if self.fail.contains(name) {
                return Err(AppError::msg("mock network failure"));
            }
            self.repos
                .iter()
                .find(|repo| repo.owner.login == owner && repo.name == name)
                .cloned()
                .ok_or_else(|| AppError::msg("not found"))
        }

        fn branches(&self, _owner: &str, _name: &str) -> AppResult<Vec<GithubBranch>> {
            Ok(self.branches.clone())
        }

        fn commits(
            &self,
            _owner: &str,
            _name: &str,
            sha: &str,
            _since: i64,
            _max_pages: usize,
        ) -> AppResult<Vec<GithubCommit>> {
            Ok(self.commits.get(sha).cloned().unwrap_or_default())
        }

        fn pull_commits(
            &self,
            _owner: &str,
            _name: &str,
            number: i64,
        ) -> AppResult<Vec<GithubCommit>> {
            Ok(self.pull_commits.get(&number).cloned().unwrap_or_default())
        }

        fn closed_pulls(&self, _o: &str, _n: &str, _since: i64) -> AppResult<Vec<GithubPull>> {
            Ok(self.pulls.clone())
        }

        fn closed_issues(&self, _o: &str, _n: &str, _since: i64) -> AppResult<Vec<GithubIssue>> {
            Ok(self.issues.clone())
        }

        fn releases(&self, _o: &str, _n: &str) -> AppResult<Vec<GithubRelease>> {
            Ok(self.releases.clone())
        }

        fn rate_limit(&self) -> Option<RateLimit> {
            self.rate
        }
    }

    fn repo(id: i64, name: &str) -> GithubRepo {
        GithubRepo {
            id,
            name: name.into(),
            full_name: format!("octocat/{name}"),
            owner: GithubOwner {
                login: "octocat".into(),
            },
            private: false,
            language: Some("Go".into()),
            default_branch: Some("main".into()),
            html_url: Some(format!("https://github.com/octocat/{name}")),
            pushed_at: Some("2024-01-01T00:00:00Z".into()),
        }
    }

    fn commit(sha: &str, ts: i64, parents: usize) -> GithubCommit {
        GithubCommit {
            sha: sha.into(),
            commit: GithubCommitInner {
                message: format!("commit {sha}"),
                author: GithubCommitAuthor {
                    name: Some("dev".into()),
                    date: Some(
                        chrono::DateTime::from_timestamp(ts, 0)
                            .unwrap()
                            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                    ),
                },
            },
            author: Some(GithubUser {
                login: "dev".into(),
                name: None,
                avatar_url: None,
            }),
            parents: (0..parents)
                .map(|i| GithubParent {
                    sha: format!("parent{i}"),
                })
                .collect(),
        }
    }

    fn setup() -> (Connection, MockApi) {
        let conn = db::open_memory().unwrap();
        db::ensure_account(&conn, "octocat", None, None).unwrap();
        let mut mock = MockApi::default();
        mock.repos.push(repo(1, "village"));
        upsert_repositories(&conn, "octocat", &mock.repos, 0).unwrap();
        conn.execute("UPDATE repositories SET selected = 1", [])
            .unwrap();
        (conn, mock)
    }

    fn gold(conn: &Connection) -> i64 {
        conn.query_row("SELECT gold FROM wallet", [], |r| r.get(0))
            .unwrap()
    }

    fn sync(conn: &Connection, api: &MockApi, now: i64) -> AppResult<SyncReport> {
        let opts = SyncOptions {
            include_branches: true,
            max_branches: 20,
            initial_days: 365,
            max_pr_commits: 10,
            max_repos: 25,
        };
        sync_account(conn, api, "octocat", &opts, now)
    }

    #[test]
    fn same_sha_across_branches_is_rewarded_once_and_merges_are_not_rewarded() {
        let (conn, mut mock) = setup();
        let now = 1_700_000_000;
        mock.commits.insert(
            "main".into(),
            vec![commit("aaa", now - 100, 1), commit("merge", now - 50, 2)],
        );
        mock.branches = vec![
            GithubBranch {
                name: "main".into(),
            },
            GithubBranch {
                name: "feature".into(),
            },
        ];
        mock.commits.insert(
            "feature".into(),
            vec![commit("aaa", now - 100, 1), commit("bbb", now - 90, 1)],
        );

        let first = sync(&conn, &mock, now).unwrap();
        assert_eq!(first.commits_seen, 3);
        assert_eq!(first.commits_rewarded, 2);
        assert_eq!(gold(&conn), 20);

        let second = sync(&conn, &mock, now + 60).unwrap();
        assert_eq!(second.commits_rewarded, 0);
        assert_eq!(gold(&conn), 20);

        let commits: i64 = conn
            .query_row("SELECT COUNT(*) FROM commits", [], |r| r.get(0))
            .unwrap();
        let ledger: i64 = conn
            .query_row("SELECT COUNT(*) FROM reward_ledger", [], |r| r.get(0))
            .unwrap();
        assert_eq!(commits, 3);
        assert_eq!(ledger, 2);
    }

    #[test]
    fn pr_issue_and_release_are_rewarded_once_and_prs_are_not_issues() {
        let (conn, mut mock) = setup();
        let now = 1_700_000_000;
        mock.pulls = vec![
            GithubPull {
                number: 1,
                title: "merged".into(),
                merged_at: Some("2023-11-14T00:00:00Z".into()),
                updated_at: Some("2023-11-14T00:00:00Z".into()),
                html_url: None,
            },
            GithubPull {
                number: 2,
                title: "closed without merge".into(),
                merged_at: None,
                updated_at: Some("2023-11-14T00:00:00Z".into()),
                html_url: None,
            },
        ];
        mock.issues = vec![
            GithubIssue {
                number: 5,
                title: "fixed".into(),
                closed_at: Some("2023-11-14T00:00:00Z".into()),
                updated_at: None,
                pull_request: None,
                html_url: None,
                labels: vec![crate::github::GithubLabel {
                    name: "bug".into(),
                }],
            },
            GithubIssue {
                number: 1,
                title: "merged PR also appears as issue".into(),
                closed_at: Some("2023-11-14T00:00:00Z".into()),
                updated_at: None,
                pull_request: Some(serde_json::json!({})),
                html_url: None,
                labels: Vec::new(),
            },
        ];
        mock.releases = vec![
            GithubRelease {
                id: 10,
                name: Some("v1.0".into()),
                tag_name: "v1.0".into(),
                published_at: Some("2023-11-14T00:00:00Z".into()),
                html_url: None,
            },
            GithubRelease {
                id: 11,
                name: Some("draft".into()),
                tag_name: "draft".into(),
                published_at: None,
                html_url: None,
            },
        ];

        let first = sync(&conn, &mock, now).unwrap();
        assert_eq!(first.events_rewarded, 3);
        assert_eq!(gold(&conn), 50 + 30 + 200);
        let stories = crate::stories::list(&conn, "octocat", 10).unwrap();
        let kinds: Vec<&str> = stories.iter().map(|story| story.kind.as_str()).collect();
        assert!(kinds.contains(&"completion"));
        assert!(kinds.contains(&"festival"));
        assert!(kinds.contains(&"bugfix"));

        let second = sync(&conn, &mock, now + 60).unwrap();
        assert_eq!(second.events_rewarded, 0);
        assert_eq!(
            crate::stories::list(&conn, "octocat", 10).unwrap().len(),
            stories.len(),
            "再同期で同じ物語を増やさない"
        );
        assert_eq!(gold(&conn), 280);
    }

    #[test]
    fn a_failed_repository_does_not_erase_existing_data() {
        let (conn, mut mock) = setup();
        let now = 1_700_000_000;
        mock.commits
            .insert("main".into(), vec![commit("aaa", now - 100, 1)]);
        sync(&conn, &mock, now).unwrap();
        assert_eq!(gold(&conn), 10);

        mock.fail.insert("village".into());
        let report = sync(&conn, &mock, now + 60).unwrap();
        assert_eq!(report.repositories, 0);
        assert_eq!(report.errors.len(), 1);
        assert_eq!(gold(&conn), 10);
        let commits: i64 = conn
            .query_row("SELECT COUNT(*) FROM commits", [], |r| r.get(0))
            .unwrap();
        assert_eq!(commits, 1);

        let error: Option<String> = conn
            .query_row(
                "SELECT last_error FROM sync_state WHERE repository_id=1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(error.unwrap().contains("mock network failure"));
    }

    #[test]
    fn rate_limit_stops_the_run_and_is_reported() {
        let (conn, mut mock) = setup();
        mock.rate_limited = true;
        let report = sync(&conn, &mock, 1_700_000_000).unwrap();
        assert!(report.rate_limited);
        assert_eq!(report.repositories, 0);
        assert_eq!(gold(&conn), 0);
    }

    #[test]
    fn deleted_branch_history_is_retained() {
        let (conn, mut mock) = setup();
        let now = 1_700_000_000;
        mock.branches = vec![
            GithubBranch {
                name: "main".into(),
            },
            GithubBranch {
                name: "feature".into(),
            },
        ];
        mock.commits
            .insert("main".into(), vec![commit("aaa", now - 100, 1)]);
        mock.commits
            .insert("feature".into(), vec![commit("bbb", now - 90, 1)]);
        sync(&conn, &mock, now).unwrap();
        assert_eq!(gold(&conn), 20);

        // Branch deleted and its commit unreachable.
        mock.branches = vec![GithubBranch {
            name: "main".into(),
        }];
        mock.commits.remove("feature");
        sync(&conn, &mock, now + 60).unwrap();
        assert_eq!(gold(&conn), 20);
        let commits: i64 = conn
            .query_row("SELECT COUNT(*) FROM commits", [], |r| r.get(0))
            .unwrap();
        assert_eq!(commits, 2);
    }

    #[test]
    fn upsert_preserves_selection_and_handles_missing_repos() {
        let conn = db::open_memory().unwrap();
        db::ensure_account(&conn, "octocat", None, None).unwrap();
        let mut repos = vec![repo(1, "one"), repo(2, "two")];
        upsert_repositories(&conn, "octocat", &repos, 0).unwrap();
        conn.execute("UPDATE repositories SET selected = 1 WHERE id = 2", [])
            .unwrap();

        // Repo 2 is renamed; ID stays, selection stays.
        repos[1].name = "two-renamed".into();
        repos[1].full_name = "octocat/two-renamed".into();
        upsert_repositories(&conn, "octocat", &repos, 10).unwrap();
        let (selected, full_name): (i64, String) = conn
            .query_row(
                "SELECT selected, full_name FROM repositories WHERE id = 2",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(selected, 1);
        assert_eq!(full_name, "octocat/two-renamed");

        // Repo 1 disappears: kept but marked unavailable.
        upsert_repositories(&conn, "octocat", &repos[1..], 20).unwrap();
        let available: i64 = conn
            .query_row("SELECT available FROM repositories WHERE id = 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(available, 0);
    }
}

/// End-to-end check against the real GitHub API. Ignored by default so the
/// normal suite never touches the network; run it with a token in
/// `COMMIT_VILLAGE_LIVE_TOKEN`:
///
/// ```text
/// $env:COMMIT_VILLAGE_LIVE_TOKEN = (gh auth token)
/// cargo test live_github -- --ignored
/// ```
#[cfg(test)]
mod live_tests {
    use super::*;
    use crate::db;
    use crate::github::*;

    #[test]
    #[ignore = "live GitHub; set COMMIT_VILLAGE_LIVE_TOKEN"]
    fn live_github_sync_rewards_real_commits() {
        let token = std::env::var("COMMIT_VILLAGE_LIVE_TOKEN")
            .expect("set COMMIT_VILLAGE_LIVE_TOKEN to a GitHub token with repo scope");
        let api = GitHubHttp::new(token).unwrap();
        let viewer = api.viewer().unwrap();
        let mut repos = api.list_repos().unwrap();
        assert!(!repos.is_empty(), "the token's account has no repositories");
        repos.sort_by_key(|repo| repo.pushed_at.clone().unwrap_or_default());
        repos.reverse();
        repos.truncate(3);

        let conn = db::open_memory().unwrap();
        db::ensure_account(&conn, &viewer.login, None, None).unwrap();
        upsert_repositories(&conn, &viewer.login, &repos, 0).unwrap();
        conn.execute(
            "UPDATE repositories SET selected = 1 WHERE available = 1",
            [],
        )
        .unwrap();

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let opts = SyncOptions {
            include_branches: false,
            max_branches: 0,
            initial_days: 30,
            max_pr_commits: 10,
            max_repos: 3,
        };
        let report = sync_account(&conn, &api, &viewer.login, &opts, now).unwrap();
        eprintln!(
            "live sync: {} repos, {} commits seen, {} rewarded, {} gold",
            report.repositories, report.commits_seen, report.commits_rewarded, report.gold
        );
        assert!(report.commits_seen > 0, "no commits in the last 30 days");
        assert!(report.commits_rewarded > 0);
        assert!(report.gold > 0);
    }
}
