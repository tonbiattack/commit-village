#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod achievements;
mod agent_events;
mod agent_setup;
mod agent_stats;
mod backfill;
mod backup;
mod commands;
mod db;
mod demo;
mod error;
mod events;
mod evolutions;
mod expeditions;
mod export;
mod game;
mod github;
mod kinds;
mod local_git;
mod localscan;
mod notifications;
mod panel;
mod prs;
mod public_view;
mod quests;
mod rare;
mod relations;
mod seasons;
mod secrets;
mod settings;
mod stories;
mod sync;
mod trade;
mod tray;
mod views;
mod villagers;
mod villages;

use tauri::{Emitter, Manager, WindowEvent};

use commands::AppState;

pub fn now_ts() -> i64 {
    chrono::Utc::now().timestamp()
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let data_dir = match std::env::var("COMMIT_VILLAGE_DATA_DIR") {
                Ok(dir) if !dir.trim().is_empty() => std::path::PathBuf::from(dir),
                _ => app.path().app_data_dir()?,
            };
            std::fs::create_dir_all(&data_dir)?;
            let conn = db::open(&data_dir.join("commit-village.db"))?;
            if std::env::var("COMMIT_VILLAGE_DEMO").as_deref() == Ok("1") {
                db::set_setting(&conn, "demo_mode", "true")?;
                db::set_setting(&conn, "onboarding_done", "true")?;
            }
            // One backup per day; cheap when today's file already exists.
            let _ = backup::run(&conn, &data_dir, now_ts(), false);
            let start_hidden = settings::Settings::load(&conn)
                .map(|loaded| loaded.bool("start_hidden"))
                .unwrap_or(false);
            app.manage(AppState::new(conn, data_dir.clone()));
            let _ = commands::apply_window_preferences(&handle);

            // The window starts hidden. The frontend reveals it through
            // `show_window` once the first frame is painted, and this fallback
            // covers the case where the webview fails to boot.
            let _ = commands::position_window(&handle);
            if !start_hidden {
                if let Some(window) = app.get_webview_window("main") {
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(1500));
                        let _ = window.show();
                    });
                }
            }

            tray::build(app)?;
            commands::spawn_scheduler(handle);
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = window.hide();
                let _ = window.app_handle().emit("window-visibility", false);
            }
            WindowEvent::Moved(_) => {
                commands::remember_window_position(window.app_handle());
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::setup_status,
            commands::save_token,
            commands::check_token_permissions,
            commands::clear_token,
            commands::claim_event,
            commands::switch_account,
            commands::delete_local_data,
            commands::list_repositories,
            commands::set_repository_selection,
            commands::set_click_through,
            commands::set_panel_open,
            commands::set_window_height,
            commands::update_settings,
            commands::set_demo_mode,
            commands::buy_decoration,
            commands::set_balance_preset,
            commands::set_scenery,
            commands::set_building_kind,
            commands::dismiss_new_repositories,
            commands::move_placement,
            commands::reset_placements,
            commands::adopt_new_repositories,
            commands::add_agent,
            commands::update_agent,
            commands::remove_agent,
            commands::set_agent_job,
            commands::rename_agent,
            commands::return_agent,
            commands::prestige,
            commands::upgrade_facility,
            commands::buy_land,
            commands::collect_seasonal,
            commands::evolve_building,
            commands::create_village,
            commands::rename_village,
            commands::delete_village,
            commands::set_active_village,
            commands::set_village_specialization,
            commands::set_village_repositories,
            commands::growth_history,
            commands::public_snapshot,
            commands::save_public_snapshot,
            commands::trade_offer,
            commands::visit_village,
            commands::set_backfill_days,
            commands::backfill_history,
            commands::local_repos,
            commands::add_local_repo,
            commands::remove_local_repo,
            commands::set_local_repo_enabled,
            commands::set_local_repo_repository,
            commands::poll_local_repos,
            commands::agent_tools,
            commands::backup_now,
            commands::preview_agent_tool,
            commands::apply_agent_tool,
            commands::revert_agent_tool,
            commands::test_agent_tool,
            commands::save_village_image,
            commands::export_commits_csv,
            commands::open_external,
            commands::scan_local_repositories,
            commands::claim_daily_bonus,
            commands::claim_quest,
            commands::sync_now,
            commands::story_list,
            commands::expedition_state,
            commands::expedition_start,
            commands::expedition_buy_gear,
            commands::public_settings,
            commands::active_account_view,
            commands::show_window,
        ])
        .run(tauri::generate_context!())
        .expect("Commit Village 縺ｮ襍ｷ蜍輔↓螟ｱ謨励＠縺ｾ縺励◆");
}
