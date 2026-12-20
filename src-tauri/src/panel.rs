//! Bottom-anchored window geometry.
//!
//! The strip is a frameless window pinned to the bottom edge of the monitor's
//! work area (so it never sits under the taskbar). Opening the side panel only
//! makes the window taller; it stays bottom-anchored so the village does not
//! jump while the player reads.

use tauri::{LogicalSize, PhysicalPosition, WebviewWindow};

pub const MIN_HEIGHT: f64 = 160.0;
pub const MAX_HEIGHT: f64 = 760.0;
pub const PANEL_HEIGHT: f64 = 620.0;
pub const MIN_WIDTH: f64 = 560.0;
pub const MAX_WIDTH: f64 = 2400.0;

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

fn clamp_axis(value: i32, size: i32, min: i32, max: i32) -> i32 {
    let upper = (max - size).max(min);
    value.clamp(min, upper)
}

fn fit_size(
    work_w: i32,
    work_h: i32,
    scale: f64,
    logical_width: f64,
    logical_height: f64,
) -> (f64, f64) {
    let width_limit = (work_w as f64 / scale).max(MIN_WIDTH);
    let width = logical_width.clamp(MIN_WIDTH, width_limit);
    let height_limit = (work_h as f64 / scale - 16.0).max(MIN_HEIGHT);
    let height = logical_height.clamp(MIN_HEIGHT, height_limit).min(MAX_HEIGHT);
    (width, height)
}

/// Moves the window to the bottom center of the current monitor and resizes it.
pub fn place_bottom(window: &WebviewWindow, logical_height: f64, logical_width: f64) -> tauri::Result<()> {
    let Some((work_x, work_y, work_w, work_h, scale)) = monitor_work_area(window)? else {
        window.set_size(LogicalSize::new(logical_width, logical_height))?;
        return Ok(());
    };

    let (logical_width, height) = fit_size(work_w, work_h, scale, logical_width, logical_height);

    let width_px = (logical_width * scale).round() as i32;
    let height_px = (height * scale).round() as i32;
    let x = work_x + ((work_w - width_px) / 2).max(0);
    let y = work_y + (work_h - height_px).max(0);

    window.set_size(LogicalSize::new(logical_width, height))?;
    window.set_position(PhysicalPosition::new(x, y))?;
    Ok(())
}

/// Places the window at a saved top-left position, clamped to the current
/// monitor's work area so a disconnected monitor cannot strand the strip.
pub fn place_at(
    window: &WebviewWindow,
    x: i32,
    y: i32,
    logical_height: f64,
    logical_width: f64,
) -> tauri::Result<()> {
    let Some((work_x, work_y, work_w, work_h, scale)) = monitor_work_area(window)? else {
        window.set_size(LogicalSize::new(logical_width, logical_height))?;
        return Ok(());
    };

    let (logical_width, height) = fit_size(work_w, work_h, scale, logical_width, logical_height);
    let width_px = (logical_width * scale).round() as i32;
    let height_px = (height * scale).round() as i32;
    let x = clamp_axis(x, width_px, work_x, work_x + work_w);
    let y = clamp_axis(y, height_px, work_y, work_y + work_h);

    window.set_size(LogicalSize::new(logical_width, height))?;
    window.set_position(PhysicalPosition::new(x, y))?;
    Ok(())
}

/// Resizes the window while keeping its current horizontal position and bottom
/// edge, so opening the panel or changing the strip height does not snap a
/// dragged window back to the bottom center.
pub fn resize_anchored(
    window: &WebviewWindow,
    logical_height: f64,
    logical_width: f64,
) -> tauri::Result<()> {
    let Some((work_x, work_y, work_w, work_h, scale)) = monitor_work_area(window)? else {
        window.set_size(LogicalSize::new(logical_width, logical_height))?;
        return Ok(());
    };

    let current_pos = window.outer_position()?;
    let (logical_width, height) = fit_size(work_w, work_h, scale, logical_width, logical_height);
    let width_px = (logical_width * scale).round() as i32;
    let height_px = (height * scale).round() as i32;
    // Keep the horizontal centre and bottom edge anchored while resizing.
    let current_size = window.outer_size()?;
    let centre = current_pos.x + current_size.width as i32 / 2;
    let bottom = current_pos.y + current_size.height as i32;
    let x = clamp_axis(centre - width_px / 2, width_px, work_x, work_x + work_w);
    let y = clamp_axis(bottom - height_px, height_px, work_y, work_y + work_h);

    window.set_size(LogicalSize::new(logical_width, height))?;
    window.set_position(PhysicalPosition::new(x, y))?;
    Ok(())
}

pub fn open_panel(window: &WebviewWindow, strip_height: f64, width: f64) -> tauri::Result<()> {
    resize_anchored(window, PANEL_HEIGHT.max(strip_height + 240.0), width)
}

pub fn close_panel(window: &WebviewWindow, strip_height: f64, width: f64) -> tauri::Result<()> {
    resize_anchored(window, strip_height, width)
}

pub fn clamp_strip_height(value: f64) -> f64 {
    value.clamp(MIN_HEIGHT, MAX_HEIGHT)
}

pub fn clamp_strip_width(value: f64) -> f64 {
    value.clamp(MIN_WIDTH, MAX_WIDTH)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_axis_keeps_the_window_inside_the_work_area() {
        assert_eq!(clamp_axis(-100, 800, 0, 1920), 0);
        assert_eq!(clamp_axis(1500, 800, 0, 1920), 1120);
        assert_eq!(clamp_axis(400, 800, 0, 1920), 400);
        // A window wider than the work area still starts at the work area edge.
        assert_eq!(clamp_axis(50, 2000, 0, 1920), 0);
    }

    #[test]
    fn fit_size_respects_minimums_and_the_work_area() {
        let (width, height) = fit_size(1920, 1040, 1.0, 1200.0, 220.0);
        assert_eq!(width, 1200.0);
        assert_eq!(height, 220.0);

        let (width, height) = fit_size(1920, 1040, 1.0, 100.0, 5000.0);
        assert_eq!(width, MIN_WIDTH);
        assert_eq!(height, MAX_HEIGHT);

        let (_, height) = fit_size(1920, 1040, 1.0, 1200.0, 100.0);
        assert_eq!(height, MIN_HEIGHT);

        let (_, height) = fit_size(1920, 300, 1.0, 1200.0, 500.0);
        assert_eq!(height, 284.0);
    }

    #[test]
    fn strip_width_is_clamped_to_a_usable_range() {
        assert_eq!(clamp_strip_width(100.0), MIN_WIDTH);
        assert_eq!(clamp_strip_width(1200.0), 1200.0);
        assert_eq!(clamp_strip_width(9999.0), MAX_WIDTH);
    }
}
