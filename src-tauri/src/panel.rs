//! Bottom-anchored window geometry.
//!
//! The strip is a frameless window pinned to the bottom edge of the monitor's
//! work area (so it never sits under the taskbar). Opening the side panel only
//! makes the window taller; it stays bottom-anchored so the village does not
//! jump while the player reads.

use tauri::{LogicalSize, PhysicalPosition, WebviewWindow};

pub const DEFAULT_STRIP_HEIGHT: f64 = 220.0;
pub const MIN_HEIGHT: f64 = 160.0;
pub const MAX_HEIGHT: f64 = 760.0;
pub const PANEL_HEIGHT: f64 = 620.0;
pub const MIN_WIDTH: f64 = 720.0;

type WorkArea = (i32, i32, i32, i32, f64);

fn monitor_work_area(window: &WebviewWindow) -> tauri::Result<Option<WorkArea>> {
    let monitor = match window.current_monitor()? {
        Some(monitor) => Some(monitor),
        None => window.primary_monitor()?,
    };
    let Some(monitor) = monitor else {
        return Ok(None);
    };
    let work = monitor.work_area();
    Ok(Some((
        work.position.x,
        work.position.y,
        work.size.width as i32,
        work.size.height as i32,
        monitor.scale_factor(),
    )))
}

/// Moves the window to the bottom center of the current monitor and resizes it.
pub fn place_bottom(window: &WebviewWindow, logical_height: f64) -> tauri::Result<()> {
    let Some((work_x, work_y, work_w, work_h, scale)) = monitor_work_area(window)? else {
        window.set_size(LogicalSize::new(MIN_WIDTH, logical_height))?;
        return Ok(());
    };

    let current = window.outer_size()?;
    let logical_width = (current.width as f64 / scale).clamp(MIN_WIDTH, work_w as f64 / scale);
    let height_limit = (work_h as f64 / scale - 16.0).max(MIN_HEIGHT);
    let height = logical_height
        .clamp(MIN_HEIGHT, height_limit)
        .min(MAX_HEIGHT);

    let width_px = (logical_width * scale).round() as i32;
    let height_px = (height * scale).round() as i32;
    let x = work_x + ((work_w - width_px) / 2).max(0);
    let y = work_y + (work_h - height_px).max(0);

    window.set_size(LogicalSize::new(logical_width, height))?;
    window.set_position(PhysicalPosition::new(x, y))?;
    Ok(())
}

pub fn open_panel(window: &WebviewWindow, strip_height: f64) -> tauri::Result<()> {
    place_bottom(window, PANEL_HEIGHT.max(strip_height + 240.0))
}

pub fn close_panel(window: &WebviewWindow, strip_height: f64) -> tauri::Result<()> {
    place_bottom(window, strip_height)
}

pub fn clamp_strip_height(value: f64) -> f64 {
    value.clamp(MIN_HEIGHT, MAX_HEIGHT)
}
