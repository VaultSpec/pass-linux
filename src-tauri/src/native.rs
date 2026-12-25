//! The browser extension's connection (spec: browser-desktop.md in pass-ios).
//!
//! - **Relay**: a browser starts this same binary as its native messaging host (`me.vaultspec.pass`). Started that way
//!   (Chrome passes `chrome-extension://…/`, Firefox the manifest path and `pass@vaultspec.me`), it opens no window: it
//!   connects to the running app's socket, starting the app in the tray if needed, and copies bytes both ways. The
//!   messages are length-prefixed JSON on both sides, so it never reads them.
//! - **Server**: the app listens on `$XDG_RUNTIME_DIR/vaultspec-pass/browser.sock` (folder 0700, socket 0600, peers
//!   checked to be this user) and hands each message to the window, which answers. No key is handled here: the
//!   window seals the account key to the paired extension itself.
//! - **Host files**: turning on Settings ▸ Browser extensions writes the native messaging manifests for the browsers
//!   installed; turning it off removes them and refuses connections.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

pub const HOST_NAME: &str = "me.vaultspec.pass";
const FIREFOX_ID: &str = "pass@vaultspec.me";
/// Development builds (pinned by the key in pass-extension), then the store IDs once known.
const CHROME_ORIGINS: &[&str] = &["chrome-extension://ehnikmlkfjjnhpdpcgdbpeljepoolkai/"];
const MAX_MESSAGE: usize = 1 << 20;

/// Chrome-family browsers' config folders under ~/.config.
const CHROME_DIRS: &[&str] = &[
    "google-chrome",
    "google-chrome-beta",
    "google-chrome-unstable",
    "chromium",
    "BraveSoftware/Brave-Browser",
    "microsoft-edge",
    "vivaldi",
];

pub fn socket_dir() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join(format!("vaultspec-pass-{}", unsafe { libc::getuid() })));
    base.join("vaultspec-pass")
}

fn socket_path() -> PathBuf {
    socket_dir().join("browser.sock")
}

// ─── Relay (the browser's native messaging host) ─────────────────────────────

/// A browser started us as its native messaging host.
pub fn is_invocation(args: &[String]) -> bool {
    args.iter().skip(1).any(|a| a.starts_with("chrome-extension://") || a == FIREFOX_ID)
}

/// The installed app to start: the AppImage when running from one, else this binary.
fn app_path() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE").map(PathBuf::from).or_else(|| std::env::current_exe().ok())
}

pub fn relay() -> ! {
    let stream = match UnixStream::connect(socket_path()) {
        Ok(s) => s,
        Err(_) => {
            // Not running: start it in the tray, and wait for it
            if let Some(app) = app_path() {
                let _ = std::process::Command::new(app)
                    .arg(crate::tray::HIDDEN_ARG)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
            }
            let started = Instant::now();
            loop {
                if let Ok(s) = UnixStream::connect(socket_path()) {
                    break s;
                }
                if started.elapsed() > Duration::from_secs(15) {
                    std::process::exit(1);
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    };
    let mut to_app = stream.try_clone().unwrap_or_else(|_| std::process::exit(1));
    let mut from_app = stream;
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut to_app);
        let _ = to_app.shutdown(std::net::Shutdown::Both);
    });
    let mut out = std::io::stdout().lock();
    let mut buf = [0u8; 16 * 1024];
    loop {
        match from_app.read(&mut buf) {
            Ok(0) | Err(_) => std::process::exit(0),
            Ok(n) => {
                if out.write_all(&buf[..n]).and_then(|_| out.flush()).is_err() {
                    std::process::exit(0);
                }
            }
        }
    }
}

// ─── Server (in the app) ─────────────────────────────────────────────────────

pub struct Native {
    enabled: AtomicBool,
    listening: AtomicBool,
    next: AtomicU64,
    conns: Mutex<HashMap<u64, Arc<Mutex<UnixStream>>>>,
}

impl Native {
    pub fn new() -> Self {
        Self { enabled: AtomicBool::new(false), listening: AtomicBool::new(false), next: AtomicU64::new(1), conns: Mutex::new(HashMap::new()) }
    }
}

fn same_user(stream: &UnixStream) -> bool {
    let mut cred = libc::ucred { pid: 0, uid: u32::MAX, gid: 0 };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let rc = unsafe {
        libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, &mut cred as *mut _ as *mut libc::c_void, &mut len)
    };
    rc == 0 && cred.uid == unsafe { libc::getuid() }
}

fn read_message(stream: &mut UnixStream) -> Option<Value> {
    let mut len = [0u8; 4];
    stream.read_exact(&mut len).ok()?;
    let len = u32::from_le_bytes(len) as usize;
    if len == 0 || len > MAX_MESSAGE {
        return None;
    }
    let mut body = vec![0u8; len];
    stream.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

fn listen(app: AppHandle) {
    let state = app.state::<Native>();
    if state.listening.swap(true, Ordering::SeqCst) {
        return;
    }
    let dir = socket_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    let path = socket_path();
    // A socket left by an earlier run: another copy can't be running (single-instance)
    let _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(_) => {
            state.listening.store(false, Ordering::SeqCst);
            return;
        }
    };
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let native = app.state::<Native>();
            if !native.enabled.load(Ordering::SeqCst) || !same_user(&stream) {
                continue;
            }
            let conn = native.next.fetch_add(1, Ordering::SeqCst);
            let Ok(writer) = stream.try_clone() else { continue };
            native.conns.lock().unwrap().insert(conn, Arc::new(Mutex::new(writer)));
            let app = app.clone();
            std::thread::spawn(move || {
                while let Some(message) = read_message(&mut stream) {
                    let _ = app.emit_to("main", "vsp-native", json!({ "conn": conn, "message": message }));
                }
                app.state::<Native>().conns.lock().unwrap().remove(&conn);
                let _ = app.emit_to("main", "vsp-native-closed", json!({ "conn": conn }));
            });
        }
    });
}

/// The window's answer (or a `state` event) to one connection.
#[tauri::command]
pub fn native_send(app: AppHandle, conn: u64, message: Value) -> Result<(), String> {
    let body = serde_json::to_vec(&message).map_err(|e| e.to_string())?;
    if body.len() > MAX_MESSAGE {
        return Err("too long".into());
    }
    let stream = app.state::<Native>().conns.lock().unwrap().get(&conn).cloned().ok_or("closed")?;
    let mut stream = stream.lock().unwrap();
    stream.write_all(&(body.len() as u32).to_le_bytes()).and_then(|_| stream.write_all(&body)).map_err(|e| e.to_string())
}

// ─── Host files ──────────────────────────────────────────────────────────────

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn manifest_paths() -> Vec<(PathBuf, bool)> {
    let Some(home) = home() else { return vec![] };
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    let mut out: Vec<(PathBuf, bool)> = CHROME_DIRS
        .iter()
        .map(|d| config.join(d))
        .filter(|d| d.is_dir())
        .map(|d| (d.join("NativeMessagingHosts").join(format!("{HOST_NAME}.json")), false))
        .collect();
    let mozilla = home.join(".mozilla");
    if mozilla.is_dir() {
        out.push((mozilla.join("native-messaging-hosts").join(format!("{HOST_NAME}.json")), true));
    }
    out
}

fn write_manifests() -> Result<(), String> {
    let path = app_path().ok_or("can't find the app")?;
    for (file, firefox) in manifest_paths() {
        let mut manifest = json!({
            "name": HOST_NAME,
            "description": "VaultSpec Pass",
            "path": path,
            "type": "stdio",
        });
        if firefox {
            manifest["allowed_extensions"] = json!([FIREFOX_ID]);
        } else {
            manifest["allowed_origins"] = json!(CHROME_ORIGINS);
        }
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&file, serde_json::to_string_pretty(&manifest).unwrap()).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn remove_manifests() {
    for (file, _) in manifest_paths() {
        let _ = std::fs::remove_file(file);
    }
}

fn enabled_setting(app: &AppHandle) -> bool {
    crate::tray::read_settings(app).get("browser").and_then(Value::as_bool).unwrap_or(false)
}

/// At start: listen if browser extensions are on, and refresh the host files (the app may have moved).
pub fn setup(app: &AppHandle) {
    if enabled_setting(app) {
        app.state::<Native>().enabled.store(true, Ordering::SeqCst);
        let _ = write_manifests();
        listen(app.clone());
    }
}

#[tauri::command]
pub fn browser_get(app: AppHandle) -> bool {
    enabled_setting(&app)
}

#[tauri::command]
pub fn browser_set(app: AppHandle, on: bool) -> Result<(), String> {
    crate::tray::write_setting(&app, "browser", json!(on))?;
    let native = app.state::<Native>();
    native.enabled.store(on, Ordering::SeqCst);
    if on {
        write_manifests()?;
        listen(app.clone());
    } else {
        remove_manifests();
        for (_, stream) in native.conns.lock().unwrap().drain() {
            let _ = stream.lock().unwrap().shutdown(std::net::Shutdown::Both);
        }
    }
    Ok(())
}

#[tauri::command]
pub fn show_window(app: AppHandle) {
    crate::tray::show_main(&app);
}
