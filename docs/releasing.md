# Releasing

1. Move `pass-fe` to the pass-FE commit to ship, set the version in `package.json` (the app, the packages and the
   update feed all take it from there), and update `src-tauri/Cargo.toml`'s `version` to match.
2. Commit, tag `vX.Y.Z`, push the tag. The Build workflow makes a draft release with the packages and `latest.json`.
3. Check the draft (install a package), then publish it. Publishing is what makes running apps update.

## One-time setup (repository secrets and variables)

| Name | Kind | What |
| --- | --- | --- |
| `TAURI_SIGNING_PRIVATE_KEY` | secret | Updater signing key, from `npx tauri signer generate -w vaultspec-pass-updater.key` (the file's contents). Keep the key file and its password offline; losing it means existing installs can't update. |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | secret | Its password |
| `VSP_UPDATER_PUBKEY` | variable | The public key it prints (`.key.pub` contents). Built into the app; without it the app never checks for updates. |

The same updater key can be used for Linux and Windows.

## Later: apt and dnf repositories

To give .deb and .rpm users automatic updates, publish the packages in an apt and a dnf repository signed with a
project GPG key (the key's public half goes on the website for `/etc/apt/keyrings/` and `rpm --import`).
