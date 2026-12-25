//! The system keyring (Secret Service: GNOME Keyring, KWallet), for a PIN that also works when the app starts.
//!
//! The window seals the account key under the PIN itself and hands this side only the sealed result, so no key or PIN
//! ever reaches Rust. The keyring adds what a file couldn't: the item is encrypted with the login password at rest.
//! Only names of the form `pin:<user id>` and `fp:<user id>` are accepted.

use keyring::{Entry, Error};

const SERVICE: &str = "me.vaultspec.pass";

fn entry(name: &str) -> Result<Entry, String> {
    let id = name.strip_prefix("pin:").or_else(|| name.strip_prefix("fp:")).ok_or("not a VaultSpec Pass name")?;
    if id.is_empty() || id.len() > 64 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("not a VaultSpec Pass name".into());
    }
    Entry::new(SERVICE, name).map_err(|e| e.to_string())
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

/// A keyring answers: there is one, and it's unlocked or can be.
#[tauri::command]
pub async fn secret_available() -> bool {
    blocking(|| {
        let probe = Entry::new(SERVICE, "probe").map_err(|e| e.to_string())?;
        Ok(matches!(probe.get_password(), Ok(_) | Err(Error::NoEntry)))
    })
    .await
    .unwrap_or(false)
}

#[tauri::command]
pub async fn secret_get(name: String) -> Result<Option<String>, String> {
    blocking(move || match entry(&name)?.get_password() {
        Ok(value) => Ok(Some(value)),
        Err(Error::NoEntry) => Ok(None),
        Err(e) => Err(e.to_string()),
    })
    .await
}

#[tauri::command]
pub async fn secret_set(name: String, value: String) -> Result<(), String> {
    if value.len() > 4096 {
        return Err("too long".into());
    }
    blocking(move || entry(&name)?.set_password(&value).map_err(|e| e.to_string())).await
}

#[tauri::command]
pub async fn secret_delete(name: String) -> Result<(), String> {
    blocking(move || match entry(&name)?.delete_credential() {
        Ok(()) | Err(Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    })
    .await
}
