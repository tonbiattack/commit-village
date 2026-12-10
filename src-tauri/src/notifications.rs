//! Desktop notifications for things the user would otherwise only notice by
//! looking at the strip: level ups, claimable quests and the daily bonus.
//!
//! Markers are stored in `settings` so a notification is delivered at most
//! once per level / quest period, even when the scheduler runs every tick.

use std::collections::BTreeMap;

use rusqlite::Connection;
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

use crate::db;
use crate::error::AppResult;
use crate::settings::Settings;
use crate::views::{BuildingView, QuestView, VillageState};

const KEY_LEVELS: &str = "notified_levels";
const KEY_QUESTS: &str = "notified_quests";

/// One desktop notification. Kept plain so it can be unit tested without a
/// window or a notification backend.
#[derive(Clone)]
pub struct Notice {
    pub title: String,
    pub body: String,
}

fn enabled(settings: &Settings, key: &str) -> bool {
    settings.raw(key) != "false"
}

/// Compares the last seen building levels with the current ones.
/// Returns the notices to send and the new marker JSON.
pub fn level_up_notices(previous: &str, buildings: &[BuildingView]) -> (Vec<Notice>, String) {
    let previous: BTreeMap<String, i64> = serde_json::from_str(previous).unwrap_or_default();
    let mut next = BTreeMap::new();
    let mut notices = Vec::new();
    for building in buildings {
        let key = building.repository_id.to_string();
        next.insert(key.clone(), building.level);
        if let Some(old) = previous.get(&key) {
            if building.level > *old {
                notices.push(Notice {
                    title: format!("{} が Lv{} になりました", building.name, building.level),
                    body: format!("{} の積み重ねが家に残っています。", building.full_name),
                });
            }
        }
    }
    let marker = serde_json::to_string(&next).unwrap_or_default();
    (notices, marker)
}

/// Compares the quests that are claimable now with the ones already announced.
pub fn quest_ready_notices(previous: &str, quests: &[QuestView]) -> (Vec<Notice>, String) {
    let previous: Vec<String> = serde_json::from_str(previous).unwrap_or_default();
    let mut ready = Vec::new();
    let mut notices = Vec::new();
    for quest in quests {
        if quest.claimed || quest.progress < quest.target {
            continue;
        }
        let key = format!("{}:{}", quest.id, quest.period_key);
        ready.push(key.clone());
        if !previous.contains(&key) {
            notices.push(Notice {
                title: format!("クエスト達成: {}", quest.title),
                body: format!("{} G を受け取れます。", quest.reward),
            });
        }
    }
    let marker = serde_json::to_string(&ready).unwrap_or_default();
    (notices, marker)
}

/// Daily bonus notice, sent only when gold was actually paid.
pub fn daily_bonus_notice(gold: i64) -> Option<Notice> {
    (gold > 0).then(|| Notice {
        title: "デイリーボーナス".to_string(),
        body: format!("{gold} G が村に届きました。"),
    })
}

/// The user-facing notification policy. `aggregate` is the default and merges
/// several notices from one evaluation into a single toast.
pub fn preset(settings: &Settings) -> &'static str {
    match settings.raw("notification_preset") {
        "important" => "important",
        "off" => "off",
        _ => "aggregate",
    }
}

/// `important` only tells the user about level ups; `off` silences desktop
/// notifications entirely. Markers are still persisted so turning the preset
/// back on does not replay old events.
pub fn apply_preset(preset: &str, level: Vec<Notice>, quest: Vec<Notice>) -> Vec<Notice> {
    match preset {
        "off" => Vec::new(),
        "important" => level,
        _ => aggregate(level.into_iter().chain(quest).collect()),
    }
}

fn aggregate(notices: Vec<Notice>) -> Vec<Notice> {
    if notices.len() <= 1 {
        return notices;
    }
    let count = notices.len();
    let body = notices
        .iter()
        .map(|notice| format!("・{}", notice.title))
        .collect::<Vec<_>>()
        .join("\n");
    vec![Notice {
        title: format!("村の更新 {count}件"),
        body,
    }]
}

/// Daily bonus is "nice to have": `important` and `off` suppress it.
pub fn daily_enabled(settings: &Settings) -> bool {
    enabled(settings, "notify_daily_bonus") && preset(settings) == "aggregate"
}

/// Evaluates all notification types, persists the markers and returns the
/// notices that should be shown now.
pub fn evaluate(conn: &Connection, state: &VillageState) -> AppResult<Vec<Notice>> {
    let settings = Settings::load(conn)?;
    let mut level = Vec::new();
    let mut quest = Vec::new();

    if enabled(&settings, "notify_level_up") {
        let (found, marker) = level_up_notices(settings.raw(KEY_LEVELS), &state.buildings);
        if !found.is_empty() {
            db::set_setting(conn, KEY_LEVELS, &marker)?;
        }
        level.extend(found);
    }

    if enabled(&settings, "notify_quest_ready") {
        let (found, marker) = quest_ready_notices(settings.raw(KEY_QUESTS), &state.quests);
        if marker != settings.raw(KEY_QUESTS) {
            db::set_setting(conn, KEY_QUESTS, &marker)?;
        }
        quest.extend(found);
    }

    Ok(apply_preset(preset(&settings), level, quest))
}

/// Sends one notification. Failures are logged and otherwise ignored: a
/// missing notification must never break a sync or a claim.
pub fn send(app: &AppHandle, notice: &Notice) {
    if let Err(error) = app
        .notification()
        .builder()
        .title(&notice.title)
        .body(&notice.body)
        .show()
    {
        eprintln!("通知を送れませんでした: {error}");
    }
}

pub fn send_all(app: &AppHandle, notices: Vec<Notice>) {
    for notice in notices {
        send(app, &notice);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn building(id: i64, name: &str, level: i64) -> BuildingView {
        BuildingView {
            repository_id: id,
            owner: "o".into(),
            name: name.into(),
            full_name: format!("o/{name}"),
            language: None,
            level,
            rewarded_commits: 0,
            total_commits: 0,
            last_activity_at: None,
            html_url: None,
            private: false,
            next_level_at: 0,
            to_next_level: 0,
            kind: "house".into(),
            kind_manual: false,
            position: None,
            evolutions: Vec::new(),
            recent_prs: Vec::new(),
        }
    }

    fn quest(id: &str, progress: i64, target: i64, claimed: bool) -> QuestView {
        QuestView {
            id: id.into(),
            title: format!("quest {id}"),
            period: "daily".into(),
            period_label: "デイリー".into(),
            target,
            progress,
            reward: 40,
            claimed,
            period_key: "2026-12-10".into(),
        }
    }

    #[test]
    fn first_observation_builds_a_marker_without_noticing() {
        let (notices, marker) = level_up_notices("", &[building(1, "village", 3)]);
        assert!(notices.is_empty());
        assert_eq!(marker, r#"{"1":3}"#);
    }

    #[test]
    fn only_increases_are_noticed_and_marker_follows() {
        let (notices, marker) = level_up_notices(
            r#"{"1":3,"2":5}"#,
            &[building(1, "village", 4), building(2, "tools", 4)],
        );
        assert_eq!(notices.len(), 1);
        assert!(notices[0].title.contains("Lv4"));
        assert_eq!(marker, r#"{"1":4,"2":4}"#);
    }

    #[test]
    fn quests_are_announced_once_per_period() {
        let current = vec![quest("daily_commits", 3, 3, false)];
        let (first, marker) = quest_ready_notices("", &current);
        assert_eq!(first.len(), 1);
        let (second, _) = quest_ready_notices(&marker, &current);
        assert!(second.is_empty());
        // A claimed quest drops out of the marker, so the next period can
        // announce it again.
        let (_, marker) = quest_ready_notices(&marker, &[quest("daily_commits", 3, 3, true)]);
        assert_eq!(marker, "[]");
    }

    #[test]
    fn incomplete_quests_are_not_announced() {
        let (notices, marker) = quest_ready_notices("", &[quest("x", 1, 3, false)]);
        assert!(notices.is_empty());
        assert_eq!(marker, "[]");
    }

    fn notice(title: &str) -> Notice {
        Notice {
            title: title.into(),
            body: "body".into(),
        }
    }

    #[test]
    fn presets_control_which_notices_are_shown() {
        let level = vec![notice("Lv4")];
        let quest = vec![notice("クエスト達成")];

        // aggregate: several notices become a single toast.
        let merged = apply_preset("aggregate", level.clone(), quest.clone());
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].title, "村の更新 2件");
        assert!(merged[0].body.contains("Lv4"));
        assert!(merged[0].body.contains("クエスト達成"));
        // A single notice is passed through untouched.
        let single = apply_preset("aggregate", level.clone(), Vec::new());
        assert_eq!(single.len(), 1);
        assert_eq!(single[0].title, "Lv4");

        // important: level ups only.
        let important = apply_preset("important", level.clone(), quest.clone());
        assert_eq!(important.len(), 1);
        assert_eq!(important[0].title, "Lv4");

        // off: nothing.
        assert!(apply_preset("off", level, quest).is_empty());
    }
}
