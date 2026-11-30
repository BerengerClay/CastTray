#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod cast_manager;
mod cast_v2;
mod commands;
mod models;
mod tray;
mod window;

use std::sync::Arc;

use cast_manager::CastManager;
use commands::AppState;
use tauri::{Emitter, Manager, WindowEvent};

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let app_handle = app.handle().clone();

            let cast = CastManager::new(move |devices| {
                let _ = app_handle.emit("cast:devices-updated", &devices);
            });
            cast.start();

            app.manage(AppState {
                cast: Arc::clone(&cast),
            });

            tray::setup(app, Arc::clone(&cast))?;

            if let Some(win) = app.get_webview_window("main") {
                let win_clone = win.clone();
                win.on_window_event(move |event| {
                    if let WindowEvent::Focused(false) = event {
                        let _ = win_clone.hide();
                    }
                });

                window::position_bottom_right(app.handle());
                let _ = win.show();
                let _ = win.set_focus();
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::cast_get_devices,
            commands::cast_rescan,
            commands::cast_play,
            commands::cast_pause,
            commands::cast_next,
            commands::cast_previous,
            commands::cast_seek,
            commands::cast_set_volume,
            commands::cast_set_muted,
            commands::cast_stop,
            commands::hide_window
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
