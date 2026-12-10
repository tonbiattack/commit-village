use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager,
};

use crate::commands;

pub fn build(app: &tauri::App) -> tauri::Result<TrayIcon> {
    let show = MenuItem::with_id(app, "show", "表示", true, None::<&str>)?;
    let hide = MenuItem::with_id(app, "hide", "隠す", true, None::<&str>)?;
    let sync = MenuItem::with_id(app, "sync", "今すぐ同期", true, None::<&str>)?;
    let click = MenuItem::with_id(
        app,
        "click_through",
        "クリック操作を切り替え",
        true,
        None::<&str>,
    )?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "終了", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &hide, &sync, &click, &separator, &quit])?;

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Commit Village")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => reveal(app),
            "hide" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
            }
            "sync" => {
                let handle = app.clone();
                std::thread::spawn(move || {
                    let _ = commands::run_sync(&handle);
                });
            }
            "click_through" => {
                let enabled = commands::click_through_enabled(app);
                let _ = commands::set_click_through_value(app, !enabled);
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                    // The frontend opens the activity panel instead of toggling
                    // the window, so a left click always leads somewhere useful.
                    let _ = app.emit("open-panel", ());
                }
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)
}

fn reveal(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}
