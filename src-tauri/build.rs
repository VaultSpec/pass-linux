fn main() {
    println!("cargo:rerun-if-env-changed=VSP_DISABLE_UPDATER");
    tauri_build::build()
}
