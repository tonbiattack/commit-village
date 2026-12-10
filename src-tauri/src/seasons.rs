//! Seasonal collectibles: a small, limited-time reward that changes with the
//! calendar.
//!
//! Each season offers three "harvest" items. One of them is available per
//! local day, in a fixed rotation, and can be picked up once. Collected items
//! stay in the collection forever, so a season that has passed keeps its
//! record while the village moves on.

use chrono::{Datelike, Local, TimeZone};

pub struct Item {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
}

pub struct SeasonInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub months: [u32; 3],
    pub items: [Item; 3],
}

pub const SEASONS: &[SeasonInfo] = &[
    SeasonInfo {
        id: "spring",
        label: "春",
        months: [3, 4, 5],
        items: [
            Item {
                id: "sakura",
                name: "さくら",
                description: "村の桜から舞い落ちる花びら。",
            },
            Item {
                id: "tsukushi",
                name: "つくし",
                description: "土手に顔を出す春の芽。",
            },
            Item {
                id: "yomogi",
                name: "よもぎ",
                description: "草餅の香りがする若葉。",
            },
        ],
    },
    SeasonInfo {
        id: "summer",
        label: "夏",
        months: [6, 7, 8],
        items: [
            Item {
                id: "sunflower",
                name: "ひまわり",
                description: "日差しを浴びて咲く大輪。",
            },
            Item {
                id: "watermelon",
                name: "すいか",
                description: "冷えた井戸水で冷やした夏の実り。",
            },
            Item {
                id: "kakigori",
                name: "かき氷",
                description: "夕涼みの縁側でひと口。",
            },
        ],
    },
    SeasonInfo {
        id: "autumn",
        label: "秋",
        months: [9, 10, 11],
        items: [
            Item {
                id: "momiji",
                name: "もみじ",
                description: "里山を染める紅葉。",
            },
            Item {
                id: "kuri",
                name: "くり",
                description: "毬から顔を出す秋の味。",
            },
            Item {
                id: "kinoko",
                name: "きのこ",
                description: "雨上がりの林で見つけた収穫。",
            },
        ],
    },
    SeasonInfo {
        id: "winter",
        label: "冬",
        months: [12, 1, 2],
        items: [
            Item {
                id: "yukikkura",
                name: "雪の結晶",
                description: "手のひらで溶ける前に見つけた結晶。",
            },
            Item {
                id: "mikan",
                name: "みかん",
                description: "こたつに欠かせない冬の実り。",
            },
            Item {
                id: "amazake",
                name: "甘酒",
                description: "冷えた体を温める一杯。",
            },
        ],
    },
];

/// The season a month belongs to, by the northern-hemisphere calendar used by
/// the village scenery.
pub fn season_for_month(month: u32) -> &'static str {
    SEASONS
        .iter()
        .find(|season| season.months.contains(&month))
        .map(|season| season.id)
        .unwrap_or("winter")
}

/// Resolves the configured value: `auto` follows the calendar, anything else is
/// taken as the manual override (validated by the settings layer).
pub fn resolve(manual: &str, month: u32) -> &'static str {
    if manual == "auto" {
        season_for_month(month)
    } else {
        SEASONS
            .iter()
            .find(|season| season.id == manual)
            .map(|season| season.id)
            .unwrap_or_else(|| season_for_month(month))
    }
}

pub fn season(id: &str) -> &'static SeasonInfo {
    SEASONS
        .iter()
        .find(|season| season.id == id)
        .unwrap_or(&SEASONS[3])
}

pub fn item(season_id: &str, item_id: &str) -> Option<&'static Item> {
    season(season_id)
        .items
        .iter()
        .find(|item| item.id == item_id)
}

/// The item available today: a stable rotation over the season's three items,
/// keyed by the local date so every launch on the same day agrees.
pub fn today_item(season_id: &str, day: &str) -> &'static Item {
    let seed: u32 = day
        .bytes()
        .filter(|byte| byte.is_ascii_digit())
        .fold(0u32, |acc, byte| {
            acc.wrapping_mul(31).wrapping_add(u32::from(byte))
        });
    &season(season_id).items[(seed as usize) % 3]
}

/// Month of the given unix timestamp in local time.
pub fn month_of(now: i64) -> u32 {
    Local
        .timestamp_opt(now, 0)
        .single()
        .map(|dt| dt.month())
        .unwrap_or(1)
}

/// The resolved season for the current local date.
pub fn current(manual: &str, now: i64) -> &'static str {
    resolve(manual, month_of(now))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_map_to_the_four_seasons() {
        assert_eq!(season_for_month(3), "spring");
        assert_eq!(season_for_month(5), "spring");
        assert_eq!(season_for_month(6), "summer");
        assert_eq!(season_for_month(8), "summer");
        assert_eq!(season_for_month(9), "autumn");
        assert_eq!(season_for_month(11), "autumn");
        assert_eq!(season_for_month(12), "winter");
        assert_eq!(season_for_month(1), "winter");
        assert_eq!(season_for_month(2), "winter");
    }

    #[test]
    fn manual_override_wins_over_the_calendar() {
        assert_eq!(resolve("winter", 7), "winter");
        assert_eq!(resolve("auto", 7), "summer");
        assert_eq!(resolve("nonsense", 7), "summer");
    }

    #[test]
    fn today_item_is_stable_and_belongs_to_the_season() {
        let first = today_item("spring", "2026-04-01");
        let again = today_item("spring", "2026-04-01");
        assert_eq!(first.id, again.id);
        assert!(item("spring", first.id).is_some());
        let days: Vec<&str> = ["2026-04-01", "2026-04-02", "2026-04-03"]
            .iter()
            .map(|day| today_item("spring", day).id)
            .collect();
        assert_eq!(days.len(), 3);
    }

    #[test]
    fn every_season_has_three_unique_items() {
        for season in SEASONS {
            let mut ids: Vec<&str> = season.items.iter().map(|item| item.id).collect();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), 3, "{}", season.id);
        }
    }
}
