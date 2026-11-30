use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize};

const WINDOW_WIDTH: f64 = 380.0;
const WINDOW_HEIGHT: f64 = 262.0;
const WINDOW_MARGIN: f64 = 12.0;

/// Positions the main popup window in the bottom-right corner of the monitor under the cursor.
pub fn position_bottom_right(app: &AppHandle) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };

    // Prefer the monitor under the cursor (where the user clicked the tray icon),
    // falling back to the primary monitor.
    let target_monitor = win
        .cursor_position()
        .ok()
        .and_then(|pos| {
            win.available_monitors().ok().and_then(|monitors| {
                monitors.into_iter().find(|m| {
                    let p = m.position();
                    let s = m.size();
                    pos.x >= p.x as f64
                        && pos.x < (p.x + s.width as i32) as f64
                        && pos.y >= p.y as f64
                        && pos.y < (p.y + s.height as i32) as f64
                })
            })
        })
        .or_else(|| win.primary_monitor().ok().flatten());

    let Some(monitor) = target_monitor else {
        return;
    };
    let scale = monitor.scale_factor();
    let work = monitor.work_area();

    let win_w = (WINDOW_WIDTH * scale).round() as i32;
    let win_h = (WINDOW_HEIGHT * scale).round() as i32;
    let margin = (WINDOW_MARGIN * scale).round() as i32;

    let x = work.position.x + work.size.width as i32 - win_w - margin;
    let y = work.position.y + work.size.height as i32 - win_h - margin;

    let _ = win.set_size(PhysicalSize::new(win_w as u32, win_h as u32));
    let _ = win.set_position(PhysicalPosition::new(x, y));
}

/// Toggles visibility of the main popup window.
pub fn toggle(app: &AppHandle) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    if win.is_visible().unwrap_or(false) {
        let _ = win.hide();
    } else {
        position_bottom_right(app);
        let _ = win.show();
        let _ = win.set_focus();
    }
}

/// Hides the main popup window.
pub fn hide(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.hide();
    }
}
