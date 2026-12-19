mod archive;
mod commands;
mod db;
mod error;
mod forge;
mod installer;
mod models;
mod spt;

use std::sync::Arc;

use tauri::Manager;

use crate::commands::AppState;
use crate::db::Database;
use crate::forge::ForgeClient;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("failed to resolve app data directory");
            let db_path = data_dir.join("spt-mod-manager.sqlite");
            let db = Arc::new(Database::open(&db_path).expect("failed to initialize database"));
            let forge = ForgeClient::new().expect("failed to initialize HTTP client");

            app.manage(AppState { db, forge });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::auto_detect_spt,
            commands::inspect_spt_path,
            commands::get_running_processes,
            commands::launch_server,
            commands::launch_launcher,
            commands::list_installed_mods,
            commands::list_conflicts,
            commands::get_mod_dependents,
            commands::get_mod_files_list,
            commands::set_mod_enabled,
            commands::remove_mod,
            commands::get_spt_versions,
            commands::get_forge_categories,
            commands::search_forge_mods,
            commands::get_forge_mod_detail,
            commands::get_forge_install_plan,
            commands::install_forge_mod,
            commands::inspect_local_archive,
            commands::install_local_archive,
            commands::check_mod_updates,
            commands::get_cache_stats,
            commands::clear_cache,
            commands::get_app_paths,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SPT Mod Manager");
}
