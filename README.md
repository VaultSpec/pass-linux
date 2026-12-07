# VaultSpec Pass for Linux

The VaultSpec Pass desktop app for Linux: an end-to-end encrypted password manager for passwords, one-time codes,
passkeys, SSH keys and notes. Packaged as a **.deb** (Debian, Ubuntu, Mint, Pop!_OS), an **.rpm** (Fedora, RHEL,
openSUSE) and an **AppImage** (any distribution), for x86_64 and arm64.

The app's screens, encryption and sync are the Pass web app's own code, from
[pass-FE](https://github.com/VaultSpec/pass-FE) (a submodule in `pass-fe/`), running in a native window
([Tauri 2](https://tauri.app), WebKitGTK). Everything is encrypted on your device before it is sent. See
[docs/architecture.md](docs/architecture.md) for how it fits together.

## Install

Download the package for your system from the [releases](../../releases).

```bash
sudo apt install ./vaultspec-pass_*_amd64.deb      # Debian, Ubuntu
sudo dnf install ./vaultspec-pass-*.x86_64.rpm     # Fedora, RHEL
chmod +x vaultspec-pass_*.AppImage && ./vaultspec-pass_*.AppImage
```

The AppImage updates itself; the .deb and .rpm are updated by installing the newer package.

## Build

You need Node.js 22, Rust (stable) and the WebKitGTK development packages:

```bash
sudo apt install libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev patchelf
git clone --recurse-submodules https://github.com/VaultSpec/pass-linux.git
cd pass-linux
npm ci
npm run app:dev      # run it, reloading on changes
npm run app:build    # src-tauri/target/release/bundle/{deb,rpm,appimage}/
```

On a Mac or any machine with Docker, `scripts/docker-build.sh` builds the packages in an Ubuntu 22.04 container
(output in `src-tauri/target/linux-bundle/`).

To use newer web app screens, move the submodule: `git -C pass-fe pull origin main`, then commit `pass-fe`.

## What's next

- Connecting the browser extension (unlock from the app, lock together)
- Unlocking with the system keyring or a fingerprint
- SSH agent
- Tray icon
- apt and dnf repositories

## License

GPL-3.0. See [LICENSE](LICENSE).
