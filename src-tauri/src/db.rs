use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension};

use crate::error::AppResult;

/// Current schema version. Bump when `SCHEMA_V1` changes.
const SCHEMA_V12: &str = "
CREATE TABLE IF NOT EXISTS rare_villagers (
    account_id   TEXT NOT NULL,
    villager_id  TEXT NOT NULL,
    unlocked_at  INTEGER NOT NULL,
    source       TEXT NOT NULL,
    PRIMARY KEY (account_id, villager_id)
);
";

const SCHEMA_V13: &str = r#"
ALTER TABLE villager_agents ADD COLUMN activity REAL NOT NULL DEFAULT 0;
ALTER TABLE villager_agents ADD COLUMN last_event_at INTEGER NOT NULL DEFAULT 0;
"#;

const SCHEMA_V14: &str = r#"
CREATE TABLE IF NOT EXISTS quest_claims (
    account_id  TEXT NOT NULL,
    quest_id    TEXT NOT NULL,
    period_key  TEXT NOT NULL,
    claimed_at  INTEGER NOT NULL,
    reward      INTEGER NOT NULL,
    PRIMARY KEY (account_id, quest_id, period_key)
);
"#;

const SCHEMA_V15: &str = r#"
CREATE TABLE IF NOT EXISTS village_land (
    account_id  TEXT PRIMARY KEY,
    plots       INTEGER NOT NULL DEFAULT 0,
    updated_at  INTEGER NOT NULL DEFAULT 0
);
"#;

const SCHEMA_V16: &str = r#"
CREATE TABLE IF NOT EXISTS building_evolution (
    repository_id  INTEGER NOT NULL,
    tier           INTEGER NOT NULL,
    branch         TEXT NOT NULL,
    bonus_percent  INTEGER NOT NULL,
    chosen_at      INTEGER NOT NULL,
    PRIMARY KEY (repository_id, tier)
);
"#;

const SCHEMA_V17: &str = r#"
CREATE TABLE IF NOT EXISTS seasonal_collectibles (
    account_id   TEXT NOT NULL,
    day          TEXT NOT NULL,
    season       TEXT NOT NULL,
    item_id      TEXT NOT NULL,
    gold         INTEGER NOT NULL,
    collected_at INTEGER NOT NULL,
    PRIMARY KEY (account_id, day)
);
"#;

const SCHEMA_V19: &str = r#"
ALTER TABLE commits ADD COLUMN pr_number INTEGER;
"#;

const SCHEMA_V18: &str = r#"
CREATE TABLE IF NOT EXISTS local_repos (
    id               INTEGER PRIMARY KEY,
    path             TEXT NOT NULL UNIQUE,
    repository_id    INTEGER,
    enabled          INTEGER NOT NULL DEFAULT 1,
    last_sha         TEXT,
    last_checked_at  INTEGER NOT NULL DEFAULT 0,
    last_error       TEXT
);
"#;

pub const SCHEMA_V20: &str = r#"
CREATE TABLE IF NOT EXISTS agent_activity (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id TEXT NOT NULL,
    agent_id INTEGER NOT NULL,
    status TEXT NOT NULL,
    at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_agent_activity
    ON agent_activity(account_id, agent_id, at);
"#;

pub const SCHEMA_V21: &str = r#"
-- Optional token usage reported by AI agent adapters. Only counts are stored;
-- prompts, responses and file contents never reach the database.
ALTER TABLE agent_activity ADD COLUMN tokens INTEGER NOT NULL DEFAULT 0;
"#;

pub const SCHEMA_V22: &str = r#"
-- Occasional village events (merchant, chest, traveller, festival). An event
-- row is only ever read by the local account; nothing leaves the device.
CREATE TABLE IF NOT EXISTS village_events (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id  TEXT NOT NULL,
    kind        TEXT NOT NULL,
    spawned_at  INTEGER NOT NULL,
    expires_at  INTEGER NOT NULL,
    resolved_at INTEGER,
    outcome     TEXT,
    reward_gold INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_village_events_account
    ON village_events(account_id, spawned_at DESC);
-- Scheduling state: the spawn counter also seeds the deterministic sequence.
CREATE TABLE IF NOT EXISTS event_state (
    account_id    TEXT PRIMARY KEY,
    spawn_count   INTEGER NOT NULL DEFAULT 0,
    next_spawn_at INTEGER NOT NULL DEFAULT 0
);
"#;

pub const SCHEMA_VERSION: i64 = 28;

/// Independent AI sessions sharing a display name are separate villagers.
/// `instance_key` is empty for events that do not carry a session identity.
pub const SCHEMA_V28: &str = r#"
ALTER TABLE villager_agents ADD COLUMN instance_key TEXT NOT NULL DEFAULT '';
CREATE INDEX IF NOT EXISTS idx_villager_agents_instance
    ON villager_agents(account_id, instance_key);
"#;

pub const SCHEMA_V24: &str = r#"
-- The village chronicle: short stories derived from GitHub activity. Only
-- titles and short details are stored; no issue or PR bodies.
CREATE TABLE IF NOT EXISTS village_stories (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id    TEXT NOT NULL,
    repository_id INTEGER,
    kind          TEXT NOT NULL,
    title         TEXT NOT NULL,
    detail        TEXT,
    count         INTEGER NOT NULL DEFAULT 1,
    first_at      INTEGER NOT NULL,
    last_at       INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_village_stories_account
    ON village_stories(account_id, last_at DESC);
"#;

pub const SCHEMA_V25: &str = r#"
-- Idle roguelike expeditions. A run is planned at start and advanced lazily;
-- the log keeps short lines only and rewards are granted once at settlement.
CREATE TABLE IF NOT EXISTS expeditions (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id      TEXT NOT NULL,
    destination     TEXT NOT NULL,
    policy          TEXT NOT NULL,
    party           TEXT NOT NULL,
    seed            INTEGER NOT NULL,
    started_at      INTEGER NOT NULL,
    ends_at         INTEGER NOT NULL,
    step            INTEGER NOT NULL DEFAULT 0,
    status          TEXT NOT NULL DEFAULT 'running',
    outcome         TEXT,
    reward_gold     INTEGER NOT NULL DEFAULT 0,
    reward_material TEXT,
    reward_qty      INTEGER NOT NULL DEFAULT 0,
    settled_at      INTEGER NOT NULL DEFAULT 0
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_expeditions_running
    ON expeditions(account_id) WHERE status = 'running';
CREATE TABLE IF NOT EXISTS expedition_log (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    expedition_id INTEGER NOT NULL,
    at            INTEGER NOT NULL,
    text          TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_expedition_log_run
    ON expedition_log(expedition_id, id);
CREATE TABLE IF NOT EXISTS expedition_materials (
    account_id TEXT NOT NULL,
    material   TEXT NOT NULL,
    qty        INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, material)
);
CREATE TABLE IF NOT EXISTS expedition_gear (
    account_id TEXT NOT NULL,
    item       TEXT NOT NULL,
    PRIMARY KEY (account_id, item)
);
"#;

pub const SCHEMA_V26: &str = r#"
-- City specialization: one free, changeable policy per village. Stored on the
-- village so two villages can run different styles side by side.
ALTER TABLE villages ADD COLUMN specialization TEXT NOT NULL DEFAULT 'none';
"#;

pub const SCHEMA_V27: &str = r#"
-- Local trade post and visit souvenirs. Both are opt-in, local-only and never
-- touch GitHub data; the ledger only stores counts per day.
CREATE TABLE IF NOT EXISTS trade_ledger (
    account_id TEXT NOT NULL,
    offer_id   TEXT NOT NULL,
    day        TEXT NOT NULL,
    count      INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, offer_id, day)
);

CREATE TABLE IF NOT EXISTS village_visitors (
    account_id  TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    who         TEXT NOT NULL,
    commits     INTEGER NOT NULL,
    at          INTEGER NOT NULL,
    PRIMARY KEY (account_id, fingerprint)
);
"#;

pub const SCHEMA_V23: &str = r#"-- Villager careers. Experience and jobs are cosmetic; retiring keeps the row so
-- the history survives an agent change.
ALTER TABLE villager_agents ADD COLUMN job TEXT NOT NULL DEFAULT 'artisan';
ALTER TABLE villager_agents ADD COLUMN xp INTEGER NOT NULL DEFAULT 0;
ALTER TABLE villager_agents ADD COLUMN level INTEGER NOT NULL DEFAULT 1;
ALTER TABLE villager_agents ADD COLUMN retired_at INTEGER NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS villager_history (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id  TEXT NOT NULL,
    agent_id    INTEGER NOT NULL,
    kind        TEXT NOT NULL,
    detail      TEXT NOT NULL,
    at          INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_villager_history_agent
    ON villager_history(account_id, agent_id, id);
"#;

pub const SCHEMA_V1: &str = r#"
CREATE TABLE IF NOT EXISTS accounts (
    id          TEXT PRIMARY KEY,
    login       TEXT NOT NULL,
    name        TEXT,
    avatar_url  TEXT,
    created_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS repositories (
    id              INTEGER PRIMARY KEY,
    account_id      TEXT NOT NULL,
    owner           TEXT NOT NULL,
    name            TEXT NOT NULL,
    full_name       TEXT NOT NULL,
    language        TEXT,
    private         INTEGER NOT NULL DEFAULT 0,
    default_branch  TEXT NOT NULL DEFAULT 'main',
    html_url        TEXT,
    pushed_at       INTEGER,
    selected        INTEGER NOT NULL DEFAULT 0,
    available       INTEGER NOT NULL DEFAULT 1,
    added_at        INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS commits (
    repository_id   INTEGER NOT NULL,
    sha             TEXT NOT NULL,
    author_login    TEXT,
    author_name     TEXT,
    authored_at     INTEGER NOT NULL,
    message         TEXT,
    parents         INTEGER NOT NULL DEFAULT 1,
    branch          TEXT,
    rewardable      INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (repository_id, sha)
);

CREATE TABLE IF NOT EXISTS activity_events (
    event_key       TEXT PRIMARY KEY,
    repository_id   INTEGER NOT NULL,
    kind            TEXT NOT NULL,
    number          INTEGER,
    title           TEXT,
    occurred_at     INTEGER NOT NULL,
    gold            INTEGER NOT NULL,
    rewarded        INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS reward_ledger (
    event_key       TEXT PRIMARY KEY,
    repository_id   INTEGER NOT NULL,
    kind            TEXT NOT NULL,
    gold            INTEGER NOT NULL,
    created_at      INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS buildings (
    repository_id       INTEGER PRIMARY KEY,
    language            TEXT,
    level               INTEGER NOT NULL DEFAULT 0,
    rewarded_commits    INTEGER NOT NULL DEFAULT 0,
    last_growth_at      INTEGER
);

CREATE TABLE IF NOT EXISTS wallet (
    account_id      TEXT PRIMARY KEY,
    gold            INTEGER NOT NULL DEFAULT 0,
    last_tick_at    INTEGER NOT NULL,
    last_tick_rate  REAL NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS decorations (
    account_id      TEXT NOT NULL,
    decoration_id   TEXT NOT NULL,
    purchased_at    INTEGER NOT NULL,
    PRIMARY KEY (account_id, decoration_id)
);

CREATE TABLE IF NOT EXISTS sync_state (
    repository_id   INTEGER PRIMARY KEY,
    last_synced_at  INTEGER,
    commits_since   INTEGER,
    events_since    INTEGER,
    last_error      TEXT,
    error_at        INTEGER
);

CREATE TABLE IF NOT EXISTS settings (
    key     TEXT PRIMARY KEY,
    value   TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_events_repo_time
    ON activity_events (repository_id, occurred_at);
CREATE INDEX IF NOT EXISTS idx_events_time
    ON activity_events (occurred_at);
CREATE INDEX IF NOT EXISTS idx_commits_time
    ON commits (repository_id, authored_at);
CREATE INDEX IF NOT EXISTS idx_repositories_selected
    ON repositories (selected);
"#;

/// v2 adds achievements. The table only records what was unlocked and when;
/// progress is derived from the existing activity tables, so no history has to
/// be backfilled.
pub const SCHEMA_V2: &str = r#"
CREATE TABLE IF NOT EXISTS achievements (
    account_id      TEXT NOT NULL,
    achievement_id  TEXT NOT NULL,
    unlocked_at     INTEGER NOT NULL,
    PRIMARY KEY (account_id, achievement_id)
);
"#;

/// v3 records an optional manual kind per building. A missing row means
/// "automatic", so the classifier can keep improving without a migration.
pub const SCHEMA_V3: &str = r#"
CREATE TABLE IF NOT EXISTS building_kinds (
    repository_id   INTEGER PRIMARY KEY,
    kind            TEXT NOT NULL
);
"#;

/// v4 remembers which new repositories the user has already been told about,
/// so the "+N new repositories" hint does not nag on every sync.
pub const SCHEMA_V4: &str = r#"
CREATE TABLE IF NOT EXISTS repo_notices (
    repository_id   INTEGER PRIMARY KEY,
    notified_at     INTEGER NOT NULL
);
"#;

pub const SCHEMA_V6: &str = r#"
CREATE TABLE IF NOT EXISTS villager_agents (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id          TEXT NOT NULL,
    name                TEXT NOT NULL,
    status              TEXT NOT NULL DEFAULT 'idle',
    repository_id       INTEGER,
    created_at          INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_villager_agents_account ON villager_agents(account_id, id);
"#;

/// User placement overrides. `x` is a fraction of the whole village
/// length (0 = far left, 1 = far right); the renderer scales it.
pub const SCHEMA_V7: &str = r#"
CREATE TABLE IF NOT EXISTS placements (
    kind        TEXT NOT NULL,
    ref_id      TEXT NOT NULL,
    x           REAL NOT NULL,
    PRIMARY KEY (kind, ref_id)
);
"#;

/// v8 stores per-facility upgrade levels. A missing row means level 0, so the
/// upgrade is a strict gold sink layered on top of decorations.
pub const SCHEMA_V10: &str = r#"
CREATE TABLE IF NOT EXISTS villages (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id  TEXT NOT NULL,
    name        TEXT NOT NULL,
    created_at  INTEGER NOT NULL,
    active      INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS village_repositories (
    village_id     INTEGER NOT NULL,
    repository_id  INTEGER NOT NULL,
    PRIMARY KEY (village_id, repository_id)
);

INSERT INTO villages (account_id, name, created_at, active)
SELECT a.id, 'わが村', 0, 1 FROM accounts a
WHERE NOT EXISTS (SELECT 1 FROM villages v WHERE v.account_id = a.id);

INSERT OR IGNORE INTO village_repositories (village_id, repository_id)
SELECT v.id, r.id FROM villages v JOIN repositories r ON r.account_id = v.account_id;
"#;

pub const SCHEMA_V9: &str = r#"
ALTER TABLE villager_agents ADD COLUMN last_seen_at INTEGER NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS agent_events_applied (
    id          TEXT PRIMARY KEY,
    applied_at  INTEGER NOT NULL
);
"#;

pub const SCHEMA_V8: &str = r#"
CREATE TABLE IF NOT EXISTS facility_upgrades (
    account_id      TEXT NOT NULL,
    facility_id     TEXT NOT NULL,
    level           INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, facility_id)
);
"#;

pub const SCHEMA_V5: &str = r#"
CREATE TABLE IF NOT EXISTS snapshots (
    account_id          TEXT NOT NULL,
    day                 TEXT NOT NULL,
    captured_at         INTEGER NOT NULL,
    commits_seen        INTEGER NOT NULL,
    commits_rewarded    INTEGER NOT NULL,
    gold                INTEGER NOT NULL,
    buildings           INTEGER NOT NULL,
    levels              TEXT NOT NULL,
    PRIMARY KEY (account_id, day)
);
"#;
/// Default settings. Rewards and timings are deliberately data, not constants,
/// so they can be tuned without a schema migration.
/// v11 stores the progress of an explicit backfill run (30/90/365 days).
pub const SCHEMA_V11: &str = r#"
CREATE TABLE IF NOT EXISTS backfill_runs (
    account_id  TEXT PRIMARY KEY,
    status      TEXT NOT NULL,
    total       INTEGER NOT NULL DEFAULT 0,
    done        INTEGER NOT NULL DEFAULT 0,
    commits     INTEGER NOT NULL DEFAULT 0,
    rewarded    INTEGER NOT NULL DEFAULT 0,
    gold        INTEGER NOT NULL DEFAULT 0,
    days        INTEGER NOT NULL DEFAULT 90,
    started_at  INTEGER NOT NULL,
    finished_at INTEGER,
    message     TEXT
);
"#;

pub const DEFAULT_SETTINGS: &[(&str, &str)] = &[
    ("sync_interval_minutes", "10"),
    ("include_branches", "true"),
    ("max_branches", "20"),
    ("max_repos_per_run", "25"),
    ("max_pr_commits", "10"),
    ("initial_days", "365"),
    ("backfill_days", "90"),
    ("click_through", "false"),
    ("always_on_top", "false"),
    ("animations", "true"),
    ("low_power", "false"),
    ("mask_private", "true"),
    ("demo_mode", "false"),
    ("onboarding_done", "false"),
    ("sound", "false"),
    ("token_effects", "true"),
    ("chatter", "true"),
    ("events_enabled", "true"),
    ("production_enabled", "true"),
    ("reward_commit", "10"),
    ("reward_pr_merge", "50"),
    ("reward_issue_closed", "30"),
    ("reward_release", "200"),
    ("window_height", "220"),
    ("window_width", "1200"),
    ("window_x", ""),
    ("window_y", ""),
    ("appreciation", "true"),
    ("start_hidden", "false"),
    ("last_sync_at", ""),
    ("active_account", ""),
];

pub fn open(path: &Path) -> AppResult<Connection> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let conn = Connection::open(path)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
    migrate(&conn)?;
    Ok(conn)
}

pub fn open_memory() -> AppResult<Connection> {
    let conn = Connection::open_in_memory()?;
    migrate(&conn)?;
    Ok(conn)
}

pub fn migrate(conn: &Connection) -> AppResult<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version < 1 {
        conn.execute_batch(SCHEMA_V1)?;
    }
    if version < 2 {
        conn.execute_batch(SCHEMA_V2)?;
    }
    if version < 3 {
        conn.execute_batch(SCHEMA_V3)?;
    }
    if version < 4 {
        conn.execute_batch(SCHEMA_V4)?;
    }
    if version < 5 {
        conn.execute_batch(SCHEMA_V5)?;
    }
    if version < 6 {
        conn.execute_batch(SCHEMA_V6)?;
    }
    if version < 7 {
        conn.execute_batch(SCHEMA_V7)?;
    }
    if version < 8 {
        conn.execute_batch(SCHEMA_V8)?;
    }
    if version < 9 {
        conn.execute_batch(SCHEMA_V9)?;
    }
    if version < 10 {
        conn.execute_batch(SCHEMA_V10)?;
    }
    if version < 11 {
        conn.execute_batch(SCHEMA_V11)?;
    }
    if version < 12 {
        conn.execute_batch(SCHEMA_V12)?;
    }
    if version < 13 {
        conn.execute_batch(SCHEMA_V13)?;
    }
    if version < 14 {
        conn.execute_batch(SCHEMA_V14)?;
    }
    if version < 15 {
        conn.execute_batch(SCHEMA_V15)?;
    }

    if version < 16 {
        conn.execute_batch(SCHEMA_V16)?;
    }

    if version < 17 {
        conn.execute_batch(SCHEMA_V17)?;
    }
    if version < 18 {
        conn.execute_batch(SCHEMA_V18)?;
    }
    if version < 19 {
        conn.execute_batch(SCHEMA_V19)?;
        crate::prs::backfill(conn)?;
    }
    if version < 20 {
        conn.execute_batch(SCHEMA_V20)?;
    }
    if version < 21 {
        conn.execute_batch(SCHEMA_V21)?;
    }
    if version < 22 {
        conn.execute_batch(SCHEMA_V22)?;
    }
    if version < 23 {
        conn.execute_batch(SCHEMA_V23)?;
    }
    if version < 24 {
        conn.execute_batch(SCHEMA_V24)?;
    }
    if version < 25 {
        conn.execute_batch(SCHEMA_V25)?;
    }
    if version < 26 {
        conn.execute_batch(SCHEMA_V26)?;
    }
    if version < 27 {
        conn.execute_batch(SCHEMA_V27)?;
    }
    if version < 28 {
        conn.execute_batch(SCHEMA_V28)?;
    }
    conn.execute_batch(&format!("PRAGMA user_version={SCHEMA_VERSION};"))?;
    for (key, value) in DEFAULT_SETTINGS {
        conn.execute(
            "INSERT OR IGNORE INTO settings (key, value) VALUES (?1, ?2)",
            params![key, value],
        )?;
    }
    Ok(())
}

pub fn get_setting(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()?)
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub fn settings_map(conn: &Connection) -> AppResult<BTreeMap<String, String>> {
    let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut map = BTreeMap::new();
    for row in rows {
        let (k, v) = row?;
        map.insert(k, v);
    }
    Ok(map)
}

/// Ensures an account row exists and points settings at it.
pub fn ensure_account(
    conn: &Connection,
    login: &str,
    name: Option<&str>,
    avatar: Option<&str>,
) -> AppResult<()> {
    let now = crate::now_ts();
    conn.execute(
        "INSERT INTO accounts (id, login, name, avatar_url, created_at)
         VALUES (?1, ?1, ?2, ?3, ?4)
         ON CONFLICT(id) DO UPDATE SET login = excluded.login, name = excluded.name,
             avatar_url = excluded.avatar_url",
        params![login, name, avatar, now],
    )?;
    conn.execute(
        "INSERT OR IGNORE INTO wallet (account_id, gold, last_tick_at, last_tick_rate)
         VALUES (?1, 0, ?2, 0)",
        params![login, now],
    )?;
    set_setting(conn, "active_account", login)?;
    Ok(())
}

pub fn reset_all(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "DELETE FROM reward_ledger;
         DELETE FROM activity_events;
         DELETE FROM commits;
         DELETE FROM buildings;
         DELETE FROM decorations;
         DELETE FROM sync_state;
         DELETE FROM wallet;
         DELETE FROM repositories;
         DELETE FROM accounts;
         UPDATE settings SET value = '' WHERE key = 'active_account';
         UPDATE settings SET value = 'false' WHERE key = 'onboarding_done';",
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_creates_defaults_and_is_idempotent() {
        let conn = open_memory().unwrap();
        let map = settings_map(&conn).unwrap();
        assert_eq!(map.get("sync_interval_minutes").unwrap(), "10");
        assert_eq!(map.get("reward_commit").unwrap(), "10");

        // Running again must not wipe or fail.
        migrate(&conn).unwrap();
        let map2 = settings_map(&conn).unwrap();
        assert_eq!(map, map2);
    }

    #[test]
    fn account_and_wallet_are_created_once() {
        let conn = open_memory().unwrap();
        ensure_account(&conn, "octocat", Some("The Octocat"), None).unwrap();
        ensure_account(&conn, "octocat", Some("The Octocat"), None).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM accounts", [], |r| r.get(0))
            .unwrap();
        let wallets: i64 = conn
            .query_row("SELECT COUNT(*) FROM wallet", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
        assert_eq!(wallets, 1);
        assert_eq!(
            get_setting(&conn, "active_account").unwrap().as_deref(),
            Some("octocat")
        );
    }
}
