use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use crate::achievements::{self, DailyBonus};
use crate::backfill;
use crate::db;
use crate::demo;
use crate::error::{AppError, AppResult};
use crate::game;
use crate::github::{GitHubApi, GitHubHttp, RateLimit};
use crate::kinds;
use crate::panel;
use crate::quests;
use crate::rare;
use crate::secrets;
use crate::settings::Settings;
use crate::sync::{self, SyncOptions, SyncReport};
use crate::views::{self, AccountView, PublicSettings, RuntimeSync, VillageState};

pub struct AppState {
    pub db: Mutex<Connection>,
    /// Directory holding the database and the agent event inbox.
    pub data_dir: std::path::PathBuf,
    pub demo: Mutex<Option<Connection>>,
    pub syncing: std::sync::atomic::AtomicBool,
    pub panel_open: std::sync::atomic::AtomicBool,
    pub backfilling: std::sync::atomic::AtomicBool,
    pub rate: Mutex<Option<RateLimit>>,
    /// Latest window position waiting to be persisted (debounced).
    pub pending_position: Mutex<Option<(i32, i32)>>,
    pub position_saver_running: std::sync::atomic::AtomicBool,
}

impl AppState {
    pub fn new(conn: Connection, data_dir: std::path::PathBuf) -> Self {
        Self {
            db: Mutex::new(conn),
            data_dir,
            demo: Mutex::new(None),
            syncing: std::sync::atomic::AtomicBool::new(false),
            panel_open: std::sync::atomic::AtomicBool::new(false),
            backfilling: std::sync::atomic::AtomicBool::new(false),
            rate: Mutex::new(None),
            pending_position: Mutex::new(None),
            position_saver_running: std::sync::atomic::AtomicBool::new(false),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn main_window(app: &AppHandle) -> AppResult<WebviewWindow> {
    app.get_webview_window("main")
        .ok_or_else(|| AppError::msg("メインウィンドウが見つかりません"))
}

fn notify(app: &AppHandle) {
    let _ = app.emit("state-changed", ());
}

/// Sends desktop notifications for things that changed since the last check.
/// Only called after activity changed (sync or agent events), so the full
/// state is not rebuilt on every scheduler tick.
fn notify_pending(app: &AppHandle, state: &AppState) {
    let settings = {
        let conn = lock(&state.db);
        match Settings::load(&conn) {
            Ok(settings) => settings,
            Err(_) => return,
        }
    };
    if settings.bool("demo_mode") {
        return;
    }
    let Ok(current) = collect_state_inner(state) else {
        return;
    };
    let notices = {
        let conn = lock(&state.db);
        crate::notifications::evaluate(&conn, &current).unwrap_or_default()
    };
    crate::notifications::send_all(app, notices);
}

async fn blocking<T, F>(app: AppHandle, task: F) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce(AppHandle) -> AppResult<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || task(app))
        .await
        .map_err(|error| AppError::msg(format!("バックグラウンド処理に失敗しました: {error}")))?
}

fn active_account(conn: &Connection) -> AppResult<Option<String>> {
    Ok(db::get_setting(conn, "active_account")?.filter(|value| !value.trim().is_empty()))
}

fn is_demo(conn: &Connection) -> AppResult<bool> {
    Ok(Settings::load(conn)?.bool("demo_mode"))
}

fn runtime(state: &AppState) -> RuntimeSync {
    RuntimeSync {
        running: state.syncing.load(Ordering::SeqCst),
        rate: *lock(&state.rate),
    }
}

fn ensure_demo_connection(state: &AppState) -> AppResult<()> {
    let mut guard = lock(&state.demo);
    if guard.is_none() {
        *guard = Some(demo::connection()?);
    }
    Ok(())
}

fn collect_state_inner(state: &AppState) -> AppResult<VillageState> {
    let runtime = runtime(state);
    let (demo_mode, account) = {
        let conn = lock(&state.db);
        (is_demo(&conn)?, active_account(&conn)?)
    };

    if demo_mode {
        ensure_demo_connection(state)?;
        let guard = lock(&state.demo);
        let conn = guard.as_ref().expect("demo connection");
        game::tick_production(conn, "demo", crate::now_ts())?;
        let _ = rare::evaluate(conn, "demo", crate::now_ts());
        let built = views::build_state(conn, "demo", true, false, &runtime);
        return built;
    }

    let conn = lock(&state.db);
    match account {
        Some(account) => {
            game::tick_production(&conn, &account, crate::now_ts())?;
            let _ = rare::evaluate(&conn, &account, crate::now_ts());
            let has_token = secrets::exists(&account);
            let built = views::build_state(&conn, &account, false, has_token, &runtime)?;
            let _ = views::capture_snapshot(&conn, &account, crate::now_ts());
            Ok(built)
        }
        None => views::empty_state(&conn, false, false, &runtime),
    }
}

#[tauri::command]
pub async fn get_state(app: AppHandle) -> AppResult<VillageState> {
    blocking(app, |app| collect_state_inner(&app.state::<AppState>())).await
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountRow {
    pub login: String,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
    pub has_token: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupStatus {
    pub demo: bool,
    pub onboarding_done: bool,
    pub active: Option<AccountRow>,
    pub accounts: Vec<AccountRow>,
    pub has_token: bool,
}

fn accounts_with_tokens(conn: &Connection) -> AppResult<Vec<AccountRow>> {
    let mut stmt = conn.prepare(
        "SELECT login, name, avatar_url FROM accounts ORDER BY created_at ASC, login ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        let login: String = row.get(0)?;
        Ok(AccountRow {
            login,
            name: row.get(1)?,
            avatar_url: row.get(2)?,
            has_token: false,
        })
    })?;
    let mut accounts = Vec::new();
    for row in rows {
        let mut row = row?;
        row.has_token = secrets::exists(&row.login);
        accounts.push(row);
    }
    Ok(accounts)
}

fn setup_status_inner(state: &AppState) -> AppResult<SetupStatus> {
    let conn = lock(&state.db);
    let settings = Settings::load(&conn)?;
    let active_login = active_account(&conn)?;
    let accounts = accounts_with_tokens(&conn)?;
    let active = active_login.as_ref().and_then(|login| {
        accounts
            .iter()
            .find(|account| &account.login == login)
            .cloned()
    });
    let has_token = active
        .as_ref()
        .map(|account| account.has_token)
        .unwrap_or(false);
    Ok(SetupStatus {
        demo: settings.bool("demo_mode"),
        onboarding_done: settings.bool("onboarding_done"),
        active,
        accounts,
        has_token,
    })
}

#[tauri::command(async)]
pub fn setup_status(app: AppHandle) -> AppResult<SetupStatus> {
    setup_status_inner(&app.state::<AppState>())
}

#[tauri::command]
pub async fn save_token(app: AppHandle, token: String) -> AppResult<VillageState> {
    blocking(app, move |app| save_token_inner(&app, token)).await
}

fn save_token_inner(app: &AppHandle, token: String) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    let token = token.trim().to_string();
    if token.len() < 20 || token.chars().any(char::is_whitespace) {
        return Err(AppError::msg(
            "トークンの形式が正しくありません。repo と read:user を読めるトークンを貼り付けてください。",
        ));
    }

    let api = GitHubHttp::new(token.clone())?;
    let viewer = api.viewer()?;
    let report = token_report_for(&api, &viewer.login);

    {
        let conn = lock(&state.db);
        db::ensure_account(
            &conn,
            &viewer.login,
            viewer.name.as_deref(),
            viewer.avatar_url.as_deref(),
        )?;
        db::set_setting(&conn, "active_account", &viewer.login)?;
        db::set_setting(&conn, "demo_mode", "false")?;
        db::set_setting(&conn, "onboarding_done", "true")?;
        db::set_setting(&conn, "last_sync_at", "0")?;
        db::set_setting(&conn, "last_sync_error", "")?;
        views::save_token_report(&conn, &report)?;
    }
    secrets::store(&viewer.login, &token)?;

    notify(app);
    collect_state_inner(&state)
}

fn token_report_for(api: &GitHubHttp, login: &str) -> views::TokenReportView {
    let report = api.token_report();
    views::TokenReportView {
        login: login.to_string(),
        kind: report.kind,
        scopes: report.scopes,
        read_only: report.read_only,
        warnings: report.warnings,
        checked_at: crate::now_ts(),
    }
}

/// Re-checks the saved token against `/user` and records what it may do.
#[tauri::command]
pub async fn check_token_permissions(app: AppHandle) -> AppResult<Option<views::TokenReportView>> {
    blocking(app, |app| {
        let state = app.state::<AppState>();
        let (_login, token) = {
            let conn = lock(&state.db);
            let Some(login) = active_account(&conn)? else {
                return Ok(None);
            };
            let Some(token) = secrets::load(&login)? else {
                return Ok(None);
            };
            (login, token)
        };
        let api = GitHubHttp::new(token)?;
        let viewer = api.viewer()?;
        let report = token_report_for(&api, &viewer.login);
        {
            let conn = lock(&state.db);
            views::save_token_report(&conn, &report)?;
        }
        notify(&app);
        Ok(Some(report))
    })
    .await
}

#[tauri::command(async)]
pub fn clear_token(app: AppHandle) -> AppResult<()> {
    let state = app.state::<AppState>();
    let conn = lock(&state.db);
    let account = active_account(&conn)?;
    drop(conn);
    if let Some(account) = account {
        secrets::delete(&account)?;
    }
    let conn = lock(&state.db);
    db::set_setting(&conn, "last_sync_error", "")?;
    drop(conn);
    notify(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn switch_account(app: AppHandle, login: String) -> AppResult<()> {
    let state = app.state::<AppState>();
    {
        let conn = lock(&state.db);
        let exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM accounts WHERE login = ?1",
            params![login],
            |row| row.get(0),
        )?;
        if exists == 0 {
            return Err(AppError::msg("そのアカウントは保存されていません"));
        }
        db::set_setting(&conn, "active_account", &login)?;
        db::set_setting(&conn, "demo_mode", "false")?;
        db::set_setting(&conn, "last_sync_at", "0")?;
        db::set_setting(&conn, "last_sync_error", "")?;
    }
    *lock(&state.rate) = None;
    notify(&app);
    Ok(())
}

#[tauri::command]
pub async fn delete_local_data(app: AppHandle) -> AppResult<()> {
    blocking(app, |app| {
        let state = app.state::<AppState>();
        let logins = {
            let conn = lock(&state.db);
            let mut stmt = conn.prepare("SELECT login FROM accounts")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        for login in logins {
            let _ = secrets::delete(&login);
        }
        {
            let conn = lock(&state.db);
            db::reset_all(&conn)?;
        }
        *lock(&state.demo) = None;
        *lock(&state.rate) = None;
        notify(&app);
        Ok(())
    })
    .await
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoOption {
    pub id: i64,
    pub owner: String,
    pub name: String,
    pub full_name: String,
    pub private: bool,
    pub language: Option<String>,
    pub pushed_at: Option<i64>,
    pub selected: bool,
    pub available: bool,
}

#[tauri::command]
pub async fn list_repositories(
    app: AppHandle,
    include_private: bool,
    refresh: bool,
) -> AppResult<Vec<RepoOption>> {
    blocking(app, move |app| {
        list_repositories_inner(&app, include_private, refresh)
    })
    .await
}

fn list_repositories_inner(
    app: &AppHandle,
    include_private: bool,
    refresh: bool,
) -> AppResult<Vec<RepoOption>> {
    let state = app.state::<AppState>();
    let (account, token) = {
        let conn = lock(&state.db);
        let account = active_account(&conn)?
            .ok_or_else(|| AppError::msg("先にGitHubアカウントを設定してください"))?;
        let token = secrets::load(&account)?.ok_or_else(|| {
            AppError::msg("トークンが保存されていません。設定からやり直してください")
        })?;
        (account, token)
    };

    if refresh {
        let api = GitHubHttp::new(token)?;
        let mut repos = api.list_repos()?;
        if !include_private {
            repos.retain(|repo| !repo.private);
        }
        let conn = lock(&state.db);
        sync::upsert_repositories(&conn, &account, &repos, crate::now_ts())?;
    }

    let conn = lock(&state.db);
    let mut stmt = conn.prepare(
        "SELECT id, owner, name, full_name, private, language, pushed_at, selected, available
         FROM repositories WHERE account_id = ?1
         ORDER BY selected DESC, COALESCE(pushed_at, 0) DESC, full_name ASC",
    )?;
    let rows = stmt.query_map(params![account], |row| {
        Ok(RepoOption {
            id: row.get(0)?,
            owner: row.get(1)?,
            name: row.get(2)?,
            full_name: row.get(3)?,
            private: row.get::<_, i64>(4)? == 1,
            language: row.get(5)?,
            pushed_at: row.get(6)?,
            selected: row.get::<_, i64>(7)? == 1,
            available: row.get::<_, i64>(8)? == 1,
        })
    })?;
    let mut result = Vec::new();
    for row in rows {
        result.push(row?);
    }
    Ok(result)
}

#[tauri::command(async)]
pub fn set_repository_selection(app: AppHandle, ids: Vec<i64>) -> AppResult<()> {
    let state = app.state::<AppState>();
    {
        let conn = lock(&state.db);
        let account = active_account(&conn)?
            .ok_or_else(|| AppError::msg("先にGitHubアカウントを設定してください"))?;
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "UPDATE repositories SET selected = 0 WHERE account_id = ?1",
            params![account],
        )?;
        for id in ids {
            let changed = tx.execute(
                "UPDATE repositories SET selected = 1 WHERE id = ?1 AND account_id = ?2",
                params![id, account],
            )?;
            if changed == 0 {
                continue;
            }
            let language: Option<Option<String>> = tx
                .query_row(
                    "SELECT language FROM repositories WHERE id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .optional()?;
            game::ensure_building(&tx, id, language.flatten().as_deref())?;
        }
        tx.commit()?;
    }
    notify(&app);
    Ok(())
}

/// Marks the current "+N new repositories" hint as seen. The repositories
/// themselves stay untracked, so the user can still add them from the panel.
#[tauri::command(async)]
pub fn dismiss_new_repositories(app: AppHandle) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    {
        let conn = lock(&state.db);
        let demo_mode = is_demo(&conn)?;
        drop(conn);
        if demo_mode {
            ensure_demo_connection(&state)?;
            let guard = lock(&state.demo);
            let conn = guard.as_ref().expect("demo connection");
            apply_dismiss_new(conn, "demo")?;
        } else {
            let conn = lock(&state.db);
            let account = active_account(&conn)?
                .ok_or_else(|| AppError::msg("先にGitHubアカウントを設定してください"))?;
            apply_dismiss_new(&conn, &account)?;
        }
    }
    notify(&app);
    collect_state_inner(&state)
}

/// Village agents are explicit user input: a name plus a status. Nothing is
/// sent anywhere, and commits are never classified as agent work.
fn valid_agent_status(status: &str) -> bool {
    matches!(status, "working" | "idle" | "resting")
}

fn clean_agent_name(name: &str) -> AppResult<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(AppError::msg("名前を入力してください"));
    }
    if trimmed.chars().count() > 24 {
        return Err(AppError::msg("名前は24文字までにしてください"));
    }
    Ok(trimmed.to_string())
}

fn validate_agent_repo(
    conn: &Connection,
    account_id: &str,
    repository_id: Option<i64>,
) -> AppResult<()> {
    if let Some(id) = repository_id {
        let found: i64 = conn.query_row(
            "SELECT COUNT(*) FROM repositories WHERE id = ?1 AND account_id = ?2",
            params![id, account_id],
            |row| row.get(0),
        )?;
        if found == 0 {
            return Err(AppError::msg("そのリポジトリは村に登録されていません"));
        }
    }
    Ok(())
}

fn apply_add_agent(
    conn: &Connection,
    account_id: &str,
    name: &str,
    status: &str,
    repository_id: Option<i64>,
    job: &str,
) -> AppResult<()> {
    if !valid_agent_status(status) {
        return Err(AppError::msg("状態を選んでください"));
    }
    if !crate::villagers::valid_job(job) {
        return Err(AppError::msg("職業を選んでください"));
    }
    validate_agent_repo(conn, account_id, repository_id)?;
    conn.execute(
        "INSERT INTO villager_agents (account_id, name, status, repository_id, created_at, job)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            account_id,
            name,
            status,
            repository_id,
            crate::now_ts(),
            job
        ],
    )?;
    let id = conn.last_insert_rowid();
    crate::agent_stats::record(conn, account_id, id, status, crate::now_ts(), 0)?;
    crate::villagers::log_created(conn, account_id, id, crate::now_ts())?;
    Ok(())
}

fn apply_update_agent(conn: &Connection, account_id: &str, id: i64, status: &str) -> AppResult<()> {
    if !valid_agent_status(status) {
        return Err(AppError::msg("状態を選んでください"));
    }
    let previous: Option<String> = conn
        .query_row(
            "SELECT status FROM villager_agents WHERE id = ?1 AND account_id = ?2",
            params![id, account_id],
            |row| row.get(0),
        )
        .optional()?;
    let Some(previous) = previous else {
        return Err(AppError::msg("その村人は見つかりません"));
    };
    conn.execute(
        "UPDATE villager_agents SET status = ?3 WHERE id = ?1 AND account_id = ?2",
        params![id, account_id, status],
    )?;
    if previous != status {
        crate::agent_stats::record(conn, account_id, id, status, crate::now_ts(), 0)?;
    }
    Ok(())
}

/// Retires a villager instead of deleting the row: the career and its history
/// outlive the agent's time in the village, and the villager can come back.
fn apply_retire_agent(conn: &Connection, account_id: &str, id: i64) -> AppResult<()> {
    crate::villagers::retire(conn, account_id, id, crate::now_ts())
}

fn apply_set_agent_job(conn: &Connection, account_id: &str, id: i64, job: &str) -> AppResult<()> {
    if !crate::villagers::valid_job(job) {
        return Err(AppError::msg("職業を選んでください"));
    }
    crate::villagers::set_job(conn, account_id, id, job, crate::now_ts())
}

/// Runs a mutation on the active connection: the in-memory demo DB or the
/// real save file, mirroring how the other village commands work.
fn with_active_connection<T>(
    state: &AppState,
    run: impl FnOnce(&Connection, &str) -> AppResult<T>,
) -> AppResult<T> {
    let conn = lock(&state.db);
    let demo_mode = is_demo(&conn)?;
    drop(conn);
    if demo_mode {
        ensure_demo_connection(state)?;
        let guard = lock(&state.demo);
        let conn = guard.as_ref().expect("demo connection");
        run(conn, "demo")
    } else {
        let conn = lock(&state.db);
        let account = active_account(&conn)?
            .ok_or_else(|| AppError::msg("先にGitHubアカウントを設定してください"))?;
        run(&conn, &account)
    }
}

#[tauri::command(async)]
pub fn set_backfill_days(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    days: i64,
) -> AppResult<VillageState> {
    if !backfill::choices_ok(days) {
        return Err(AppError::msg(
            "取り込む期間は 30日・90日・365日 から選んでください",
        ));
    }
    with_active_connection(&state, |conn, _| {
        db::set_setting(conn, "backfill_days", &days.to_string())
    })?;
    notify(&app);
    collect_state_inner(&state)
}

#[tauri::command(async)]
pub fn backfill_history(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    days: i64,
) -> AppResult<VillageState> {
    if !backfill::choices_ok(days) {
        return Err(AppError::msg(
            "取り込む期間は 30日・90日・365日 から選んでください",
        ));
    }
    if state.backfilling.swap(true, Ordering::SeqCst) {
        return Err(AppError::msg("過去の取り込みはすでに実行中です"));
    }
    let (account, token) = {
        let conn = lock(&state.db);
        if is_demo(&conn)? {
            state.backfilling.store(false, Ordering::SeqCst);
            return Err(AppError::msg("デモモードでは過去の取り込みを使えません"));
        }
        let account = active_account(&conn)?
            .ok_or_else(|| AppError::msg("先にGitHubアカウントを設定してください"))?;
        db::set_setting(&conn, "backfill_days", &days.to_string())?;
        let token = secrets::load(&account)?
            .ok_or_else(|| AppError::msg("トークンが保存されていません"))?;
        (account, token)
    };
    let data_dir = state.data_dir.clone();
    let handle = app.clone();
    std::thread::spawn(move || {
        let path = data_dir.join("commit-village.db");
        let result = (|| -> AppResult<()> {
            let conn = db::open(&path)?;
            let api = GitHubHttp::new(token)?;
            backfill::run(&conn, &api, &account, days, crate::now_ts(), &mut || {
                notify(&handle)
            })
        })();
        if let Err(error) = &result {
            if let Ok(conn) = db::open(&path) {
                let _ = backfill::finish(
                    &conn,
                    &account,
                    "error",
                    Some(&error.to_string()),
                    crate::now_ts(),
                );
            }
        }
        handle
            .state::<AppState>()
            .backfilling
            .store(false, Ordering::SeqCst);
        notify(&handle);
    });
    collect_state_inner(&state)
}

#[tauri::command(async)]
pub fn add_agent(
    app: AppHandle,
    name: String,
    status: String,
    repository_id: Option<i64>,
    job: Option<String>,
) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    let name = clean_agent_name(&name)?;
    let job = job.unwrap_or_else(|| "artisan".into());
    with_active_connection(&state, |conn, account| {
        apply_add_agent(conn, account, &name, &status, repository_id, &job)
    })?;
    notify(&app);
    collect_state_inner(&state)
}

#[tauri::command(async)]
pub fn update_agent(app: AppHandle, id: i64, status: String) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    with_active_connection(&state, |conn, account| {
        apply_update_agent(conn, account, id, &status)
    })?;
    notify(&app);
    collect_state_inner(&state)
}

/// Optional prestige reset: keeps the whole recorded history, resets gold and
/// decorations, and turns the run into permanent renown.
/// Spends gold to raise one production facility by a level.
#[tauri::command(async)]
pub fn create_village(app: AppHandle, name: String) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    with_active_connection(&state, |conn, account| {
        crate::villages::create(conn, account, &name, crate::now_ts()).map(|_| ())
    })?;
    notify(&app);
    collect_state_inner(&state)
}

#[tauri::command(async)]
pub fn rename_village(app: AppHandle, id: i64, name: String) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    with_active_connection(&state, |conn, account| {
        crate::villages::rename(conn, account, id, &name)
    })?;
    notify(&app);
    collect_state_inner(&state)
}

#[tauri::command(async)]
pub fn delete_village(app: AppHandle, id: i64) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    with_active_connection(&state, |conn, account| {
        crate::villages::delete(conn, account, id).map(|_| ())
    })?;
    notify(&app);
    collect_state_inner(&state)
}

#[tauri::command(async)]
pub fn set_active_village(app: AppHandle, id: i64) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    with_active_connection(&state, |conn, account| {
        crate::villages::set_active(conn, account, id)
    })?;
    notify(&app);
    collect_state_inner(&state)
}

#[tauri::command(async)]
pub fn set_village_specialization(app: AppHandle, value: String) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    with_active_connection(&state, |conn, account| {
        crate::villages::set_specialization(conn, account, &value)
    })?;
    notify(&app);
    collect_state_inner(&state)
}

/// Exchanges expedition materials at the local trade post. Local-only; the
/// demo sandbox has no economy of its own.
#[tauri::command(async)]
pub fn trade_offer(app: AppHandle, offer: String) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    if is_demo(&lock(&state.db))? {
        return Err(AppError::msg("デモ中は交易できません"));
    }
    with_active_connection(&state, |conn, account| {
        crate::trade::trade(conn, account, &offer, crate::now_ts()).map(|_| ())
    })?;
    notify(&app);
    collect_state_inner(&state)
}

/// Welcomes a village from a public snapshot the user pasted. Never fetches
/// anything; at most two different villages per local day.
#[tauri::command(async)]
pub fn visit_village(app: AppHandle, json: String) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    if is_demo(&lock(&state.db))? {
        return Err(AppError::msg("デモ中は旅人を迎えられません"));
    }
    with_active_connection(&state, |conn, account| {
        crate::trade::visit(conn, account, &json, crate::now_ts()).map(|_| ())
    })?;
    notify(&app);
    collect_state_inner(&state)
}

#[tauri::command(async)]
pub fn set_village_repositories(
    app: AppHandle,
    id: i64,
    repository_ids: Vec<i64>,
) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    with_active_connection(&state, |conn, account| {
        crate::villages::set_repos(conn, account, id, &repository_ids)
    })?;
    notify(&app);
    collect_state_inner(&state)
}

#[tauri::command(async)]
pub fn upgrade_facility(app: AppHandle, id: String) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    with_active_connection(&state, |conn, account| {
        game::upgrade_facility(conn, account, &id, crate::now_ts()).map(|_| ())
    })?;
    notify(&app);
    collect_state_inner(&state)
}

/// Buys one extra plot beside the village with gold.
/// Chooses one evolution branch for a building, charging its gold cost.
#[tauri::command(async)]
pub fn evolve_building(
    app: AppHandle,
    repository_id: i64,
    tier: i64,
    branch: String,
) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    with_active_connection(&state, |conn, _account| {
        crate::game::evolve(conn, repository_id, tier, &branch, crate::now_ts())
    })?;
    notify(&app);
    collect_state_inner(&state)
}

/// Collects today's seasonal harvest.
#[tauri::command(async)]
pub fn agent_tools(app: AppHandle) -> AppResult<Vec<crate::agent_setup::AgentToolView>> {
    let state = app.state::<AppState>();
    Ok(crate::agent_setup::scan(&state.data_dir))
}

#[tauri::command(async)]
pub fn preview_agent_tool(
    app: AppHandle,
    tool: String,
) -> AppResult<crate::agent_setup::AgentToolPreview> {
    let state = app.state::<AppState>();
    crate::agent_setup::preview(&tool, &state.data_dir)
}

#[tauri::command(async)]
pub fn apply_agent_tool(
    app: AppHandle,
    tool: String,
) -> AppResult<Vec<crate::agent_setup::AgentToolView>> {
    let state = app.state::<AppState>();
    crate::agent_setup::apply(&tool, &state.data_dir)?;
    Ok(crate::agent_setup::scan(&state.data_dir))
}

#[tauri::command(async)]
pub fn revert_agent_tool(
    app: AppHandle,
    tool: String,
) -> AppResult<Vec<crate::agent_setup::AgentToolView>> {
    let state = app.state::<AppState>();
    crate::agent_setup::revert(&tool, &state.data_dir)?;
    Ok(crate::agent_setup::scan(&state.data_dir))
}

#[tauri::command(async)]
pub fn test_agent_tool(app: AppHandle) -> AppResult<crate::agent_setup::AgentToolTest> {
    let state = app.state::<AppState>();
    let conn = lock(&state.db);
    let account = active_account(&conn)?
        .ok_or_else(|| crate::error::AppError::msg("先に GitHub アカウントを接続してください"))?;
    let result = crate::agent_setup::test_event(&conn, &account, &state.data_dir, crate::now_ts())?;
    drop(conn);
    notify(&app);
    Ok(result)
}

#[tauri::command(async)]
pub fn local_repos(app: AppHandle) -> AppResult<Vec<crate::local_git::LocalRepoView>> {
    let state = app.state::<AppState>();
    let conn = lock(&state.db);
    crate::local_git::list(&conn)
}

#[tauri::command(async)]
pub fn add_local_repo(
    app: AppHandle,
    path: String,
    repository_id: Option<i64>,
) -> AppResult<Vec<crate::local_git::LocalRepoView>> {
    let state = app.state::<AppState>();
    let conn = lock(&state.db);
    crate::local_git::add(&conn, &path, repository_id, crate::now_ts())?;
    let repos = crate::local_git::list(&conn)?;
    drop(conn);
    notify(&app);
    Ok(repos)
}

#[tauri::command(async)]
pub fn remove_local_repo(
    app: AppHandle,
    id: i64,
) -> AppResult<Vec<crate::local_git::LocalRepoView>> {
    let state = app.state::<AppState>();
    let conn = lock(&state.db);
    crate::local_git::remove(&conn, id)?;
    let repos = crate::local_git::list(&conn)?;
    drop(conn);
    notify(&app);
    Ok(repos)
}

#[tauri::command(async)]
pub fn set_local_repo_enabled(
    app: AppHandle,
    id: i64,
    enabled: bool,
) -> AppResult<Vec<crate::local_git::LocalRepoView>> {
    let state = app.state::<AppState>();
    let conn = lock(&state.db);
    crate::local_git::set_enabled(&conn, id, enabled)?;
    let repos = crate::local_git::list(&conn)?;
    drop(conn);
    notify(&app);
    Ok(repos)
}

#[tauri::command(async)]
pub fn set_local_repo_repository(
    app: AppHandle,
    id: i64,
    repository_id: Option<i64>,
) -> AppResult<Vec<crate::local_git::LocalRepoView>> {
    let state = app.state::<AppState>();
    let conn = lock(&state.db);
    crate::local_git::set_repository(&conn, id, repository_id)?;
    let repos = crate::local_git::list(&conn)?;
    drop(conn);
    notify(&app);
    Ok(repos)
}

#[tauri::command(async)]
pub fn poll_local_repos(app: AppHandle) -> AppResult<usize> {
    let state = app.state::<AppState>();
    let conn = lock(&state.db);
    let Some(account) = active_account(&conn)? else {
        return Ok(0);
    };
    let settings = Settings::load(&conn)?;
    let awarded = crate::local_git::poll(&conn, &account, crate::now_ts(), &settings)?;
    drop(conn);
    if awarded > 0 {
        notify(&app);
    }
    Ok(awarded)
}

#[tauri::command(async)]
pub fn collect_seasonal(app: AppHandle) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    with_active_connection(&state, |conn, account| {
        let settings = crate::settings::Settings::load(conn)?;
        let now = crate::now_ts();
        let season = crate::seasons::current(settings.raw("season"), now);
        let day = crate::views::local_day(now);
        let item = crate::seasons::today_item(season, &day);
        crate::game::collect_seasonal(conn, account, season, item.id, &day, now)?;
        Ok(())
    })?;
    notify(&app);
    collect_state_inner(&state)
}

#[tauri::command(async)]
pub fn buy_land(app: AppHandle) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    with_active_connection(&state, |conn, account| {
        crate::game::buy_land(conn, account, crate::now_ts()).map(|_| ())
    })?;
    notify(&app);
    collect_state_inner(&state)
}

#[tauri::command(async)]
pub fn prestige(app: AppHandle) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    with_active_connection(&state, |conn, account| {
        game::prestige(conn, account, crate::now_ts()).map(|_| ())
    })?;
    notify(&app);
    collect_state_inner(&state)
}

/// Puts a villager into retirement. The row stays, so their career and history
/// survive; use `return_agent` to bring them back.
#[tauri::command(async)]
pub fn remove_agent(app: AppHandle, id: i64) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    with_active_connection(&state, |conn, account| {
        apply_retire_agent(conn, account, id)
    })?;
    notify(&app);
    collect_state_inner(&state)
}

#[tauri::command(async)]
pub fn set_agent_job(app: AppHandle, id: i64, job: String) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    with_active_connection(&state, |conn, account| {
        apply_set_agent_job(conn, account, id, &job)
    })?;
    notify(&app);
    collect_state_inner(&state)
}

#[tauri::command(async)]
pub fn rename_agent(app: AppHandle, id: i64, name: String) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    let name = clean_agent_name(&name)?;
    with_active_connection(&state, |conn, account| {
        crate::villagers::rename(conn, account, id, &name, crate::now_ts())
    })?;
    notify(&app);
    collect_state_inner(&state)
}

#[tauri::command(async)]
pub fn return_agent(app: AppHandle, id: i64) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    with_active_connection(&state, |conn, account| {
        crate::villagers::unretire(conn, account, id, crate::now_ts())
    })?;
    notify(&app);
    collect_state_inner(&state)
}

fn apply_dismiss_new(conn: &Connection, account_id: &str) -> AppResult<usize> {
    let now = crate::now_ts();
    let count = conn.execute(
        "INSERT OR IGNORE INTO repo_notices (repository_id, notified_at)
         SELECT id, ?2 FROM repositories
         WHERE account_id = ?1 AND selected = 0 AND available = 1",
        params![account_id, now],
    )?;
    Ok(count)
}

/// Starts tracking repositories discovered by sync, then refreshes them.
#[tauri::command]
pub async fn adopt_new_repositories(app: AppHandle, ids: Vec<i64>) -> AppResult<VillageState> {
    blocking(app, move |app| {
        let state = app.state::<AppState>();
        {
            let conn = lock(&state.db);
            let demo_mode = is_demo(&conn)?;
            drop(conn);
            if demo_mode {
                ensure_demo_connection(&state)?;
                let guard = lock(&state.demo);
                let conn = guard.as_ref().expect("demo connection");
                apply_adopt_new(conn, "demo", &ids)?;
            } else {
                let conn = lock(&state.db);
                let account = active_account(&conn)?
                    .ok_or_else(|| AppError::msg("先にGitHubアカウントを設定してください"))?;
                apply_adopt_new(&conn, &account, &ids)?;
                drop(conn);
                let _ = run_sync(&app);
            }
        }
        notify(&app);
        collect_state_inner(&state)
    })
    .await
}

fn apply_adopt_new(conn: &Connection, account_id: &str, ids: &[i64]) -> AppResult<()> {
    let tx = conn.unchecked_transaction()?;
    for id in ids {
        let changed = tx.execute(
            "UPDATE repositories SET selected = 1
             WHERE id = ?1 AND account_id = ?2 AND available = 1",
            params![id, account_id],
        )?;
        if changed == 0 {
            continue;
        }
        let language: Option<Option<String>> = tx
            .query_row(
                "SELECT language FROM repositories WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?;
        game::ensure_building(&tx, *id, language.flatten().as_deref())?;
    }
    tx.commit()?;
    Ok(())
}

pub fn click_through_enabled(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    let conn = lock(&state.db);
    Settings::load(&conn)
        .map(|settings| settings.bool("click_through"))
        .unwrap_or(false)
}

pub(crate) fn set_click_through_value(app: &AppHandle, enabled: bool) -> AppResult<()> {
    let state = app.state::<AppState>();
    let window = main_window(app)?;
    window.set_ignore_cursor_events(enabled)?;
    {
        let conn = lock(&state.db);
        db::set_setting(
            &conn,
            "click_through",
            if enabled { "true" } else { "false" },
        )?;
    }
    notify(app);
    Ok(())
}

#[tauri::command(async)]
pub fn set_click_through(app: AppHandle, enabled: bool) -> AppResult<()> {
    set_click_through_value(&app, enabled)
}

pub fn always_on_top_enabled(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    let conn = lock(&state.db);
    Settings::load(&conn)
        .map(|settings| settings.bool("always_on_top"))
        .unwrap_or(false)
}

pub(crate) fn set_always_on_top_value(app: &AppHandle, enabled: bool) -> AppResult<()> {
    let state = app.state::<AppState>();
    let window = main_window(app)?;
    window.set_always_on_top(enabled)?;
    {
        let conn = lock(&state.db);
        db::set_setting(
            &conn,
            "always_on_top",
            if enabled { "true" } else { "false" },
        )?;
    }
    notify(app);
    Ok(())
}

/// Applies the saved window preferences at startup. Without this, a saved
/// "always on top" or click-through state only took effect after the user
/// toggled it again.
pub fn apply_window_preferences(app: &AppHandle) -> AppResult<()> {
    let state = app.state::<AppState>();
    let (always_on_top, click_through) = {
        let conn = lock(&state.db);
        let settings = Settings::load(&conn)?;
        (
            settings.bool("always_on_top"),
            settings.bool("click_through"),
        )
    };
    let window = main_window(app)?;
    window.set_always_on_top(always_on_top)?;
    window.set_ignore_cursor_events(click_through)?;
    Ok(())
}

/// Remembers the dragged window position. Moves arrive continuously while
/// dragging, so the write is debounced on a short-lived background thread.
pub fn remember_window_position(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Ok(window) = main_window(app) else {
        return;
    };
    let Ok(position) = window.outer_position() else {
        return;
    };
    *lock(&state.pending_position) = Some((position.x, position.y));
    if state.position_saver_running.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(350));
        let state = app.state::<AppState>();
        let pending = lock(&state.pending_position).take();
        if let Some((x, y)) = pending {
            let conn = lock(&state.db);
            let _ = db::set_setting(&conn, "window_x", &x.to_string());
            let _ = db::set_setting(&conn, "window_y", &y.to_string());
            continue;
        }
        state.position_saver_running.store(false, Ordering::SeqCst);
        if lock(&state.pending_position).is_none() {
            break;
        }
        if state.position_saver_running.swap(true, Ordering::SeqCst) {
            break;
        }
    });
}

#[tauri::command(async)]
pub fn set_panel_open(app: AppHandle, open: bool) -> AppResult<()> {
    let state = app.state::<AppState>();
    state.panel_open.store(open, Ordering::SeqCst);
    let window = main_window(&app)?;
    let (strip, width) = {
        let conn = lock(&state.db);
        let settings = Settings::load(&conn)?;
        (
            panel::clamp_strip_height(settings.i64("window_height") as f64),
            panel::clamp_strip_width(settings.i64("window_width") as f64),
        )
    };
    if open {
        panel::open_panel(&window, strip, width)?;
    } else {
        panel::close_panel(&window, strip, width)?;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn set_window_height(app: AppHandle, height: i64) -> AppResult<()> {
    let state = app.state::<AppState>();
    let height = panel::clamp_strip_height(height as f64);
    {
        let conn = lock(&state.db);
        db::set_setting(&conn, "window_height", &(height as i64).to_string())?;
    }
    if !state.panel_open.load(Ordering::SeqCst) {
        let width = {
            let conn = lock(&state.db);
            panel::clamp_strip_width(Settings::load(&conn)?.i64("window_width") as f64)
        };
        let window = main_window(&app)?;
        panel::resize_anchored(&window, height, width)?;
    }
    notify(&app);
    Ok(())
}

fn json_scalar(value: &Value) -> AppResult<String> {
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Bool(flag) => Ok(flag.to_string()),
        Value::Number(number) => Ok(number.to_string()),
        _ => Err(AppError::msg("設定値の形式が不正です")),
    }
}

/// Toggles that also need a window side effect accept a JSON boolean or its
/// string form. Older panels sent "true"/"false"; keeping both avoids a hard
/// error when a checkbox is flipped.
fn json_bool(value: &Value, message: &str) -> AppResult<bool> {
    match value {
        Value::Bool(flag) => Ok(*flag),
        Value::String(text) if text == "true" => Ok(true),
        Value::String(text) if text == "false" => Ok(false),
        _ => Err(AppError::msg(message)),
    }
}

#[tauri::command(async)]
pub fn update_settings(app: AppHandle, patch: Value) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    let object = patch
        .as_object()
        .ok_or_else(|| AppError::msg("設定の形式が不正です"))?;

    for (key, value) in object {
        match key.as_str() {
            "demo_mode" => {
                let enabled = json_bool(value, "デモ設定の形式が不正です")?;
                set_demo_mode_value(&app, enabled)?;
            }
            "click_through" => {
                let enabled = json_bool(value, "クリック設定の形式が不正です")?;
                set_click_through_value(&app, enabled)?;
            }
            "always_on_top" => {
                let enabled = json_bool(value, "常時表示設定の形式が不正です")?;
                set_always_on_top_value(&app, enabled)?;
            }
            _ => {
                let text = json_scalar(value)?;
                let applied =
                    with_settings_connection(&state, |conn| Settings::apply(conn, key, &text))?;
                if !applied {
                    return Err(AppError::msg(format!("変更できない設定です: {key}")));
                }
                if (key == "window_height" || key == "window_width")
                    && !state.panel_open.load(Ordering::SeqCst)
                {
                    let (height, width) = {
                        let conn = lock(&state.db);
                        let settings = Settings::load(&conn)?;
                        (
                            panel::clamp_strip_height(settings.i64("window_height") as f64),
                            panel::clamp_strip_width(settings.i64("window_width") as f64),
                        )
                    };
                    panel::resize_anchored(&main_window(&app)?, height, width)?;
                }
                if key == "balance_preset" {
                    let conn = lock(&state.db);
                    game::recalculate_levels(&conn)?;
                }
            }
        }
    }

    notify(&app);
    collect_state_inner(&state)
}

pub fn set_demo_mode_value(app: &AppHandle, enabled: bool) -> AppResult<()> {
    let state = app.state::<AppState>();
    if enabled {
        ensure_demo_connection(&state)?;
        let conn = lock(&state.db);
        db::set_setting(&conn, "demo_mode", "true")?;
        db::set_setting(&conn, "onboarding_done", "true")?;
    } else {
        let conn = lock(&state.db);
        let account = active_account(&conn)?;
        let can_leave = match account {
            Some(account) => secrets::exists(&account),
            None => false,
        };
        if !can_leave {
            return Err(AppError::msg(
                "デモを終了するには、先にGitHubトークンを設定してください",
            ));
        }
        db::set_setting(&conn, "demo_mode", "false")?;
    }
    notify(app);
    Ok(())
}

#[tauri::command(async)]
pub fn set_demo_mode(app: AppHandle, enabled: bool) -> AppResult<()> {
    set_demo_mode_value(&app, enabled)
}

#[tauri::command(async)]
pub fn buy_decoration(app: AppHandle, id: String) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    {
        let conn = lock(&state.db);
        let demo_mode = is_demo(&conn)?;
        drop(conn);
        if demo_mode {
            ensure_demo_connection(&state)?;
            let guard = lock(&state.demo);
            let conn = guard.as_ref().expect("demo connection");
            game::buy_decoration(conn, "demo", &id, crate::now_ts())?;
        } else {
            let conn = lock(&state.db);
            let account = active_account(&conn)?
                .ok_or_else(|| AppError::msg("先にGitHubアカウントを設定してください"))?;
            game::buy_decoration(&conn, &account, &id, crate::now_ts())?;
        }
    }
    notify(&app);
    collect_state_inner(&state)
}

/// Switches the growth curve between the standard pacing and the "heavy"
/// preset for people whose agents commit all day. Levels are recomputed from
/// stored commits; gold, decorations and history are left untouched.
#[tauri::command(async)]
pub fn set_balance_preset(app: AppHandle, preset: String) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    {
        let conn = lock(&state.db);
        let demo_mode = is_demo(&conn)?;
        drop(conn);
        if demo_mode {
            ensure_demo_connection(&state)?;
            let guard = lock(&state.demo);
            let conn = guard.as_ref().expect("demo connection");
            apply_balance_preset(conn, &preset)?;
        } else {
            let conn = lock(&state.db);
            apply_balance_preset(&conn, &preset)?;
        }
    }
    notify(&app);
    collect_state_inner(&state)
}

/// Runs a settings write against the active database: the in-memory demo
/// connection in demo mode, otherwise the on-disk connection.
fn with_settings_connection<T>(
    state: &AppState,
    write: impl FnOnce(&Connection) -> AppResult<T>,
) -> AppResult<T> {
    let demo_mode = {
        let conn = lock(&state.db);
        is_demo(&conn)?
    };
    if demo_mode {
        ensure_demo_connection(state)?;
        let guard = lock(&state.demo);
        let conn = guard.as_ref().expect("demo connection");
        write(conn)
    } else {
        let conn = lock(&state.db);
        write(&conn)
    }
}

/// Stores the scenery overrides. "auto" follows the local clock; a fixed
/// value keeps the village there until the user changes it again.
#[tauri::command(async)]
pub fn set_scenery(
    app: AppHandle,
    time_of_day: String,
    season: String,
    weather: String,
) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    with_settings_connection(&state, |conn| {
        apply_scenery(conn, &time_of_day, &season, &weather)
    })?;
    notify(&app);
    collect_state_inner(&state)
}

fn apply_scenery(
    conn: &Connection,
    time_of_day: &str,
    season: &str,
    weather: &str,
) -> AppResult<()> {
    for (key, value) in [
        ("time_of_day", time_of_day),
        ("season", season),
        ("weather", weather),
    ] {
        if !Settings::apply(conn, key, value)? {
            return Err(AppError::msg(
                "景観の設定が不正です（時間帯・季節・天候を選び直してください）",
            ));
        }
    }
    Ok(())
}

fn apply_balance_preset(conn: &Connection, preset: &str) -> AppResult<()> {
    if !Settings::apply(conn, "balance_preset", preset)? {
        return Err(AppError::msg(
            "不明なバランスです（standard / heavy のいずれか）",
        ));
    }
    game::recalculate_levels(conn)?;
    Ok(())
}

/// Moves a building or decoration. `x` is a fraction of the village
/// length, so the layout stays sensible after a window resize.
#[tauri::command(async)]
pub fn move_placement(
    app: AppHandle,
    kind: String,
    ref_id: String,
    x: f64,
) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    with_settings_connection(&state, |conn| apply_placement(conn, &kind, &ref_id, x))?;
    notify(&app);
    collect_state_inner(&state)
}

#[tauri::command(async)]
pub fn reset_placements(app: AppHandle) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    with_settings_connection(&state, clear_placements)?;
    notify(&app);
    collect_state_inner(&state)
}

pub(crate) fn apply_placement(
    conn: &Connection,
    kind: &str,
    ref_id: &str,
    x: f64,
) -> AppResult<()> {
    if kind != "building" && kind != "decoration" {
        return Err(AppError::msg("配置の種類が不正です"));
    }
    if !x.is_finite() || !(0.0..=1.0).contains(&x) {
        return Err(AppError::msg("配置の位置が不正です"));
    }
    conn.execute(
        "INSERT INTO placements (kind, ref_id, x) VALUES (?1, ?2, ?3)
         ON CONFLICT(kind, ref_id) DO UPDATE SET x = excluded.x",
        params![kind, ref_id, x],
    )?;
    Ok(())
}

fn clear_placements(conn: &Connection) -> AppResult<()> {
    conn.execute("DELETE FROM placements", [])?;
    Ok(())
}

/// Manual override of a building's look. `kind = None` restores the guess.
#[tauri::command(async)]
pub fn set_building_kind(
    app: AppHandle,
    repository_id: i64,
    kind: Option<String>,
) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    {
        let conn = lock(&state.db);
        let demo_mode = is_demo(&conn)?;
        drop(conn);
        if demo_mode {
            ensure_demo_connection(&state)?;
            let guard = lock(&state.demo);
            let conn = guard.as_ref().expect("demo connection");
            apply_building_kind(conn, repository_id, kind.as_deref())?;
        } else {
            let conn = lock(&state.db);
            apply_building_kind(&conn, repository_id, kind.as_deref())?;
        }
    }
    notify(&app);
    collect_state_inner(&state)
}

fn apply_building_kind(conn: &Connection, repository_id: i64, kind: Option<&str>) -> AppResult<()> {
    match kind {
        None => {
            conn.execute(
                "DELETE FROM building_kinds WHERE repository_id = ?1",
                params![repository_id],
            )?;
        }
        Some(kind) if kinds::valid(kind) => {
            conn.execute(
                "INSERT INTO building_kinds (repository_id, kind) VALUES (?1, ?2)
                 ON CONFLICT(repository_id) DO UPDATE SET kind = excluded.kind",
                params![repository_id, kind],
            )?;
        }
        Some(_) => return Err(AppError::msg("不明な建物タイプです")),
    }
    Ok(())
}

/// Claims today's welcome-back bonus. Safe to call on every launch: a second
/// call on the same local day returns `alreadyClaimed` and pays nothing.
#[tauri::command(async)]
pub fn claim_daily_bonus(app: AppHandle) -> AppResult<DailyBonus> {
    let state = app.state::<AppState>();
    let bonus = {
        let conn = lock(&state.db);
        let demo_mode = is_demo(&conn)?;
        drop(conn);
        if demo_mode {
            ensure_demo_connection(&state)?;
            let guard = lock(&state.demo);
            let conn = guard.as_ref().expect("demo connection");
            achievements::claim_daily_bonus(conn, "demo", crate::now_ts())?
        } else {
            let conn = lock(&state.db);
            let account = active_account(&conn)?
                .ok_or_else(|| AppError::msg("先にGitHubアカウントを設定してください"))?;
            achievements::claim_daily_bonus(&conn, &account, crate::now_ts())?
        }
    };
    if bonus.gold > 0 {
        let enabled = {
            let conn = lock(&state.db);
            Settings::load(&conn)
                .map(|settings| crate::notifications::daily_enabled(&settings))
                .unwrap_or(true)
        };
        if enabled {
            if let Some(notice) = crate::notifications::daily_bonus_notice(bonus.gold) {
                crate::notifications::send(&app, &notice);
            }
        }
        notify(&app);
    }
    Ok(bonus)
}

/// Claims one daily/weekly quest. The reward is keyed by quest + local period,
/// so paying twice for the same period is impossible even after a re-sync.
#[tauri::command(async)]
pub fn claim_quest(app: AppHandle, id: String) -> AppResult<VillageState> {
    let state = app.state::<AppState>();
    let now = crate::now_ts();
    {
        let conn = lock(&state.db);
        let demo_mode = is_demo(&conn)?;
        drop(conn);
        if demo_mode {
            ensure_demo_connection(&state)?;
            let guard = lock(&state.demo);
            let conn = guard.as_ref().expect("demo connection");
            quests::claim(conn, "demo", &id, now)?;
        } else {
            let conn = lock(&state.db);
            let account = active_account(&conn)?
                .ok_or_else(|| AppError::msg("先にGitHubアカウントを設定してください"))?;
            quests::claim(&conn, &account, &id, now)?;
        }
    }
    notify(&app);
    collect_state_inner(&state)
}

pub(crate) fn run_sync(app: &AppHandle) -> AppResult<SyncReport> {
    let state = app.state::<AppState>();
    if state.syncing.swap(true, Ordering::SeqCst) {
        return Err(AppError::msg("同期はすでに実行中です"));
    }
    let _guard = SyncGuard { state: &state };
    let _ = app.emit("sync-started", ());

    let result = run_sync_inner(app, &state);

    match &result {
        Ok(report) => {
            {
                let conn = lock(&state.db);
                let _ = db::set_setting(&conn, "last_sync_error", "");
            }
            let _ = app.emit("sync-finished", report.clone());
        }
        Err(error) => {
            let message = error.to_string();
            {
                let conn = lock(&state.db);
                let _ = db::set_setting(&conn, "last_sync_error", &message);
                let _ = db::set_setting(&conn, "last_sync_error_at", &crate::now_ts().to_string());
            }
            let _ = app.emit("sync-failed", message);
        }
    }
    let _ = app.emit("state-changed", ());
    result
}

struct SyncGuard<'a> {
    state: &'a AppState,
}

impl Drop for SyncGuard<'_> {
    fn drop(&mut self) {
        self.state.syncing.store(false, Ordering::SeqCst);
    }
}

/// Runs the network-bound part of a sync on a dedicated connection. Holding
/// the shared connection's mutex across GitHub requests stalls every command
/// and freezes the window for the whole sync, so this connection works
/// alongside the UI's one thanks to SQLite WAL mode (see `backfill_history`).
fn sync_into_database(
    state: &AppState,
    api: &dyn GitHubApi,
    account: &str,
    now: i64,
) -> AppResult<SyncReport> {
    let conn = db::open(&state.data_dir.join("commit-village.db"))?;
    let opts = SyncOptions::from_settings(&Settings::load(&conn)?);
    let report = sync::sync_account(&conn, api, account, &opts, now)?;
    game::tick_production(&conn, account, now)?;
    db::set_setting(&conn, "last_sync_error", "")?;
    Ok(report)
}

fn run_sync_inner(app: &AppHandle, state: &AppState) -> AppResult<SyncReport> {
    let account = {
        let conn = lock(&state.db);
        if is_demo(&conn)? {
            return Err(AppError::msg(
                "デモモードでは同期できません。トークンを設定すると実際のリポジトリを同期します。",
            ));
        }
        active_account(&conn)?
            .ok_or_else(|| AppError::msg("GitHubアカウントが設定されていません"))?
    };
    let token = secrets::load(&account)?
        .ok_or_else(|| AppError::msg("トークンが保存されていません。設定からやり直してください"))?;
    let api = GitHubHttp::new(token)?;

    let now = crate::now_ts();
    let report = sync_into_database(state, &api, &account, now)?;
    if let Some(rate) = api.rate_limit() {
        *lock(&state.rate) = Some(rate);
    }
    let _ = app.emit("sync-progress", report.summary());
    Ok(report)
}

#[tauri::command]
pub async fn sync_now(app: AppHandle) -> AppResult<SyncReport> {
    blocking(app, |app| run_sync(&app)).await
}

#[tauri::command(async)]
pub fn story_list(app: AppHandle) -> AppResult<Vec<crate::stories::StoryView>> {
    let state = app.state::<AppState>();
    let conn = lock(&state.db);
    let Some(account) = active_account(&conn)? else {
        return Ok(Vec::new());
    };
    crate::stories::list(&conn, &account, 20)
}

#[tauri::command(async)]
pub fn expedition_state(app: AppHandle) -> AppResult<crate::expeditions::ExpeditionView> {
    let state = app.state::<AppState>();
    let conn = lock(&state.db);
    if is_demo(&conn)? {
        return Ok(crate::expeditions::empty_view());
    }
    let Some(account) = active_account(&conn)? else {
        return Ok(crate::expeditions::empty_view());
    };
    crate::expeditions::state(&conn, &account, crate::now_ts())
}

#[tauri::command(async)]
pub fn expedition_start(
    app: AppHandle,
    party: Vec<i64>,
    destination: String,
    policy: String,
    gear: Vec<String>,
) -> AppResult<()> {
    let state = app.state::<AppState>();
    let conn = lock(&state.db);
    if is_demo(&conn)? {
        return Err(AppError::msg("デモモードでは遠征できません"));
    }
    let Some(account) = active_account(&conn)? else {
        return Err(AppError::msg("先に GitHub と接続してください"));
    };
    crate::expeditions::start(
        &conn,
        &account,
        &party,
        &destination,
        &policy,
        &gear,
        crate::now_ts(),
    )
}

#[tauri::command(async)]
pub fn expedition_buy_gear(app: AppHandle, item: String) -> AppResult<()> {
    let state = app.state::<AppState>();
    let conn = lock(&state.db);
    if is_demo(&conn)? {
        return Err(AppError::msg("デモモードでは装備を買えません"));
    }
    let Some(account) = active_account(&conn)? else {
        return Err(AppError::msg("先に GitHub と接続してください"));
    };
    crate::expeditions::buy_gear(&conn, &account, &item)
}

#[tauri::command(async)]
pub fn public_settings(app: AppHandle) -> AppResult<PublicSettings> {
    let state = app.state::<AppState>();
    let conn = lock(&state.db);
    Ok(views::public_settings(&Settings::load(&conn)?))
}

#[tauri::command(async)]
pub fn active_account_view(app: AppHandle) -> AppResult<Option<AccountView>> {
    let state = app.state::<AppState>();
    let conn = lock(&state.db);
    let Some(login) = active_account(&conn)? else {
        return Ok(None);
    };
    Ok(conn
        .query_row(
            "SELECT login, name, avatar_url FROM accounts WHERE login = ?1",
            params![login],
            |row| {
                Ok(AccountView {
                    login: row.get(0)?,
                    name: row.get(1)?,
                    avatar_url: row.get(2)?,
                })
            },
        )
        .optional()?)
}

/// Shows the main window once the first paint is ready. The window starts
/// hidden so Windows never flashes an empty white strip at login.
#[tauri::command(async)]
pub fn show_window(app: AppHandle) -> AppResult<()> {
    let window = main_window(&app)?;
    position_window(&app)?;
    window.show()?;
    Ok(())
}

/// Checks and saves the bottom anchor. Called from the setup path so the first
/// paint already sits on the taskbar edge instead of a default screen corner.
pub fn position_window(app: &AppHandle) -> AppResult<()> {
    let state = app.state::<AppState>();
    let (strip, width, panel_open, saved) = {
        let conn = lock(&state.db);
        let settings = Settings::load(&conn)?;
        let saved = match (
            settings.raw("window_x").parse::<i32>(),
            settings.raw("window_y").parse::<i32>(),
        ) {
            (Ok(x), Ok(y)) => Some((x, y)),
            _ => None,
        };
        (
            panel::clamp_strip_height(settings.i64("window_height") as f64),
            panel::clamp_strip_width(settings.i64("window_width") as f64),
            state.panel_open.load(Ordering::SeqCst),
            saved,
        )
    };
    let window = main_window(app)?;
    let height = if panel_open {
        panel::PANEL_HEIGHT.max(strip + 240.0)
    } else {
        strip
    };
    // A panel may already be open (for example when the first-run onboarding
    // opened it before the window was shown). Sizing back to the bare strip
    // here would push the panel off-screen, so match the current state.
    if let Some((x, y)) = saved {
        panel::place_at(&window, x, y, height, width)?;
    } else if panel_open {
        panel::open_panel(&window, strip, width)?;
    } else {
        panel::place_bottom(&window, strip, width)?;
    }
    Ok(())
}

/// Runs the periodic sync without blocking the UI thread. The first sync after
/// launch happens quickly; failures back off for five minutes instead of
/// hammering the API every thirty seconds.
pub fn spawn_scheduler(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(5));
        loop {
            if let Err(error) = scheduler_tick(&app) {
                eprintln!("同期スケジューラ: {error}");
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
    });
}

/// Runs a backup immediately, even when today's file already exists. The UI
/// uses this for the "今すぐバックアップ" button.
#[tauri::command(async)]
pub fn backup_now(app: AppHandle) -> AppResult<Option<String>> {
    let state = app.state::<AppState>();
    let conn = lock(&state.db);
    let path = crate::backup::run(&conn, &state.data_dir, crate::now_ts(), true)?;
    Ok(path.map(|path| path.to_string_lossy().into_owned()))
}

fn scheduler_tick(app: &AppHandle) -> AppResult<()> {
    let state = app.state::<AppState>();
    // Local agent events are cheap to read, so they are applied on every tick
    // even while a network sync is in flight.
    {
        let data_dir = state.data_dir.clone();
        let conn = lock(&state.db);
        let now = crate::now_ts();
        // Daily backup; returns immediately when today's file already exists.
        let _ = crate::backup::run(&conn, &data_dir, now, false);
        if let Ok(Some(account)) = active_account(&conn) {
            let applied = crate::agent_events::poll(&conn, &account, &data_dir, now)?;
            let expired = crate::agent_events::expire(&conn, &account, now)?;
            // Occasional visitors are entirely local: a spawn or an expiry only
            // matters to the window, so it goes through the same notification
            // path as real activity.
            let event_changed = crate::events::tick(&conn, &account, now)?;
            // Local Git polling is read-only and returns immediately when no
            // repository is registered.
            let settings = Settings::load(&conn)?;
            let awarded = crate::local_git::poll(&conn, &account, now, &settings)?;
            if applied > 0 || expired > 0 || awarded > 0 || event_changed {
                drop(conn);
                notify(app);
                notify_pending(app, &state);
            }
        }
    }
    if state.syncing.load(Ordering::SeqCst) {
        return Ok(());
    }
    let (demo_mode, account, interval, last_sync, last_error_at) = {
        let conn = lock(&state.db);
        let settings = Settings::load(&conn)?;
        (
            settings.bool("demo_mode"),
            active_account(&conn)?,
            settings.i64("sync_interval_minutes").clamp(1, 1440),
            settings.i64("last_sync_at"),
            settings.i64("last_sync_error_at"),
        )
    };
    let Some(account) = account else {
        return Ok(());
    };
    if demo_mode || !secrets::exists(&account) {
        return Ok(());
    }
    let now = crate::now_ts();
    if last_sync > 0 && now - last_sync < interval * 60 {
        return Ok(());
    }
    if last_sync == 0 && last_error_at > 0 && now - last_error_at < 300 {
        return Ok(());
    }
    let _ = run_sync(app);
    notify_pending(app, &state);
    Ok(())
}

/// Daily history for the growth chart and the timelapse preview.
#[tauri::command]
pub async fn public_snapshot(app: AppHandle) -> AppResult<crate::public_view::PublicSnapshot> {
    blocking(app, move |app| {
        let state = app.state::<AppState>();
        let (demo_mode, account) = {
            let conn = lock(&state.db);
            (is_demo(&conn)?, active_account(&conn)?)
        };
        let account = account.unwrap_or_else(|| "demo".to_string());
        if demo_mode {
            ensure_demo_connection(&state)?;
            let guard = lock(&state.demo);
            let conn = guard.as_ref().expect("demo connection");
            crate::public_view::build(conn, "demo", crate::now_ts())
        } else {
            let conn = lock(&state.db);
            crate::public_view::build(&conn, &account, crate::now_ts())
        }
    })
    .await
}

#[tauri::command]
pub async fn save_public_snapshot(app: AppHandle) -> AppResult<String> {
    blocking(app, move |app| {
        let snapshot = {
            let state = app.state::<AppState>();
            let (demo_mode, account) = {
                let conn = lock(&state.db);
                (is_demo(&conn)?, active_account(&conn)?)
            };
            if demo_mode {
                ensure_demo_connection(&state)?;
                let guard = lock(&state.demo);
                let conn = guard.as_ref().expect("demo connection");
                crate::public_view::build(conn, "demo", crate::now_ts())?
            } else {
                let account = account.unwrap_or_else(|| "demo".to_string());
                crate::public_view::build(&lock(&state.db), &account, crate::now_ts())?
            }
        };
        let json = serde_json::to_string_pretty(&snapshot).map_err(|error| {
            crate::error::AppError::msg(format!("スナップショットを作成できませんでした: {error}"))
        })?;
        for dir in image_dirs() {
            if std::fs::create_dir_all(&dir).is_err() {
                continue;
            }
            let path = dir.join("village-public.json");
            if std::fs::write(&path, &json).is_ok() {
                return Ok(path.display().to_string());
            }
        }
        Err(crate::error::AppError::msg(
            "スナップショットを保存できませんでした",
        ))
    })
    .await
}

#[tauri::command]
pub async fn growth_history(
    app: AppHandle,
    days: Option<u32>,
) -> AppResult<Vec<views::SnapshotView>> {
    blocking(app, move |app| {
        let state = app.state::<AppState>();
        let days = days.unwrap_or(90).clamp(1, 365);
        let (demo_mode, account) = {
            let conn = lock(&state.db);
            (is_demo(&conn)?, active_account(&conn)?)
        };
        if demo_mode {
            ensure_demo_connection(&state)?;
            let guard = lock(&state.demo);
            let conn = guard.as_ref().expect("demo connection");
            return views::growth_history(conn, "demo", days);
        }
        match account {
            Some(account) => views::growth_history(&lock(&state.db), &account, days),
            None => Ok(Vec::new()),
        }
    })
    .await
}

fn b64_value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Minimal standard base64 decoder (no padding requirements, no line breaks).
fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let payload = input.rsplit(',').next()?.trim();
    let mut out = Vec::with_capacity(payload.len() / 4 * 3);
    let mut buffer = 0u32;
    let mut bits = 0u32;
    let mut padding = 0usize;
    for byte in payload.bytes() {
        if byte == b'=' {
            padding += 1;
            continue;
        }
        let value = b64_value(byte)? as u32;
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    if padding > 2 || bits >= 6 {
        return None;
    }
    Some(out)
}

/// Pictures first (easy to find), then the app data folder: Windows Defender's
/// controlled folder access can reject writes to Pictures for unsigned apps.
fn image_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    // Lets tests and packaged builds redirect exports somewhere writable.
    if let Some(dir) = std::env::var_os("COMMIT_VILLAGE_IMAGE_DIR") {
        dirs.push(std::path::PathBuf::from(dir));
    }
    if let Some(home) = std::env::var_os("USERPROFILE") {
        dirs.push(
            std::path::PathBuf::from(home)
                .join("Pictures")
                .join("commit-village"),
        );
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        dirs.push(
            std::path::PathBuf::from(appdata)
                .join("commit-village")
                .join("images"),
        );
    }
    dirs.push(std::env::temp_dir().join("commit-village"));
    dirs
}

fn save_image(data_base64: &str) -> AppResult<String> {
    let bytes = decode_base64(data_base64).ok_or_else(|| AppError::msg("画像データが不正です"))?;
    let name = format!(
        "commit-village-{}.png",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    );
    let mut last_error = None;
    for dir in image_dirs() {
        let path = dir.join(&name);
        if let Err(error) = std::fs::create_dir_all(&dir) {
            last_error = Some(format!("{}: {error}", dir.display()));
            continue;
        }
        match std::fs::write(&path, &bytes) {
            Ok(()) => return Ok(path.display().to_string()),
            Err(error) => last_error = Some(format!("{}: {error}", path.display())),
        }
    }
    Err(AppError::msg(format!(
        "画像を保存できません: {}",
        last_error.unwrap_or_else(|| "保存先がありません".into())
    )))
}

/// Saves a PNG captured from the canvas and returns the written path.
#[tauri::command]
pub async fn save_village_image(app: AppHandle, data_base64: String) -> AppResult<String> {
    blocking(app, move |_app| save_image(&data_base64)).await
}

/// Scans the configured folder (default: the user profile) for Git checkouts
/// whose origin is a GitHub repository of the active account.
#[tauri::command]
pub async fn scan_local_repositories(app: AppHandle) -> AppResult<Vec<views::LocalRepoView>> {
    blocking(app, |app| {
        let state = app.state::<AppState>();
        let conn = lock(&state.db);
        let account =
            active_account(&conn)?.ok_or_else(|| AppError::msg("アカウントがありません"))?;
        let configured = db::get_setting(&conn, "local_scan_root")?;
        let root = configured
            .filter(|value| !value.trim().is_empty())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(crate::localscan::default_root);
        let found = crate::localscan::scan(&root, 3);
        let matches = crate::localscan::matched(&conn, &account, &found)?;
        Ok(found
            .into_iter()
            .zip(matches)
            .map(|(repo, (repository_id, selected))| views::LocalRepoView {
                path: repo.path,
                full_name: repo.full_name,
                remote: repo.remote,
                repository_id,
                selected,
            })
            .collect())
    })
    .await
}

/// Opens an http(s) link in the user's browser.
#[tauri::command(async)]
pub fn open_external(url: String) -> AppResult<()> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err(AppError::msg("外部リンクは http(s) の URL だけ開けます"));
    }
    #[cfg(windows)]
    std::process::Command::new("cmd")
        .args(["/C", "start", "", trimmed])
        .spawn()?;
    #[cfg(not(windows))]
    std::process::Command::new("xdg-open")
        .arg(trimmed)
        .spawn()?;
    Ok(())
}

/// Writes every fetched commit to a CSV file and returns its path.
#[tauri::command]
pub async fn export_commits_csv(app: AppHandle) -> AppResult<String> {
    blocking(app, |app| {
        let state = app.state::<AppState>();
        let conn = lock(&state.db);
        let mut dirs: Vec<std::path::PathBuf> = Vec::new();
        if let Some(dir) = std::env::var_os("COMMIT_VILLAGE_EXPORT_DIR") {
            dirs.push(std::path::PathBuf::from(dir));
        }
        if let Some(home) = std::env::var_os("USERPROFILE") {
            dirs.push(
                std::path::PathBuf::from(home)
                    .join("Documents")
                    .join("Commit Village")
                    .join("exports"),
            );
        }
        dirs.push(state.data_dir.join("exports"));
        let mut last_error = None;
        for dir in dirs {
            match crate::export::write(&conn, &dir, crate::now_ts()) {
                Ok(path) => return Ok(path.to_string_lossy().into_owned()),
                Err(error) => last_error = Some(error),
            }
        }
        Err(last_error.unwrap_or_else(|| crate::error::AppError::msg("書き出し先が見つかりません")))
    })
    .await
}

#[cfg(test)]
mod kind_tests {
    use super::*;
    use crate::db;

    #[test]
    fn manual_override_can_be_set_and_cleared() {
        let conn = db::open_memory().expect("memory db");
        apply_building_kind(&conn, 7, Some("workshop")).expect("set");
        let kind: String = conn
            .query_row(
                "SELECT kind FROM building_kinds WHERE repository_id = 7",
                [],
                |row| row.get(0),
            )
            .expect("row");
        assert_eq!(kind, "workshop");

        apply_building_kind(&conn, 7, None).expect("clear");
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM building_kinds WHERE repository_id = 7",
                [],
                |row| row.get(0),
            )
            .expect("count");
        assert_eq!(count, 0);
    }

    #[test]
    fn unknown_kind_is_rejected() {
        let conn = db::open_memory().expect("memory db");
        assert!(apply_building_kind(&conn, 7, Some("castle")).is_err());
    }
}

#[cfg(test)]
mod history_tests {

    #[test]
    fn agent_status_and_name_are_validated() {
        assert!(valid_agent_status("working"));
        assert!(valid_agent_status("idle"));
        assert!(valid_agent_status("resting"));
        assert!(!valid_agent_status("unknown"));
        assert_eq!(clean_agent_name("  Claude  ").unwrap(), "Claude");
        assert!(clean_agent_name("   ").is_err());
        assert!(clean_agent_name(&"a".repeat(25)).is_err());
    }
    use super::*;
    use crate::db;

    #[test]
    fn snapshots_keep_one_row_per_day() {
        let conn = db::open_memory().expect("memory db");
        crate::db::ensure_account(&conn, "octo", None, None).expect("account");
        views::capture_snapshot(&conn, "octo", 1_700_000_000).expect("first");
        views::capture_snapshot(&conn, "octo", 1_700_000_500).expect("same day");
        views::capture_snapshot(&conn, "octo", 1_700_090_000).expect("next day");
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM snapshots", [], |row| row.get(0))
            .expect("count");
        assert_eq!(count, 2);
        let rows = views::growth_history(&conn, "octo", 30).expect("history");
        assert_eq!(rows.len(), 2);
        assert!(rows[0].captured_at <= rows[1].captured_at);
    }

    #[test]
    fn scenery_settings_are_validated_and_saved() {
        let conn = db::open_memory().expect("memory db");
        apply_scenery(&conn, "night", "winter", "snow").expect("valid scenery");
        let settings = Settings::load(&conn).expect("settings");
        assert_eq!(settings.raw("time_of_day"), "night");
        assert_eq!(settings.raw("season"), "winter");
        assert_eq!(settings.raw("weather"), "snow");
        assert!(apply_scenery(&conn, "noon", "winter", "snow").is_err());
        assert!(apply_scenery(&conn, "auto", "monsoon", "snow").is_err());
        assert!(apply_scenery(&conn, "auto", "auto", "typhoon").is_err());
        apply_scenery(&conn, "auto", "auto", "auto").expect("reset");
    }

    #[test]
    fn base64_decoder_handles_png_payloads() {
        assert_eq!(decode_base64("aGVsbG8=").expect("decode"), b"hello");
        assert_eq!(
            decode_base64("data:image/png;base64,aGVsbG8=").expect("data url"),
            b"hello"
        );
        assert!(decode_base64("***").is_none());
        assert!(decode_base64("a").is_none());
    }
}

#[cfg(test)]
mod placement_tests {
    use super::*;

    #[test]
    fn placements_are_clamped_and_reset() -> AppResult<()> {
        let conn = crate::db::open_memory()?;
        apply_placement(&conn, "building", "2", 0.4)?;
        apply_placement(&conn, "building", "2", 0.7)?;
        let x: f64 = conn.query_row(
            "SELECT x FROM placements WHERE kind = 'building' AND ref_id = '2'",
            [],
            |row| row.get(0),
        )?;
        assert_eq!(x, 0.7);
        assert!(apply_placement(&conn, "building", "2", 1.5).is_err());
        assert!(apply_placement(&conn, "tree", "2", 0.5).is_err());
        assert!(apply_placement(&conn, "decoration", "lamp", 0.0).is_ok());

        clear_placements(&conn)?;
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM placements", [], |row| row.get(0))?;
        assert_eq!(count, 0);
        Ok(())
    }
}

/// Claims an active village event. The reward is paid exactly once; a repeat
/// call reports `already` without paying again.
#[tauri::command(async)]
pub fn claim_event(app: AppHandle, id: i64) -> AppResult<crate::events::ClaimResult> {
    let state = app.state::<AppState>();
    let account = {
        let conn = lock(&state.db);
        active_account(&conn)?.ok_or_else(|| AppError::msg("アカウントが設定されていません"))?
    };
    let result = {
        let conn = lock(&state.db);
        crate::events::claim(&conn, &account, id, crate::now_ts())?
    };
    notify(&app);
    Ok(result)
}

#[cfg(test)]
mod villager_command_tests {
    use super::*;
    use crate::db;

    #[test]
    fn retiring_keeps_the_villager_and_its_history() {
        let conn = db::open_memory().expect("memory db");
        db::ensure_account(&conn, "octo", None, None).expect("account");
        apply_add_agent(&conn, "octo", "Claude", "idle", None, "scholar").expect("add");
        let id: i64 = conn
            .query_row("SELECT id FROM villager_agents", [], |row| row.get(0))
            .expect("id");
        apply_retire_agent(&conn, "octo", id).expect("retire");
        let agents = views::agents(&conn, "octo").expect("agents");
        assert_eq!(agents.len(), 1);
        assert!(agents[0].retired_at > 0);
        assert_eq!(agents[0].job, "scholar");
        assert!(agents[0].career.iter().any(|entry| entry.kind == "retired"));

        apply_set_agent_job(&conn, "octo", id, "explorer").expect("job");
        let agents = views::agents(&conn, "octo").expect("agents");
        assert_eq!(agents[0].job, "explorer");
        assert!(agents[0].career.iter().any(|entry| entry.kind == "job"));

        crate::villagers::unretire(&conn, "octo", id, 10).expect("return");
        let agents = views::agents(&conn, "octo").expect("agents");
        assert_eq!(agents[0].retired_at, 0);
        assert!(agents[0]
            .career
            .iter()
            .any(|entry| entry.kind == "returned"));
    }

    #[test]
    fn unknown_jobs_are_rejected() {
        let conn = db::open_memory().expect("memory db");
        db::ensure_account(&conn, "octo", None, None).expect("account");
        assert!(apply_add_agent(&conn, "octo", "Claude", "idle", None, "wizard").is_err());
    }
}

#[cfg(test)]
mod freeze_tests {
    use super::*;
    use crate::github::*;
    use std::sync::mpsc;
    use std::sync::Arc;
    use std::time::Duration;

    /// An API whose first `repo` call parks until the test releases it, so the
    /// test can inspect the shared connection while a sync is mid-network.
    struct BlockingApi {
        repo: GithubRepo,
        entered: mpsc::Sender<()>,
        release: Mutex<mpsc::Receiver<()>>,
    }

    impl GitHubApi for BlockingApi {
        fn viewer(&self) -> AppResult<GithubUser> {
            Ok(GithubUser {
                login: "octocat".into(),
                name: None,
                avatar_url: None,
            })
        }

        fn list_repos(&self) -> AppResult<Vec<GithubRepo>> {
            Ok(vec![self.repo.clone()])
        }

        fn repo(&self, _owner: &str, _name: &str) -> AppResult<GithubRepo> {
            let _ = self.entered.send(());
            let _ = self
                .release
                .lock()
                .expect("release lock")
                .recv_timeout(Duration::from_secs(10));
            Ok(self.repo.clone())
        }

        fn branches(&self, _owner: &str, _name: &str) -> AppResult<Vec<GithubBranch>> {
            Ok(Vec::new())
        }

        fn commits(
            &self,
            _owner: &str,
            _name: &str,
            _sha: &str,
            _since: i64,
            _max_pages: usize,
        ) -> AppResult<Vec<GithubCommit>> {
            Ok(Vec::new())
        }

        fn pull_commits(
            &self,
            _owner: &str,
            _name: &str,
            _number: i64,
        ) -> AppResult<Vec<GithubCommit>> {
            Ok(Vec::new())
        }

        fn closed_pulls(&self, _owner: &str, _name: &str, _since: i64) -> AppResult<Vec<GithubPull>> {
            Ok(Vec::new())
        }

        fn closed_issues(
            &self,
            _owner: &str,
            _name: &str,
            _since: i64,
        ) -> AppResult<Vec<GithubIssue>> {
            Ok(Vec::new())
        }

        fn releases(&self, _owner: &str, _name: &str) -> AppResult<Vec<GithubRelease>> {
            Ok(Vec::new())
        }
    }

    #[test]
    fn sync_does_not_hold_the_shared_database_lock_while_network_is_pending() {
        // The OS temp directory may be locked down on Windows; keep the test
        // database under the build directory instead.
        let temp_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        let dir = tempfile::tempdir_in(temp_root).expect("temp dir");
        let conn = db::open(&dir.path().join("commit-village.db")).expect("db");
        db::ensure_account(&conn, "octocat", None, None).expect("account");
        let repo = GithubRepo {
            id: 1,
            name: "village".into(),
            full_name: "octocat/village".into(),
            owner: GithubOwner {
                login: "octocat".into(),
            },
            private: false,
            language: Some("Go".into()),
            default_branch: Some("main".into()),
            html_url: Some("https://github.com/octocat/village".into()),
            pushed_at: Some("2024-01-01T00:00:00Z".into()),
        };
        sync::upsert_repositories(
            &conn,
            "octocat",
            std::slice::from_ref(&repo),
            1_700_000_000,
        )
        .expect("repos");
        conn.execute("UPDATE repositories SET selected = 1", [])
            .expect("select");
        let state = Arc::new(AppState::new(conn, dir.path().to_path_buf()));

        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let api = BlockingApi {
            repo,
            entered: entered_tx,
            release: Mutex::new(release_rx),
        };
        let sync_state = Arc::clone(&state);
        let sync_thread =
            std::thread::spawn(move || sync_into_database(&sync_state, &api, "octocat", 1_700_000_000));
        entered_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("sync should reach the network step");

        let probe_state = Arc::clone(&state);
        let (probe_tx, probe_rx) = mpsc::channel();
        let probe_thread = std::thread::spawn(move || {
            let conn = lock(&probe_state.db);
            let value: i64 = conn
                .query_row("SELECT 1", [], |row| row.get(0))
                .expect("query");
            drop(conn);
            let _ = probe_tx.send(value);
        });
        let locked_while_pending = probe_rx.recv_timeout(Duration::from_secs(2)).is_ok();
        let _ = release_tx.send(());
        let result = sync_thread.join().expect("sync thread");
        probe_thread.join().expect("probe thread");

        assert!(
            locked_while_pending,
            "the shared database lock must stay free while GitHub requests are in flight"
        );
        result.expect("sync should succeed");
    }

    #[test]
    fn toggle_values_accept_booleans_and_strings() {
        assert!(json_bool(&Value::Bool(true), "bad").unwrap());
        assert!(!json_bool(&Value::Bool(false), "bad").unwrap());
        assert!(json_bool(&Value::String("true".into()), "bad").unwrap());
        assert!(!json_bool(&Value::String("false".into()), "bad").unwrap());
        assert_eq!(
            json_bool(&Value::String("yes".into()), "bad").unwrap_err().to_string(),
            "bad"
        );
    }
}
