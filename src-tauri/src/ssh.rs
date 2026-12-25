//! The SSH agent: the OpenSSH agent protocol (draft-miller-ssh-agent) on
//! `$XDG_RUNTIME_DIR/vaultspec-pass/ssh-agent.sock`.
//!
//! This side only speaks the protocol and names who's asking. The window holds the keys: listing them and signing
//! are asked of it (`vsp-ssh` events, answered by `ssh_reply`), and it asks the person before each use. Only
//! "list keys" and "sign" are answered; adding, removing and locking keys are refused, as they belong to the vault.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

const FAILURE: u8 = 5;
const REQUEST_IDENTITIES: u8 = 11;
const IDENTITIES_ANSWER: u8 = 12;
const SIGN_REQUEST: u8 = 13;
const SIGN_RESPONSE: u8 = 14;
const MAX_MESSAGE: usize = 256 * 1024;

pub struct Agent {
    enabled: AtomicBool,
    listening: AtomicBool,
    next: AtomicU64,
    waiting: Mutex<HashMap<u64, Sender<Value>>>,
}

impl Agent {
    pub fn new() -> Self {
        Self { enabled: AtomicBool::new(false), listening: AtomicBool::new(false), next: AtomicU64::new(1), waiting: Mutex::new(HashMap::new()) }
    }
}

pub fn socket_path() -> PathBuf {
    crate::native::socket_dir().join("ssh-agent.sock")
}

// ─── Who's asking ────────────────────────────────────────────────────────────

fn peer_pid(stream: &UnixStream) -> Option<(i32, u32)> {
    let mut cred = libc::ucred { pid: 0, uid: u32::MAX, gid: 0 };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let rc = unsafe {
        libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, &mut cred as *mut _ as *mut libc::c_void, &mut len)
    };
    (rc == 0).then_some((cred.pid, cred.uid))
}

/// The name, parent and start time of a process, from /proc/<pid>/stat.
fn proc_stat(pid: i32) -> Option<(String, i32, u64)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    let name = stat[open + 1..close].to_string();
    let rest: Vec<&str> = stat[close + 2..].split(' ').collect();
    // After the name: state(0) ppid(1) … starttime(19)
    Some((name, rest.get(1)?.parse().ok()?, rest.get(19)?.parse().ok()?))
}

/// Shells and plumbing between the program that asked and the app it runs in.
const PLUMBING: &[&str] = &[
    "ssh", "git", "git-remote-http", "scp", "sftp", "rsync", "sh", "bash", "zsh", "fish", "dash", "ksh", "tcsh", "sudo",
    "doas", "env", "tmux", "tmux: server", "screen", "login", "sshd", "su", "nohup", "xargs", "make", "npm", "node",
    "python", "python3", "timeout",
];

/// The program that asked (ssh, git) and the app it runs in: the first ancestor that isn't a shell or plumbing.
fn client_of(pid: i32) -> Value {
    let Some((name, mut parent, _)) = proc_stat(pid) else {
        return json!({ "name": "Unknown program", "app": "", "appKey": format!("{pid}:0") });
    };
    let mut app = (String::new(), pid, proc_stat(pid).map(|s| s.2).unwrap_or(0));
    for _ in 0..16 {
        if parent <= 1 {
            break;
        }
        let Some((pname, pparent, started)) = proc_stat(parent) else { break };
        if !PLUMBING.contains(&pname.as_str()) {
            if matches!(pname.as_str(), "systemd" | "init" | "plasmashell" | "gnome-shell" | "kwin_wayland" | "kwin_x11") {
                break;
            }
            app = (pname, parent, started);
            break;
        }
        parent = pparent;
    }
    json!({ "name": name, "app": app.0, "appKey": format!("{}:{}", app.1, app.2) })
}

// ─── Protocol ────────────────────────────────────────────────────────────────

fn read_u32(b: &[u8], at: &mut usize) -> Option<u32> {
    let v = u32::from_be_bytes(b.get(*at..*at + 4)?.try_into().ok()?);
    *at += 4;
    Some(v)
}

fn read_string<'a>(b: &'a [u8], at: &mut usize) -> Option<&'a [u8]> {
    let n = read_u32(b, at)? as usize;
    let v = b.get(*at..*at + n)?;
    *at += n;
    Some(v)
}

fn put_string(out: &mut Vec<u8>, s: &[u8]) {
    out.extend_from_slice(&(s.len() as u32).to_be_bytes());
    out.extend_from_slice(s);
}

/// Asks the window and waits for its answer.
fn ask_window(app: &AppHandle, mut request: Value, wait: Duration) -> Option<Value> {
    let agent = app.state::<Agent>();
    let id = agent.next.fetch_add(1, Ordering::SeqCst);
    let (tx, rx) = channel();
    agent.waiting.lock().unwrap().insert(id, tx);
    request["id"] = json!(id);
    let answer = app.emit_to("main", "vsp-ssh", request).ok().and_then(|_| rx.recv_timeout(wait).ok());
    agent.waiting.lock().unwrap().remove(&id);
    answer.filter(|v| !v.is_null())
}

fn answer(app: &AppHandle, message: &[u8], client: &Value) -> Vec<u8> {
    let failure = vec![FAILURE];
    match message.first() {
        Some(&REQUEST_IDENTITIES) => {
            let Some(Value::Array(keys)) = ask_window(app, json!({ "kind": "list" }), Duration::from_secs(70)) else {
                return vec![IDENTITIES_ANSWER, 0, 0, 0, 0];
            };
            let mut out = vec![IDENTITIES_ANSWER];
            let mut body = Vec::new();
            let mut count = 0u32;
            for key in keys {
                let (Some(blob), comment) = (key["blob"].as_str().and_then(|b| B64.decode(b).ok()), key["comment"].as_str().unwrap_or("")) else { continue };
                put_string(&mut body, &blob);
                put_string(&mut body, comment.as_bytes());
                count += 1;
            }
            out.extend_from_slice(&count.to_be_bytes());
            out.extend_from_slice(&body);
            out
        }
        Some(&SIGN_REQUEST) => {
            let mut at = 1;
            let Some(blob) = read_string(message, &mut at) else { return failure };
            let Some(data) = read_string(message, &mut at) else { return failure };
            let flags = read_u32(message, &mut at).unwrap_or(0);
            let request = json!({ "kind": "sign", "blob": B64.encode(blob), "data": B64.encode(data), "flags": flags, "client": client });
            let Some(signature) = ask_window(app, request, Duration::from_secs(180)).and_then(|v| v.as_str().and_then(|s| B64.decode(s).ok())) else {
                return failure;
            };
            let mut out = vec![SIGN_RESPONSE];
            put_string(&mut out, &signature);
            out
        }
        _ => failure,
    }
}

fn serve(app: AppHandle, mut stream: UnixStream) {
    let Some((pid, uid)) = peer_pid(&stream) else { return };
    if uid != unsafe { libc::getuid() } {
        return;
    }
    let client = client_of(pid);
    loop {
        let mut len = [0u8; 4];
        if stream.read_exact(&mut len).is_err() {
            return;
        }
        let len = u32::from_be_bytes(len) as usize;
        if len == 0 || len > MAX_MESSAGE {
            return;
        }
        let mut message = vec![0u8; len];
        if stream.read_exact(&mut message).is_err() {
            return;
        }
        let reply = if app.state::<Agent>().enabled.load(Ordering::SeqCst) { answer(&app, &message, &client) } else { vec![FAILURE] };
        let mut out = (reply.len() as u32).to_be_bytes().to_vec();
        out.extend_from_slice(&reply);
        if stream.write_all(&out).is_err() {
            return;
        }
    }
}

fn listen(app: AppHandle) {
    let agent = app.state::<Agent>();
    if agent.listening.swap(true, Ordering::SeqCst) {
        return;
    }
    let dir = crate::native::socket_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    let path = socket_path();
    let _ = std::fs::remove_file(&path);
    let Ok(listener) = UnixListener::bind(&path) else {
        agent.listening.store(false, Ordering::SeqCst);
        return;
    };
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let app = app.clone();
            std::thread::spawn(move || serve(app, stream));
        }
    });
}

fn enabled_setting(app: &AppHandle) -> bool {
    crate::tray::read_settings(app).get("ssh").and_then(Value::as_bool).unwrap_or(false)
}

pub fn setup(app: &AppHandle) {
    if enabled_setting(app) {
        app.state::<Agent>().enabled.store(true, Ordering::SeqCst);
        listen(app.clone());
    }
}

/// The window's answer: the keys, a signature, or null for "no".
#[tauri::command]
pub fn ssh_reply(app: AppHandle, id: u64, result: Value) {
    if let Some(tx) = app.state::<Agent>().waiting.lock().unwrap().remove(&id) {
        let _ = tx.send(result);
    }
}

#[tauri::command]
pub fn ssh_get(app: AppHandle) -> bool {
    enabled_setting(&app)
}

#[tauri::command]
pub fn ssh_set(app: AppHandle, on: bool) -> Result<(), String> {
    crate::tray::write_setting(&app, "ssh", json!(on))?;
    app.state::<Agent>().enabled.store(on, Ordering::SeqCst);
    if on {
        listen(app.clone());
    }
    Ok(())
}

#[tauri::command]
pub fn ssh_socket() -> String {
    socket_path().to_string_lossy().into_owned()
}
