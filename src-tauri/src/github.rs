use std::sync::Mutex;
use std::time::Duration;

use serde::Deserialize;

use crate::error::{AppError, AppResult};

pub const GITHUB_API: &str = "https://api.github.com";

#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RateLimit {
    pub limit: i64,
    pub remaining: i64,
    pub reset_at: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GithubUser {
    pub login: String,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GithubOwner {
    pub login: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GithubRepo {
    pub id: i64,
    pub name: String,
    pub full_name: String,
    pub owner: GithubOwner,
    pub private: bool,
    pub language: Option<String>,
    pub default_branch: Option<String>,
    pub html_url: Option<String>,
    pub pushed_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GithubBranch {
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GithubCommit {
    pub sha: String,
    pub commit: GithubCommitInner,
    pub author: Option<GithubUser>,
    pub parents: Vec<GithubParent>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GithubCommitInner {
    pub message: String,
    pub author: GithubCommitAuthor,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GithubCommitAuthor {
    pub name: Option<String>,
    pub date: Option<String>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct GithubParent {
    pub sha: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct GithubPull {
    pub number: i64,
    pub title: String,
    pub merged_at: Option<String>,
    pub updated_at: Option<String>,
    pub html_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GithubLabel {
    pub name: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct GithubIssue {
    pub number: i64,
    pub title: String,
    pub closed_at: Option<String>,
    pub updated_at: Option<String>,
    pub pull_request: Option<serde_json::Value>,
    pub html_url: Option<String>,
    #[serde(default)]
    pub labels: Vec<GithubLabel>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct GithubRelease {
    pub id: i64,
    pub name: Option<String>,
    pub tag_name: String,
    pub published_at: Option<String>,
    pub html_url: Option<String>,
}

/// The network surface used by the sync engine. Implemented for real GitHub
/// and by mocks in tests, so sync logic never needs network access in CI.
pub trait GitHubApi {
    fn viewer(&self) -> AppResult<GithubUser>;
    fn list_repos(&self) -> AppResult<Vec<GithubRepo>>;
    fn repo(&self, owner: &str, name: &str) -> AppResult<GithubRepo>;
    fn branches(&self, owner: &str, name: &str) -> AppResult<Vec<GithubBranch>>;
    fn commits(
        &self,
        owner: &str,
        name: &str,
        sha: &str,
        since: i64,
        max_pages: usize,
    ) -> AppResult<Vec<GithubCommit>>;
    /// Commits between since and until, newest first. The default ignores
    /// the upper bound so test doubles stay simple.
    fn commits_until(
        &self,
        owner: &str,
        name: &str,
        sha: &str,
        since: i64,
        until: i64,
        max_pages: usize,
    ) -> AppResult<Vec<GithubCommit>> {
        let _ = until;
        self.commits(owner, name, sha, since, max_pages)
    }
    fn pull_commits(&self, owner: &str, name: &str, number: i64) -> AppResult<Vec<GithubCommit>>;
    fn closed_pulls(&self, owner: &str, name: &str, since: i64) -> AppResult<Vec<GithubPull>>;
    fn closed_issues(&self, owner: &str, name: &str, since: i64) -> AppResult<Vec<GithubIssue>>;
    fn releases(&self, owner: &str, name: &str) -> AppResult<Vec<GithubRelease>>;
    fn rate_limit(&self) -> Option<RateLimit> {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenReport {
    /// "classic", "fine-grained" or "unknown" (no request made yet).
    pub kind: String,
    pub scopes: Vec<String>,
    pub read_only: bool,
    pub warnings: Vec<String>,
}

impl Default for TokenReport {
    fn default() -> Self {
        Self {
            kind: "unknown".to_string(),
            scopes: Vec::new(),
            read_only: false,
            warnings: Vec::new(),
        }
    }
}

/// Classic PATs are the only tokens that expose scopes via `X-OAuth-Scopes`;
/// fine-grained PATs omit the header, which is how they are told apart.
pub const WRITE_SCOPES: [&str; 12] = [
    "repo",
    "public_repo",
    "workflow",
    "delete_repo",
    "admin:org",
    "admin:public_key",
    "admin:repo_hook",
    "admin:gpg_key",
    "gist",
    "write:packages",
    "delete:packages",
    "codespace",
];

pub fn parse_scopes(header: &str) -> Vec<String> {
    let mut scopes: Vec<String> = header
        .split(',')
        .map(str::trim)
        .filter(|scope| !scope.is_empty())
        .map(|scope| scope.to_ascii_lowercase())
        .collect();
    scopes.sort();
    scopes.dedup();
    scopes
}

pub fn classify_scopes(scopes: &[String]) -> (bool, Vec<String>) {
    let write: Vec<&str> = scopes
        .iter()
        .map(String::as_str)
        .filter(|scope| {
            WRITE_SCOPES.contains(scope)
                || scope.starts_with("write:")
                || scope.starts_with("admin:")
        })
        .collect();
    let mut warnings = Vec::new();
    if !write.is_empty() {
        warnings.push(format!(
            "書き込み権限が含まれています（{}）。読み取り専用にするなら Fine-grained PAT の Contents / Pull requests / Issues を Read で発行してください。",
            write.join(", ")
        ));
    }
    (write.is_empty(), warnings)
}

pub struct GitHubHttp {
    client: reqwest::blocking::Client,
    token: String,
    base: String,
    rate: Mutex<Option<RateLimit>>,
    oauth_scopes: Mutex<Option<Vec<String>>>,
    requests: Mutex<u64>,
}

impl GitHubHttp {
    pub fn new(token: impl Into<String>) -> AppResult<Self> {
        Self::with_base(token, GITHUB_API)
    }

    pub fn with_base(token: impl Into<String>, base: &str) -> AppResult<Self> {
        let client = reqwest::blocking::Client::builder()
            .user_agent("commit-village/0.1 (+https://github.com/tonbiattack/commit-village)")
            .timeout(Duration::from_secs(30))
            .build()?;
        Ok(Self {
            client,
            token: token.into(),
            base: base.trim_end_matches('/').to_string(),
            rate: Mutex::new(None),
            oauth_scopes: Mutex::new(None),
            requests: Mutex::new(0),
        })
    }

    /// Reports what the token can do, based on its `X-OAuth-Scopes` header.
    pub fn token_report(&self) -> TokenReport {
        let seen = self.requests.lock().map(|guard| *guard).unwrap_or(0) > 0;
        match self.oauth_scopes.lock().ok().and_then(|guard| guard.clone()) {
            Some(scopes) => {
                let (read_only, warnings) = classify_scopes(&scopes);
                TokenReport {
                    kind: "classic".to_string(),
                    scopes,
                    read_only,
                    warnings,
                }
            }
            None if seen => TokenReport {
                kind: "fine-grained".to_string(),
                scopes: Vec::new(),
                read_only: true,
                warnings: vec![
                    "Fine-grained PAT はスコープを返さないため、付与した権限は GitHub の設定画面で確認してください（Contents / Pull requests / Issues = Read、Metadata = Read）。"
                        .to_string(),
                ],
            },
            None => TokenReport::default(),
        }
    }

    fn capture_auth(&self, headers: &reqwest::header::HeaderMap) {
        if let Ok(mut guard) = self.requests.lock() {
            *guard += 1;
        }
        if let Some(value) = headers
            .get("x-oauth-scopes")
            .and_then(|value| value.to_str().ok())
        {
            if let Ok(mut guard) = self.oauth_scopes.lock() {
                *guard = Some(parse_scopes(value));
            }
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }

    fn get_json<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        query: &[(String, String)],
    ) -> AppResult<T> {
        let mut request = self
            .client
            .get(self.url(path))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .bearer_auth(&self.token);
        if !query.is_empty() {
            request = request.query(query);
        }
        let response = request.send()?;
        self.capture_auth(response.headers());
        self.capture_rate(response.headers());
        let status = response.status();
        if !status.is_success() {
            return Err(self.map_error(status, path));
        }
        let text = response.text()?;
        serde_json::from_str(&text).map_err(|error| {
            AppError::msg(format!(
                "GitHub APIの応答を解析できませんでした（{path}）: {error}"
            ))
        })
    }

    fn capture_rate(&self, headers: &reqwest::header::HeaderMap) {
        let get = |name: &str| -> Option<i64> {
            headers
                .get(name)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse().ok())
        };
        if let (Some(limit), Some(remaining), Some(reset_at)) = (
            get("x-ratelimit-limit"),
            get("x-ratelimit-remaining"),
            get("x-ratelimit-reset"),
        ) {
            if let Ok(mut guard) = self.rate.lock() {
                *guard = Some(RateLimit {
                    limit,
                    remaining,
                    reset_at,
                });
            }
        }
    }

    fn map_error(&self, status: reqwest::StatusCode, path: &str) -> AppError {
        let remaining = self.rate_limit().map(|r| r.remaining).unwrap_or(-1);
        let reset_at = self
            .rate_limit()
            .map(|r| r.reset_at)
            .unwrap_or_else(|| crate::now_ts() + 60);
        match status.as_u16() {
            401 => AppError::msg("GitHubトークンが無効です。設定から保存し直してください。"),
            403 | 429 if remaining == 0 => AppError::rate_limited(reset_at),
            403 => AppError::msg(
                "GitHub APIへのアクセスが拒否されました（403）。トークンの権限を確認してください。Fine-grained PAT なら Contents / Pull requests / Issues の Read が必要です。",
            ),
            404 => AppError::msg(format!(
                "GitHubリソースが見つかりません（404: {path}）。表示権限（Fine-grained PAT の Contents / Metadata など）を確認してください。"
            )),
            _ => AppError::msg(format!("GitHub APIエラー（HTTP {status}: {path}）")),
        }
    }

    fn paginate<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        base_query: &[(String, String)],
        max_pages: usize,
    ) -> AppResult<Vec<T>> {
        let mut all = Vec::new();
        for page in 1..=max_pages.max(1) {
            let mut query = base_query.to_vec();
            query.push(("per_page".into(), "100".into()));
            query.push(("page".into(), page.to_string()));
            let batch: Vec<T> = self.get_json(path, &query)?;
            let received = batch.len();
            all.extend(batch);
            if received < 100 {
                break;
            }
        }
        Ok(all)
    }
}

fn repo_path(owner: &str, name: &str) -> AppResult<String> {
    let valid = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if !valid(owner) || !valid(name) {
        return Err(AppError::msg("リポジトリ名が不正です"));
    }
    Ok(format!("/repos/{owner}/{name}"))
}

fn iso(timestamp: i64) -> String {
    chrono::DateTime::from_timestamp(timestamp, 0)
        .unwrap_or_else(|| chrono::DateTime::from_timestamp(0, 0).unwrap())
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

impl GitHubApi for GitHubHttp {
    fn viewer(&self) -> AppResult<GithubUser> {
        self.get_json("/user", &[])
    }

    fn list_repos(&self) -> AppResult<Vec<GithubRepo>> {
        // Includes private repositories the token can read. Public-only tokens
        // simply receive public repositories.
        self.paginate(
            "/user/repos",
            &[
                (
                    "affiliation".into(),
                    "owner,collaborator,organization_member".into(),
                ),
                ("sort".into(), "pushed".into()),
                ("direction".into(), "desc".into()),
            ],
            10,
        )
    }

    fn repo(&self, owner: &str, name: &str) -> AppResult<GithubRepo> {
        self.get_json(&repo_path(owner, name)?, &[])
    }

    fn branches(&self, owner: &str, name: &str) -> AppResult<Vec<GithubBranch>> {
        self.paginate(&format!("{}/branches", repo_path(owner, name)?), &[], 3)
    }

    fn commits(
        &self,
        owner: &str,
        name: &str,
        sha: &str,
        since: i64,
        max_pages: usize,
    ) -> AppResult<Vec<GithubCommit>> {
        self.paginate(
            &format!("{}/commits", repo_path(owner, name)?),
            &[
                ("sha".into(), sha.to_string()),
                ("since".into(), iso(since)),
            ],
            max_pages,
        )
    }

    fn commits_until(
        &self,
        owner: &str,
        name: &str,
        sha: &str,
        since: i64,
        until: i64,
        max_pages: usize,
    ) -> AppResult<Vec<GithubCommit>> {
        self.paginate(
            &format!("{}/commits", repo_path(owner, name)?),
            &[
                ("sha".into(), sha.to_string()),
                ("since".into(), iso(since)),
                ("until".into(), iso(until)),
            ],
            max_pages,
        )
    }

    fn pull_commits(&self, owner: &str, name: &str, number: i64) -> AppResult<Vec<GithubCommit>> {
        self.paginate(
            &format!("{}/pulls/{number}/commits", repo_path(owner, name)?),
            &[],
            3,
        )
    }

    fn closed_pulls(&self, owner: &str, name: &str, since: i64) -> AppResult<Vec<GithubPull>> {
        let mut all = Vec::new();
        for page in 1..=10 {
            let batch: Vec<GithubPull> = self.get_json(
                &format!("{}/pulls", repo_path(owner, name)?),
                &[
                    ("state".into(), "closed".into()),
                    ("sort".into(), "updated".into()),
                    ("direction".into(), "desc".into()),
                    ("per_page".into(), "100".into()),
                    ("page".into(), page.to_string()),
                ],
            )?;
            let received = batch.len();
            let mut reached_old = false;
            for pull in batch {
                let updated = pull
                    .updated_at
                    .as_deref()
                    .and_then(crate::github::parse_ts)
                    .unwrap_or(0);
                if updated < since {
                    reached_old = true;
                } else {
                    all.push(pull);
                }
            }
            if received < 100 || reached_old {
                break;
            }
        }
        Ok(all)
    }

    fn closed_issues(&self, owner: &str, name: &str, since: i64) -> AppResult<Vec<GithubIssue>> {
        self.paginate(
            &format!("{}/issues", repo_path(owner, name)?),
            &[
                ("state".into(), "closed".into()),
                ("since".into(), iso(since)),
                ("sort".into(), "updated".into()),
                ("direction".into(), "desc".into()),
            ],
            10,
        )
    }

    fn releases(&self, owner: &str, name: &str) -> AppResult<Vec<GithubRelease>> {
        self.paginate(&format!("{}/releases", repo_path(owner, name)?), &[], 1)
    }

    fn rate_limit(&self) -> Option<RateLimit> {
        self.rate.lock().ok().and_then(|guard| *guard)
    }
}

pub fn parse_ts(value: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|instant| instant.timestamp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_paths_reject_traversal() {
        assert!(repo_path("owner", "repo").is_ok());
        assert!(repo_path("owner", "../etc").is_err());
        assert!(repo_path("own er", "repo").is_err());
        assert!(repo_path("", "repo").is_err());
    }

    #[test]
    fn parse_iso_timestamps() {
        assert_eq!(parse_ts("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_ts("2024-01-02T03:04:05Z"), Some(1704164645));
        assert_eq!(parse_ts("not a date"), None);
    }

    #[test]
    fn parses_and_dedupes_scopes() {
        assert_eq!(
            parse_scopes("read:user, repo ,read:org,repo"),
            vec!["read:org", "read:user", "repo"]
        );
        assert!(parse_scopes(" ").is_empty());
    }

    #[test]
    fn flags_write_scopes_and_accepts_read_only_ones() {
        let (read_only, warnings) = classify_scopes(&parse_scopes("read:user, read:org, project"));
        assert!(read_only);
        assert!(warnings.is_empty());

        let (read_only, warnings) = classify_scopes(&parse_scopes("repo, workflow"));
        assert!(!read_only);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("repo"));
        assert!(warnings[0].contains("workflow"));

        let (read_only, _) = classify_scopes(&parse_scopes("admin:org, write:packages"));
        assert!(!read_only);
    }

    /// Opt-in check against the real API: set COMMIT_VILLAGE_LIVE_TOKEN.
    #[test]
    #[ignore = "live GitHub; set COMMIT_VILLAGE_LIVE_TOKEN"]
    fn live_token_report_reads_classic_scopes() {
        let token = std::env::var("COMMIT_VILLAGE_LIVE_TOKEN")
            .expect("COMMIT_VILLAGE_LIVE_TOKEN is not set");
        let api = GitHubHttp::new(token).unwrap();
        api.viewer().unwrap();
        let report = api.token_report();
        println!(
            "kind={} read_only={} scopes={:?}",
            report.kind, report.read_only, report.scopes
        );
        assert_eq!(report.kind, "classic");
        assert!(!report.scopes.is_empty());
        assert!(!report.read_only);
        assert!(!report.warnings.is_empty());
    }
}
