# Architecture

VaultSpec Pass for Linux and VaultSpec Pass for Windows are two repositories built the same way. Each one is a
[Tauri 2](https://tauri.app) app in three layers:

```
┌──────────────────────────────────────────────────────────────┐
│ pass-fe/  (git submodule: VaultSpec/pass-FE)                 │
│   web/src — screens, encryption, sync. The same code as the  │
│   web app and the browser extension. Never copied or forked. │
├──────────────────────────────────────────────────────────────┤
│ src/  desktop adapter (TypeScript, runs in the window)       │
│   main.ts   — loads bridge.ts, then the web app's main.tsx   │
│   bridge.ts — API calls through the app, links to browser    │
├──────────────────────────────────────────────────────────────┤
│ src-tauri/  shell (Rust)                                     │
│   lib.rs    — window, plugins, single instance               │
│   update.rs — signed updates from the GitHub release feed    │
│   capabilities/ — what the window may ask the shell for      │
│   (later) platform features: OS unlock, browser connection  │
└──────────────────────────────────────────────────────────────┘
```

## Rules that keep it this way

1. **The web app is the app.** Every screen, the encryption and the sync come from `pass-fe/web/src`, unchanged.
   When the desktop app needs the web app to behave differently, the change goes into pass-FE as a seam the web app
   doesn't notice (as `StoreHost` in `lib/store.ts` lets the browser extension supply its own storage), never as a
   patched copy here. Updating the app's screens is moving the submodule.
2. **Keys stay in the window.** As in the browser, the password, the account key, the vault keys and decrypted items
   exist only in the window's memory and are dropped on lock. The Rust side carries encrypted requests and responses
   (and, for the breach check, the first 5 characters of a hash); it never sees a key. A future OS unlock (below) changes this on purpose and only in one place.
3. **The window can reach only what it needs.** `capabilities/default.json` lists the hosts the window may call
   through the shell (the Pass API, VaultSpec Cloud, attachment storage, and Have I Been Pwned for
   Password Health's breach check) and what it may open in the browser. The
   content security policy (`tauri.conf.json`) matches the web app's own. Nothing is loaded from the network into the
   window: its code is bundled into the app.
4. **The two repositories share their adapter and shell.** `src/` and `src-tauri/src/` are kept identical in
   pass-linux and pass-windows, except for code behind `cfg(target_os = …)`. Platform features are added in the
   repository for that platform; when both platforms get a feature, its common part is written once and copied.
   (If the shared part grows past a few files, move it into a crate and package both repositories depend on.)

## Why the API calls go through the shell

The window's origin is `tauri://localhost` (`http://tauri.localhost` on Windows). The Pass and Cloud APIs only accept
cross-origin calls from the web app's own site, so a call from the window would be refused by the webview's CORS
check. `bridge.ts` replaces `window.fetch` for those hosts with tauri-plugin-http's, which makes the request from Rust,
where CORS doesn't apply. Any other request (the app's own files, the Argon2 worker) uses the page's fetch.

The alternative, adding the desktop origins to the APIs' CORS lists, would also work and would let the bridge go, but
couples a release of the apps to a server change.

## Data on disk

| What | Where (Linux) | Where (Windows) |
| --- | --- | --- |
| "Remember this device": refresh tokens and sealed key material (`localStorage` of the window's origin; changing the origin, e.g. Tauri's `useHttpsScheme` on Windows, would sign everyone out) | `~/.local/share/me.vaultspec.pass/` | `%LOCALAPPDATA%\me.vaultspec.pass\EBWebView\` |
| Settings (theme, auto-lock, generator options) | same | same |
| Window size and position | `~/.config/me.vaultspec.pass/` | `%APPDATA%\me.vaultspec.pass\` |

Without "Remember this device" the session lives in `sessionStorage`, which ends when the app quits. The vault itself
is fetched from the server after unlock, as in the web app; the app's screens load without a connection, the vault
does not (an encrypted offline copy is listed below).

## Updates

`update.rs` checks the release feed (`latest.json` on the newest GitHub release) at start-up. When a newer version
is out it asks first (installing restarts the app, which locks the vault), then installs it and restarts. The feed and each package are signed with the project's updater key; the public half
is in `tauri.conf.json` (`plugins.updater.pubkey`). Debug builds never check, nor does a build made with
`VSP_DISABLE_UPDATER` set (for distributions that ship the app in their own packages).

- **Windows**: the NSIS installer updates in place.
- **Linux**: only the AppImage updates itself. The .deb and .rpm are left to the system's package manager (an apt and a
  dnf repository, signed with a GPG key, are the way to give those automatic updates).

## Planned platform features

These fit in the shell without changing the layers above.

| Feature | Linux | Windows |
| --- | --- | --- |
| Browser extension connection (unlock from the app, lock together). Protocol: the Mac app's, host `me.vaultspec.pass` | Host manifest in `~/.config/{google-chrome,chromium,BraveSoftware/…}/NativeMessagingHosts/` and `~/.mozilla/native-messaging-hosts/`; the app binary runs as the host when started by the browser, and talks to the running app over a Unix socket in `$XDG_RUNTIME_DIR` | Host manifest path in `HKCU\Software\{Google\Chrome,Microsoft\Edge,Mozilla}\NativeMessagingHosts\me.vaultspec.pass`; a named pipe to the running app |
| Unlock without the password | A key kept in the Secret Service (GNOME Keyring, KWallet) wraps the unlock key; fingerprint through fprintd/polkit where available | Windows Hello (`UserConsentVerifier`) with the key protected by DPAPI or a TPM-backed key (`KeyCredentialManager`) |
| SSH agent | `$XDG_RUNTIME_DIR/vaultspec-pass/ssh-agent.sock`, `SSH_AUTH_SOCK` set by the user | The `\\.\pipe\openssh-ssh-agent` pipe (when the Windows OpenSSH agent service is off) |
| Tray icon, lock from the tray, start at login | libayatana-appindicator | Notification area |
| Encrypted offline copy of the vault | the window's IndexedDB, items still encrypted | same |

The unlock-without-password feature is the one place where key material leaves the window: the shell would hold a
key that is useless without the OS's consent, never the vault keys themselves.
