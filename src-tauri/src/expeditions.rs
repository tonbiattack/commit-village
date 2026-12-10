//! Idle roguelike expeditions.
//!
//! A small party of the user's villagers walks out for a minute or two. The run
//! is planned deterministically when it starts, and lazily advanced whenever the
//! frontend asks for its state. Nothing runs in the background, so restarting
//! the app neither loses nor duplicates progress.
//!
//! Failure is never permanent: the party returns, keeps every villager and keeps
//! a part of the materials. Villagers are cosmetic records, so an expedition can
//! never affect real AI work.

use std::collections::BTreeMap;

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::error::{AppError, AppResult};

pub const MAX_PARTY: usize = 3;
pub const STEP_COUNT: i64 = 4;

pub struct DestinationDef {
    pub id: &'static str,
    pub duration: i64,
    pub material: &'static str,
    pub gold: i64,
    pub monster: i64,
}

pub const DESTINATIONS: [DestinationDef; 3] = [
    DestinationDef {
        id: "forest",
        duration: 60,
        material: "wood",
        gold: 45,
        monster: 14,
    },
    DestinationDef {
        id: "ruins",
        duration: 80,
        material: "cloth",
        gold: 70,
        monster: 24,
    },
    DestinationDef {
        id: "cavern",
        duration: 100,
        material: "ore",
        gold: 110,
        monster: 34,
    },
];

#[derive(Debug, Clone, Copy)]
pub struct PolicyDef {
    pub id: &'static str,
    /// Percent of the destination gold a successful run pays.
    pub reward_percent: i64,
    /// Party power modifier. Bold runs trade safety for loot.
    pub power: i64,
}

pub const POLICIES: [PolicyDef; 3] = [
    PolicyDef {
        id: "safe",
        reward_percent: 80,
        power: 10,
    },
    PolicyDef {
        id: "standard",
        reward_percent: 100,
        power: 0,
    },
    PolicyDef {
        id: "bold",
        reward_percent: 140,
        power: -8,
    },
];

pub struct GearDef {
    pub id: &'static str,
    pub cost: i64,
    pub power: i64,
    pub material_bonus: i64,
}

pub const GEAR: [GearDef; 3] = [
    GearDef {
        id: "map",
        cost: 320,
        power: 8,
        material_bonus: 1,
    },
    GearDef {
        id: "torch",
        cost: 480,
        power: 6,
        material_bonus: 0,
    },
    GearDef {
        id: "medkit",
        cost: 700,
        power: 12,
        material_bonus: 1,
    },
];

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    pub at: i64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunView {
    pub id: i64,
    pub destination: String,
    pub policy: String,
    pub party: Vec<String>,
    pub status: String,
    pub started_at: i64,
    pub ends_at: i64,
    pub step: i64,
    pub log: Vec<LogLine>,
    pub outcome: Option<String>,
    pub reward_gold: Option<i64>,
    pub reward_material: Option<String>,
    pub reward_qty: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DestinationView {
    pub id: String,
    pub duration: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolicyView {
    pub id: String,
    pub reward_percent: i64,
    pub power: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GearView {
    pub id: String,
    pub cost: i64,
    pub power: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpeditionView {
    pub run: Option<RunView>,
    pub materials: BTreeMap<String, i64>,
    pub gear: Vec<String>,
    pub destinations: Vec<DestinationView>,
    pub policies: Vec<PolicyView>,
    pub gear_shop: Vec<GearView>,
}

pub fn destination(id: &str) -> Option<&'static DestinationDef> {
    DESTINATIONS.iter().find(|d| d.id == id)
}

pub fn destination_name(id: &str) -> &'static str {
    match id {
        "forest" => "若草の森",
        "ruins" => "忘れられた遺跡",
        "cavern" => "晶洞の洞窟",
        _ => "村はずれ",
    }
}


pub fn policy(id: &str) -> Option<&'static PolicyDef> {
    POLICIES.iter().find(|p| p.id == id)
}

pub fn gear(id: &str) -> Option<&'static GearDef> {
    GEAR.iter().find(|g| g.id == id)
}

fn job_power(job: &str) -> i64 {
    match job {
        "artisan" => 5,
        "scholar" => 4,
        "explorer" => 6,
        _ => 3,
    }
}

/// A villager's contribution: level and job, never anything GitHub-related.
pub fn villager_power(level: i64, job: &str) -> i64 {
    (level.max(1) * 2) + job_power(job)
}

fn lcg(seed: &mut u64) -> i64 {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    ((*seed >> 33) % 10_000) as i64
}

fn seed_for(account_id: &str, now: i64) -> u64 {
    let mut hash = now as u64 ^ 0x9e3779b97f4a7c15;
    for byte in account_id.bytes() {
        hash = (hash ^ byte as u64).wrapping_mul(1099511628211);
    }
    hash
}

pub struct PartyMember {
    pub name: String,
    pub level: i64,
    pub job: String,
}

pub fn party(conn: &Connection, account_id: &str, ids: &[i64]) -> AppResult<Vec<PartyMember>> {
    let mut out = Vec::new();
    for id in ids {
        let row: Option<(String, i64, String, i64)> = conn
            .query_row(
                "SELECT name, level, job, retired_at FROM villager_agents
                 WHERE id = ?1 AND account_id = ?2",
                params![id, account_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        let Some((name, level, job, retired)) = row else {
            return Err(AppError::msg("パーティに村人が見つかりません"));
        };
        if retired != 0 {
            return Err(AppError::msg(format!("{name} は引退中のため遠征できません")));
        }
        out.push(PartyMember { name, level, job });
    }
    Ok(out)
}

fn owned_gear(conn: &Connection, account_id: &str) -> AppResult<Vec<String>> {
    let mut stmt =
        conn.prepare("SELECT item FROM expedition_gear WHERE account_id = ?1 ORDER BY item")?;
    let rows = stmt.query_map(params![account_id], |row| row.get::<_, String>(0))?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn buy_gear(conn: &Connection, account_id: &str, item: &str) -> AppResult<()> {
    let def = gear(item).ok_or_else(|| AppError::msg("その装備は存在しません"))?;
    if owned_gear(conn, account_id)?.iter().any(|owned| owned == item) {
        return Err(AppError::msg("その装備はすでに持っています"));
    }
    let gold: i64 = conn.query_row(
        "SELECT gold FROM wallet WHERE account_id = ?1",
        params![account_id],
        |row| row.get(0),
    )?;
    if gold < def.cost {
        return Err(AppError::msg(format!(
            "ゴールドが足りません（必要 {}G / 所持 {}G）",
            def.cost, gold
        )));
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE wallet SET gold = gold - ?1 WHERE account_id = ?2",
        params![def.cost, account_id],
    )?;
    tx.execute(
        "INSERT INTO expedition_gear (account_id, item) VALUES (?1, ?2)",
        params![account_id, item],
    )?;
    tx.commit()?;
    Ok(())
}

fn running(conn: &Connection, account_id: &str) -> AppResult<Option<RunRow>> {
    Ok(conn
        .query_row(
            "SELECT id, destination, policy, party, started_at, ends_at, step, outcome,
                    reward_gold, reward_material, reward_qty
             FROM expeditions WHERE account_id = ?1 AND status = 'running'
             ORDER BY id DESC LIMIT 1",
            params![account_id],
            |row| {
                Ok(RunRow {
                    id: row.get(0)?,
                    destination: row.get(1)?,
                    policy: row.get(2)?,
                    party: row.get(3)?,
                    started_at: row.get(4)?,
                    ends_at: row.get(5)?,
                    step: row.get(6)?,
                    outcome: row.get(7)?,
                    reward_gold: row.get(8)?,
                    reward_material: row.get(9)?,
                    reward_qty: row.get(10)?,
                })
            },
        )
        .optional()?)
}

struct RunRow {
    id: i64,
    destination: String,
    policy: String,
    party: String,
    started_at: i64,
    ends_at: i64,
    step: i64,
    outcome: Option<String>,
    reward_gold: Option<i64>,
    reward_material: Option<String>,
    reward_qty: Option<i64>,
}

fn party_ids(raw: &str) -> Vec<i64> {
    raw.split(',')
        .filter_map(|part| part.trim().parse::<i64>().ok())
        .collect()
}

fn names_for(conn: &Connection, account_id: &str, ids: &[i64]) -> String {
    let mut names = Vec::new();
    for id in ids {
        let name: Option<String> = conn
            .query_row(
                "SELECT name FROM villager_agents WHERE id = ?1 AND account_id = ?2",
                params![id, account_id],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten();
        names.push(name.unwrap_or_else(|| "村人".to_string()));
    }
    names.join("・")
}

fn start_log(destination: &str, party: &[PartyMember]) -> String {
    let names = party
        .iter()
        .map(|member| member.name.as_str())
        .collect::<Vec<_>>()
        .join("・");
    format!("{names} が{}へ出発した", destination_name(destination))
}

fn step_text(run: &RunRow, step: i64, names: &str) -> String {
    let success = run.outcome.as_deref() == Some("success");
    let dest = destination_name(&run.destination);
    match step {
        1 => match run.policy.as_str() {
            "safe" => format!("{dest}の安全な道を選び、足元を確かめながら進んだ"),
            "bold" => "近道の獣道を突き進んだ。速いが、気配がする".to_string(),
            _ => "分かれ道を、荷物の軽い方へ進んだ".to_string(),
        },
        2 => {
            if success {
                format!("{dest}の番人を退けた。{names} は無事だ")
            } else {
                "強い気配に押され、宝物を諦めて引き返した".to_string()
            }
        }
        3 => {
            if success {
                "古い宝箱を見つけ、使えそうな素材を持ち帰った".to_string()
            } else {
                "道中で拾った素材だけを背負い、村を目指す".to_string()
            }
        }
        4 => {
            if success {
                format!("{names} が村に戻った。遠征は成功だ")
            } else {
                format!("{names} が村に戻った。全員無事で、被害はない")
            }
        }
        _ => String::new(),
    }
}

fn step_at(run: &RunRow, step: i64) -> i64 {
    let span = (run.ends_at - run.started_at).max(1);
    run.started_at + span * step / STEP_COUNT
}

fn append_log(conn: &Connection, id: i64, at: i64, text: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO expedition_log (expedition_id, at, text) VALUES (?1, ?2, ?3)",
        params![id, at, text],
    )?;
    Ok(())
}

/// Advances a running expedition as far as `now` allows. Grants rewards exactly
/// once, in the same transaction that marks the run finished.
pub fn tick(conn: &Connection, account_id: &str, now: i64) -> AppResult<()> {
    for _ in 0..16 {
        let Some(run) = running(conn, account_id)? else {
            return Ok(());
        };
        let names = names_for(conn, account_id, &party_ids(&run.party));
        let mut step = run.step;
        let mut started_any = false;
        while step < STEP_COUNT && step_at(&run, step + 1) <= now {
            let text = step_text(&run, step + 1, &names);
            append_log(conn, run.id, step_at(&run, step + 1), &text)?;
            step += 1;
            started_any = true;
        }
        if step >= STEP_COUNT {
            let tx = conn.unchecked_transaction()?;
            let changed = tx.execute(
                "UPDATE expeditions SET status = 'done', step = ?3, settled_at = ?4
                 WHERE id = ?1 AND account_id = ?2 AND status = 'running'",
                params![run.id, account_id, step, now],
            )?;
            if changed == 1 {
                let gold = run.reward_gold.unwrap_or(0);
                let material = run.reward_material.clone().unwrap_or_default();
                let qty = run.reward_qty.unwrap_or(0);
                if gold > 0 {
                    tx.execute(
                        "UPDATE wallet SET gold = gold + ?1 WHERE account_id = ?2",
                        params![gold, account_id],
                    )?;
                }
                if !material.is_empty() && qty > 0 {
                    tx.execute(
                        "INSERT INTO expedition_materials (account_id, material, qty)
                         VALUES (?1, ?2, ?3)
                         ON CONFLICT(account_id, material) DO UPDATE SET qty = qty + excluded.qty",
                        params![account_id, material, qty],
                    )?;
                }
            }
            tx.commit()?;
            return Ok(());
        }
        if !started_any {
            return Ok(());
        }
        conn.execute(
            "UPDATE expeditions SET step = ?3 WHERE id = ?1 AND account_id = ?2",
            params![run.id, account_id, step],
        )?;
    }
    Ok(())
}

pub fn start(
    conn: &Connection,
    account_id: &str,
    party_ids: &[i64],
    destination_id: &str,
    policy_id: &str,
    gear_ids: &[String],
    now: i64,
) -> AppResult<()> {
    if party_ids.is_empty() || party_ids.len() > MAX_PARTY {
        return Err(AppError::msg("パーティは1〜3人で組んでください"));
    }
    let mut unique = party_ids.to_vec();
    unique.sort_unstable();
    unique.dedup();
    if unique.len() != party_ids.len() {
        return Err(AppError::msg("同じ村人を重複して選べません"));
    }
    let dest = destination(destination_id).ok_or_else(|| AppError::msg("その目的地はありません"))?;
    let polic = policy(policy_id).ok_or_else(|| AppError::msg("その方針はありません"))?;
    let members = party(conn, account_id, party_ids)?;
    if running(conn, account_id)?.is_some() {
        return Err(AppError::msg("すでに遠征中です。帰還を待ってください"));
    }
    let owned = owned_gear(conn, account_id)?;
    let mut gear_power = 0;
    let mut material_bonus = 0;
    for id in gear_ids {
        let def = gear(id).ok_or_else(|| AppError::msg("その装備はありません"))?;
        if !owned.iter().any(|item| item == id) {
            return Err(AppError::msg("持っていない装備は選べません"));
        }
        gear_power += def.power;
        material_bonus += def.material_bonus;
    }
    let base_power: i64 = members
        .iter()
        .map(|member| villager_power(member.level, &member.job))
        .sum();
    let power = base_power + gear_power + polic.power;
    let mut seed = seed_for(account_id, now);
    let monster = dest.monster + lcg(&mut seed) % 8;
    let success = power >= monster;
    let outcome = if success { "success" } else { "failure" };
    let spec = crate::villages::specialization(conn, account_id)?;
    let gold = if success {
        (dest.gold * polic.reward_percent / 100 + lcg(&mut seed) % 15)
            * crate::villages::expedition_percent(&spec)
            / 100
    } else {
        0
    };
    let qty = if success {
        2 + lcg(&mut seed) % 3 + material_bonus
    } else {
        1 + lcg(&mut seed) % 2
    };
    let ends_at = now + dest.duration;
    let party_raw = party_ids
        .iter()
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO expeditions
         (account_id, destination, policy, party, seed, started_at, ends_at, step,
          outcome, reward_gold, reward_material, reward_qty)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?9, ?10, ?11)",
        params![
            account_id,
            dest.id,
            polic.id,
            party_raw,
            seed as i64,
            now,
            ends_at,
            outcome,
            gold,
            dest.material,
            qty
        ],
    )?;
    let id = tx.last_insert_rowid();
    let text = start_log(dest.id, &members);
    tx.execute(
        "INSERT INTO expedition_log (expedition_id, at, text) VALUES (?1, ?2, ?3)",
        params![id, now, text],
    )?;
    tx.commit()?;
    Ok(())
}

fn log_for(conn: &Connection, id: i64) -> AppResult<Vec<LogLine>> {
    let mut stmt =
        conn.prepare("SELECT at, text FROM expedition_log WHERE expedition_id = ?1 ORDER BY id")?;
    let rows = stmt.query_map(params![id], |row| {
        Ok(LogLine {
            at: row.get(0)?,
            text: row.get(1)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn materials(conn: &Connection, account_id: &str) -> AppResult<BTreeMap<String, i64>> {
    let mut stmt =
        conn.prepare("SELECT material, qty FROM expedition_materials WHERE account_id = ?1")?;
    let rows = stmt.query_map(params![account_id], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })?;
    Ok(rows.collect::<Result<BTreeMap<_, _>, _>>()?)
}

fn defs() -> (Vec<DestinationView>, Vec<PolicyView>, Vec<GearView>) {
    (
        DESTINATIONS
            .iter()
            .map(|d| DestinationView {
                id: d.id.to_string(),
                duration: d.duration,
            })
            .collect(),
        POLICIES
            .iter()
            .map(|p| PolicyView {
                id: p.id.to_string(),
                reward_percent: p.reward_percent,
                power: p.power,
            })
            .collect(),
        GEAR
            .iter()
            .map(|g| GearView {
                id: g.id.to_string(),
                cost: g.cost,
                power: g.power,
            })
            .collect(),
    )
}

/// Definitions without any account data, used by demo mode and before login.
pub fn empty_view() -> ExpeditionView {
    let (destinations, policies, gear_shop) = defs();
    ExpeditionView {
        run: None,
        materials: BTreeMap::new(),
        gear: Vec::new(),
        destinations,
        policies,
        gear_shop,
    }
}

pub fn state(conn: &Connection, account_id: &str, now: i64) -> AppResult<ExpeditionView> {
    tick(conn, account_id, now)?;
    let run = conn
        .query_row(
            "SELECT id, destination, policy, party, status, started_at, ends_at, step,
                    outcome, reward_gold, reward_material, reward_qty
             FROM expeditions WHERE account_id = ?1 ORDER BY id DESC LIMIT 1",
            params![account_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, i64>(7)?,
                    row.get::<_, Option<String>>(8)?,
                    row.get::<_, Option<i64>>(9)?,
                    row.get::<_, Option<String>>(10)?,
                    row.get::<_, Option<i64>>(11)?,
                ))
            },
        )
        .optional()?;
    let run = match run {
        Some((id, destination, policy, party_raw, status, started_at, ends_at, step, outcome, gold, material, qty)) => {
            let members = party_ids(&party_raw);
            let names = party(conn, account_id, &members)
                .map(|list| list.into_iter().map(|m| m.name).collect::<Vec<_>>())
                .unwrap_or_default();
            Some(RunView {
                id,
                destination,
                policy,
                party: names,
                status,
                started_at,
                ends_at,
                step,
                log: log_for(conn, id)?,
                outcome,
                reward_gold: gold,
                reward_material: material,
                reward_qty: qty,
            })
        }
        None => None,
    };
    let (destinations, policies, gear_shop) = defs();
    Ok(ExpeditionView {
        run,
        materials: materials(conn, account_id)?,
        gear: owned_gear(conn, account_id)?,
        destinations,
        policies,
        gear_shop,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn setup() -> Connection {
        let conn = db::open_memory().unwrap();
        conn.execute(
            "INSERT INTO accounts (id, login, created_at) VALUES ('a', 'a', 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO wallet (account_id, gold, last_tick_at, last_tick_rate)
             VALUES ('a', 2000, 0, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO villager_agents (account_id, name, status, job, level, created_at)
             VALUES ('a', 'Claude', 'idle', 'artisan', 5, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO villager_agents (account_id, name, status, job, level, created_at)
             VALUES ('a', 'Codex', 'idle', 'explorer', 4, 0)",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn power_uses_level_and_job() {
        assert_eq!(villager_power(1, "artisan"), 7);
        assert_eq!(villager_power(5, "scholar"), 14);
        assert_eq!(villager_power(4, "explorer"), 14);
    }

    #[test]
    fn start_rejects_bad_parties_and_duplicates() {
        let conn = setup();
        assert!(start(&conn, "a", &[], "forest", "safe", &[], 0).is_err());
        assert!(start(&conn, "a", &[1, 2, 1], "forest", "safe", &[], 0).is_err());
        assert!(start(&conn, "a", &[1], "moon", "safe", &[], 0).is_err());
        assert!(start(&conn, "a", &[1], "forest", "yolo", &[], 0).is_err());
        assert!(start(&conn, "a", &[1], "forest", "safe", &["map".to_string()], 0).is_err());
    }

    #[test]
    fn a_run_logs_steps_and_pays_once() {
        let conn = setup();
        start(&conn, "a", &[1, 2], "forest", "standard", &[], 100).unwrap();
        let view = state(&conn, "a", 100).unwrap();
        assert_eq!(view.run.as_ref().unwrap().step, 0);
        let view = state(&conn, "a", 130).unwrap();
        assert!(view.run.as_ref().unwrap().log.len() > 1);
        let view = state(&conn, "a", 1000).unwrap();
        let run = view.run.unwrap();
        assert_eq!(run.status, "done");
        assert_eq!(run.step, 4);
        let gold: i64 = conn
            .query_row("SELECT gold FROM wallet WHERE account_id = 'a'", [], |r| r.get(0))
            .unwrap();
        let materials = view.materials.values().copied().sum::<i64>();
        assert!(gold >= 2000);
        assert!(materials >= 1);
        // A second state call must not pay again.
        let again = state(&conn, "a", 2000).unwrap();
        let gold_again: i64 = conn
            .query_row("SELECT gold FROM wallet WHERE account_id = 'a'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(gold, gold_again);
        assert_eq!(again.materials.values().copied().sum::<i64>(), materials);
    }

    #[test]
    fn failure_never_takes_anything_away() {
        let conn = setup();
        conn.execute(
            "UPDATE villager_agents SET level = 1, job = 'scholar' WHERE id = 1",
            [],
        )
        .unwrap();
        conn.execute("UPDATE wallet SET gold = 0 WHERE account_id = 'a'", [])
            .unwrap();
        start(&conn, "a", &[1], "cavern", "bold", &[], 0).unwrap();
        let view = state(&conn, "a", 5000).unwrap();
        let run = view.run.unwrap();
        assert_eq!(run.status, "done");
        let gold: i64 = conn
            .query_row("SELECT gold FROM wallet WHERE account_id = 'a'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(gold, 0);
        assert!(view.materials.values().copied().sum::<i64>() >= 1);
    }

    #[test]
    fn only_one_run_at_a_time_and_gear_is_bought_once() {
        let conn = setup();
        buy_gear(&conn, "a", "map").unwrap();
        assert!(buy_gear(&conn, "a", "map").is_err());
        start(&conn, "a", &[1], "forest", "safe", &["map".to_string()], 0).unwrap();
        assert!(start(&conn, "a", &[2], "forest", "safe", &[], 0).is_err());
    }

    #[test]
    fn retired_villagers_cannot_join() {
        let conn = setup();
        conn.execute("UPDATE villager_agents SET retired_at = 5 WHERE id = 2", [])
            .unwrap();
        assert!(start(&conn, "a", &[2], "forest", "safe", &[], 0).is_err());
    }
}
