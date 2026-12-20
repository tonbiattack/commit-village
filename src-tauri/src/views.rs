use std::collections::BTreeMap;

use chrono::{Datelike, Duration, Local, NaiveDate, TimeZone};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::achievements::{self, AchievementView};
use crate::db;
use crate::error::AppResult;
use crate::game::{self, next_threshold};
use crate::github::RateLimit;
use crate::rare;
use crate::settings::Settings;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub login: String,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildingView {
    pub repository_id: i64,
    pub owner: String,
    pub name: String,
    pub full_name: String,
    pub language: Option<String>,
    pub level: i64,
    pub rewarded_commits: i64,
    pub total_commits: i64,
    pub last_activity_at: Option<i64>,
    pub html_url: Option<String>,
    pub private: bool,
    pub next_level_at: i64,
    pub to_next_level: i64,
    /// Effective look: manual override or the automatic guess.
    pub kind: String,
    /// True when the user picked the kind themselves.
    pub kind_manual: bool,
    /// Custom position as a fraction of the village length. `None` = auto.
    pub position: Option<f64>,
    /// Evolution tiers offered at this building's kind and level.
    pub evolutions: Vec<EvolutionView>,
    /// Pull requests linked from this building's commit messages, newest first.
    pub recent_prs: Vec<PrLinkView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalRepoView {
    pub path: String,
    pub full_name: String,
    pub remote: String,
    /// Matched repository id, or -1 when this account does not track it yet.
    pub repository_id: i64,
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrLinkView {
    pub number: i64,
    pub url: String,
    pub message: String,
    pub authored_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvolutionOptionView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub cost: i64,
    pub bonus_percent: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvolutionView {
    pub tier: i64,
    pub required_level: i64,
    pub chosen: Option<String>,
    pub options: Vec<EvolutionOptionView>,
}

fn pr_links(
    conn: &Connection,
    repository_id: i64,
    html_url: Option<String>,
    masked: bool,
    cache: &std::cell::RefCell<std::collections::HashMap<i64, Vec<crate::prs::LinkedPull>>>,
) -> Vec<PrLinkView> {
    if masked {
        return Vec::new();
    }
    let Some(base) = html_url else {
        return Vec::new();
    };
    let entries = {
        let mut cache = cache.borrow_mut();
        cache
            .entry(repository_id)
            .or_insert_with(|| crate::prs::recent_for(conn, repository_id, 5).unwrap_or_default())
            .clone()
    };
    entries
        .into_iter()
        .map(|pull| PrLinkView {
            number: pull.number,
            url: format!("{base}/pull/{}", pull.number),
            message: pull.message,
            authored_at: pull.authored_at,
        })
        .collect()
}

fn evolution_views(
    repository_id: i64,
    kind: &str,
    chosen: &std::collections::HashMap<String, String>,
) -> Vec<EvolutionView> {
    let Some(entry) = crate::evolutions::paths(kind) else {
        return Vec::new();
    };
    entry
        .paths
        .iter()
        .map(|path| EvolutionView {
            tier: path.tier,
            required_level: path.required_level,
            chosen: chosen
                .get(&format!("{repository_id}:{}", path.tier))
                .cloned(),
            options: path
                .branches
                .iter()
                .map(|branch| EvolutionOptionView {
                    id: branch.id.to_string(),
                    name: branch.name.to_string(),
                    description: branch.description.to_string(),
                    cost: branch.cost,
                    bonus_percent: branch.bonus_percent,
                })
                .collect(),
        })
        .collect()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletView {
    pub gold: i64,
    pub per_hour: f64,
    pub last_tick_at: i64,
    /// Percentage bonus on production from decorations (0, 5, 10, ...).
    pub income_bonus_percent: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayView {
    pub date: String,
    pub count: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsView {
    pub days: Vec<DayView>,
    pub today: i64,
    pub week: i64,
    pub month: i64,
    pub total: i64,
    pub pr_merges: i64,
    pub issues_closed: i64,
    pub releases: i64,
    pub active_repos: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TotalsView {
    pub commits_seen: i64,
    pub commits_rewarded: i64,
    pub buildings: i64,
    pub events: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncView {
    pub running: bool,
    pub last_success_at: Option<i64>,
    pub last_error: Option<String>,
    pub rate_remaining: Option<i64>,
    pub rate_reset_at: Option<i64>,
    pub selected_repositories: i64,
    pub available_repositories: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicSettings {
    pub sync_interval_minutes: i64,
    pub include_branches: bool,
    pub max_repos_per_run: i64,
    pub click_through: bool,
    pub always_on_top: bool,
    pub animations: bool,
    pub low_power: bool,
    pub mask_private: bool,
    pub demo_mode: bool,
    pub onboarding_done: bool,
    pub sound: bool,
    /// When true, villagers sparkle as their adapters report token usage.
    pub token_effects: bool,
    /// When true, villagers occasionally show short speech bubbles. The lines
    /// are flavour text, not messages exchanged between the agents.
    pub chatter: bool,
    /// When true, occasional visitors (merchant, chest, traveller, festival)
    /// appear in the village.
    pub random_events: bool,
    pub window_height: i64,
    pub window_width: i64,
    /// When true the HUD and name plates stay hidden until the top edge is hovered.
    pub appreciation: bool,
    /// When true the window starts in the tray instead of appearing on launch.
    pub start_hidden: bool,
    pub balance_preset: String,
    pub time_of_day: String,
    pub season: String,
    pub weather: String,
    pub notify_daily_bonus: bool,
    pub notify_level_up: bool,
    pub notify_quest_ready: bool,
    pub notification_preset: String,
    pub backup_enabled: bool,
    /// Empty when the default `<data dir>/backups` is used.
    pub backup_dir: String,
    /// Local date of the newest backup, e.g. `2026-12-10`.
    pub backup_last_date: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DecorationView {
    pub id: String,
    pub name: String,
    pub cost: i64,
    pub description: String,
    pub owned: bool,
    /// Custom offset as a fraction of the village length. `None` = auto.
    pub position: Option<f64>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenReportView {
    pub login: String,
    /// "classic", "fine-grained" or "unknown".
    pub kind: String,
    pub scopes: Vec<String>,
    pub read_only: bool,
    pub warnings: Vec<String>,
    pub checked_at: i64,
}

pub const TOKEN_REPORT_KEY: &str = "token_report";

pub fn load_token_report(settings: &crate::settings::Settings) -> Option<TokenReportView> {
    let raw = settings.raw(TOKEN_REPORT_KEY);
    if raw.is_empty() {
        return None;
    }
    serde_json::from_str::<TokenReportView>(raw).ok()
}

pub fn save_token_report(conn: &rusqlite::Connection, report: &TokenReportView) -> AppResult<()> {
    let raw = serde_json::to_string(report).map_err(|error| {
        crate::error::AppError::msg(format!("権限情報を保存できません: {error}"))
    })?;
    crate::db::set_setting(conn, TOKEN_REPORT_KEY, &raw)
}

/// Progress toward the optional prestige ("転生") reset. Renown is a
/// permanent production bonus, so long-running villages still have a goal
/// after the city stage.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrestigeView {
    pub count: i64,
    pub renown: i64,
    pub multiplier: f64,
    pub gain: i64,
    pub can_prestige: bool,
    pub total_commits: i64,
    pub required_commits: i64,
}

/// A production facility that can be upgraded with gold.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FacilityView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub level: i64,
    pub max_level: i64,
    pub next_cost: Option<i64>,
    pub effect_percent: i64,
    pub next_effect_percent: Option<i64>,
}

/// A repository and the village it currently lives in.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VillageRepoView {
    pub id: i64,
    pub full_name: String,
    pub village_id: Option<i64>,
}

/// One named group of repositories shown as a village.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VillageView {
    pub id: i64,
    pub name: String,
    pub repo_count: i64,
    pub active: bool,
}

/// Extra land bought with gold; the strip draws one plot per unit.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LandView {
    pub plots: i64,
    pub max: i64,
    pub next_cost: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeasonalItemView {
    pub id: String,
    pub name: String,
    pub description: String,
    /// How many times this item has been collected, across all seasons.
    pub count: i64,
    pub last_collected_at: Option<i64>,
    /// Whether this is the item offered today.
    pub today: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeasonalView {
    pub season: String,
    pub label: String,
    pub today_item_id: String,
    pub collected_today: bool,
    pub items: Vec<SeasonalItemView>,
}

/// The seasonal harvest state for the given account. One item per local day is
/// offered; collected items stay in the list as a memento.
pub fn seasonal_view(conn: &Connection, account_id: &str, now: i64) -> AppResult<SeasonalView> {
    let settings = Settings::load(conn)?;
    let season_id = crate::seasons::current(settings.raw("season"), now);
    let info = crate::seasons::season(season_id);
    let day = local_day(now);
    let today = crate::seasons::today_item(season_id, &day);
    let collected_today: i64 = conn.query_row(
        "SELECT COUNT(*) FROM seasonal_collectibles WHERE account_id = ?1 AND day = ?2",
        rusqlite::params![account_id, day],
        |row| row.get(0),
    )?;
    let mut items = Vec::new();
    for item in &info.items {
        let (count, last): (i64, Option<i64>) = conn.query_row(
            "SELECT COUNT(*), MAX(collected_at) FROM seasonal_collectibles
             WHERE account_id = ?1 AND item_id = ?2",
            rusqlite::params![account_id, item.id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        items.push(SeasonalItemView {
            id: item.id.to_string(),
            name: item.name.to_string(),
            description: item.description.to_string(),
            count,
            last_collected_at: last,
            today: item.id == today.id,
        });
    }
    Ok(SeasonalView {
        season: season_id.to_string(),
        label: info.label.to_string(),
        today_item_id: today.id.to_string(),
        collected_today: collected_today > 0,
        items,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VillageState {
    pub account: Option<AccountView>,
    pub demo: bool,
    /// City-wide specialization of the active village ("none" when unset).
    pub specialization: String,
    pub has_token: bool,
    pub buildings: Vec<BuildingView>,
    pub wallet: WalletView,
    pub stats: StatsView,
    pub totals: TotalsView,
    pub sync: SyncView,
    pub settings: PublicSettings,
    pub decorations: Vec<String>,
    pub catalog: Vec<DecorationView>,
    pub achievements: Vec<AchievementView>,
    pub rare: Vec<rare::RareView>,
    /// Per-agent activity summaries for the 活動量 panel.
    pub agent_stats: Vec<crate::agent_stats::AgentStatView>,
    /// Recent activity and the occasional village event (at most one).
    pub random_events: Vec<crate::events::RandomEventView>,
    /// Last known token permission report for the active account.
    pub auth: Option<TokenReportView>,
    /// Activity from the last 24 hours, newest first. The UI plays a short
    /// animation only for events it has not seen before.
    pub recent_events: Vec<EventView>,
    /// Repositories discovered by sync that are not tracked yet and have not
    /// been dismissed. The strip shows a "+N" hint while this is non-empty.
    pub new_repositories: Vec<NewRepoView>,
    /// Named villager agents the user registered. Empty means "no agents";
    /// the village then behaves exactly as before.
    pub agents: Vec<AgentView>,
    /// Acquaintances, friends and close co-workers among the villagers.
    pub relations: Vec<crate::relations::RelationView>,
    /// Local trade post and visitor souvenirs (opt-in, no network).
    pub trade: crate::trade::TradeView,
    /// Daily and weekly goals.
    pub quests: Vec<QuestView>,
    pub prestige: PrestigeView,
    pub facilities: Vec<FacilityView>,
    /// Villages owned by the account, oldest first.
    pub villages: Vec<VillageView>,
    /// Repository-group view currently shown.
    pub active_village: i64,
    /// Every repository with its village, used by the village editor.
    pub village_repositories: Vec<VillageRepoView>,
    /// Latest explicit backfill run, if one has been started.
    pub backfill: Option<crate::backfill::BackfillView>,
    /// Selected window for explicit backfills, in days.
    pub backfill_days: i64,
    /// Local repositories watched for unpushed commits.
    pub local_repos: Vec<crate::local_git::LocalRepoView>,
    /// Detected AI tools and whether Commit Village hooks are installed.
    pub agent_tools: Vec<crate::agent_setup::AgentToolView>,
    pub land: LandView,
    /// This season's harvest and its collection.
    pub seasonal: SeasonalView,
    pub generated_at: i64,
}

#[derive(Debug, Clone, Default)]
pub struct RuntimeSync {
    pub running: bool,
    pub rate: Option<RateLimit>,
}

/// A recently recorded activity event, used by the village to play one short
/// animation per new commit / merge / closed issue / release.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventView {
    pub key: String,
    pub kind: String,
    pub repository_id: i64,
    pub repository: String,
    pub number: Option<i64>,
    pub title: Option<String>,
    pub occurred_at: i64,
    pub gold: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewRepoView {
    pub id: i64,
    pub full_name: String,
    pub name: String,
    pub private: bool,
    pub language: Option<String>,
    pub pushed_at: Option<i64>,
}

/// A villager agent as configured by the user. Commit data is never used to
/// infer that work was done by an agent: the name and status are explicit input.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentView {
    pub id: i64,
    pub name: String,
    pub status: String,
    pub repository_id: Option<i64>,
    /// Decayed event count: higher means the agent has been busy recently.
    pub activity: f64,
    pub last_event_at: i64,
    /// Last time the adapter reported this session. The UI derives whether
    /// the signal is live or disconnected from this timestamp.
    pub last_seen_at: i64,
    /// artisan / scholar / explorer.
    pub job: String,
    pub xp: i64,
    pub level: i64,
    /// Non-zero when the villager has retired; the row stays for its history.
    pub retired_at: i64,
    /// Recent career events, newest first.
    pub career: Vec<crate::villagers::HistoryEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestView {
    pub id: String,
    pub title: String,
    /// "daily" or "weekly".
    pub period: String,
    pub period_label: String,
    pub target: i64,
    pub progress: i64,
    pub reward: i64,
    pub claimed: bool,
    pub period_key: String,
}

/// Daily and weekly goals plus their progress in the current period.
pub fn quests(conn: &Connection, account_id: &str, now: i64) -> AppResult<Vec<QuestView>> {
    crate::quests::QUESTS
        .iter()
        .map(|def| {
            let key = def.period.key(now);
            Ok(QuestView {
                id: def.id.to_string(),
                title: def.title.to_string(),
                period: match def.period {
                    crate::quests::Period::Daily => "daily",
                    crate::quests::Period::Weekly => "weekly",
                }
                .to_string(),
                period_label: def.period.label().to_string(),
                target: def.target,
                progress: crate::quests::progress(conn, account_id, def, now)?,
                reward: def.reward,
                claimed: crate::quests::claimed(conn, account_id, def.id, &key)?,
                period_key: key,
            })
        })
        .collect()
}

pub fn agents(conn: &Connection, account_id: &str) -> AppResult<Vec<AgentView>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, status, repository_id, activity, last_event_at, job, xp, level,
                retired_at, last_seen_at
         FROM villager_agents WHERE account_id = ?1 ORDER BY id",
    )?;
    let rows = stmt.query_map(params![account_id], |row| {
        Ok(AgentView {
            id: row.get(0)?,
            name: row.get(1)?,
            status: row.get(2)?,
            repository_id: row.get(3)?,
            activity: (row.get::<_, f64>(4)? * 10.0).round() / 10.0,
            last_event_at: row.get(5)?,
            job: row.get(6)?,
            xp: row.get(7)?,
            level: row.get(8)?,
            retired_at: row.get(9)?,
            last_seen_at: row.get(10)?,
            career: Vec::new(),
        })
    })?;
    let mut out = rows.collect::<Result<Vec<_>, _>>()?;
    for agent in &mut out {
        agent.career = crate::villagers::history(conn, account_id, agent.id)?;
    }
    Ok(out)
}

/// At most this many events are shipped to the frontend; the UI only plays a
/// handful, but a slightly longer list lets it tell "new" from "already seen"
/// without a round trip.
const RECENT_EVENT_LIMIT: i64 = 20;
/// Events older than this are history, not something to animate.
const RECENT_EVENT_MAX_AGE: i64 = 24 * 60 * 60;

fn recent_events(
    conn: &Connection,
    account_id: &str,
    now: i64,
    mask_private: bool,
) -> AppResult<Vec<EventView>> {
    let since = now - RECENT_EVENT_MAX_AGE;
    let mut stmt = conn.prepare(
        "SELECT e.event_key, e.kind, e.repository_id, r.full_name, r.private,
                e.number, e.title, e.occurred_at, e.gold
         FROM activity_events e
         JOIN repositories r ON r.id = e.repository_id
         WHERE r.account_id = ?1 AND r.selected = 1 AND e.occurred_at >= ?2
         ORDER BY e.occurred_at DESC, e.event_key DESC
         LIMIT ?3",
    )?;
    let rows = stmt.query_map(params![account_id, since, RECENT_EVENT_LIMIT], |row| {
        let private: i64 = row.get(4)?;
        let masked = private == 1 && mask_private;
        let full_name: String = row.get(3)?;
        Ok(EventView {
            key: row.get(0)?,
            kind: row.get(1)?,
            repository_id: row.get(2)?,
            repository: if masked {
                "非公開リポジトリ".into()
            } else {
                full_name
            },
            number: row.get(5)?,
            title: if masked { None } else { row.get(6)? },
            occurred_at: row.get(7)?,
            gold: row.get(8)?,
        })
    })?;
    let mut events = Vec::new();
    for row in rows {
        events.push(row?);
    }
    Ok(events)
}

pub fn public_settings(settings: &Settings) -> PublicSettings {
    PublicSettings {
        sync_interval_minutes: settings.i64("sync_interval_minutes"),
        include_branches: settings.bool("include_branches"),
        max_repos_per_run: settings.i64("max_repos_per_run"),
        click_through: settings.bool("click_through"),
        always_on_top: settings.bool("always_on_top"),
        animations: settings.bool("animations"),
        low_power: settings.bool("low_power"),
        mask_private: settings.bool("mask_private"),
        demo_mode: settings.bool("demo_mode"),
        onboarding_done: settings.bool("onboarding_done"),
        sound: settings.bool("sound"),
        token_effects: settings.bool("token_effects"),
        chatter: settings.bool("chatter"),
        random_events: settings.bool("events_enabled"),
        window_height: settings.i64("window_height"),
        window_width: settings.i64("window_width"),
        appreciation: settings.bool("appreciation"),
        start_hidden: settings.bool("start_hidden"),
        balance_preset: if settings.raw("balance_preset").is_empty() {
            "standard".to_string()
        } else {
            settings.raw("balance_preset").to_string()
        },
        time_of_day: raw_or(settings, "time_of_day", "auto"),
        season: raw_or(settings, "season", "auto"),
        weather: raw_or(settings, "weather", "auto"),
        notify_daily_bonus: notify_enabled(settings, "notify_daily_bonus"),
        notify_level_up: notify_enabled(settings, "notify_level_up"),
        notify_quest_ready: notify_enabled(settings, "notify_quest_ready"),
        notification_preset: match settings.raw("notification_preset") {
            "important" => "important".into(),
            "off" => "off".into(),
            _ => "aggregate".into(),
        },
        backup_enabled: notify_enabled(settings, "backup_enabled"),
        backup_dir: settings.raw("backup_dir").trim().to_string(),
        backup_last_date: settings.raw(crate::backup::KEY_LAST).to_string(),
    }
}

/// Notifications default to on: only an explicit "false" turns them off.
fn notify_enabled(settings: &Settings, key: &str) -> bool {
    settings.raw(key) != "false"
}

fn raw_or(settings: &Settings, key: &str, fallback: &str) -> String {
    if settings.raw(key).is_empty() {
        fallback.to_string()
    } else {
        settings.raw(key).to_string()
    }
}

pub fn build_state(
    conn: &Connection,
    account_id: &str,
    demo: bool,
    has_token: bool,
    runtime: &RuntimeSync,
) -> AppResult<VillageState> {
    let settings = Settings::load(conn)?;
    let mask_private = settings.bool("mask_private");
    let growth_scale = game::growth_scale(&settings);
    let now = crate::now_ts();
    let active_village = crate::villages::ensure(conn, account_id, now)?;
    let villages = crate::villages::list(conn, account_id)?;
    let village_repositories: std::collections::HashSet<i64> =
        crate::villages::repo_ids(conn, active_village)?
            .into_iter()
            .collect();
    // Evaluate achievements first: an unlock pays gold, and the wallet value
    // returned below must already include that reward.
    let achievements = achievements::refresh(conn, account_id, now)?;
    let rare_villagers = rare::collection(conn, account_id)?;
    let agent_stats = crate::agent_stats::stats_for(conn, account_id)?;
    let random_events = if settings.bool("events_enabled") {
        crate::events::active(conn, account_id, now)?
    } else {
        Vec::new()
    };

    let account = conn
        .query_row(
            "SELECT login, name, avatar_url FROM accounts WHERE id = ?1",
            params![account_id],
            |row| {
                Ok(AccountView {
                    login: row.get(0)?,
                    name: row.get(1)?,
                    avatar_url: row.get(2)?,
                })
            },
        )
        .optional()?;

    let mut placements: std::collections::HashMap<(String, String), f64> =
        std::collections::HashMap::new();
    let mut evolution_stmt =
        conn.prepare("SELECT repository_id, tier, branch FROM building_evolution")?;
    let evolution_rows = evolution_stmt.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    let pr_cache: std::cell::RefCell<std::collections::HashMap<i64, Vec<crate::prs::LinkedPull>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    let mut chosen_evolutions: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();
    for row in evolution_rows {
        let (repo, tier, branch) = row?;
        chosen_evolutions.insert(format!("{repo}:{tier}"), branch);
    }

    let mut placement_stmt = conn.prepare("SELECT kind, ref_id, x FROM placements")?;
    for row in placement_stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, f64>(2)?,
        ))
    })? {
        let (kind, ref_id, x) = row?;
        placements.insert((kind, ref_id), x);
    }

    let mut stmt = conn.prepare(
        "SELECT b.repository_id, r.owner, r.name, r.full_name, b.language, b.level,
                b.rewarded_commits,
                (SELECT COUNT(*) FROM commits c WHERE c.repository_id = r.id),
                (SELECT MAX(e.occurred_at) FROM activity_events e WHERE e.repository_id = r.id),
                r.html_url, r.private,
                b.last_growth_at, k.kind
         FROM buildings b
         JOIN repositories r ON r.id = b.repository_id
         LEFT JOIN building_kinds k ON k.repository_id = b.repository_id
         WHERE r.account_id = ?1 AND r.selected = 1
           AND r.id IN (SELECT repository_id FROM village_repositories WHERE village_id = ?2)
         ORDER BY b.level DESC, r.full_name ASC",
    )?;
    let rows = stmt.query_map(params![account_id, active_village], |row| {
        let private: i64 = row.get(10)?;
        let masked = private == 1 && mask_private;
        let owner: String = row.get(1)?;
        let name: String = row.get(2)?;
        let full_name: String = row.get(3)?;
        let rewarded: i64 = row.get(6)?;
        let level = game::level_for(rewarded, growth_scale);
        let next = next_threshold(level, growth_scale);
        let language: Option<String> = row.get(4)?;
        let manual: Option<String> = row.get(12)?;
        let auto = crate::kinds::classify(language.as_deref(), &name);
        let kind_manual = manual.as_deref().is_some_and(crate::kinds::valid);
        let kind = if kind_manual {
            manual.unwrap_or_else(|| auto.to_string())
        } else {
            auto.to_string()
        };
        let kind_string = kind.clone();
        let repository_id: i64 = row.get(0)?;
        Ok(BuildingView {
            repository_id,
            owner: if masked { "非公開".into() } else { owner },
            name: if masked {
                "非公開リポジトリ".into()
            } else {
                name
            },
            full_name: if masked {
                "非公開リポジトリ".into()
            } else {
                full_name
            },
            language,
            level,
            rewarded_commits: rewarded,
            total_commits: row.get(7)?,
            last_activity_at: row
                .get::<_, Option<i64>>(8)?
                .or(row.get::<_, Option<i64>>(11)?),
            html_url: if masked { None } else { row.get(9)? },
            private: private == 1,
            next_level_at: next,
            to_next_level: (next - rewarded).max(0),
            kind,
            kind_manual,
            position: placements
                .get(&("building".to_string(), repository_id.to_string()))
                .copied(),
            evolutions: evolution_views(repository_id, &kind_string, &chosen_evolutions),
            recent_prs: pr_links(
                conn,
                repository_id,
                row.get::<_, Option<String>>(9)?,
                masked,
                &pr_cache,
            ),
        })
    })?;
    let mut buildings = Vec::new();
    for row in rows {
        buildings.push(row?);
    }
    // A village shows only the repositories assigned to it.
    buildings.retain(|building| village_repositories.contains(&building.repository_id));
    let (gold, per_hour, last_tick_at) = conn
        .query_row(
            "SELECT gold, last_tick_rate, last_tick_at FROM wallet WHERE account_id = ?1",
            params![account_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?
        .unwrap_or((0, 0.0f64, now));

    let local_now = chrono::Local::now();
    let day_start = chrono::Local
        .with_ymd_and_hms(
            local_now.year(),
            local_now.month(),
            local_now.day(),
            0,
            0,
            0,
        )
        .single()
        .map(|d| d.timestamp())
        .unwrap_or_else(|| local_now.timestamp());
    let stats = stats_for(conn, account_id, day_start)?;

    let total_commits_seen: i64 = conn.query_row(
        "SELECT COUNT(*) FROM commits c
         JOIN repositories r ON r.id = c.repository_id
         WHERE r.account_id = ?1 AND r.selected = 1",
        params![account_id],
        |row| row.get(0),
    )?;
    let commits_rewarded: i64 = conn.query_row(
        "SELECT COALESCE(SUM(b.rewarded_commits), 0) FROM buildings b
         JOIN repositories r ON r.id = b.repository_id
         WHERE r.account_id = ?1 AND r.selected = 1",
        params![account_id],
        |row| row.get(0),
    )?;
    let event_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM activity_events e
         JOIN repositories r ON r.id = e.repository_id
         WHERE r.account_id = ?1 AND r.selected = 1",
        params![account_id],
        |row| row.get(0),
    )?;

    let last_success_at = db::get_setting(conn, "last_sync_at")?
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|value| *value > 0);
    let global_error = db::get_setting(conn, "last_sync_error")?.filter(|value| !value.is_empty());
    let global_error_at = db::get_setting(conn, "last_sync_error_at")?
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(0);
    let repo_error: Option<String> = conn
        .query_row(
            "SELECT s.last_error FROM sync_state s
             JOIN repositories r ON r.id = s.repository_id
             WHERE r.account_id = ?1 AND s.last_error IS NOT NULL
             ORDER BY s.error_at DESC LIMIT 1",
            params![account_id],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    let last_error = if global_error.is_some() && global_error_at > last_success_at.unwrap_or(0) {
        global_error
    } else {
        repo_error
    };
    let selected_repositories: i64 = conn.query_row(
        "SELECT COUNT(*) FROM repositories WHERE account_id = ?1 AND selected = 1",
        params![account_id],
        |row| row.get(0),
    )?;
    let available_repositories: i64 = conn.query_row(
        "SELECT COUNT(*) FROM repositories WHERE account_id = ?1 AND selected = 1 AND available = 1",
        params![account_id],
        |row| row.get(0),
    )?;

    let mut decorations = Vec::new();
    let mut deco_stmt = conn.prepare(
        "SELECT decoration_id FROM decorations WHERE account_id = ?1 ORDER BY purchased_at",
    )?;
    for row in deco_stmt.query_map(params![account_id], |row| row.get::<_, String>(0))? {
        decorations.push(row?);
    }
    let catalog = game::DECORATIONS
        .iter()
        .map(|def| DecorationView {
            id: def.id.to_string(),
            name: def.name.to_string(),
            cost: def.cost,
            description: def.description.to_string(),
            owned: decorations.iter().any(|id| id == def.id),
            position: placements
                .get(&("decoration".to_string(), def.id.to_string()))
                .copied(),
        })
        .collect();

    let auth = load_token_report(&settings).filter(|report| {
        account
            .as_ref()
            .is_some_and(|account| account.login == report.login)
    });
    let recent_events = recent_events(conn, account_id, now, mask_private)?;

    let new_repositories = new_repositories(conn, account_id)?;
    let mut village_repo_rows = conn.prepare(
        "SELECT r.id, r.full_name, vr.village_id
         FROM repositories r
         LEFT JOIN village_repositories vr ON vr.repository_id = r.id
         WHERE r.account_id = ?1 AND r.selected = 1
         ORDER BY r.full_name",
    )?;
    let village_repositories_view: Vec<VillageRepoView> = village_repo_rows
        .query_map(params![account_id], |row| {
            Ok(VillageRepoView {
                id: row.get(0)?,
                full_name: row.get(1)?,
                village_id: row.get(2)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut agents = agents(conn, account_id)?;
    agents.retain(|agent| {
        agent
            .repository_id
            .map_or(true, |id| village_repositories.contains(&id))
    });
    let relations = crate::relations::for_agents(conn, account_id, &agents)?;
    Ok(VillageState {
        account,
        demo,
        specialization: crate::villages::specialization(conn, account_id)?,
        has_token,
        buildings,
        wallet: WalletView {
            gold,
            per_hour,
            last_tick_at,
            income_bonus_percent: ((achievements::decoration_multiplier(decorations.len() as i64)
                - 1.0)
                * 100.0)
                .round() as i64,
        },
        stats,
        totals: TotalsView {
            commits_seen: total_commits_seen,
            commits_rewarded,
            buildings: conn.query_row(
                "SELECT COUNT(*) FROM buildings b JOIN repositories r ON r.id=b.repository_id
                 WHERE r.account_id = ?1 AND r.selected = 1",
                params![account_id],
                |row| row.get(0),
            )?,
            events: event_count,
        },
        sync: SyncView {
            running: runtime.running,
            last_success_at,
            last_error,
            rate_remaining: runtime.rate.map(|rate| rate.remaining),
            rate_reset_at: runtime.rate.map(|rate| rate.reset_at),
            selected_repositories,
            available_repositories,
        },
        land: LandView {
            plots: crate::game::land_plots(conn, account_id)?,
            max: crate::game::LAND_MAX_PLOTS,
            next_cost: {
                let plots = crate::game::land_plots(conn, account_id)?;
                (plots < crate::game::LAND_MAX_PLOTS).then(|| crate::game::land_cost(plots))
            },
        },
        seasonal: seasonal_view(conn, account_id, now)?,
        settings: public_settings(&settings),
        decorations,
        catalog,
        achievements,
        rare: rare_villagers,
        agent_stats,
        random_events,
        auth,
        recent_events,
        new_repositories,
        agents,
        relations,
        trade: crate::trade::view(conn, account_id, now)?,
        quests: quests(conn, account_id, now)?,
        prestige: prestige_view(conn, account_id)?,
        facilities: facilities(conn, account_id)?,
        villages,
        active_village,
        village_repositories: village_repositories_view,
        backfill: crate::backfill::load(conn, account_id)?,
        backfill_days: db::get_setting(conn, "backfill_days")?
            .and_then(|value| value.parse().ok())
            .unwrap_or(90),
        local_repos: crate::local_git::list(conn)?,
        agent_tools: crate::agent_setup::scan(&crate::agent_setup::default_data_dir()),
        generated_at: now,
    })
}

/// Repositories that are available but not tracked, excluding ones the user
/// already dismissed. Newest-looking first, capped so the strip stays calm.
pub fn new_repositories(conn: &Connection, account_id: &str) -> AppResult<Vec<NewRepoView>> {
    let mut stmt = conn.prepare(
        "SELECT r.id, r.full_name, r.name, r.private, r.language, r.pushed_at
         FROM repositories r
         WHERE r.account_id = ?1 AND r.selected = 0 AND r.available = 1
           AND NOT EXISTS (SELECT 1 FROM repo_notices n WHERE n.repository_id = r.id)
         ORDER BY r.pushed_at DESC, r.full_name ASC
         LIMIT 8",
    )?;
    let rows = stmt.query_map(params![account_id], |row| {
        Ok(NewRepoView {
            id: row.get(0)?,
            full_name: row.get(1)?,
            name: row.get(2)?,
            private: row.get::<_, i64>(3)? != 0,
            language: row.get(4)?,
            pushed_at: row.get(5)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn facilities(conn: &Connection, account_id: &str) -> AppResult<Vec<FacilityView>> {
    let mut out = Vec::new();
    for def in game::FACILITIES {
        let level = game::facility_level(conn, account_id, def.id)?;
        let maxed = level >= game::FACILITY_MAX_LEVEL;
        out.push(FacilityView {
            id: def.id.to_string(),
            name: def.name.to_string(),
            description: def.description.to_string(),
            level,
            max_level: game::FACILITY_MAX_LEVEL,
            next_cost: if maxed {
                None
            } else {
                Some(game::facility_cost(def, level))
            },
            effect_percent: level * 3,
            next_effect_percent: if maxed { None } else { Some((level + 1) * 3) },
        });
    }
    Ok(out)
}

pub fn prestige_view(conn: &Connection, account_id: &str) -> AppResult<PrestigeView> {
    let settings = Settings::load(conn)?;
    let count = settings.i64("prestige_count").max(0);
    let renown = settings.i64("renown").max(0);
    let total = game::total_commits(conn, account_id)?;
    let required = game::prestige_requirement(count);
    Ok(PrestigeView {
        count,
        renown,
        multiplier: game::renown_multiplier(renown),
        gain: game::prestige_gain(total, count),
        can_prestige: total >= required,
        total_commits: total,
        required_commits: required,
    })
}

pub fn empty_state(
    conn: &Connection,
    demo: bool,
    has_token: bool,
    runtime: &RuntimeSync,
) -> AppResult<VillageState> {
    let settings = Settings::load(conn)?;
    let now = crate::now_ts();
    Ok(VillageState {
        account: None,
        demo,
        specialization: "none".to_string(),
        has_token,
        buildings: Vec::new(),
        wallet: WalletView {
            gold: 0,
            per_hour: 0.0,
            last_tick_at: now,
            income_bonus_percent: 0,
        },
        stats: StatsView::default(),
        totals: TotalsView::default(),
        sync: SyncView {
            running: runtime.running,
            last_success_at: None,
            last_error: None,
            rate_remaining: runtime.rate.map(|rate| rate.remaining),
            rate_reset_at: runtime.rate.map(|rate| rate.reset_at),
            selected_repositories: 0,
            available_repositories: 0,
        },
        land: LandView {
            plots: 0,
            max: crate::game::LAND_MAX_PLOTS,
            next_cost: Some(crate::game::land_cost(0)),
        },
        seasonal: SeasonalView {
            season: crate::seasons::current(settings.raw("season"), now).to_string(),
            label: crate::seasons::season(crate::seasons::current(settings.raw("season"), now))
                .label
                .to_string(),
            today_item_id: String::new(),
            collected_today: false,
            items: Vec::new(),
        },
        settings: public_settings(&settings),
        decorations: Vec::new(),
        achievements: Vec::new(),
        rare: Vec::new(),
        agent_stats: Vec::new(),
        random_events: Vec::new(),
        auth: None,
        recent_events: Vec::new(),
        new_repositories: Vec::new(),
        agents: Vec::new(),
        relations: Vec::new(),
        trade: crate::trade::empty_view(),
        quests: Vec::new(),
        prestige: PrestigeView {
            count: 0,
            renown: 0,
            multiplier: 1.0,
            gain: 10,
            can_prestige: false,
            total_commits: 0,
            required_commits: game::PRESTIGE_MIN_COMMITS,
        },
        facilities: Vec::new(),
        villages: Vec::new(),
        active_village: 0,
        village_repositories: Vec::new(),
        backfill: None,
        backfill_days: 90,
        local_repos: Vec::new(),
        agent_tools: Vec::new(),
        catalog: game::DECORATIONS
            .iter()
            .map(|def| DecorationView {
                id: def.id.to_string(),
                name: def.name.to_string(),
                cost: def.cost,
                description: def.description.to_string(),
                owned: false,
                position: None,
            })
            .collect(),
        generated_at: now,
    })
}

fn stats_for(conn: &Connection, account_id: &str, day_start: i64) -> AppResult<StatsView> {
    let window = |seconds: i64| -> i64 { day_start + seconds };
    let count_commits = |since: i64| -> AppResult<i64> {
        Ok(conn.query_row(
            "SELECT COUNT(*) FROM activity_events e
             JOIN repositories r ON r.id = e.repository_id
             WHERE r.account_id = ?1 AND r.selected = 1 AND e.kind = 'commit'
               AND e.occurred_at >= ?2",
            params![account_id, since],
            |row| row.get(0),
        )?)
    };
    let count_kind = |kind: &str| -> AppResult<i64> {
        Ok(conn.query_row(
            "SELECT COUNT(*) FROM activity_events e
             JOIN repositories r ON r.id = e.repository_id
             WHERE r.account_id = ?1 AND r.selected = 1 AND e.kind = ?2",
            params![account_id, kind],
            |row| row.get(0),
        )?)
    };
    let days = {
        // Windows' system SQLite (winsqlite3.dll) is built without localtime
        // support, so `date(..., 'localtime')` returns NULL. Bucket the
        // timestamps in Rust instead and fill in the days without activity.
        let mut stmt = conn.prepare(
            "SELECT e.occurred_at
             FROM activity_events e
             JOIN repositories r ON r.id = e.repository_id
             WHERE r.account_id = ?1 AND r.selected = 1 AND e.kind = 'commit'
               AND e.occurred_at >= ?2",
        )?;
        let mut counts: BTreeMap<NaiveDate, i64> = BTreeMap::new();
        let mut rows = stmt.query(params![account_id, window(-6 * 86_400)])?;
        while let Some(row) = rows.next()? {
            let occurred_at: i64 = row.get(0)?;
            if let Some(local) = Local.timestamp_opt(occurred_at, 0).single() {
                *counts.entry(local.date_naive()).or_default() += 1;
            }
        }
        let today = Local::now().date_naive();
        (0..7)
            .rev()
            .map(|offset| {
                let date = today - Duration::days(offset);
                DayView {
                    date: date.format("%Y-%m-%d").to_string(),
                    count: *counts.get(&date).unwrap_or(&0),
                }
            })
            .collect::<Vec<_>>()
    };
    Ok(StatsView {
        days,
        today: count_commits(day_start)?,
        week: count_commits(window(-6 * 86_400))?,
        month: count_commits(window(-29 * 86_400))?,
        total: count_commits(0)?,
        pr_merges: count_kind("pr_merge")?,
        issues_closed: count_kind("issue_closed")?,
        releases: count_kind("release")?,
        active_repos: conn.query_row(
            "SELECT COUNT(DISTINCT e.repository_id) FROM activity_events e
             JOIN repositories r ON r.id = e.repository_id
             WHERE r.account_id = ?1 AND r.selected = 1 AND e.occurred_at >= ?2",
            params![account_id, window(-29 * 86_400)],
            |row| row.get(0),
        )?,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotBuilding {
    pub repository_id: i64,
    pub level: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotView {
    pub day: String,
    pub captured_at: i64,
    pub commits_seen: i64,
    pub commits_rewarded: i64,
    pub gold: i64,
    pub buildings: i64,
    pub levels: Vec<SnapshotBuilding>,
}

pub fn local_day(now: i64) -> String {
    Local
        .timestamp_opt(now, 0)
        .single()
        .map(|dt| dt.date_naive().format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "1970-01-01".into())
}

/// Stores at most one snapshot per local day: the first state seen that day wins,
/// so the history reads as "how the village looked when the day started".
pub fn capture_snapshot(conn: &Connection, account_id: &str, now: i64) -> AppResult<()> {
    let day = local_day(now);
    let exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM snapshots WHERE account_id = ?1 AND day = ?2",
        params![account_id, day],
        |row| row.get(0),
    )?;
    if exists > 0 {
        return Ok(());
    }
    let (commits_rewarded, buildings) = conn.query_row(
        "SELECT COALESCE(SUM(b.rewarded_commits), 0), COUNT(b.repository_id)
         FROM buildings b JOIN repositories r ON r.id = b.repository_id
         WHERE r.account_id = ?1",
        params![account_id],
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
    )?;
    let commits_seen: i64 = conn.query_row(
        "SELECT COUNT(*) FROM commits c JOIN repositories r ON r.id = c.repository_id
         WHERE r.account_id = ?1",
        params![account_id],
        |row| row.get(0),
    )?;
    let gold: i64 = conn
        .query_row(
            "SELECT COALESCE(gold, 0) FROM wallet WHERE account_id = ?1",
            params![account_id],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(0);
    let mut stmt = conn.prepare(
        "SELECT b.repository_id, b.level FROM buildings b
         JOIN repositories r ON r.id = b.repository_id
         WHERE r.account_id = ?1 ORDER BY b.repository_id",
    )?;
    let levels = stmt
        .query_map(params![account_id], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    conn.execute(
        "INSERT INTO snapshots
            (account_id, day, captured_at, commits_seen, commits_rewarded, gold, buildings, levels)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            account_id,
            day,
            now,
            commits_seen,
            commits_rewarded,
            gold,
            buildings,
            serde_json::to_string(&levels).unwrap_or_else(|_| "[]".into())
        ],
    )?;
    Ok(())
}

pub fn growth_history(
    conn: &Connection,
    account_id: &str,
    days: u32,
) -> AppResult<Vec<SnapshotView>> {
    let mut stmt = conn.prepare(
        "SELECT day, captured_at, commits_seen, commits_rewarded, gold, buildings, levels
         FROM snapshots WHERE account_id = ?1 ORDER BY day DESC LIMIT ?2",
    )?;
    let mut rows = stmt
        .query_map(params![account_id, days], |row| {
            let levels_json: String = row.get(6)?;
            let levels = serde_json::from_str::<Vec<(i64, i64)>>(&levels_json)
                .unwrap_or_default()
                .into_iter()
                .map(|(repository_id, level)| SnapshotBuilding {
                    repository_id,
                    level,
                })
                .collect();
            Ok(SnapshotView {
                day: row.get(0)?,
                captured_at: row.get(1)?,
                commits_seen: row.get(2)?,
                commits_rewarded: row.get(3)?,
                gold: row.get(4)?,
                buildings: row.get(5)?,
                levels,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    rows.reverse();
    Ok(rows)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn seed(conn: &Connection) -> AppResult<()> {
        conn.execute(
            "INSERT INTO accounts (id, login, name, avatar_url, created_at)
             VALUES ('a', 'alice', 'Alice', NULL, 0)",
            [],
        )?;
        conn.execute(
            "INSERT INTO repositories
                (id, account_id, owner, name, full_name, language, private,
                 default_branch, html_url, pushed_at, selected, available, added_at)
             VALUES
                (1, 'a', 'alice', 'secret', 'alice/secret', 'Rust', 1, 'main', NULL, 0, 1, 1, 0),
                (2, 'a', 'alice', 'public', 'alice/public', 'TypeScript', 0, 'main', NULL, 0, 1, 1, 0),
                (3, 'a', 'alice', 'unselected', 'alice/unselected', 'Go', 0, 'main', NULL, 0, 0, 1, 0)",
            [],
        )?;
        Ok(())
    }

    fn add_event(
        conn: &Connection,
        key: &str,
        repository_id: i64,
        kind: &str,
        at: i64,
    ) -> AppResult<()> {
        conn.execute(
            "INSERT INTO activity_events (event_key, repository_id, kind, occurred_at, gold)
             VALUES (?1, ?2, ?3, ?4, 10)",
            params![key, repository_id, kind, at],
        )?;
        Ok(())
    }

    #[test]
    fn recent_events_are_newest_first_and_skip_old_or_unselected() -> AppResult<()> {
        let conn = db::open_memory()?;
        seed(&conn)?;
        let now = 1_800_000_000;
        add_event(&conn, "old", 2, "commit", now - 25 * 60 * 60)?;
        add_event(&conn, "second", 2, "pr_merge", now - 60)?;
        add_event(&conn, "newest", 1, "commit", now)?;
        add_event(&conn, "other-account", 3, "commit", now)?;

        let events = recent_events(&conn, "a", now, false)?;
        let keys: Vec<_> = events.iter().map(|event| event.key.as_str()).collect();
        assert_eq!(keys, vec!["newest", "second"]);
        assert_eq!(events[0].repository, "alice/secret");
        Ok(())
    }

    #[test]
    fn recent_events_hide_private_repositories_when_masked() -> AppResult<()> {
        let conn = db::open_memory()?;
        seed(&conn)?;
        let now = 1_800_000_000;
        add_event(&conn, "private-commit", 1, "commit", now)?;

        let events = recent_events(&conn, "a", now, true)?;
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].repository, "非公開リポジトリ");
        assert!(events[0].title.is_none());
        Ok(())
    }

    #[test]
    fn custom_placements_are_attached_to_buildings() -> AppResult<()> {
        let conn = db::open_memory()?;
        seed(&conn)?;
        crate::game::ensure_building(&conn, 2, Some("TypeScript"))?;
        conn.execute(
            "INSERT INTO placements (kind, ref_id, x) VALUES ('building', '2', 0.25)",
            [],
        )?;

        let state = build_state(&conn, "a", false, false, &RuntimeSync::default())?;
        let building = state
            .buildings
            .iter()
            .find(|building| building.repository_id == 2)
            .expect("building");
        assert_eq!(building.position, Some(0.25));
        assert!(state
            .catalog
            .iter()
            .all(|decoration| decoration.position.is_none()));
        Ok(())
    }

    #[test]
    fn buildings_are_scoped_to_the_active_village() -> AppResult<()> {
        let conn = db::open_memory()?;
        seed(&conn)?;
        crate::game::ensure_building(&conn, 1, Some("Rust"))?;
        crate::game::ensure_building(&conn, 2, Some("TypeScript"))?;
        let first = crate::villages::ensure(&conn, "a", 0)?;
        let second = crate::villages::create(&conn, "a", "second", 0)?;
        crate::villages::set_repos(&conn, "a", second, &[2])?;
        crate::villages::set_active(&conn, "a", second)?;

        let state = build_state(&conn, "a", false, false, &RuntimeSync::default())?;
        let ids: Vec<i64> = state.buildings.iter().map(|b| b.repository_id).collect();
        assert_eq!(ids, vec![2]);

        crate::villages::set_active(&conn, "a", first)?;
        let state = build_state(&conn, "a", false, false, &RuntimeSync::default())?;
        let ids: Vec<i64> = state.buildings.iter().map(|b| b.repository_id).collect();
        assert_eq!(ids, vec![1]);
        Ok(())
    }

    #[test]
    fn linked_pull_requests_appear_unless_masked() -> AppResult<()> {
        let conn = db::open_memory()?;
        seed(&conn)?;
        crate::game::ensure_building(&conn, 2, Some("TypeScript"))?;
        conn.execute(
            "UPDATE repositories SET html_url = 'https://github.com/alice/public' WHERE id = 2",
            [],
        )?;
        conn.execute(
            "INSERT INTO commits (repository_id, sha, authored_at, message, branch, rewardable, pr_number)
             VALUES (2, 'abc', 1765000000, 'feat: quests (#7)', 'main', 1, 7)",
            [],
        )?;

        let state = build_state(&conn, "a", false, false, &RuntimeSync::default())?;
        let building = state
            .buildings
            .iter()
            .find(|building| building.repository_id == 2)
            .expect("building");
        assert_eq!(building.recent_prs.len(), 1);
        assert_eq!(building.recent_prs[0].number, 7);
        assert_eq!(
            building.recent_prs[0].url,
            "https://github.com/alice/public/pull/7"
        );

        // Masking hides private repositories only; this one is public.
        let masked = build_state(&conn, "a", true, false, &RuntimeSync::default())?;
        let building = masked
            .buildings
            .iter()
            .find(|building| building.repository_id == 2)
            .expect("building");
        assert_eq!(building.recent_prs.len(), 1);
        Ok(())
    }

    #[test]
    fn manual_kind_override_wins_over_the_guess() -> AppResult<()> {
        let conn = db::open_memory()?;
        seed(&conn)?;
        crate::game::ensure_building(&conn, 2, Some("TypeScript"))?;
        let runtime = RuntimeSync::default();

        let auto = build_state(&conn, "a", false, false, &runtime)?;
        let building = auto
            .buildings
            .iter()
            .find(|building| building.repository_id == 2)
            .expect("building");
        assert_eq!(building.kind, "shop");
        assert!(!building.kind_manual);
        let level = building.level;

        conn.execute(
            "INSERT INTO building_kinds (repository_id, kind) VALUES (2, 'arcade')",
            [],
        )?;
        let overridden = build_state(&conn, "a", false, false, &runtime)?;
        let building = overridden
            .buildings
            .iter()
            .find(|building| building.repository_id == 2)
            .expect("building");
        assert_eq!(building.kind, "arcade");
        assert!(building.kind_manual);
        assert_eq!(building.level, level);
        Ok(())
    }

    #[test]
    fn new_repositories_lists_untracked_until_dismissed() -> AppResult<()> {
        let conn = db::open_memory()?;
        seed(&conn)?;
        let rows = new_repositories(&conn, "a")?;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, 3);

        conn.execute(
            "INSERT INTO repo_notices (repository_id, notified_at) VALUES (3, 0)",
            [],
        )?;
        assert!(new_repositories(&conn, "a")?.is_empty());
        Ok(())
    }
}
