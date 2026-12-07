//! Updates from the GitHub release feed (latest.json), signed with the project's updater key.
//!
//! The public key is built in from VSP_UPDATER_PUBKEY (set by the release workflow). A build without it (a local or
//! a distribution's own build) never checks for updates: those are updated by their package manager.

use tauri::{AppHandle, Runtime};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_updater::UpdaterExt;

const PUBKEY: Option<&str> = option_env!("VSP_UPDATER_PUBKEY");

fn pubkey() -> Option<&'static str> {
    PUBKEY.map(str::trim).filter(|k| !k.is_empty())
}

pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R, tauri_plugin_updater::Config> {
    let builder = tauri_plugin_updater::Builder::new();
    match pubkey() {
        Some(key) => builder.pubkey(key).build(),
        None => builder.build(),
    }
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
    if pubkey().is_none() || !updatable() {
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
