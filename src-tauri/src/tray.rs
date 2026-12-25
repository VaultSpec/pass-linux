//! The tray icon, closing to the tray, and starting at login.
//!
//! With the tray on (the default), closing the window hides it: VaultSpec Pass keeps running, so the browser extension
//! and a PIN kept while the app is open go on working. The tray menu opens the window, locks the vault (the window
//! does the locking; this side only asks) and quits. Desktops without a tray (GNOME without the AppIndicator
//! extension) show no icon; a second launch still brings the window back (single-instance).
//!
//! Starting at login is an XDG autostart entry with `--hidden`: the app starts in the tray, locked.

use std::sync::Mutex;

use serde_json::{json, Value};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, Runtime, WindowEvent};
use tauri_plugin_autostart::ManagerExt;

const TRAY_ID: &str = "main";
pub const HIDDEN_ARG: &str = "--hidden";

/// The lock item, enabled while the vault is open.
pub struct TrayState {
    lock: Mutex<Option<MenuItem<tauri::Wry>>>,
    locked: Mutex<bool>,
}

impl TrayState {
    pub fn new() -> Self {
        Self { lock: Mutex::new(None), locked: Mutex::new(true) }
    }
}

fn settings_path<R: Runtime>(app: &AppHandle<R>) -> Option<std::path::PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("desktop.json"))
}

pub fn read_settings<R: Runtime>(app: &AppHandle<R>) -> Value {
    settings_path(app)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| json!({}))
}

pub fn write_setting<R: Runtime>(app: &AppHandle<R>, key: &str, value: Value) -> Result<(), String> {
    let path = settings_path(app).ok_or("no config folder")?;
    let mut settings = read_settings(app);
    settings[key] = value;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, settings.to_string()).map_err(|e| e.to_string())
}

pub fn tray_enabled<R: Runtime>(app: &AppHandle<R>) -> bool {
    read_settings(app).get("tray").and_then(Value::as_bool).unwrap_or(true)
}

pub fn show_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    if app.tray_by_id(TRAY_ID).is_some() {
        return Ok(());
    }
    let open = MenuItem::with_id(app, "open", "Open VaultSpec Pass", true, None::<&str>)?;
    let locked = *app.state::<TrayState>().locked.lock().unwrap();
    let lock = MenuItem::with_id(app, "lock", "Lock Now", !locked, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit VaultSpec Pass", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &lock, &quit])?;
    *app.state::<TrayState>().lock.lock().unwrap() = Some(lock);
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("VaultSpec Pass")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "lock" => {
                let _ = app.emit_to("main", "vsp-lock", ());
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let tauri::tray::TrayIconEvent::Click { button: tauri::tray::MouseButton::Left, .. } = event {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

fn remove_tray(app: &AppHandle) {
    let _ = app.remove_tray_by_id(TRAY_ID);
    *app.state::<TrayState>().lock.lock().unwrap() = None;
}

/// At start: the tray if it's on, and hidden if started at login.
pub fn setup(app: &AppHandle) {
    if tray_enabled(app) {
        let _ = build_tray(app);
        if std::env::args().any(|a| a == HIDDEN_ARG) {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.hide();
            }
        }
    }
}

/// Closing the window hides it while the tray is on.
pub fn on_window_event(window: &tauri::Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        if window.label() == "main" && window.app_handle().tray_by_id(TRAY_ID).is_some() {
            api.prevent_close();
            let _ = window.hide();
        }
    }
}

#[tauri::command]
pub fn tray_get(app: AppHandle) -> bool {
    tray_enabled(&app)
}

#[tauri::command]
pub fn tray_set(app: AppHandle, on: bool) -> Result<(), String> {
    write_setting(&app, "tray", json!(on))?;
    if on {
        build_tray(&app).map_err(|e| e.to_string())
    } else {
        remove_tray(&app);
        Ok(())
    }
}

#[tauri::command]
pub fn autostart_get(app: AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
pub fn autostart_set(app: AppHandle, on: bool) -> Result<(), String> {
    let launcher = app.autolaunch();
    if on { launcher.enable() } else { launcher.disable() }.map_err(|e| e.to_string())
}

/// The window says whether the vault is open: "Lock Now" is offered only then.
#[tauri::command]
pub fn lock_state(app: AppHandle, locked: bool) {
    let state = app.state::<TrayState>();
    *state.locked.lock().unwrap() = locked;
    let item = state.lock.lock().unwrap().clone();
    if let Some(item) = item {
        let _ = item.set_enabled(!locked);
    }
}
