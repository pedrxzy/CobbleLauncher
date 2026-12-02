#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod account_skins;
mod auth;
mod core;
mod minecraft;
mod skins;

fn main() {
    lighty_launcher::core::AppState::init("CobbleLauncher").expect("Could not initialize Lighty");

    tauri::Builder::default()
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(core::State::default())
        .invoke_handler(tauri::generate_handler![core::dispatch])
        .run(tauri::generate_context!())
        .expect("Could not start CobbleLauncher");
}
