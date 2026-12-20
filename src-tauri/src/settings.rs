use std::collections::BTreeMap;

use rusqlite::Connection;

use crate::db;
use crate::error::AppResult;

/// Typed, read-only view of the `settings` table.
#[derive(Debug, Clone)]
pub struct Settings {
    map: BTreeMap<String, String>,
}

impl Settings {
    pub fn load(conn: &Connection) -> AppResult<Self> {
        Ok(Self {
            map: db::settings_map(conn)?,
        })
    }

    pub fn raw(&self, key: &str) -> &str {
        self.map.get(key).map(String::as_str).unwrap_or("")
    }

    pub fn bool(&self, key: &str) -> bool {
        matches!(self.raw(key), "true" | "1" | "yes")
    }

    pub fn i64(&self, key: &str) -> i64 {
        self.raw(key).parse().unwrap_or(0)
    }

    /// Keys the UI may change. Anything else is rejected so a compromised
    /// renderer cannot write arbitrary settings.
    pub const WRITABLE: &'static [&'static str] = &[
        "sync_interval_minutes",
        "include_branches",
        "max_branches",
        "max_repos_per_run",
        "max_pr_commits",
        "click_through",
        "always_on_top",
        "animations",
        "low_power",
        "mask_private",
        "demo_mode",
        "onboarding_done",
        "sound",
        "production_enabled",
        "window_height",
        "window_width",
        "appreciation",
        "start_hidden",
        "window_x",
        "window_y",
        "balance_preset",
        "time_of_day",
        "season",
        "weather",
        "notify_daily_bonus",
        "notify_level_up",
        "notify_quest_ready",
        "notification_preset",
        "backup_enabled",
        "backup_dir",
        "local_scan_root",
        "public_show_name",
        "token_effects",
        "chatter",
    ];

    /// Applies only known-safe values. Returns false when the key is not
    /// writable or the value is out of range.
    pub fn apply(conn: &Connection, key: &str, value: &str) -> AppResult<bool> {
        if !Self::WRITABLE.contains(&key) {
            return Ok(false);
        }
        let normalized = match key {
            "sync_interval_minutes" => clamp_int(value, 1, 1440)?.to_string(),
            "max_branches" => clamp_int(value, 0, 100)?.to_string(),
            "max_repos_per_run" => clamp_int(value, 1, 200)?.to_string(),
            "max_pr_commits" => clamp_int(value, 0, 50)?.to_string(),
            "window_height" => clamp_int(value, 160, 760)?.to_string(),
            "window_width" => clamp_int(value, 560, 2400)?.to_string(),
            "notification_preset" => match value {
                "aggregate" | "important" | "off" => value.to_string(),
                _ => return Ok(false),
            },
            "balance_preset" => match value {
                "standard" | "heavy" => value.to_string(),
                _ => return Ok(false),
            },
            "time_of_day" => match value {
                "auto" | "morning" | "day" | "evening" | "night" => value.to_string(),
                _ => return Ok(false),
            },
            "season" => match value {
                "auto" | "spring" | "summer" | "autumn" | "winter" => value.to_string(),
                _ => return Ok(false),
            },
            "weather" => match value {
                "auto" | "clear" | "rain" | "snow" => value.to_string(),
                _ => return Ok(false),
            },
            "window_x" | "window_y" => match value.parse::<i32>() {
                Ok(v) => v.to_string(),
                Err(_) => String::new(),
            },
            "include_branches" | "click_through" | "always_on_top" | "animations" | "low_power"
            | "mask_private" | "demo_mode" | "onboarding_done" | "sound" | "production_enabled"
            | "notify_daily_bonus" | "notify_level_up" | "notify_quest_ready"
            | "backup_enabled" | "public_show_name" | "token_effects" | "chatter"
            | "appreciation" | "start_hidden" => {
                if matches!(value, "true" | "false") {
                    value.to_string()
                } else {
                    return Ok(false);
                }
            }
            _ => value.to_string(),
        };
        db::set_setting(conn, key, &normalized)?;
        Ok(true)
    }
}

fn clamp_int(value: &str, min: i64, max: i64) -> AppResult<i64> {
    let parsed: i64 = value
        .parse()
        .map_err(|_| crate::error::AppError::msg("設定値が数値ではありません"))?;
    Ok(parsed.clamp(min, max))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writable_values_are_clamped() {
        let conn = db::open_memory().unwrap();
        assert!(Settings::apply(&conn, "sync_interval_minutes", "0").unwrap());
        let s = Settings::load(&conn).unwrap();
        assert_eq!(s.i64("sync_interval_minutes"), 1);

        assert!(Settings::apply(&conn, "max_branches", "9999").unwrap());
        let s = Settings::load(&conn).unwrap();
        assert_eq!(s.i64("max_branches"), 100);
    }

    #[test]
    fn unknown_keys_are_rejected() {
        let conn = db::open_memory().unwrap();
        assert!(!Settings::apply(&conn, "active_account", "attacker").unwrap());
        let s = Settings::load(&conn).unwrap();
        assert_eq!(s.raw("active_account"), "");
    }

    #[test]
    fn chatter_defaults_on_and_accepts_only_booleans() {
        let conn = db::open_memory().unwrap();
        let s = Settings::load(&conn).unwrap();
        assert!(s.bool("chatter"));
        assert!(crate::views::public_settings(&s).chatter);

        assert!(Settings::apply(&conn, "chatter", "false").unwrap());
        let s = Settings::load(&conn).unwrap();
        assert!(!s.bool("chatter"));
        assert!(!crate::views::public_settings(&s).chatter);

        assert!(!Settings::apply(&conn, "chatter", "loud").unwrap());
        let s = Settings::load(&conn).unwrap();
        assert!(!s.bool("chatter"));
    }

    #[test]
    fn appreciation_defaults_on_and_window_width_is_clamped() {
        let conn = db::open_memory().unwrap();
        let s = Settings::load(&conn).unwrap();
        assert!(s.bool("appreciation"));
        assert!(!s.bool("start_hidden"));
        assert_eq!(s.i64("window_width"), 1200);
        assert!(crate::views::public_settings(&s).appreciation);
        assert_eq!(crate::views::public_settings(&s).window_width, 1200);

        assert!(Settings::apply(&conn, "window_width", "100").unwrap());
        assert!(Settings::apply(&conn, "appreciation", "false").unwrap());
        assert!(Settings::apply(&conn, "start_hidden", "true").unwrap());
        let s = Settings::load(&conn).unwrap();
        assert_eq!(s.i64("window_width"), 560);
        assert!(!s.bool("appreciation"));
        assert!(s.bool("start_hidden"));
        assert!(!crate::views::public_settings(&s).appreciation);
    }
}
