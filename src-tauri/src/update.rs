//! Updates from the GitHub release feed (latest.json), signed with the project's updater key.
//!
//! The public key is in tauri.conf.json (plugins.updater.pubkey). Debug builds never check, and neither does a build
//! made with VSP_DISABLE_UPDATER set (for distributions that update the app through their own packages).

use tauri::{AppHandle, Runtime};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_updater::UpdaterExt;

const DISABLED: bool = cfg!(debug_assertions) || option_env!("VSP_DISABLE_UPDATER").is_some();

pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R, tauri_plugin_updater::Config> {
    tauri_plugin_updater::Builder::new().build()
}

/// Only the packages the updater can replace in place: the AppImage on Linux, the installers on Windows.
fn updatable() -> bool {
    if cfg!(target_os = "linux") {
        std::env::var_os("APPIMAGE").is_some()
    } else {
        true
    }
}

pub fn check_in_background<R: Runtime>(app: AppHandle<R>) {
    if DISABLED || !updatable() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        if let Err(e) = check(&app).await {
            eprintln!("update check failed: {e}");
        }
    });
}

async fn check<R: Runtime>(app: &AppHandle<R>) -> Result<(), Box<dyn std::error::Error>> {
    let Some(update) = app.updater()?.check().await? else { return Ok(()) };
    // Ask first: installing restarts the app (on Windows the installer closes it), which locks the vault.
    let dialog = app
        .dialog()
        .message(format!(
            "VaultSpec Pass {} is available (you have {}). Install it now? The app restarts and your vault locks.",
            update.version, update.current_version
        ))
        .title("Update available")
        .kind(MessageDialogKind::Info)
        .buttons(MessageDialogButtons::OkCancelCustom("Install and restart".into(), "Later".into()));
    let install = tauri::async_runtime::spawn_blocking(move || dialog.blocking_show()).await?;
    if !install {
        return Ok(());
    }
    update.download_and_install(|_, _| {}, || {}).await?;
    app.restart();
}
