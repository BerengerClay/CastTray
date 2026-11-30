use std::sync::Arc;

use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

use crate::autostart;
use crate::cast_manager::CastManager;
use crate::window;

/// Builds the system tray icon, context menu, and click/menu handlers.
pub fn setup(app: &tauri::App, cast: Arc<CastManager>) -> tauri::Result<()> {
    let toggle_item = MenuItem::with_id(
        app,
        "toggle",
        "Afficher / Masquer le contrôleur",
        true,
        None::<&str>,
    )?;
    let rescan_item =
        MenuItem::with_id(app, "rescan", "Rechercher les enceintes", true, None::<&str>)?;
    let autostart_item = CheckMenuItem::with_id(
        app,
        "autostart",
        "Lancer au démarrage de Windows",
        true,
        autostart::is_enabled(),
        None::<&str>,
    )?;
    let quit_item = MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &toggle_item,
            &rescan_item,
            &PredefinedMenuItem::separator(app)?,
            &autostart_item,
            &PredefinedMenuItem::separator(app)?,
            &quit_item,
        ],
    )?;

    let tray_icon = Image::from_bytes(include_bytes!("../icons/tray-icon.png"))?;
    let autostart_ref = autostart_item.clone();

    TrayIconBuilder::with_id("main-tray")
        .icon(tray_icon)
        .tooltip("Cast Tray — Google Cast")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "toggle" => window::toggle(app),
            "rescan" => cast.rescan(),
            "autostart" => {
                let checked = autostart_ref.is_checked().unwrap_or(false);
                autostart::set_enabled(checked);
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
                window::toggle(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}
