//! VaultSpec Pass desktop shell.
//!
//! The window is the Pass web app (pass-fe/web), bundled into the app; it does all of the encryption itself. This
//! side only gives it what a browser tab would have had: network access to the Pass and Cloud APIs (tauri-plugin-http,
//! limited to those hosts in capabilities/default.json), links in the default browser (tauri-plugin-opener), and one
//! window that remembers its size. Desktop-only features (updates, the keyring for PIN unlock, later the
//! browser-extension connection) live here.

mod secrets;
mod update;

use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        // A second launch brings the open window forward instead of starting another copy (another set of keys).
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(update::plugin())
        .invoke_handler(tauri::generate_handler![
            secrets::secret_available,
            secrets::secret_get,
            secrets::secret_set,
            secrets::secret_delete
        ])
        .setup(|app| {
            update::check_in_background(app.handle().clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("VaultSpec Pass failed to start");
}
