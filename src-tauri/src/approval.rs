//! A small window of its own for a request that needs a yes or no (a program using an SSH key), as the Mac app's
//! panel: in front, wherever you are, without bringing up the whole Pass window.
//!
//! The main window asks (`approval_ask`, which waits for the answer); the popup reads what to show
//! (`approval_get`) and answers (`approval_answer`). Closing the popup is "Don't Allow". Only the question and
//! the answer pass through here: no key or secret.

use std::sync::mpsc::{channel, Sender};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::Value;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

/// Each popup is `approval-<n>`, so a popup closing late can't answer the next one's question.
const PREFIX: &str = "approval-";

#[derive(Default)]
pub struct Approval {
    next: AtomicU64,
    pending: Mutex<Option<(u64, Value, Sender<Option<String>>)>>,
}

fn finish(app: &AppHandle, answer: Option<String>) {
    let taken = app.state::<Approval>().pending.lock().unwrap().take();
    if let Some((id, _, tx)) = taken {
        let _ = tx.send(answer);
        if let Some(window) = app.get_webview_window(&format!("{PREFIX}{id}")) {
            let _ = window.destroy();
        }
    }
}

/// Shows the popup and waits for the answer: "once", "locked", or null for no.
#[tauri::command]
pub async fn approval_ask(app: AppHandle, ask: Value) -> Result<Option<String>, String> {
    // A question still open is answered "no" first: one popup at a time
    finish(&app, None);
    let (tx, rx) = channel();
    let id = app.state::<Approval>().next.fetch_add(1, Ordering::SeqCst);
    *app.state::<Approval>().pending.lock().unwrap() = Some((id, ask, tx));
    let window = WebviewWindowBuilder::new(&app, format!("{PREFIX}{id}"), WebviewUrl::App("index.html#approval".into()))
        .title("VaultSpec Pass")
        .inner_size(460.0, 214.0)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .center()
        .focused(true)
        .build();
    if let Err(e) = window {
        app.state::<Approval>().pending.lock().unwrap().take();
        return Err(e.to_string());
    }
    let answer = tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(180)).ok().flatten())
        .await
        .ok()
        .flatten();
    // Timed out: take this question (not a newer one) off
    let mine = matches!(*app.state::<Approval>().pending.lock().unwrap(), Some((p, _, _)) if p == id);
    if mine {
        finish(&app, None);
    }
    Ok(answer)
}

/// What the popup shows.
#[tauri::command]
pub fn approval_get(app: AppHandle) -> Option<Value> {
    app.state::<Approval>().pending.lock().unwrap().as_ref().map(|(_, ask, _)| ask.clone())
}

#[tauri::command]
pub fn approval_answer(app: AppHandle, answer: Option<String>) {
    let answer = answer.filter(|a| a == "once" || a == "locked");
    finish(&app, answer);
}

/// The popup closed without an answer: no.
pub fn on_window_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    let Some(id) = window.label().strip_prefix(PREFIX).and_then(|n| n.parse::<u64>().ok()) else { return };
    if matches!(event, tauri::WindowEvent::Destroyed) {
        let state = window.app_handle().state::<Approval>();
        let mut pending = state.pending.lock().unwrap();
        if matches!(*pending, Some((p, _, _)) if p == id) {
            if let Some((_, _, tx)) = pending.take() {
                let _ = tx.send(None);
            }
        }
    }
}
