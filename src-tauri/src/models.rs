use serde::Serialize;

/// Snapshot of the currently playing media on a Cast device.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSnapshot {
    pub title: String,
    pub subtitle: String,
    pub album_name: String,
    pub artwork_url: Option<String>,
    pub player_state: String,
    pub current_time: f32,
    pub duration: f32,
    pub updated_at: u64,
}

/// Snapshot of a discovered Google Cast device and its playback state.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceSnapshot {
    pub id: String,
    pub friendly_name: String,
    pub model_name: String,
    pub host: String,
    pub port: u16,
    pub connected: bool,
    pub volume: f32,
    pub muted: bool,
    pub app_name: Option<String>,
    pub status_text: Option<String>,
    pub is_idle: bool,
    pub media: Option<MediaSnapshot>,
}

/// Commands dispatched to a device worker thread.
pub enum DeviceCommand {
    Play,
    Pause,
    Next,
    Previous,
    Seek(f32),
    SetVolume(f32),
    SetMuted(bool),
    StopCasting,
    Shutdown,
}
