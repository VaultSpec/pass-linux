//! Fingerprint checks through fprintd, with its own tools (fprintd-list, fprintd-verify), so the reader, the prompt
//! on the reader and the enrolled fingers stay the system's. This only says whether a finger matched; the key it
//! releases is kept and opened by the window, from the keyring.

use std::process::Command;

fn user() -> String {
    std::env::var("USER").unwrap_or_default()
}

/// fprintd is installed and this user has a finger enrolled.
#[tauri::command]
pub async fn fingerprint_available() -> bool {
    tauri::async_runtime::spawn_blocking(|| {
        let Ok(out) = Command::new("fprintd-list").arg(user()).output() else { return false };
        let text = String::from_utf8_lossy(&out.stdout);
        out.status.success() && text.lines().any(|l| l.trim_start().starts_with("- #"))
    })
    .await
    .unwrap_or(false)
}

/// Asks for a finger on the reader; true on a match.
#[tauri::command]
pub async fn fingerprint_verify() -> bool {
    tauri::async_runtime::spawn_blocking(|| {
        let Ok(out) = Command::new("fprintd-verify").arg(user()).output() else { return false };
        out.status.success() && String::from_utf8_lossy(&out.stdout).contains("verify-match")
    })
    .await
    .unwrap_or(false)
}
