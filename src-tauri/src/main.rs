// No console window behind the app on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Started by a browser as its native messaging host: relay to the running app, with no window
    let args: Vec<String> = std::env::args().collect();
    if vaultspec_pass_lib::is_native_invocation(&args) {
        vaultspec_pass_lib::native_relay();
    }
    vaultspec_pass_lib::run()
}
