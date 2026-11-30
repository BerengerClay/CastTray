use std::collections::HashMap;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mdns_sd::{ServiceDaemon, ServiceEvent};
use serde_json::Value;

use crate::cast_v2::CastSocket;
use crate::models::{DeviceCommand, DeviceSnapshot, MediaSnapshot};

const MEDIA_NAMESPACE: &str = "urn:x-cast:com.google.cast.media";
const RECEIVER_NAMESPACE: &str = "urn:x-cast:com.google.cast.receiver";
const HEARTBEAT_NAMESPACE: &str = "urn:x-cast:com.google.cast.tp.heartbeat";

struct DeviceEntry {
    snapshot: DeviceSnapshot,
    cmd_tx: Sender<DeviceCommand>,
}

type StateCallback = Arc<dyn Fn(Vec<DeviceSnapshot>) + Send + Sync>;

pub struct CastManager {
    devices: Arc<Mutex<HashMap<String, DeviceEntry>>>,
    on_state: StateCallback,
    rescan_tx: Mutex<Option<Sender<()>>>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl CastManager {
    pub fn new<F>(on_state: F) -> Arc<Self>
    where
        F: Fn(Vec<DeviceSnapshot>) + Send + Sync + 'static,
    {
        Arc::new(Self {
            devices: Arc::new(Mutex::new(HashMap::new())),
            on_state: Arc::new(on_state),
            rescan_tx: Mutex::new(None),
        })
    }

    pub fn start(self: &Arc<Self>) {
        self.rescan();
    }

    pub fn rescan(self: &Arc<Self>) {
        if let Some(old_tx) = self.rescan_tx.lock().unwrap().take() {
            let _ = old_tx.send(());
        }

        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        *self.rescan_tx.lock().unwrap() = Some(stop_tx);

        let manager = Arc::clone(self);
        thread::spawn(move || {
            let Ok(mdns) = ServiceDaemon::new() else {
                return;
            };
            let Ok(receiver) = mdns.browse("_googlecast._tcp.local.") else {
                return;
            };

            loop {
                if stop_rx.try_recv().is_ok() {
                    let _ = mdns.shutdown();
                    break;
                }

                match receiver.recv_timeout(Duration::from_millis(400)) {
                    Ok(ServiceEvent::ServiceResolved(info)) => {
                        let props = info.get_properties();
                        let id = props
                            .get_property_val_str("id")
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| info.get_fullname().to_string());
                        let friendly_name = props
                            .get_property_val_str("fn")
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| info.get_fullname().to_string());
                        let model_name = props
                            .get_property_val_str("md")
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| "Google Cast".to_string());

                        let host = info
                            .get_addresses_v4()
                            .into_iter()
                            .next()
                            .map(|ip| ip.to_string())
                            .or_else(|| {
                                info.get_addresses()
                                    .into_iter()
                                    .next()
                                    .map(|ip| ip.to_string())
                            });

                        let Some(host) = host else { continue };
                        let port = info.get_port();

                        manager.upsert_device(id, friendly_name, model_name, host, port);
                    }
                    Ok(_) => {}
                    Err(e) => {
                        if e.to_string().contains("disconnected") {
                            break;
                        }
                    }
                }
            }
        });
    }

    fn upsert_device(
        self: &Arc<Self>,
        id: String,
        friendly_name: String,
        model_name: String,
        host: String,
        port: u16,
    ) {
        let mut map = self.devices.lock().unwrap();
        if let Some(entry) = map.get_mut(&id) {
            let changed = entry.snapshot.host != host || entry.snapshot.port != port;
            entry.snapshot.friendly_name = friendly_name.clone();
            entry.snapshot.model_name = model_name.clone();
            if !changed {
                drop(map);
                self.emit_state();
                return;
            }
            let _ = entry.cmd_tx.send(DeviceCommand::Shutdown);
        }

        let snapshot = DeviceSnapshot {
            id: id.clone(),
            friendly_name,
            model_name,
            host: host.clone(),
            port,
            connected: false,
            volume: 0.5,
            muted: false,
            app_name: None,
            status_text: None,
            is_idle: true,
            media: None,
        };

        let (cmd_tx, cmd_rx) = mpsc::channel::<DeviceCommand>();
        map.insert(
            id.clone(),
            DeviceEntry {
                snapshot,
                cmd_tx,
            },
        );
        drop(map);

        self.emit_state();

        let manager = Arc::clone(self);
        thread::spawn(move || {
            device_worker(manager, id, host, port, cmd_rx);
        });
    }

    pub fn get_snapshot(&self) -> Vec<DeviceSnapshot> {
        let map = self.devices.lock().unwrap();
        let mut list: Vec<DeviceSnapshot> = map.values().map(|e| e.snapshot.clone()).collect();
        list.sort_by(|a, b| {
            a.media
                .is_none()
                .cmp(&b.media.is_none())
                .then_with(|| a.is_idle.cmp(&b.is_idle))
                .then_with(|| a.friendly_name.to_lowercase().cmp(&b.friendly_name.to_lowercase()))
        });
        list
    }

    fn emit_state(&self) {
        let snap = self.get_snapshot();
        (self.on_state)(snap);
    }

    fn update_device<F: FnOnce(&mut DeviceSnapshot)>(&self, id: &str, f: F) {
        let mut map = self.devices.lock().unwrap();
        if let Some(entry) = map.get_mut(id) {
            f(&mut entry.snapshot);
            drop(map);
            self.emit_state();
        }
    }

    pub fn send_command(&self, id: &str, cmd: DeviceCommand) -> bool {
        let map = self.devices.lock().unwrap();
        if let Some(entry) = map.get(id) {
            entry.cmd_tx.send(cmd).is_ok()
        } else {
            false
        }
    }
}

fn wait_or_shutdown(cmd_rx: &mpsc::Receiver<DeviceCommand>, dur: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < dur {
        match cmd_rx.recv_timeout(Duration::from_millis(250)) {
            Ok(DeviceCommand::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => return true,
            _ => {}
        }
    }
    false
}

fn device_worker(
    manager: Arc<CastManager>,
    id: String,
    host: String,
    port: u16,
    cmd_rx: mpsc::Receiver<DeviceCommand>,
) {
    loop {
        if let Ok(DeviceCommand::Shutdown) = cmd_rx.try_recv() {
            return;
        }

        let Ok(mut sock) = CastSocket::connect(&host, port) else {
            manager.update_device(&id, |s| s.connected = false);
            if wait_or_shutdown(&cmd_rx, Duration::from_secs(6)) {
                return;
            }
            continue;
        };

        manager.update_device(&id, |s| s.connected = true);
        let _ = sock.request_receiver_status();

        let mut connected_transport: Option<String> = None;
        let mut active_session_id: Option<String> = None;
        let mut active_media_session_id: Option<i64> = None;
        let mut last_ping = Instant::now();
        let mut last_poll = Instant::now();

        loop {
            // Drain any pending commands immediately
            while let Ok(cmd) = cmd_rx.try_recv() {
                match cmd {
                    DeviceCommand::Shutdown => return,
                    DeviceCommand::Play => {
                        if let (Some(tr), Some(msid)) = (&connected_transport, active_media_session_id) {
                            let _ = sock.send_media_cmd(tr, "PLAY", msid, None);
                            manager.update_device(&id, |s| {
                                if let Some(m) = &mut s.media {
                                    m.player_state = "PLAYING".to_string();
                                    m.updated_at = now_ms();
                                }
                            });
                        }
                    }
                    DeviceCommand::Pause => {
                        if let (Some(tr), Some(msid)) = (&connected_transport, active_media_session_id) {
                            let _ = sock.send_media_cmd(tr, "PAUSE", msid, None);
                            manager.update_device(&id, |s| {
                                if let Some(m) = &mut s.media {
                                    m.player_state = "PAUSED".to_string();
                                    m.updated_at = now_ms();
                                }
                            });
                        }
                    }
                    DeviceCommand::Next => {
                        if let (Some(tr), Some(msid)) = (&connected_transport, active_media_session_id) {
                            let _ = sock.send_media_cmd(tr, "QUEUE_NEXT", msid, None);
                        }
                    }
                    DeviceCommand::Previous => {
                        if let (Some(tr), Some(msid)) = (&connected_transport, active_media_session_id) {
                            let _ = sock.send_media_cmd(tr, "QUEUE_PREV", msid, None);
                        }
                    }
                    DeviceCommand::Seek(t) => {
                        if let (Some(tr), Some(msid)) = (&connected_transport, active_media_session_id) {
                            let _ = sock.send_media_cmd(
                                tr,
                                "SEEK",
                                msid,
                                Some(("currentTime", Value::from(t.max(0.0)))),
                            );
                            manager.update_device(&id, |s| {
                                if let Some(m) = &mut s.media {
                                    m.current_time = t.max(0.0);
                                    m.updated_at = now_ms();
                                }
                            });
                        }
                    }
                    DeviceCommand::SetVolume(lvl) => {
                        let clamped = lvl.clamp(0.0, 1.0);
                        manager.update_device(&id, |s| s.volume = clamped);
                        let _ = sock.set_volume(clamped);
                    }
                    DeviceCommand::SetMuted(muted) => {
                        manager.update_device(&id, |s| s.muted = muted);
                        let _ = sock.set_muted(muted);
                    }
                    DeviceCommand::StopCasting => {
                        if let Some(sid) = &active_session_id {
                            let _ = sock.stop_app(sid);
                            connected_transport = None;
                            active_session_id = None;
                            active_media_session_id = None;
                            manager.update_device(&id, |s| {
                                s.is_idle = true;
                                s.app_name = None;
                                s.status_text = None;
                                s.media = None;
                            });
                        }
                    }
                }
            }

            // Heartbeat every 5s
            if last_ping.elapsed() >= Duration::from_secs(5) {
                if sock.send_ping().is_err() {
                    break;
                }
                last_ping = Instant::now();
            }

            // Periodic refresh every 4s (also catches media position updates)
            if last_poll.elapsed() >= Duration::from_secs(4) {
                last_poll = Instant::now();
                if sock.request_receiver_status().is_err() {
                    break;
                }
                if let Some(tr) = &connected_transport {
                    let _ = sock.request_media_status(tr);
                }
            }

            // Non-blocking-ish read (350ms socket timeout)
            match sock.try_read() {
                Ok(Some(msg)) => {
                    let Ok(val) = serde_json::from_str::<Value>(&msg.payload_utf8) else {
                        continue;
                    };
                    let msg_type = val.get("type").and_then(|v| v.as_str()).unwrap_or("");

                    if msg.namespace == HEARTBEAT_NAMESPACE && msg_type == "PING" {
                        let _ = sock.send_pong();
                        continue;
                    }

                    if msg.namespace == RECEIVER_NAMESPACE && msg_type == "RECEIVER_STATUS" {
                        handle_receiver_status(
                            &manager,
                            &id,
                            &mut sock,
                            &val,
                            &mut connected_transport,
                            &mut active_session_id,
                            &mut active_media_session_id,
                        );
                    } else if msg.namespace == MEDIA_NAMESPACE && msg_type == "MEDIA_STATUS" {
                        handle_media_status(
                            &manager,
                            &id,
                            &val,
                            &mut active_media_session_id,
                        );
                    }
                }
                Ok(None) => {}
                Err(_) => break,
            }
        }

        manager.update_device(&id, |s| s.connected = false);
        if wait_or_shutdown(&cmd_rx, Duration::from_secs(5)) {
            return;
        }
    }
}

fn handle_receiver_status(
    manager: &CastManager,
    id: &str,
    sock: &mut CastSocket,
    val: &Value,
    connected_transport: &mut Option<String>,
    active_session_id: &mut Option<String>,
    active_media_session_id: &mut Option<i64>,
) {
    let Some(status) = val.get("status") else {
        return;
    };

    let vol_level = status
        .pointer("/volume/level")
        .and_then(|v| v.as_f64())
        .map(|v| (v as f32).clamp(0.0, 1.0));
    let vol_muted = status.pointer("/volume/muted").and_then(|v| v.as_bool());

    let apps = status.get("applications").and_then(|v| v.as_array());
    let active_app = apps
        .and_then(|arr| {
            arr.iter()
                .find(|a| !a.get("isIdleScreen").and_then(|b| b.as_bool()).unwrap_or(false))
                .or_else(|| arr.first())
        })
        .filter(|a| !a.get("isIdleScreen").and_then(|b| b.as_bool()).unwrap_or(false));

    let Some(app) = active_app else {
        *connected_transport = None;
        *active_session_id = None;
        *active_media_session_id = None;
        manager.update_device(id, |s| {
            if let Some(l) = vol_level {
                s.volume = l;
            }
            if let Some(m) = vol_muted {
                s.muted = m;
            }
            s.is_idle = true;
            s.app_name = None;
            s.status_text = None;
            s.media = None;
        });
        return;
    };

    let session_id = app
        .get("sessionId")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let transport_id = app
        .get("transportId")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let display_name = app
        .get("displayName")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let status_text = app
        .get("statusText")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    let has_media_ns = app
        .get("namespaces")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .any(|n| n.get("name").and_then(|s| s.as_str()) == Some(MEDIA_NAMESPACE))
        })
        .unwrap_or(false);

    *active_session_id = session_id;

    manager.update_device(id, |s| {
        if let Some(l) = vol_level {
            s.volume = l;
        }
        if let Some(m) = vol_muted {
            s.muted = m;
        }
        s.is_idle = false;
        s.app_name = display_name;
        s.status_text = status_text;
        if !has_media_ns {
            s.media = None;
        }
    });

    if has_media_ns {
        if let Some(tr) = transport_id {
            if connected_transport.as_deref() != Some(tr.as_str()) {
                if sock.send_connect(&tr).is_ok() {
                    *connected_transport = Some(tr.clone());
                    let _ = sock.request_media_status(&tr);
                }
            }
        }
    } else {
        *connected_transport = None;
        *active_media_session_id = None;
    }
}

fn handle_media_status(
    manager: &CastManager,
    id: &str,
    val: &Value,
    active_media_session_id: &mut Option<i64>,
) {
    let Some(entries) = val.get("status").and_then(|v| v.as_array()) else {
        return;
    };
    let Some(entry) = entries.first() else {
        // Keep previous media snapshot if Cast briefly reports an empty status array while transitioning tracks
        return;
    };

    if let Some(msid) = entry.get("mediaSessionId").and_then(|v| v.as_i64()) {
        *active_media_session_id = Some(msid);
    }

    let player_state = entry
        .get("playerState")
        .and_then(|v| v.as_str())
        .unwrap_or("IDLE")
        .to_string();

    let current_time = entry
        .get("currentTime")
        .and_then(|v| v.as_f64())
        .map(|v| v as f32);

    let media_obj = entry.get("media");
    let duration = media_obj
        .and_then(|m| m.get("duration"))
        .and_then(|v| v.as_f64())
        .map(|v| v as f32);

    let meta = media_obj.and_then(|m| m.get("metadata"));

    manager.update_device(id, |s| {
        let prev = s.media.as_ref();
        let title = meta
            .and_then(|m| m.get("title").or_else(|| m.get("episodeTitle")).and_then(|v| v.as_str()))
            .map(|x| x.to_string())
            .or_else(|| prev.map(|p| p.title.clone()))
            .or_else(|| s.status_text.clone())
            .or_else(|| s.app_name.clone())
            .unwrap_or_else(|| "En cours de lecture".to_string());

        let subtitle = meta
            .and_then(|m| {
                m.get("artist")
                    .or_else(|| m.get("subtitle"))
                    .or_else(|| m.get("albumArtist"))
                    .or_else(|| m.get("seriesTitle"))
                    .and_then(|v| v.as_str())
            })
            .map(|x| x.to_string())
            .or_else(|| prev.map(|p| p.subtitle.clone()))
            .unwrap_or_default();

        let album_name = meta
            .and_then(|m| m.get("albumName").and_then(|v| v.as_str()))
            .map(|x| x.to_string())
            .or_else(|| prev.map(|p| p.album_name.clone()))
            .unwrap_or_default();

        let artwork_url = meta
            .and_then(|m| m.get("images").and_then(|v| v.as_array()))
            .and_then(|arr| arr.first())
            .and_then(|img| img.get("url").and_then(|v| v.as_str()))
            .map(|x| x.to_string())
            .or_else(|| prev.and_then(|p| p.artwork_url.clone()));

        s.media = Some(MediaSnapshot {
            title,
            subtitle,
            album_name,
            artwork_url,
            player_state,
            current_time: current_time.unwrap_or_else(|| prev.map(|p| p.current_time).unwrap_or(0.0)),
            duration: duration.unwrap_or_else(|| prev.map(|p| p.duration).unwrap_or(0.0)),
            updated_at: now_ms(),
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore]
    fn live_discover() {
        let mgr = CastManager::new(|devices| {
            println!("--- UPDATE ({} devices) ---", devices.len());
            for d in &devices {
                println!(
                    "  {} ({}) @ {}:{} conn={} vol={}% idle={} app={:?} media={:?}",
                    d.friendly_name,
                    d.model_name,
                    d.host,
                    d.port,
                    d.connected,
                    (d.volume * 100.0).round(),
                    d.is_idle,
                    d.app_name,
                    d.media.as_ref().map(|m| format!("[{}] {}", m.player_state, m.title))
                );
            }
        });
        mgr.start();
        thread::sleep(Duration::from_secs(7));
    }
}
