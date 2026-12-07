fn main() {
    println!("cargo:rerun-if-env-changed=VSP_UPDATER_PUBKEY");
    tauri_build::build()
}
