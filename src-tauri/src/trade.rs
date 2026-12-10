//! Trading post and visitor souvenirs.
//!
//! Both features are local-only and opt-in: nothing is sent anywhere, and the
//! only network-free exchange is the user pasting a public snapshot they already
//! have. A visit stores just the village name, its commit count and a
//! fingerprint, so no repository data can leak into this table.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::public_view::{PublicSnapshot, VERSION};
use crate::quests::Period;

/// How many times one offer may be traded per local day.
pub const MAX_TRADES_PER_OFFER: i64 = 3;
/// How many villages may be welcomed per local day.
pub const MAX_VISITS_PER_DAY: i64 = 2;
/// Gold a single welcomed village brings.
pub const VISIT_GOLD: i64 = 30;
/// Visitors kept for the panel; older rows are pruned on insert.
const MAX_VISITORS: usize = 10;
const MAX_HOUSES: usize = 500;
const MAX_TOTAL: i64 = 10_000_000;

/// A fixed exchange: spend expedition materials, receive gold.
pub struct OfferDef {
    pub id: &'static str,
    /// Material key used by expeditions ("wood", "cloth", "ore").
    pub material: &'static str,
    pub cost: i64,
    pub gold: i64,
}

pub const OFFERS: [OfferDef; 3] = [
    OfferDef {
        id: "wood",
        material: "wood",
        cost: 5,
        gold: 110,
    },
    OfferDef {
        id: "cloth",
        material: "cloth",
        cost: 4,
        gold: 90,
    },
    OfferDef {
        id: "ore",
        material: "ore",
        cost: 3,
        gold: 150,
    },
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfferView {
    pub id: String,
    pub material: String,
    pub cost: i64,
    pub gold: i64,
    /// Trades left for this offer today.
    pub remaining: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VisitorView {
    pub who: String,
    pub commits: i64,
    pub at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TradeView {
    pub offers: Vec<OfferView>,
    pub visitors: Vec<VisitorView>,
    /// Gold one welcomed village brings.
    pub visit_gold: i64,
    /// Villages that may still be welcomed today.
    pub visits_remaining: i64,
}

fn def(id: &str) -> AppResult<&'static OfferDef> {
    OFFERS
        .iter()
        .find(|offer| offer.id == id)
        .ok_or_else(|| AppError::msg("その交易品はありません"))
}

fn traded_today(conn: &Connection, account_id: &str, offer_id: &str, now: i64) -> AppResult<i64> {
    let count: i64 = conn.query_row(
        "SELECT count FROM trade_ledger WHERE account_id = ?1 AND offer_id = ?2 AND day = ?3",
        params![account_id, offer_id, Period::Daily.key(now)],
        |row| row.get(0),
    )
    .optional()?
    .unwrap_or(0);
    Ok(count)
}

fn visits_today(conn: &Connection, account_id: &str, now: i64) -> AppResult<i64> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM village_visitors WHERE account_id = ?1 AND at >= ?2",
        params![account_id, Period::Daily.start(now)],
        |row| row.get(0),
    )?;
    Ok(count)
}

/// Local trade post: offers with today's remaining counts and recent visitors.
pub fn view(conn: &Connection, account_id: &str, now: i64) -> AppResult<TradeView> {
    let mut offers = Vec::with_capacity(OFFERS.len());
    for offer in &OFFERS {
        let used = traded_today(conn, account_id, offer.id, now)?;
        offers.push(OfferView {
            id: offer.id.to_string(),
            material: offer.material.to_string(),
            cost: offer.cost,
            gold: offer.gold,
            remaining: (MAX_TRADES_PER_OFFER - used).max(0),
        });
    }
    let mut stmt = conn.prepare(
        "SELECT who, commits, at FROM village_visitors WHERE account_id = ?1
         ORDER BY at DESC, rowid DESC LIMIT 10",
    )?;
    let visitors = stmt
        .query_map(params![account_id], |row| {
            Ok(VisitorView {
                who: row.get(0)?,
                commits: row.get(1)?,
                at: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(TradeView {
        offers,
        visitors,
        visit_gold: VISIT_GOLD,
        visits_remaining: (MAX_VISITS_PER_DAY - visits_today(conn, account_id, now)?).max(0),
    })
}

pub fn empty_view() -> TradeView {
    TradeView {
        offers: OFFERS
            .iter()
            .map(|offer| OfferView {
                id: offer.id.to_string(),
                material: offer.material.to_string(),
                cost: offer.cost,
                gold: offer.gold,
                remaining: MAX_TRADES_PER_OFFER,
            })
            .collect(),
        visitors: Vec::new(),
        visit_gold: VISIT_GOLD,
        visits_remaining: MAX_VISITS_PER_DAY,
    }
}

fn add_gold(conn: &Connection, account_id: &str, gold: i64, now: i64) -> AppResult<()> {
    conn.execute(
        "INSERT INTO wallet (account_id, gold, last_tick_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(account_id) DO UPDATE SET gold = gold + excluded.gold",
        params![account_id, gold, now],
    )?;
    Ok(())
}

/// Spends `cost` materials of one offer and pays gold. Returns the gold gained.
pub fn trade(conn: &Connection, account_id: &str, offer_id: &str, now: i64) -> AppResult<i64> {
    let offer = def(offer_id)?;
    if traded_today(conn, account_id, offer.id, now)? >= MAX_TRADES_PER_OFFER {
        return Err(AppError::msg(format!(
            "今日はこれ以上「{}」を交換できません",
            offer.material
        )));
    }
    let stock: i64 = conn
        .query_row(
            "SELECT qty FROM expedition_materials WHERE account_id = ?1 AND material = ?2",
            params![account_id, offer.material],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(0);
    if stock < offer.cost {
        return Err(AppError::msg(format!(
            "素材が足りません（必要: {}）",
            offer.cost
        )));
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE expedition_materials SET qty = qty - ?1 WHERE account_id = ?2 AND material = ?3",
        params![offer.cost, account_id, offer.material],
    )?;
    tx.execute(
        "INSERT INTO trade_ledger (account_id, offer_id, day, count) VALUES (?1, ?2, ?3, 1)
         ON CONFLICT(account_id, offer_id, day) DO UPDATE SET count = count + 1",
        params![account_id, offer.id, Period::Daily.key(now)],
    )?;
    add_gold(&tx, account_id, offer.gold, now)?;
    tx.commit()?;
    Ok(offer.gold)
}

/// Stable identity for a pasted snapshot. Volatile fields (gold, generatedAt)
/// are excluded so the same village keeps one row while its balance changes.
fn fingerprint(snapshot: &PublicSnapshot) -> String {
    let mut hasher = DefaultHasher::new();
    snapshot.who.hash(&mut hasher);
    snapshot.season.hash(&mut hasher);
    snapshot.totals.commits.hash(&mut hasher);
    snapshot.totals.buildings.hash(&mut hasher);
    snapshot.totals.levels.hash(&mut hasher);
    snapshot.totals.pr_merges.hash(&mut hasher);
    let mut houses: Vec<&str> = snapshot.houses.iter().map(|house| house.name.as_str()).collect();
    houses.sort_unstable();
    houses.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn validate(snapshot: &PublicSnapshot) -> AppResult<()> {
    let bad = |reason: &str| Err(AppError::msg(format!("村のデータが不正です: {reason}")));
    if snapshot.version != VERSION {
        return Err(AppError::msg("この村の形式には対応していません"));
    }
    if snapshot.who.trim().is_empty() || snapshot.who.chars().count() > 40 {
        return bad("名前");
    }
    if snapshot.houses.len() > MAX_HOUSES {
        return bad("建物が多すぎます");
    }
    let totals = &snapshot.totals;
    for value in [totals.commits, totals.buildings, totals.levels, totals.pr_merges] {
        if !(0..=MAX_TOTAL).contains(&value) {
            return bad("集計");
        }
    }
    for house in &snapshot.houses {
        if house.name.chars().count() > 60 || !(0..=MAX_TOTAL).contains(&house.commits) {
            return bad("建物");
        }
    }
    Ok(())
}

/// Welcomes a village from a pasted public snapshot. One reward per snapshot,
/// at most `MAX_VISITS_PER_DAY` different villages per local day.
pub fn visit(
    conn: &Connection,
    account_id: &str,
    json: &str,
    now: i64,
) -> AppResult<VisitorView> {
    let snapshot: PublicSnapshot = serde_json::from_str(json)
        .map_err(|_| AppError::msg("村のデータを読み取れませんでした"))?;
    validate(&snapshot)?;
    let fingerprint = fingerprint(&snapshot);
    let known: bool = conn
        .query_row(
            "SELECT 1 FROM village_visitors WHERE account_id = ?1 AND fingerprint = ?2",
            params![account_id, fingerprint],
            |_| Ok(true),
        )
        .optional()?
        .unwrap_or(false);
    if known {
        return Err(AppError::msg("この村はすでに迎えています"));
    }
    if visits_today(conn, account_id, now)? >= MAX_VISITS_PER_DAY {
        return Err(AppError::msg(
            "今日はもう旅人を迎えました（1日2村まで）",
        ));
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO village_visitors (account_id, fingerprint, who, commits, at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            account_id,
            fingerprint,
            snapshot.who,
            snapshot.totals.commits,
            now
        ],
    )?;
    tx.execute(
        "DELETE FROM village_visitors WHERE account_id = ?1 AND fingerprint NOT IN (
             SELECT fingerprint FROM village_visitors WHERE account_id = ?1
             ORDER BY at DESC, rowid DESC LIMIT ?2)",
        params![account_id, MAX_VISITORS as i64],
    )?;
    add_gold(&tx, account_id, VISIT_GOLD, now)?;
    tx.commit()?;
    Ok(VisitorView {
        who: snapshot.who,
        commits: snapshot.totals.commits,
        at: now,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    const ACCOUNT: &str = "local";

    fn connection() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();
        conn.execute(
            "INSERT INTO accounts (id, login, created_at) VALUES (?1, ?1, 0)",
            params![ACCOUNT],
        )
        .unwrap();
        conn
    }

    fn now() -> i64 {
        1_800_000_000
    }

    fn materials(conn: &Connection, material: &str, qty: i64) {
        conn.execute(
            "INSERT INTO expedition_materials (account_id, material, qty) VALUES (?1, ?2, ?3)
             ON CONFLICT(account_id, material) DO UPDATE SET qty = ?3",
            params![ACCOUNT, material, qty],
        )
        .unwrap();
    }

    fn gold(conn: &Connection) -> i64 {
        conn.query_row(
            "SELECT gold FROM wallet WHERE account_id = ?1",
            params![ACCOUNT],
            |row| row.get(0),
        )
        .unwrap_or(0)
    }

    fn snapshot_json(who: &str) -> String {
        serde_json::json!({
            "version": VERSION,
            "generatedAt": 0,
            "who": who,
            "season": "夏",
            "gold": 1000,
            "totals": { "commits": 120, "buildings": 3, "levels": 5, "prMerges": 2 },
            "houses": [
                { "name": "alpha", "level": 2, "commits": 60, "kind": "blue", "private": false },
                { "name": "beta", "level": 1, "commits": 60, "kind": "green", "private": false }
            ]
        })
        .to_string()
    }

    #[test]
    fn trade_spends_materials_and_pays_gold() {
        let conn = connection();
        materials(&conn, "wood", 6);
        let gained = trade(&conn, ACCOUNT, "wood", now()).unwrap();
        assert_eq!(gained, 110);
        assert_eq!(gold(&conn), 110);
        let left: i64 = conn
            .query_row(
                "SELECT qty FROM expedition_materials WHERE account_id = ?1 AND material = 'wood'",
                params![ACCOUNT],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(left, 1);
    }

    #[test]
    fn trade_stops_without_materials() {
        let conn = connection();
        materials(&conn, "wood", 4);
        let err = trade(&conn, ACCOUNT, "wood", now()).unwrap_err().to_string();
        assert!(err.contains("素材が足りません"), "{err}");
        assert_eq!(gold(&conn), 0);
    }

    #[test]
    fn trade_is_capped_per_local_day() {
        let conn = connection();
        materials(&conn, "ore", 100);
        for _ in 0..MAX_TRADES_PER_OFFER {
            trade(&conn, ACCOUNT, "ore", now()).unwrap();
        }
        let err = trade(&conn, ACCOUNT, "ore", now()).unwrap_err().to_string();
        assert!(err.contains("交換できません"), "{err}");
        let view = view(&conn, ACCOUNT, now()).unwrap();
        assert_eq!(view.offers[2].remaining, 0);
    }

    #[test]
    fn visit_pays_once_per_snapshot() {
        let conn = connection();
        let visitor = visit(&conn, ACCOUNT, &snapshot_json("かえで村"), now()).unwrap();
        assert_eq!(visitor.commits, 120);
        assert_eq!(gold(&conn), VISIT_GOLD);
        let again = visit(&conn, ACCOUNT, &snapshot_json("かえで村"), now())
            .unwrap_err()
            .to_string();
        assert!(again.contains("すでに迎えています"), "{again}");
        assert_eq!(gold(&conn), VISIT_GOLD);
    }

    #[test]
    fn visit_is_capped_per_local_day() {
        let conn = connection();
        visit(&conn, ACCOUNT, &snapshot_json("一村"), now()).unwrap();
        visit(&conn, ACCOUNT, &snapshot_json("二村"), now()).unwrap();
        let err = visit(&conn, ACCOUNT, &snapshot_json("三村"), now())
            .unwrap_err()
            .to_string();
        assert!(err.contains("1日2村まで"), "{err}");
        let view = view(&conn, ACCOUNT, now()).unwrap();
        assert_eq!(view.visits_remaining, 0);
    }

    #[test]
    fn visit_rejects_broken_snapshots() {
        let conn = connection();
        for broken in [
            r#"{"version":1}"#,
            r#"{"version":99,"who":"x","season":"夏","totals":{"commits":0,"buildings":0,"levels":0,"prMerges":0},"houses":[]}"#,
            r#"{"version":1,"who":"","season":"夏","totals":{"commits":0,"buildings":0,"levels":0,"prMerges":0},"houses":[]}"#,
        ] {
            assert!(visit(&conn, ACCOUNT, broken, now()).is_err(), "{broken}");
        }
        assert_eq!(gold(&conn), 0);
    }

    #[test]
    fn visitors_are_trimmed_to_the_newest_rows() {
        let conn = connection();
        for index in 0..(MAX_VISITORS + 2) {
            // One village per day keeps the daily cap out of the way; rows are
            // still pruned by count once the list grows past the limit.
            let at = now() + index as i64 * 86_400;
            visit(&conn, ACCOUNT, &snapshot_json(&format!("村{index}")), at).unwrap();
        }
        let total: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM village_visitors WHERE account_id = ?1",
                params![ACCOUNT],
                |row| row.get(0),
            )
            .unwrap();
        assert!(total <= MAX_VISITORS as i64, "kept {total}");
    }
}
