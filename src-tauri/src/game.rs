use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{AppError, AppResult};
use crate::settings::Settings;

/// Offline production is capped at 24 hours. Longer absences do not
/// retroactively pay out, so leaving the app closed is never punished.
pub const OFFLINE_CAP_SECS: i64 = 24 * 60 * 60;

/// Gold earned per building level per hour while the app is running or was
/// running within the offline cap.
pub const GOLD_PER_LEVEL_HOUR: f64 = 1.0;

/// Cumulative rewarded commits required for levels 1..=6. Beyond level 6 the
/// requirement grows by roughly 1.5x each level, without a hard cap.
pub const LEVEL_THRESHOLDS: [i64; 6] = [1, 10, 30, 100, 300, 1000];

/// Presets offered in the settings panel. Values are wider than the strings
/// are long on purpose: they are stored in `settings.balance_preset`.
pub const BALANCE_PRESET_STANDARD: &str = "standard";
pub const BALANCE_PRESET_HEAVY: &str = "heavy";

/// Growth multiplier applied to level thresholds.
///
/// `standard` is the original curve. `heavy` exists for people whose agents
/// commit all day: it keeps the village from maxing out during a single
/// afternoon, without changing gold, decorations or stored history.
pub fn growth_scale_for(preset: &str) -> f64 {
    match preset {
        BALANCE_PRESET_HEAVY => 4.0,
        _ => 1.0,
    }
}

pub fn growth_scale(settings: &Settings) -> f64 {
    let preset = settings.raw("balance_preset");
    growth_scale_for(if preset.is_empty() {
        BALANCE_PRESET_STANDARD
    } else {
        preset
    })
}

fn sanitized_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

#[derive(Debug, Clone)]
pub struct Rewards {
    pub commit: i64,
    pub pr_merge: i64,
    pub issue_closed: i64,
    pub release: i64,
}

impl Rewards {
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            commit: settings.i64("reward_commit").max(0),
            pr_merge: settings.i64("reward_pr_merge").max(0),
            issue_closed: settings.i64("reward_issue_closed").max(0),
            release: settings.i64("reward_release").max(0),
        }
    }
}

/// City specialization multiplies the gold part of every reward. Applied once
/// where rewards are built, so sync, backfill and local git all agree.
pub fn scale_rewards(rewards: Rewards, specialization: &str) -> Rewards {
    let percent = crate::villages::gold_percent(specialization);
    if percent == 100 {
        return rewards;
    }
    Rewards {
        commit: rewards.commit * percent / 100,
        pr_merge: rewards.pr_merge * percent / 100,
        issue_closed: rewards.issue_closed * percent / 100,
        release: rewards.release * percent / 100,
    }
}

pub fn next_threshold(level: i64, scale: f64) -> i64 {
    let scale = sanitized_scale(scale);
    let base_threshold = if level <= 0 {
        LEVEL_THRESHOLDS[0]
    } else if level < LEVEL_THRESHOLDS.len() as i64 {
        LEVEL_THRESHOLDS[level as usize]
    } else {
        let base = LEVEL_THRESHOLDS[LEVEL_THRESHOLDS.len() - 1] as f64;
        let grown = base * 1.5f64.powi((level - (LEVEL_THRESHOLDS.len() as i64 - 1)) as i32);
        if grown >= i64::MAX as f64 {
            return i64::MAX;
        }
        grown.ceil() as i64
    };
    ((base_threshold as f64) * scale)
        .ceil()
        .min(i64::MAX as f64) as i64
}

/// Level for a cumulative rewarded-commit count under the given threshold
/// scale. Level 0 means "no commits yet"; level 1 starts at the first commit.
pub fn level_for(rewarded_commits: i64, scale: f64) -> i64 {
    if rewarded_commits <= 0 {
        return 0;
    }
    let scale = sanitized_scale(scale);
    let mut level = 0i64;
    let mut threshold = next_threshold(0, scale);
    while rewarded_commits >= threshold && level < 500 {
        level += 1;
        threshold = next_threshold(level, scale);
    }
    level
}

/// Cumulative commits needed to prestige for the (n+1)-th time. Each prestige
/// raises the bar by another full city, so the bonus cannot be farmed without
/// new real work.
pub const PRESTIGE_MIN_COMMITS: i64 = 5_000;

/// Every renown point permanently adds 5% gold production.
pub const RENOWN_BONUS_PER_POINT: f64 = 0.05;

pub fn prestige_requirement(prestige_count: i64) -> i64 {
    PRESTIGE_MIN_COMMITS.saturating_mul(prestige_count.max(0).saturating_add(1))
}

/// Renown awarded by a prestige at this commit total. It grows with history
/// and shrinks by 5 per earlier prestige, but never below 10.
pub fn prestige_gain(total_commits: i64, prestige_count: i64) -> i64 {
    let base = 10i64.saturating_add(total_commits.max(0) / 1_000);
    base.saturating_sub(5i64.saturating_mul(prestige_count.max(0)))
        .max(10)
}

pub fn renown_multiplier(renown: i64) -> f64 {
    1.0 + renown.max(0) as f64 * RENOWN_BONUS_PER_POINT
}

/// All commits ever seen for the account, including deselected repositories.
pub fn total_commits(conn: &Connection, account_id: &str) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM commits c
         JOIN repositories r ON r.id = c.repository_id
         WHERE r.account_id = ?1",
        params![account_id],
        |row| row.get(0),
    )?)
}

/// Resets gold and decorations but keeps commits, achievements, snapshots and
/// building levels. Returns the renown gained.
pub fn prestige(conn: &Connection, account_id: &str, now: i64) -> AppResult<i64> {
    let settings = Settings::load(conn)?;
    let count = settings.i64("prestige_count").max(0);
    let total = total_commits(conn, account_id)?;
    let required = prestige_requirement(count);
    if total < required {
        return Err(AppError::msg(format!(
            "転生には累計 {required} コミット必要です（現在 {total}）"
        )));
    }
    let gain = prestige_gain(total, count);
    let renown = settings.i64("renown").max(0).saturating_add(gain);
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE wallet SET gold = 0, last_tick_rate = 0, last_tick_at = ?2 WHERE account_id = ?1",
        params![account_id, now],
    )?;
    tx.execute(
        "DELETE FROM decorations WHERE account_id = ?1",
        params![account_id],
    )?;
    for (key, value) in [
        ("prestige_count", (count + 1).to_string()),
        ("renown", renown.to_string()),
    ] {
        tx.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
    }
    tx.commit()?;
    Ok(gain)
}

pub struct DecorationDef {
    pub id: &'static str,
    pub name: &'static str,
    pub cost: i64,
    pub description: &'static str,
}

pub const DECORATIONS: &[DecorationDef] = &[
    DecorationDef {
        id: "lamp",
        name: "街灯",
        cost: 300,
        description: "夜になると村の道を照らす。",
    },
    DecorationDef {
        id: "bench",
        name: "ベンチ",
        cost: 450,
        description: "住民が休むための木のベンチ。",
    },
    DecorationDef {
        id: "tree",
        name: "記念樹",
        cost: 700,
        description: "村の広場に育つ常緑樹。",
    },
    DecorationDef {
        id: "well",
        name: "井戸",
        cost: 900,
        description: "石積みの井戸。村の水源になる。",
    },
    DecorationDef {
        id: "fountain",
        name: "噴水",
        cost: 1800,
        description: "水が循環する広場の噴水。",
    },
    DecorationDef {
        id: "statue",
        name: "記念像",
        cost: 3000,
        description: "最初のコミットを記念する像。",
    },
    DecorationDef {
        id: "gate",
        name: "村の門",
        cost: 5000,
        description: "村の入口に立つ木の門。",
    },
];

pub struct FacilityDef {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub base_cost: i64,
}

pub const FACILITY_MAX_LEVEL: i64 = 5;
/// Each facility level adds 3% production, stacking additively.
pub const FACILITY_BONUS_PER_LEVEL: f64 = 0.03;

pub const FACILITIES: &[FacilityDef] = &[
    FacilityDef {
        id: "library",
        name: "図書館",
        description: "村の知識が生産を後押しします。",
        base_cost: 400,
    },
    FacilityDef {
        id: "workshop",
        name: "工房",
        description: "道具と修理で作業がはかどります。",
        base_cost: 600,
    },
    FacilityDef {
        id: "market",
        name: "市場",
        description: "人と物が集まり、村が潤います。",
        base_cost: 900,
    },
];

pub fn facility(id: &str) -> Option<&'static FacilityDef> {
    FACILITIES.iter().find(|def| def.id == id)
}

/// Cost of the next level (0-based). Doubles per level and saturates instead
/// of overflowing, so a corrupted save cannot wrap the price to a negative.
pub fn facility_cost(def: &FacilityDef, level: i64) -> i64 {
    if !(0..FACILITY_MAX_LEVEL).contains(&level) {
        return i64::MAX;
    }
    let factor = 1i64.checked_shl(level as u32).unwrap_or(i64::MAX);
    def.base_cost.saturating_mul(factor)
}

pub fn facility_bonus(levels: i64) -> f64 {
    1.0 + levels.max(0) as f64 * FACILITY_BONUS_PER_LEVEL
}

pub fn facility_level(conn: &Connection, account_id: &str, id: &str) -> AppResult<i64> {
    Ok(conn
        .query_row(
            "SELECT level FROM facility_upgrades WHERE account_id = ?1 AND facility_id = ?2",
            params![account_id, id],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(0))
}

pub fn facility_levels(conn: &Connection, account_id: &str) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(level), 0) FROM facility_upgrades WHERE account_id = ?1",
        params![account_id],
        |row| row.get(0),
    )?)
}

/// Spends gold to raise one facility by one level. Returns the new level.
pub fn upgrade_facility(conn: &Connection, account_id: &str, id: &str, now: i64) -> AppResult<i64> {
    let def = facility(id).ok_or_else(|| AppError::msg("その施設は存在しません"))?;
    let level = facility_level(conn, account_id, id)?;
    if level >= FACILITY_MAX_LEVEL {
        return Err(AppError::msg("この施設は最大まで強化済みです"));
    }
    let cost = facility_cost(def, level);
    let gold: i64 = conn.query_row(
        "SELECT gold FROM wallet WHERE account_id = ?1",
        params![account_id],
        |row| row.get(0),
    )?;
    if gold < cost {
        return Err(AppError::msg(format!(
            "ゴールドが足りません（必要 {}G / 所持 {}G）",
            cost, gold
        )));
    }
    let next = level + 1;
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE wallet SET gold = gold - ?1 WHERE account_id = ?2",
        params![cost, account_id],
    )?;
    tx.execute(
        "INSERT INTO facility_upgrades (account_id, facility_id, level) VALUES (?1, ?2, ?3)
         ON CONFLICT(account_id, facility_id) DO UPDATE SET level = excluded.level",
        params![account_id, id, next],
    )?;
    tx.commit()?;
    let _ = now;
    Ok(next)
}

pub fn decoration(id: &str) -> Option<&'static DecorationDef> {
    DECORATIONS.iter().find(|d| d.id == id)
}

pub fn ensure_building(
    conn: &Connection,
    repository_id: i64,
    language: Option<&str>,
) -> AppResult<()> {
    conn.execute(
        "INSERT OR IGNORE INTO buildings (repository_id, language, level, rewarded_commits)
         VALUES (?1, ?2, 0, 0)",
        params![repository_id, language],
    )?;
    Ok(())
}

pub fn recompute_level(conn: &Connection, repository_id: i64) -> AppResult<i64> {
    let scale = growth_scale(&Settings::load(conn)?);
    let rewarded: i64 = conn.query_row(
        "SELECT rewarded_commits FROM buildings WHERE repository_id = ?1",
        params![repository_id],
        |row| row.get(0),
    )?;
    let level = level_for(rewarded, scale);
    conn.execute(
        "UPDATE buildings SET level = ?1 WHERE repository_id = ?2",
        params![level, repository_id],
    )?;
    Ok(level)
}

/// Recomputes every building's level from its stored commit count. Used when
/// the balance preset changes; gold, decorations and history are untouched.
pub fn recalculate_levels(conn: &Connection) -> AppResult<usize> {
    let scale = growth_scale(&Settings::load(conn)?);
    let rows = {
        let mut stmt = conn.prepare("SELECT repository_id, rewarded_commits FROM buildings")?;
        let mapped =
            stmt.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))?;
        mapped.collect::<Result<Vec<_>, _>>()?
    };
    for (repository_id, rewarded) in &rows {
        conn.execute(
            "UPDATE buildings SET level = ?1 WHERE repository_id = ?2",
            params![level_for(*rewarded, scale), repository_id],
        )?;
    }
    Ok(rows.len())
}

/// Records an activity event and awards gold exactly once.
///
/// The event row, the ledger row and the wallet update happen in the caller's
/// transaction. Re-inserting the same `event_key` (same commit SHA, same PR
/// merge, same issue close, same release) is a no-op.
#[allow(clippy::too_many_arguments)]
pub fn record_event(
    conn: &Connection,
    account_id: &str,
    repository_id: i64,
    event_key: &str,
    kind: &str,
    occurred_at: i64,
    gold: i64,
    title: Option<&str>,
    number: Option<i64>,
    now: i64,
) -> AppResult<bool> {
    let inserted = conn.execute(
        "INSERT OR IGNORE INTO activity_events
             (event_key, repository_id, kind, number, title, occurred_at, gold, rewarded)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0)",
        params![
            event_key,
            repository_id,
            kind,
            number,
            title,
            occurred_at,
            gold
        ],
    )?;
    if inserted == 0 {
        return Ok(false);
    }

    let rewarded = conn.execute(
        "INSERT OR IGNORE INTO reward_ledger
             (event_key, repository_id, kind, gold, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![event_key, repository_id, kind, gold, now],
    )?;
    if rewarded == 0 {
        return Ok(false);
    }

    conn.execute(
        "UPDATE wallet SET gold = gold + ?1 WHERE account_id = ?2",
        params![gold, account_id],
    )?;
    conn.execute(
        "UPDATE activity_events SET rewarded = 1 WHERE event_key = ?1",
        params![event_key],
    )?;

    if kind == "commit" {
        ensure_building(conn, repository_id, None)?;
        conn.execute(
            "UPDATE buildings
             SET rewarded_commits = rewarded_commits + 1,
                 last_growth_at = MAX(COALESCE(last_growth_at, 0), ?1)
             WHERE repository_id = ?2",
            params![occurred_at, repository_id],
        )?;
        recompute_level(conn, repository_id)?;
    }

    Ok(true)
}

/// Effective kind of one building: the manual override when valid, else the
/// automatic classification. Mirrors the rule used by the state views.
fn effective_kind(conn: &Connection, repository_id: i64) -> AppResult<&'static str> {
    let (language, name): (Option<String>, String) = conn.query_row(
        "SELECT b.language, r.name FROM buildings b
         JOIN repositories r ON r.id = b.repository_id
         WHERE b.repository_id = ?1",
        params![repository_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let manual: Option<String> = conn
        .query_row(
            "SELECT kind FROM building_kinds WHERE repository_id = ?1",
            params![repository_id],
            |row| row.get(0),
        )
        .optional()?;
    let mut kind = crate::kinds::classify(language.as_deref(), &name);
    if let Some(manual) = manual {
        if let Some((id, _)) = crate::kinds::KINDS
            .iter()
            .find(|(id, _)| *id == manual.as_str())
        {
            kind = id;
        }
    }
    Ok(kind)
}

/// Applies one evolution choice, charging its gold cost.
pub fn evolve(
    conn: &Connection,
    repository_id: i64,
    tier: i64,
    branch: &str,
    now: i64,
) -> AppResult<()> {
    let kind = effective_kind(conn, repository_id)?;
    let (path, choice) = crate::evolutions::choice(kind, tier, branch)
        .ok_or_else(|| AppError::msg("この建物では選べない進化です"))?;
    let level: i64 = conn.query_row(
        "SELECT level FROM buildings WHERE repository_id = ?1",
        params![repository_id],
        |row| row.get(0),
    )?;
    if level < path.required_level {
        return Err(AppError::msg(format!(
            "レベル {} から選べます（現在 Lv {}）",
            path.required_level, level
        )));
    }
    let already: Option<String> = conn
        .query_row(
            "SELECT branch FROM building_evolution WHERE repository_id = ?1 AND tier = ?2",
            params![repository_id, tier],
            |row| row.get(0),
        )
        .optional()?;
    if already.is_some() {
        return Err(AppError::msg("この段階はすでに進化しています"));
    }
    let account_id: String = conn.query_row(
        "SELECT account_id FROM repositories WHERE id = ?1",
        params![repository_id],
        |row| row.get(0),
    )?;
    let gold: i64 = conn.query_row(
        "SELECT gold FROM wallet WHERE account_id = ?1",
        params![account_id],
        |row| row.get(0),
    )?;
    if gold < choice.cost {
        return Err(AppError::msg(format!(
            "ゴールドが足りません（必要 {}G / 所持 {}G）",
            choice.cost, gold
        )));
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE wallet SET gold = gold - ?1 WHERE account_id = ?2",
        params![choice.cost, account_id],
    )?;
    tx.execute(
        "INSERT INTO building_evolution (repository_id, tier, branch, bonus_percent, chosen_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![repository_id, tier, branch, choice.bonus_percent, now],
    )?;
    tx.commit()?;
    Ok(())
}

/// Gold awarded for one seasonal harvest.
pub const SEASONAL_GOLD: i64 = 60;

/// Collects today's seasonal item once. The season is part of the record so a
/// collection keeps its meaning after the calendar moves on.
pub fn collect_seasonal(
    conn: &Connection,
    account_id: &str,
    season: &str,
    item_id: &str,
    day: &str,
    now: i64,
) -> AppResult<i64> {
    if crate::seasons::item(season, item_id).is_none() {
        return Err(AppError::msg("この季節の実りではありません"));
    }
    let collected: i64 = conn.query_row(
        "SELECT COUNT(*) FROM seasonal_collectibles WHERE account_id = ?1 AND day = ?2",
        params![account_id, day],
        |row| row.get(0),
    )?;
    if collected > 0 {
        return Err(AppError::msg("今日はもう集めました"));
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO seasonal_collectibles (account_id, day, season, item_id, gold, collected_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![account_id, day, season, item_id, SEASONAL_GOLD, now],
    )?;
    tx.execute(
        "UPDATE wallet SET gold = gold + ?1 WHERE account_id = ?2",
        params![SEASONAL_GOLD, account_id],
    )?;
    tx.commit()?;
    Ok(SEASONAL_GOLD)
}

/// Total gold per hour from all owned buildings, boosted by decorations.
///
/// Evolved buildings multiply their own level by their evolution bonus, so the
/// village can keep growing after every building reaches a high level.
pub fn current_rate(conn: &Connection, account_id: &str) -> AppResult<f64> {
    let total_levels: f64 = conn.query_row(
        "SELECT COALESCE(SUM(b.level * (1.0 + COALESCE(ev.bonus, 0) / 100.0)), 0)
         FROM buildings b
         JOIN repositories r ON r.id = b.repository_id
         LEFT JOIN (
             SELECT repository_id, SUM(bonus_percent) AS bonus
             FROM building_evolution
             GROUP BY repository_id
         ) ev ON ev.repository_id = b.repository_id
         WHERE r.account_id = ?1 AND r.selected = 1",
        params![account_id],
        |row| row.get(0),
    )?;
    let owned: i64 = conn.query_row(
        "SELECT COUNT(*) FROM decorations WHERE account_id = ?1",
        params![account_id],
        |row| row.get(0),
    )?;
    let settings = Settings::load(conn)?;
    Ok(total_levels
        * GOLD_PER_LEVEL_HOUR
        * crate::achievements::decoration_multiplier(owned)
        * renown_multiplier(settings.i64("renown"))
        * facility_bonus(facility_levels(conn, account_id)?))
}

/// Applies offline/online production up to now.
///
/// * Elapsed time is clamped to `[0, 24h]`, so a clock rollback pays nothing
///   and a long shutdown does not accumulate more than one day.
/// * The rate used for the elapsed window is the rate stored at the previous
///   tick, so growth from a sync that just happened is not paid retroactively.
/// * The wallet is the single source of truth; restarting cannot pay twice.
pub fn tick_production(conn: &Connection, account_id: &str, now: i64) -> AppResult<i64> {
    let row: Option<(i64, i64, f64)> = conn
        .query_row(
            "SELECT gold, last_tick_at, last_tick_rate FROM wallet WHERE account_id = ?1",
            params![account_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((_gold, last_tick_at, last_tick_rate)) = row else {
        return Ok(0);
    };

    let elapsed = (now - last_tick_at).clamp(0, OFFLINE_CAP_SECS);
    let earned = ((last_tick_rate.max(0.0) * elapsed as f64) / 3600.0).floor() as i64;
    let new_rate = current_rate(conn, account_id)?;

    conn.execute(
        "UPDATE wallet SET gold = gold + ?1, last_tick_at = ?2, last_tick_rate = ?3
         WHERE account_id = ?4",
        params![earned, now, new_rate, account_id],
    )?;
    Ok(earned)
}

pub fn buy_decoration(conn: &Connection, account_id: &str, id: &str, now: i64) -> AppResult<i64> {
    let def = decoration(id).ok_or_else(|| AppError::msg("その装飾は存在しません"))?;
    let spec = crate::villages::specialization(conn, account_id)?;
    let cost = (def.cost * crate::villages::decoration_percent(&spec) / 100).max(1);
    let owned: i64 = conn.query_row(
        "SELECT COUNT(*) FROM decorations WHERE account_id = ?1 AND decoration_id = ?2",
        params![account_id, id],
        |row| row.get(0),
    )?;
    if owned > 0 {
        return Err(AppError::msg("その装飾はすでに解放済みです"));
    }
    let gold: i64 = conn.query_row(
        "SELECT gold FROM wallet WHERE account_id = ?1",
        params![account_id],
        |row| row.get(0),
    )?;
    if gold < cost {
        return Err(AppError::msg(format!(
            "ゴールドが足りません（必要 {}G / 所持 {}G）",
            cost, gold
        )));
    }

    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE wallet SET gold = gold - ?1 WHERE account_id = ?2",
        params![cost, account_id],
    )?;
    tx.execute(
        "INSERT INTO decorations (account_id, decoration_id, purchased_at) VALUES (?1, ?2, ?3)",
        params![account_id, id, now],
    )?;
    tx.commit()?;
    Ok(gold - cost)
}

/// Long-term gold sink: extra plots beside the village. The cost grows 1.6x
/// per plot so late-game gold has somewhere meaningful to go.
pub const LAND_BASE_COST: i64 = 600;
pub const LAND_MAX_PLOTS: i64 = 4;

pub fn land_plots(conn: &Connection, account_id: &str) -> AppResult<i64> {
    Ok(conn
        .query_row(
            "SELECT plots FROM village_land WHERE account_id = ?1",
            params![account_id],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(0))
}

pub fn land_cost(plots: i64) -> i64 {
    (LAND_BASE_COST as f64 * 1.6_f64.powi(plots.clamp(0, LAND_MAX_PLOTS) as i32)).round() as i64
}

pub fn buy_land(conn: &Connection, account_id: &str, now: i64) -> AppResult<i64> {
    let plots = land_plots(conn, account_id)?;
    if plots >= LAND_MAX_PLOTS {
        return Err(AppError::msg("土地はこれ以上購入できません"));
    }
    let cost = land_cost(plots);
    let gold: i64 = conn.query_row(
        "SELECT gold FROM wallet WHERE account_id = ?1",
        params![account_id],
        |row| row.get(0),
    )?;
    if gold < cost {
        return Err(AppError::msg(format!(
            "ゴールドが足りません（必要 {}G / 所持 {}G）",
            cost, gold
        )));
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE wallet SET gold = gold - ?1 WHERE account_id = ?2",
        params![cost, account_id],
    )?;
    tx.execute(
        "INSERT INTO village_land (account_id, plots, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(account_id) DO UPDATE SET plots = excluded.plots, updated_at = excluded.updated_at",
        params![account_id, plots + 1, now],
    )?;
    tx.commit()?;
    Ok(plots + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn seed_repo(conn: &Connection, account: &str, id: i64) -> AppResult<()> {
        conn.execute(
            "INSERT INTO repositories
                (id, account_id, owner, name, full_name, language, private, default_branch,
                 html_url, pushed_at, selected, available, added_at)
             VALUES (?1, ?2, 'o', 'n', 'o/n', 'Go', 0, 'main', 'https://github.com/o/n', 0, 1, 1, 0)",
            params![id, account],
        )?;
        ensure_building(conn, id, Some("Go"))?;
        Ok(())
    }

    #[test]
    fn levels_follow_the_spec_thresholds() {
        assert_eq!(level_for(0, 1.0), 0);
        assert_eq!(level_for(1, 1.0), 1);
        assert_eq!(level_for(9, 1.0), 1);
        assert_eq!(level_for(10, 1.0), 2);
        assert_eq!(level_for(29, 1.0), 2);
        assert_eq!(level_for(30, 1.0), 3);
        assert_eq!(level_for(100, 1.0), 4);
        assert_eq!(level_for(300, 1.0), 5);
        assert_eq!(level_for(1000, 1.0), 6);
        assert_eq!(level_for(1500, 1.0), 7);
        assert_eq!(level_for(2250, 1.0), 8);
    }

    #[test]
    fn level_thresholds_never_shrink_and_do_not_overflow() {
        let mut prev = 0;
        for level in 0..80 {
            let t = next_threshold(level, 1.0);
            assert!(t > prev, "threshold at level {level} must grow");
            prev = t;
        }
        assert_eq!(next_threshold(500, 1.0), i64::MAX);
    }

    #[test]
    fn heavy_preset_slows_growth_without_touching_history() {
        assert_eq!(next_threshold(0, 4.0), 4);
        assert_eq!(next_threshold(1, 4.0), 40);
        assert_eq!(level_for(1000, 1.0), 6);
        assert_eq!(level_for(1000, 4.0), 4);
        // A nonsensical scale falls back to the standard curve instead of
        // zeroing every threshold.
        assert_eq!(level_for(1000, 0.0), 6);

        let conn = db::open_memory().unwrap();
        db::ensure_account(&conn, "octocat", None, None).unwrap();
        seed_repo(&conn, "octocat", 1).unwrap();
        conn.execute(
            "UPDATE buildings SET level = 4, rewarded_commits = 100 WHERE repository_id = 1",
            [],
        )
        .unwrap();
        db::set_setting(&conn, "balance_preset", "heavy").unwrap();

        assert_eq!(recalculate_levels(&conn).unwrap(), 1);
        let (level, rewarded): (i64, i64) = conn
            .query_row(
                "SELECT level, rewarded_commits FROM buildings WHERE repository_id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(level, 2);
        assert_eq!(rewarded, 100);
    }

    #[test]
    fn duplicate_event_awards_gold_once() {
        let conn = db::open_memory().unwrap();
        db::ensure_account(&conn, "octocat", None, None).unwrap();
        seed_repo(&conn, "octocat", 1).unwrap();
        let rewards = Rewards {
            commit: 10,
            pr_merge: 50,
            issue_closed: 30,
            release: 200,
        };

        let first = record_event(
            &conn,
            "octocat",
            1,
            "commit:1:abc",
            "commit",
            100,
            10,
            None,
            None,
            100,
        )
        .unwrap();
        let second = record_event(
            &conn,
            "octocat",
            1,
            "commit:1:abc",
            "commit",
            100,
            10,
            None,
            None,
            200,
        )
        .unwrap();
        assert!(first);
        assert!(!second);

        let gold: i64 = conn
            .query_row(
                "SELECT gold FROM wallet WHERE account_id='octocat'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let ledger: i64 = conn
            .query_row("SELECT COUNT(*) FROM reward_ledger", [], |r| r.get(0))
            .unwrap();
        let rewarded_commits: i64 = conn
            .query_row(
                "SELECT rewarded_commits FROM buildings WHERE repository_id=1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(gold, 10);
        assert_eq!(ledger, 1);
        assert_eq!(rewarded_commits, 1);
        assert_eq!(rewards.commit, 10);
    }

    #[test]
    fn pr_issue_and_release_rewards_do_not_grow_buildings() {
        let conn = db::open_memory().unwrap();
        db::ensure_account(&conn, "octocat", None, None).unwrap();
        seed_repo(&conn, "octocat", 1).unwrap();

        record_event(
            &conn,
            "octocat",
            1,
            "pr:1:7:merged",
            "pr_merge",
            100,
            50,
            Some("PR"),
            Some(7),
            100,
        )
        .unwrap();
        record_event(
            &conn,
            "octocat",
            1,
            "issue:1:9:closed",
            "issue_closed",
            110,
            30,
            Some("Issue"),
            Some(9),
            110,
        )
        .unwrap();
        record_event(
            &conn,
            "octocat",
            1,
            "release:1:3",
            "release",
            120,
            200,
            Some("v1"),
            None,
            120,
        )
        .unwrap();

        let gold: i64 = conn
            .query_row(
                "SELECT gold FROM wallet WHERE account_id='octocat'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let rewarded_commits: i64 = conn
            .query_row(
                "SELECT rewarded_commits FROM buildings WHERE repository_id=1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(gold, 280);
        assert_eq!(rewarded_commits, 0);
    }

    #[test]
    fn offline_production_is_capped_and_uses_stored_rate() {
        let conn = db::open_memory().unwrap();
        db::ensure_account(&conn, "octocat", None, None).unwrap();
        seed_repo(&conn, "octocat", 1).unwrap();
        record_event(
            &conn,
            "octocat",
            1,
            "commit:1:a",
            "commit",
            0,
            10,
            None,
            None,
            0,
        )
        .unwrap();
        let rate = current_rate(&conn, "octocat").unwrap();
        assert_eq!(rate, 1.0);
        conn.execute(
            "UPDATE wallet SET last_tick_at = 0, last_tick_rate = 1.0, gold = 0 WHERE account_id='octocat'",
            [],
        ).unwrap();

        // 25 hours later pays at most 24 hours.
        let earned = tick_production(&conn, "octocat", 25 * 3600).unwrap();
        assert_eq!(earned, 24);
        let gold: i64 = conn
            .query_row(
                "SELECT gold FROM wallet WHERE account_id='octocat'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(gold, 24);

        // A clock rollback pays zero and does not get stuck in the future.
        let earned = tick_production(&conn, "octocat", 10).unwrap();
        assert_eq!(earned, 0);
        let last_tick: i64 = conn
            .query_row("SELECT last_tick_at FROM wallet", [], |r| r.get(0))
            .unwrap();
        assert_eq!(last_tick, 10);
    }

    #[test]
    fn new_buildings_do_not_pay_for_past_time() {
        let conn = db::open_memory().unwrap();
        db::ensure_account(&conn, "octocat", None, None).unwrap();
        seed_repo(&conn, "octocat", 1).unwrap();
        record_event(
            &conn,
            "octocat",
            1,
            "commit:1:a",
            "commit",
            0,
            10,
            None,
            None,
            0,
        )
        .unwrap();
        conn.execute(
            "UPDATE wallet SET last_tick_at = 0, last_tick_rate = 0, gold = 0",
            [],
        )
        .unwrap();
        // No production at the previous tick, even though a level now exists.
        let earned = tick_production(&conn, "octocat", 3600).unwrap();
        assert_eq!(earned, 0);
        let rate: f64 = conn
            .query_row("SELECT last_tick_rate FROM wallet", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rate, 1.0);
    }

    #[test]
    fn commerce_makes_decorations_cheaper() {
        let conn = db::open_memory().unwrap();
        db::ensure_account(&conn, "octocat", None, None).unwrap();
        crate::villages::ensure(&conn, "octocat", 0).unwrap();
        conn.execute(
            "UPDATE wallet SET gold = 1000 WHERE account_id='octocat'",
            [],
        )
        .unwrap();
        crate::villages::set_specialization(&conn, "octocat", "commerce").unwrap();
        let left = buy_decoration(&conn, "octocat", "lamp", 0).unwrap();
        assert_eq!(left, 1000 - 300 * 85 / 100);
    }

    #[test]
    fn scale_rewards_follows_the_city_policy() {
        let rewards = Rewards {
            commit: 100,
            pr_merge: 50,
            issue_closed: 30,
            release: 200,
        };
        let industry = scale_rewards(rewards.clone(), "industry");
        assert_eq!(industry.commit, 115);
        assert_eq!(industry.pr_merge, 57);
        assert_eq!(scale_rewards(rewards, "none").commit, 100);
    }

    #[test]
    fn decoration_purchase_validates_funds_and_ownership() {
        let conn = db::open_memory().unwrap();
        db::ensure_account(&conn, "octocat", None, None).unwrap();
        let err = buy_decoration(&conn, "octocat", "lamp", 0).unwrap_err();
        assert!(err.to_string().contains("ゴールドが足りません"));
        conn.execute(
            "UPDATE wallet SET gold = 1000 WHERE account_id='octocat'",
            [],
        )
        .unwrap();
        let left = buy_decoration(&conn, "octocat", "lamp", 0).unwrap();
        assert_eq!(left, 700);
        let err = buy_decoration(&conn, "octocat", "lamp", 0).unwrap_err();
        assert!(err.to_string().contains("すでに解放済み"));
    }

    fn add_commits(conn: &Connection, repo_id: i64, count: i64) -> AppResult<()> {
        let start: i64 = conn.query_row(
            "SELECT COUNT(*) FROM commits WHERE repository_id = ?1",
            params![repo_id],
            |row| row.get(0),
        )?;
        let tx = conn.unchecked_transaction()?;
        for i in 0..count {
            tx.execute(
                "INSERT OR IGNORE INTO commits
                    (repository_id, sha, message, authored_at, rewardable)
                 VALUES (?1, ?2, 'c', ?3, 1)",
                params![
                    repo_id,
                    format!("sha-{repo_id}-{}", start + i),
                    1_700_000_000 + i
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    #[test]
    fn facility_upgrades_cost_double_and_stop_at_max() {
        let conn = db::open_memory().unwrap();
        db::ensure_account(&conn, "alice", None, None).unwrap();
        conn.execute("UPDATE wallet SET gold = 100000", []).unwrap();
        let library = facility("library").unwrap();
        assert_eq!(facility_cost(library, 0), 400);
        assert_eq!(facility_cost(library, 1), 800);
        assert_eq!(facility_cost(library, 4), 6400);
        assert_eq!(facility_cost(library, 5), i64::MAX);

        assert_eq!(upgrade_facility(&conn, "alice", "library", 1).unwrap(), 1);
        let gold: i64 = conn
            .query_row("SELECT gold FROM wallet", [], |row| row.get(0))
            .unwrap();
        assert_eq!(gold, 99_600);
        for expected in 2..=FACILITY_MAX_LEVEL {
            assert_eq!(
                upgrade_facility(&conn, "alice", "library", 1).unwrap(),
                expected
            );
        }
        assert!(upgrade_facility(&conn, "alice", "library", 1).is_err());
    }

    #[test]
    fn facility_upgrade_rejects_insufficient_gold_and_unknown_ids() {
        let conn = db::open_memory().unwrap();
        db::ensure_account(&conn, "alice", None, None).unwrap();
        assert!(upgrade_facility(&conn, "alice", "library", 1).is_err());
        assert!(upgrade_facility(&conn, "alice", "nope", 1).is_err());
        assert!(facility_bonus(0) == 1.0);
        assert!((facility_bonus(2) - 1.06).abs() < 1e-9);
    }

    #[test]
    fn facility_bonus_is_reflected_in_the_rate() {
        let conn = db::open_memory().unwrap();
        db::ensure_account(&conn, "alice", None, None).unwrap();
        seed_repo(&conn, "alice", 1).unwrap();
        conn.execute("UPDATE wallet SET gold = 10000", []).unwrap();
        conn.execute("UPDATE buildings SET level = 10", []).unwrap();
        let before = current_rate(&conn, "alice").unwrap();
        upgrade_facility(&conn, "alice", "library", 1).unwrap();
        let after = current_rate(&conn, "alice").unwrap();
        assert!((after - before * 1.03).abs() < 1e-9);
    }

    #[test]
    fn prestige_requires_fresh_commits_and_only_resets_economy() {
        let conn = db::open_memory().unwrap();
        seed_repo(&conn, "alice", 1).unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO wallet (account_id, gold, last_tick_at, last_tick_rate)
             VALUES ('alice', 0, 0, 0)",
            [],
        )
        .unwrap();
        add_commits(&conn, 1, 4_999).unwrap();
        assert!(prestige(&conn, "alice", 1_700_000_000).is_err());

        conn.execute("UPDATE wallet SET gold = 1234", []).unwrap();
        conn.execute(
            "INSERT INTO decorations (account_id, decoration_id, purchased_at)
             VALUES ('alice', 'lamp', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO achievements (account_id, achievement_id, unlocked_at)
             VALUES ('alice', 'first-commit', 1)",
            [],
        )
        .unwrap();

        add_commits(&conn, 1, 1).unwrap();
        let gain = prestige(&conn, "alice", 1_700_100_000).unwrap();
        assert!(gain >= 10);
        let gold: i64 = conn
            .query_row("SELECT gold FROM wallet", [], |row| row.get(0))
            .unwrap();
        assert_eq!(gold, 0);
        let decorations: i64 = conn
            .query_row("SELECT COUNT(*) FROM decorations", [], |row| row.get(0))
            .unwrap();
        assert_eq!(decorations, 0);
        let achievements: i64 = conn
            .query_row("SELECT COUNT(*) FROM achievements", [], |row| row.get(0))
            .unwrap();
        assert_eq!(achievements, 1);
        let total: i64 = conn
            .query_row("SELECT COUNT(*) FROM commits", [], |row| row.get(0))
            .unwrap();
        assert_eq!(total, 5_000);

        // The next prestige needs another 5,000 commits, not the same 5,000.
        assert!(prestige(&conn, "alice", 1_700_100_001).is_err());
        let settings = Settings::load(&conn).unwrap();
        assert_eq!(settings.i64("prestige_count"), 1);
        assert_eq!(settings.i64("renown"), gain);
    }

    #[test]
    fn renown_boosts_production_and_gain_never_goes_negative() {
        assert!((renown_multiplier(0) - 1.0).abs() < 1e-9);
        assert!((renown_multiplier(10) - 1.5).abs() < 1e-9);
        assert_eq!(prestige_gain(5_000, 0), 15);
        assert_eq!(prestige_gain(10_000, 1), 15);
        assert_eq!(prestige_gain(0, 5), 10);
    }

    #[test]
    fn balance_simulation_for_10_100_1000_commits_per_day() {
        for per_day in [10i64, 100, 1000] {
            let conn = db::open_memory().unwrap();
            db::ensure_account(&conn, "octocat", None, None).unwrap();
            let repo_count = 100;
            for repo in 0..repo_count {
                seed_repo(&conn, "octocat", repo).unwrap();
            }
            let days = 365;
            let tx = conn.unchecked_transaction().unwrap();
            for day in 0..days {
                for i in 0..per_day {
                    let repo = (day * per_day + i) % repo_count;
                    let key = format!("commit:{repo}:{day}-{i}");
                    record_event(
                        &tx,
                        "octocat",
                        repo,
                        &key,
                        "commit",
                        day * 86400,
                        10,
                        None,
                        None,
                        day * 86400,
                    )
                    .unwrap();
                }
            }
            tx.commit().unwrap();

            let total: i64 = conn
                .query_row("SELECT COUNT(*) FROM reward_ledger", [], |r| r.get(0))
                .unwrap();
            let gold: i64 = conn
                .query_row("SELECT gold FROM wallet", [], |r| r.get(0))
                .unwrap();
            assert_eq!(total, per_day * days);
            assert_eq!(gold, per_day * days * 10);
            assert!(gold > 0 && gold < i64::MAX / 2);

            let max_level: i64 = conn
                .query_row("SELECT MAX(level) FROM buildings", [], |r| r.get(0))
                .unwrap();
            assert!(max_level >= 1, "buildings should grow for {per_day}/day");
            if per_day == 1000 {
                assert!(max_level >= 4, "1000/day should reach a high level");
            }
        }
    }

    #[test]
    fn seasonal_harvest_pays_once_per_day() {
        let conn = db::open_memory().unwrap();
        db::ensure_account(&conn, "octocat", None, None).unwrap();
        let gold =
            collect_seasonal(&conn, "octocat", "spring", "sakura", "2026-04-01", 10).unwrap();
        assert_eq!(gold, 60);
        let wallet: i64 = conn
            .query_row(
                "SELECT gold FROM wallet WHERE account_id='octocat'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(wallet, 60);
        assert!(collect_seasonal(&conn, "octocat", "spring", "sakura", "2026-04-01", 11).is_err());
        assert!(collect_seasonal(&conn, "octocat", "spring", "sakura", "2026-04-02", 12).is_ok());
        assert!(collect_seasonal(&conn, "octocat", "summer", "sakura", "2026-04-03", 13).is_err());
    }

    #[test]
    fn evolutions_check_level_gold_and_unique_tiers() {
        let conn = db::open_memory().unwrap();
        db::ensure_account(&conn, "octocat", None, None).unwrap();
        seed_repo(&conn, "octocat", 1).unwrap();
        let err = evolve(&conn, 1, 1, "forge", 10).unwrap_err();
        assert!(err.to_string().contains("Lv 0"), "{err}");
        conn.execute(
            "UPDATE buildings SET level = 3, rewarded_commits = 30 WHERE repository_id = 1",
            [],
        )
        .unwrap();
        let err = evolve(&conn, 1, 1, "forge", 10).unwrap_err();
        assert!(err.to_string().contains("400G"), "{err}");
        conn.execute(
            "UPDATE wallet SET gold = 5000 WHERE account_id = 'octocat'",
            [],
        )
        .unwrap();
        evolve(&conn, 1, 1, "forge", 10).unwrap();
        let gold: i64 = conn
            .query_row(
                "SELECT gold FROM wallet WHERE account_id = 'octocat'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(gold, 4600);
        assert!(evolve(&conn, 1, 1, "laboratory", 11).is_err());
        let rate = current_rate(&conn, "octocat").unwrap();
        assert!((rate - 3.0 * 1.05).abs() < 1e-6, "{rate}");
        assert!(evolve(&conn, 1, 2, "factory", 12).is_err());
        assert!(evolve(&conn, 1, 2, "nope", 12).is_err());
        let bonus: i64 = conn
            .query_row(
                "SELECT SUM(bonus_percent) FROM building_evolution WHERE repository_id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(bonus, 5);
    }

    #[test]
    fn land_purchases_charge_gold_and_stop_at_the_cap() {
        let conn = db::open_memory().unwrap();
        db::ensure_account(&conn, "octocat", None, None).unwrap();
        assert_eq!(land_cost(0), 600);
        let err = buy_land(&conn, "octocat", 10).unwrap_err();
        assert!(err.to_string().contains("ゴールド"), "{err}");
        conn.execute(
            "UPDATE wallet SET gold = 10000 WHERE account_id = 'octocat'",
            [],
        )
        .unwrap();
        assert_eq!(buy_land(&conn, "octocat", 10).unwrap(), 1);
        let gold: i64 = conn
            .query_row(
                "SELECT gold FROM wallet WHERE account_id = 'octocat'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(gold, 9400);
        assert_eq!(land_plots(&conn, "octocat").unwrap(), 1);
        assert_eq!(land_cost(1), 960);
        for _ in 1..LAND_MAX_PLOTS {
            buy_land(&conn, "octocat", 10).unwrap();
        }
        assert_eq!(land_plots(&conn, "octocat").unwrap(), LAND_MAX_PLOTS);
        let err = buy_land(&conn, "octocat", 10).unwrap_err();
        assert!(err.to_string().contains("これ以上"), "{err}");
    }
}
