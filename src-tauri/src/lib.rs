mod archive;
mod commands;
mod db;
mod dll_ids;
mod error;
mod forge;
mod installer;
mod logs;
mod mcp;
mod models;
mod modpack;
mod spt;
mod translator;
mod updater;

use std::sync::Arc;

use tauri::http::{header, Response, StatusCode};
use tauri::Manager;
use url::Url;

use crate::commands::AppState;
use crate::db::Database;
use crate::forge::ForgeClient;
use crate::translator::Translator;

fn build_error_response(status: StatusCode, msg: &str) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .body(msg.as_bytes().to_vec())
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // `--mcp` serves AI agents over stdio without a window, next to a running UI if there is one.
    let mcp = std::env::args().any(|a| a == "--mcp");
    let read_only = std::env::args().any(|a| a == "--read-only");
    let mut context = tauri::generate_context!();
    if mcp {
        context.config_mut().app.windows.clear();
    }

    let mut builder = tauri::Builder::default();
    #[cfg(desktop)]
    if !mcp {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app
                .get_webview_window("main")
                .or_else(|| app.webview_windows().into_values().next())
            {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .register_asynchronous_uri_scheme_protocol("forgeimg", |ctx, request, responder| {
            let uri_str = request.uri().to_string();
            let target_url = Url::parse(&uri_str).ok().and_then(|u| {
                u.query_pairs()
                    .find(|(k, _)| k == "u")
                    .map(|(_, v)| v.into_owned())
            });

            let Some(raw_url) = target_url else {
                responder.respond(build_error_response(StatusCode::BAD_REQUEST, "Missing u param"));
                return;
            };

            let state = ctx.app_handle().state::<AppState>();
            let forge = state.forge.clone();
            let cache_dir = state.img_cache_dir.clone();

            tauri::async_runtime::spawn(async move {
                match forge.fetch_forge_image(&cache_dir, &raw_url).await {
                    Ok((bytes, content_type)) => {
                        let resp = Response::builder()
                            .status(StatusCode::OK)
                            .header(header::CONTENT_TYPE, content_type)
                            .header(header::CACHE_CONTROL, "public, max-age=86400")
                            .body(bytes)
                            .unwrap_or_else(|_| {
                                build_error_response(
                                    StatusCode::INTERNAL_SERVER_ERROR,
                                    "Response build error",
                                )
                            });
                        responder.respond(resp);
                    }
                    Err(err) => {
                        let status = if err.code() == "UNSAFE_URL" {
                            StatusCode::FORBIDDEN
                        } else {
                            StatusCode::BAD_GATEWAY
                        };
                        responder.respond(build_error_response(status, &err.to_string()));
                    }
                }
            });
        })
        .setup(move |app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("failed to resolve app data directory");
            let db_path = data_dir.join("stash-mod-manager.sqlite");
            // Preserve existing v0.1/v0.2.0 local database (including SQLite WAL sidecars) after rebrand.
            if !db_path.exists() {
                if let Some(parent) = data_dir.parent() {
                    let legacy_dir = parent.join("com.t58574.spt-mod-manager");
                    let legacy_db = legacy_dir.join("spt-mod-manager.sqlite");
                    if legacy_db.is_file() {
                        let _ = std::fs::create_dir_all(&data_dir);
                        let _ = std::fs::copy(&legacy_db, &db_path);
                        for suffix in ["-wal", "-shm"] {
                            let src = legacy_dir.join(format!("spt-mod-manager.sqlite{suffix}"));
                            if src.is_file() {
                                let dst = data_dir.join(format!("stash-mod-manager.sqlite{suffix}"));
                                let _ = std::fs::copy(&src, &dst);
                            }
                        }
                    }
                }
            }
            let img_cache_dir = data_dir.join("img_cache");
            let db = Arc::new(Database::open(&db_path).expect("failed to initialize database"));
            let forge = ForgeClient::new().expect("failed to initialize HTTP client");
            let translator = Translator::new().expect("failed to initialize translator client");

            app.manage(AppState {
                db,
                forge,
                translator,
                img_cache_dir,
            });
            if mcp {
                mcp::serve(app.handle().clone(), read_only);
            }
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
            commands::scan_existing_mods,
            commands::adopt_existing_mods,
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
            commands::get_forge_api_status,
            commands::get_cache_stats,
            commands::clear_cache,
            commands::get_app_paths,
            commands::open_folder,
            commands::relink_local_mod,
            commands::list_profiles,
            commands::save_profile,
            commands::update_profile,
            commands::delete_profile,
            commands::apply_profile,
            commands::export_modlist,
            commands::preview_import_modlist,
            commands::preview_import_modlist_json,
            commands::search_forge_addons,
            commands::get_forge_addon_detail,
            commands::get_forge_addon_file_tree,
            commands::install_forge_addon,
            commands::set_mod_version,
            commands::list_log_sources,
            commands::read_log_source,
            commands::clear_log_source,
            commands::check_app_update,
            commands::download_and_install_app_update,
            commands::translate_texts,
        ])
        .run(context)
        .expect("error while running Stash Mod Manager");
}
