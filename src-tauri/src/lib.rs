//! VaultSpec Pass desktop shell.
//!
//! The window is the Pass web app (pass-fe/web), bundled into the app; it does all of the encryption itself. This
//! side only gives it what a browser tab would have had: network access to the Pass and Cloud APIs (tauri-plugin-http,
//! limited to those hosts in capabilities/default.json), links in the default browser (tauri-plugin-opener), and one
//! window that remembers its size. Desktop-only features (updates, the keyring for PIN unlock, later the
//! browser-extension connection) live here.

#[cfg(unix)]
mod native;
mod approval;
mod fingerprint;
mod secrets;
#[cfg(unix)]
mod ssh;
mod tray;
mod update;


#[cfg(unix)]
pub use native::{is_invocation as is_native_invocation, relay as native_relay};

pub fn run() {
    tauri::Builder::default()
        // A second launch brings the open window forward instead of starting another copy (another set of keys).
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| tray::show_main(app)))
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(update::plugin())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![tray::HIDDEN_ARG]),
        ))
        .manage(tray::TrayState::new())
        .manage(native::Native::new())
        .manage(ssh::Agent::new())
        .manage(approval::Approval::default())
        .on_window_event(|window, event| {
            tray::on_window_event(window, event);
            approval::on_window_event(window, event);
        })
        .invoke_handler(tauri::generate_handler![
            secrets::secret_available,
            secrets::secret_get,
            secrets::secret_set,
            secrets::secret_delete,
            tray::tray_get,
            tray::tray_set,
            tray::autostart_get,
            tray::autostart_set,
            tray::lock_state,
            native::native_send,
            native::browser_get,
            native::browser_set,
            native::show_window,
            ssh::ssh_reply,
            ssh::ssh_get,
            ssh::ssh_set,
            ssh::ssh_socket,
            fingerprint::fingerprint_available,
            fingerprint::fingerprint_verify,
            approval::approval_ask,
            approval::approval_get,
            approval::approval_answer
        ])
        .setup(|app| {
            tray::setup(app.handle());
            native::setup(app.handle());
            ssh::setup(app.handle());
            update::check_in_background(app.handle().clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("VaultSpec Pass failed to start");
}
