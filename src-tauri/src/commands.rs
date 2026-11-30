use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::cast_manager::CastManager;
use crate::models::{DeviceCommand, DeviceSnapshot};
use crate::window;

/// Shared application state exposed to Tauri commands.
pub struct AppState {
    pub cast: Arc<CastManager>,
}

#[tauri::command]
pub fn cast_get_devices(state: State<AppState>) -> Vec<DeviceSnapshot> {
    state.cast.get_snapshot()
}

#[tauri::command]
pub fn cast_rescan(state: State<AppState>) -> bool {
    state.cast.rescan();
    true
}

#[tauri::command]
pub fn cast_play(state: State<AppState>, id: String) -> bool {
    state.cast.send_command(&id, DeviceCommand::Play)
}

#[tauri::command]
pub fn cast_pause(state: State<AppState>, id: String) -> bool {
    state.cast.send_command(&id, DeviceCommand::Pause)
}

#[tauri::command]
pub fn cast_next(state: State<AppState>, id: String) -> bool {
    state.cast.send_command(&id, DeviceCommand::Next)
}

#[tauri::command]
pub fn cast_previous(state: State<AppState>, id: String) -> bool {
    state.cast.send_command(&id, DeviceCommand::Previous)
}

#[tauri::command]
pub fn cast_seek(state: State<AppState>, id: String, time: f32) -> bool {
    state.cast.send_command(&id, DeviceCommand::Seek(time))
}

#[tauri::command]
pub fn cast_set_volume(state: State<AppState>, id: String, level: f32) -> bool {
    state.cast.send_command(&id, DeviceCommand::SetVolume(level))
}

#[tauri::command]
pub fn cast_set_muted(state: State<AppState>, id: String, muted: bool) -> bool {
    state.cast.send_command(&id, DeviceCommand::SetMuted(muted))
}

#[tauri::command]
pub fn cast_stop(state: State<AppState>, id: String) -> bool {
    state.cast.send_command(&id, DeviceCommand::StopCasting)
}

#[tauri::command]
pub fn hide_window(app: AppHandle) {
    window::hide(&app);
}
