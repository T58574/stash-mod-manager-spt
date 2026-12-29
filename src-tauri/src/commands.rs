use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use std::time::Instant;

use tauri::{AppHandle, Emitter, Manager, State};

use crate::archive::inspect_zip;
use crate::db::{now_iso_utc, now_unix, Database};
use crate::dll_ids::{read_dll_ids, DllIds};
use crate::error::{AppError, AppResult};
use crate::forge::{normalize_paths, strip_role_suffix, ForgeClient};
use crate::installer::{
    adopt_untracked_mods, backups_dir, detect_conflicts, dir_size, disabled_mod_dir,
    install_from_zip_with_progress, manager_dir, scan_untracked_mods, staging_dir, toggle_mod, uninstall_mod,
};
use crate::logs::{clear_log_file, list_log_sources as scan_log_sources, read_log_tail};
use crate::models::{
    AdoptExistingResult, AppSettings, CacheStats, ConflictEntry, DiskModCandidate,
    ExportedModEntry, ForgeAddonDetail, ForgeAddonSearchResponse, ForgeApiStatus, ForgeCategory,
    ForgeDependencyItem, ForgeInstallPlan, ForgeModDetail, ForgeModSummary,
    ForgeModVersion, ForgeSearchParams, ForgeSearchResponse, ForgeSptVersion, ImportModlistItem, ImportModlistPlan, InstallMetaInput, InstallProgressEvent,
    InstallResult, InstalledMod, LocalMatchResult, LogContentResponse, LogSourceInfo,
    ModDependencyRecord, ModProfile, ModlistExport, ProfileSwitchResult, RelinkModResult,
    RunningProcesses, SptInspection, ToggleResult, UninstallResult, UpdatesResponse,
};
use crate::modpack::parse_import_payload;
use crate::spt::{
    check_running_processes, check_version_spt_compat, detect_spt_roots, inspect_spt_root,
    launch_spt_launcher, launch_spt_server, select_build_for_spt, select_version_for_spt,
};
use crate::translator::Translator;

const INSTALL_PROGRESS_EVENT: &str = "install-progress";

pub struct AppState {
    pub db: Arc<Database>,
    pub forge: ForgeClient,
    pub translator: Translator,
    pub img_cache_dir: PathBuf,
}

fn emit_install_progress(app: &AppHandle, event: InstallProgressEvent) {
    let _ = app.emit(INSTALL_PROGRESS_EVENT, event);
}

#[allow(clippy::too_many_arguments)]
async fn run_install_with_progress(
    app: &AppHandle,
    db: &Arc<Database>,
    root: &Path,
    zip_path: &Path,
    meta: InstallMetaInput,
    overwrite_conflicts: bool,
    keep_backup: bool,
    existing_mod_id: Option<String>,
    task_id: &str,
    mod_name: &str,
    item_kind: &str,
    current_item: usize,
    total_items: usize,
) -> AppResult<InstallResult> {
    let app_clone = app.clone();
    let db_clone = db.clone();
    let root_buf = root.to_path_buf();
    let zip_buf = zip_path.to_path_buf();
    let task_id_owned = task_id.to_string();
    let mod_name_owned = mod_name.to_string();
    let item_kind_owned = item_kind.to_string();

    tokio::task::spawn_blocking(move || {
        let mut last_phase = String::new();
        let mut phase_start = Instant::now();
        let mut last_emit = phase_start;
        let mut last_bytes: u64 = 0;
        let mut ema_speed: f64 = 0.0;

        let mut cb = |phase: &str, bytes_done: u64, bytes_total: u64, files_done: usize, files_total: usize| {
            let now = Instant::now();
            let phase_changed = phase != last_phase;
            if phase_changed {
                last_phase = phase.to_string();
                phase_start = now;
                last_emit = now;
                last_bytes = bytes_done;
                ema_speed = 0.0;
            }
            let is_complete = files_total > 0 && files_done >= files_total && bytes_done >= bytes_total;
            let dt = now.duration_since(last_emit).as_secs_f64();
            if !phase_changed && !is_complete && dt < 0.12 {
                return;
            }
            if dt > 0.01 && bytes_done >= last_bytes {
                let instant = (bytes_done - last_bytes) as f64 / dt;
                ema_speed = if ema_speed <= 0.0 {
                    instant
                } else {
                    ema_speed * 0.65 + instant * 0.35
                };
            } else if is_complete && ema_speed <= 0.0 {
                let total_elapsed = now.duration_since(phase_start).as_secs_f64().max(0.001);
                ema_speed = bytes_done as f64 / total_elapsed;
            }
            let eta = if is_complete {
                Some(0.0)
            } else if bytes_total > bytes_done && ema_speed > 1.0 {
                Some((bytes_total - bytes_done) as f64 / ema_speed)
            } else {
                None
            };
            last_emit = now;
            last_bytes = bytes_done;

            emit_install_progress(
                &app_clone,
                InstallProgressEvent {
                    task_id: task_id_owned.clone(),
                    mod_name: mod_name_owned.clone(),
                    item_kind: item_kind_owned.clone(),
                    phase: phase.to_string(),
                    current_item,
                    total_items,
                    bytes_done,
                    bytes_total: (bytes_total > 0).then_some(bytes_total),
                    files_done,
                    files_total,
                    speed_bps: ema_speed,
                    eta_seconds: eta,
                    message: None,
                },
            );
        };

        install_from_zip_with_progress(
            &db_clone,
            &root_buf,
            &zip_buf,
            &meta,
            overwrite_conflicts,
            keep_backup,
            existing_mod_id.as_deref(),
            &mut cb,
        )
    })
    .await
    .map_err(|e| AppError::coded("INTERNAL_ERROR", format!("Install task failed: {e}")))?
}

fn require_spt_root(db: &Database) -> AppResult<PathBuf> {
    let settings = db.load_settings()?;
    let root = settings
        .spt_root
        .ok_or_else(|| AppError::coded("NO_SPT_ROOT", "SPT folder is not configured yet."))?;
    let path = PathBuf::from(root);
    if !path.is_dir() {
        return Err(AppError::coded(
            "INVALID_SPT_ROOT",
            "Configured SPT folder no longer exists.",
        ));
    }
    Ok(path)
}

fn resolve_effective_spt_version(db: &Database, spt_root: Option<&Path>) -> Option<String> {
    if let Ok(s) = db.load_settings() {
        if let Some(ov) = s.spt_version_override {
            if !ov.trim().is_empty() {
                return Some(ov);
            }
        }
    }
    spt_root.and_then(|p| inspect_spt_root(p).detected_version)
}

/// Configured or detected version of the current SPT install.
pub fn current_spt_version(db: &Database) -> Option<String> {
    let root = db.load_settings().ok()?.spt_root;
    resolve_effective_spt_version(db, root.as_deref().map(Path::new))
}

fn flatten_deps(items: &[ForgeDependencyItem], out: &mut Vec<ForgeDependencyItem>, seen: &mut HashSet<i64>) {
    for item in items {
        flatten_deps(&item.dependencies, out, seen);
        if !item.already_installed && !item.conflict && seen.insert(item.id) {
            out.push(item.clone());
        }
    }
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppResult<AppSettings> {
    state.db.load_settings()
}

#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: AppSettings) -> AppResult<AppSettings> {
    state.db.save_settings(&settings)?;
    state.db.load_settings()
}

#[tauri::command]
pub fn auto_detect_spt() -> Vec<SptInspection> {
    detect_spt_roots()
}

#[tauri::command]
pub fn inspect_spt_path(path: String) -> SptInspection {
    inspect_spt_root(Path::new(&path))
}

#[tauri::command]
pub fn get_running_processes() -> RunningProcesses {
    check_running_processes()
}

#[tauri::command]
pub fn launch_server(state: State<'_, AppState>) -> AppResult<()> {
    let root = require_spt_root(&state.db)?;
    launch_spt_server(&root)
}

#[tauri::command]
pub fn launch_launcher(state: State<'_, AppState>) -> AppResult<()> {
    let root = require_spt_root(&state.db)?;
    launch_spt_launcher(&root)
}

#[tauri::command]
pub fn list_installed_mods(state: State<'_, AppState>) -> AppResult<Vec<InstalledMod>> {
    let spt_root = state.db.load_settings()?.spt_root;
    let spt_version = spt_root
        .as_deref()
        .and_then(|r| resolve_effective_spt_version(&state.db, Some(Path::new(r))));
    let mut mods = state.db.list_mods()?;
    for m in &mut mods {
        m.spt_compat = crate::spt::check_spt_compat(
            m.spt_constraint.as_deref(),
            spt_version.as_deref(),
        )
        .to_string();
    }
    Ok(mods)
}

#[tauri::command]
pub fn set_mod_version(
    state: State<'_, AppState>,
    mod_id: String,
    version: String,
) -> AppResult<()> {
    state.db.set_mod_version(&mod_id, &version)
}

#[tauri::command]
pub fn scan_existing_mods(state: State<'_, AppState>) -> AppResult<Vec<DiskModCandidate>> {
    let root = require_spt_root(&state.db)?;
    scan_untracked_mods(&state.db, &root)
}

#[tauri::command]
pub fn adopt_existing_mods(
    state: State<'_, AppState>,
    keys: Vec<String>,
) -> AppResult<AdoptExistingResult> {
    let root = require_spt_root(&state.db)?;
    adopt_untracked_mods(&state.db, &root, &keys)
}

#[tauri::command]
pub fn list_conflicts(state: State<'_, AppState>) -> AppResult<Vec<ConflictEntry>> {
    state.db.list_conflicts()
}

#[tauri::command]
pub fn get_mod_dependents(state: State<'_, AppState>, mod_id: String) -> AppResult<Vec<String>> {
    state.db.enabled_dependents(&mod_id)
}

#[tauri::command]
pub fn set_mod_enabled(
    state: State<'_, AppState>,
    mod_id: String,
    enabled: bool,
) -> AppResult<ToggleResult> {
    let root = require_spt_root(&state.db)?;
    toggle_mod(&state.db, &root, &mod_id, enabled)
}

#[tauri::command]
pub fn remove_mod(
    state: State<'_, AppState>,
    mod_id: String,
    remove_configs: bool,
) -> AppResult<UninstallResult> {
    let root = require_spt_root(&state.db)?;
    uninstall_mod(&state.db, &root, &mod_id, remove_configs)
}

#[tauri::command]
pub async fn get_spt_versions(state: State<'_, AppState>) -> AppResult<Vec<ForgeSptVersion>> {
    state.forge.get_spt_versions(&state.db).await
}

#[tauri::command]
pub async fn get_forge_categories(state: State<'_, AppState>) -> AppResult<Vec<ForgeCategory>> {
    state.forge.get_categories(&state.db).await
}

#[tauri::command]
pub async fn search_forge_mods(
    state: State<'_, AppState>,
    params: ForgeSearchParams,
) -> AppResult<ForgeSearchResponse> {
    let mut res = state.forge.search_mods(&state.db, &params).await?;
    let spt_root = state.db.load_settings().ok().and_then(|s| s.spt_root);
    let spt_version = resolve_effective_spt_version(&state.db, spt_root.as_deref().map(Path::new));
    for item in &mut res.items {
        if let Some(ver) = item.latest_version.as_mut() {
            ver.spt_compat = check_version_spt_compat(ver, spt_version.as_deref()).to_string();
        }
    }
    Ok(res)
}

#[tauri::command]
pub async fn get_forge_mod_detail(
    state: State<'_, AppState>,
    mod_id: i64,
    force_refresh: Option<bool>,
) -> AppResult<ForgeModDetail> {
    let mut detail = state
        .forge
        .get_mod_detail(&state.db, mod_id, force_refresh.unwrap_or(false))
        .await?;
    let spt_root = state.db.load_settings().ok().and_then(|s| s.spt_root);
    let spt_version = resolve_effective_spt_version(&state.db, spt_root.as_deref().map(Path::new));
    for v in &mut detail.versions {
        v.spt_compat = check_version_spt_compat(v, spt_version.as_deref()).to_string();
        if let Some(build_len) =
            select_build_for_spt(v, spt_version.as_deref()).and_then(|b| b.content_length)
        {
            v.content_length = Some(build_len);
        }
    }
    if let Some(latest) = detail.summary.latest_version.as_mut() {
        latest.spt_compat = check_version_spt_compat(latest, spt_version.as_deref()).to_string();
    }
    Ok(detail)
}

#[tauri::command]
pub async fn get_forge_install_plan(
    state: State<'_, AppState>,
    mod_id: i64,
    version_id: Option<i64>,
) -> AppResult<ForgeInstallPlan> {
    let root = require_spt_root(&state.db)?;
    let detail = state.forge.get_mod_detail(&state.db, mod_id, false).await?;
    let spt_version = resolve_effective_spt_version(&state.db, Some(&root)).unwrap_or_default();
    let spt_opt = (!spt_version.is_empty()).then_some(spt_version.as_str());
    let mut version = match version_id {
        Some(vid) => detail
            .versions
            .iter()
            .find(|v| v.id == vid)
            .cloned()
            .or_else(|| select_version_for_spt(&detail.versions, spt_opt).cloned()),
        None => select_version_for_spt(&detail.versions, spt_opt).cloned(),
    }
    .ok_or_else(|| AppError::coded("NO_VERSION", "No downloadable version was found for this mod."))?;

    if let Some(build_len) = select_build_for_spt(&version, spt_opt).and_then(|b| b.content_length) {
        version.content_length = Some(build_len);
    }

    let dependencies = if !spt_version.is_empty() {
        // Always key dependency lookups by numeric mod_id so install-plan and install reuse the same cache entry.
        state
            .forge
            .resolve_dependencies(&state.db, &detail.summary.id.to_string(), &version.version, &spt_version)
            .await
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let file_tree = state
        .forge
        .get_file_tree(&state.db, mod_id, version.id)
        .await
        .unwrap_or(None);

    let existing_mod_id = state.db.find_mod_by_forge_id(mod_id)?;
    let conflicts = match &file_tree {
        Some(ft) => detect_conflicts(&state.db, &root, &ft.files, existing_mod_id.as_deref())?,
        None => Vec::new(),
    };

    let spt_compat = check_version_spt_compat(&version, spt_opt).to_string();
    version.spt_compat = spt_compat.clone();

    Ok(ForgeInstallPlan {
        mod_detail: detail.summary,
        version,
        dependencies,
        file_tree,
        conflicts,
        running: check_running_processes(),
        existing_mod_id,
        spt_compat,
    })
}

#[tauri::command]
pub async fn install_forge_mod(
    app: AppHandle,
    state: State<'_, AppState>,
    mod_id: i64,
    version_id: Option<i64>,
    install_dependencies: bool,
    overwrite_conflicts: bool,
) -> AppResult<Vec<InstallResult>> {
    let settings = state.db.load_settings()?;
    let root = require_spt_root(&state.db)?;
    let spt_version = resolve_effective_spt_version(&state.db, Some(&root)).unwrap_or_default();
    let spt_opt = (!spt_version.is_empty()).then_some(spt_version.as_str());

    let detail = state.forge.get_mod_detail(&state.db, mod_id, false).await?;
    let version = match version_id {
        Some(vid) => detail
            .versions
            .iter()
            .find(|v| v.id == vid)
            .cloned()
            .or_else(|| select_version_for_spt(&detail.versions, spt_opt).cloned()),
        None => select_version_for_spt(&detail.versions, spt_opt).cloned(),
    }
    .ok_or_else(|| AppError::coded("NO_VERSION", "No downloadable version was found for this mod."))?;

    let raw_deps = if !spt_version.is_empty() {
        state
            .forge
            .resolve_dependencies(&state.db, &mod_id.to_string(), &version.version, &spt_version)
            .await
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let mut ordered_deps = Vec::new();
    if install_dependencies && !raw_deps.is_empty() {
        let mut seen = HashSet::new();
        flatten_deps(&raw_deps, &mut ordered_deps, &mut seen);
        ordered_deps.retain(|d| {
            d.latest_compatible_version
                .as_ref()
                .and_then(|v| v.link.as_ref())
                .is_some()
        });
    }

    let total_items = ordered_deps.len() + 1;
    let task_id = format!("mod-{mod_id}-{}", now_unix());
    let mut results = Vec::new();
    let dl_dir = staging_dir(&root, &format!("downloads-{}", now_unix()));
    std::fs::create_dir_all(&dl_dir)?;

    let install_op = async {
        for (idx, dep) in ordered_deps.into_iter().enumerate() {
            let current_item = idx + 1;
            let Some(dep_ver) = dep.latest_compatible_version else {
                continue;
            };
            let Some(dep_url) = dep_ver.link else {
                continue;
            };
            let zip_path = dl_dir.join(format!("dep-{}-{}.zip", dep.id, dep_ver.id));
            let dep_name = dep.name.clone();
            state
                .forge
                .download_archive_with_progress(
                    &dep_url,
                    &zip_path,
                    dep_ver.content_length,
                    |bytes_done, bytes_total, speed_bps, eta_seconds| {
                        emit_install_progress(
                            &app,
                            InstallProgressEvent {
                                task_id: task_id.clone(),
                                mod_name: dep_name.clone(),
                                item_kind: "dep".to_string(),
                                phase: "downloading".to_string(),
                                current_item,
                                total_items,
                                bytes_done,
                                bytes_total,
                                files_done: 0,
                                files_total: 0,
                                speed_bps,
                                eta_seconds,
                                message: None,
                            },
                        );
                    },
                )
                .await?;
            let dep_detail = state.forge.get_mod_detail(&state.db, dep.id, false).await.ok();
            let dep_meta = InstallMetaInput {
                item_kind: "mod".to_string(),
                forge_id: Some(dep.id),
                guid: dep.guid.clone(),
                name: dep.name.clone(),
                slug: Some(dep.slug.clone()),
                author: dep_detail.as_ref().map(|d| d.summary.owner_name.clone()),
                version: dep_ver.version.clone(),
                version_id: Some(dep_ver.id),
                summary: dep_detail.as_ref().and_then(|d| d.summary.teaser.clone()),
                thumbnail_url: dep_detail.as_ref().and_then(|d| d.summary.thumbnail.clone()),
                detail_url: dep_detail.as_ref().and_then(|d| d.summary.detail_url.clone()),
                spt_constraint: dep_detail
                    .as_ref()
                    .and_then(|d| d.versions.iter().find(|v| v.id == dep_ver.id))
                    .and_then(|v| v.spt_version_constraint.clone()),
                fika_compat: dep_ver.fika_compatibility.clone(),
                source: "forge".to_string(),
                dependencies: Vec::new(),
            };
            let existing = state.db.find_mod_by_forge_id(dep.id)?;
            let res = run_install_with_progress(
                &app,
                &state.db,
                &root,
                &zip_path,
                dep_meta,
                overwrite_conflicts,
                settings.keep_archive_backups,
                existing,
                &task_id,
                &dep.name,
                "dep",
                current_item,
                total_items,
            )
            .await?;
            results.push(res);
        }

        let selected_build = select_build_for_spt(&version, spt_opt);
        let download_url = selected_build
            .and_then(|b| b.link.clone())
            .or_else(|| version.link.clone())
            .ok_or_else(|| AppError::coded("NO_DOWNLOAD_URL", "Version has no download link."))?;

        let known_size = selected_build
            .and_then(|b| b.content_length)
            .or(version.content_length);

        let zip_path = dl_dir.join(format!("mod-{}-{}.zip", mod_id, version.id));
        let main_name = detail.summary.name.clone();
        state
            .forge
            .download_archive_with_progress(
                &download_url,
                &zip_path,
                known_size,
                |bytes_done, bytes_total, speed_bps, eta_seconds| {
                    emit_install_progress(
                        &app,
                        InstallProgressEvent {
                            task_id: task_id.clone(),
                            mod_name: main_name.clone(),
                            item_kind: "mod".to_string(),
                            phase: "downloading".to_string(),
                            current_item: total_items,
                            total_items,
                            bytes_done,
                            bytes_total,
                            files_done: 0,
                            files_total: 0,
                            speed_bps,
                            eta_seconds,
                            message: None,
                        },
                    );
                },
            )
            .await?;

        let dep_records: Vec<ModDependencyRecord> = raw_deps
            .iter()
            .map(|d| ModDependencyRecord {
                forge_id: Some(d.id),
                guid: d.guid.clone(),
                name: d.name.clone(),
            })
            .collect();

        let meta = InstallMetaInput {
            item_kind: "mod".to_string(),
            forge_id: Some(detail.summary.id),
            guid: detail.summary.guid.clone(),
            name: detail.summary.name.clone(),
            slug: Some(detail.summary.slug.clone()),
            author: Some(detail.summary.owner_name.clone()),
            version: version.version.clone(),
            version_id: Some(version.id),
            summary: detail.summary.teaser.clone(),
            thumbnail_url: detail.summary.thumbnail.clone(),
            detail_url: detail.summary.detail_url.clone(),
            spt_constraint: version.spt_version_constraint.clone(),
            fika_compat: version.fika_compatibility.clone(),
            source: "forge".to_string(),
            dependencies: dep_records,
        };
        let existing = state.db.find_mod_by_forge_id(mod_id)?;
        let res = run_install_with_progress(
            &app,
            &state.db,
            &root,
            &zip_path,
            meta,
            overwrite_conflicts,
            settings.keep_archive_backups,
            existing,
            &task_id,
            &detail.summary.name,
            "mod",
            total_items,
            total_items,
        )
        .await?;
        results.push(res);
        Ok::<(), AppError>(())
    }
    .await;

    let _ = std::fs::remove_dir_all(&dl_dir);
    match &install_op {
        Ok(()) => emit_install_progress(
            &app,
            InstallProgressEvent {
                task_id,
                mod_name: detail.summary.name,
                item_kind: "mod".to_string(),
                phase: "done".to_string(),
                current_item: total_items,
                total_items,
                bytes_done: 0,
                bytes_total: None,
                files_done: 0,
                files_total: 0,
                speed_bps: 0.0,
                eta_seconds: Some(0.0),
                message: None,
            },
        ),
        Err(err) => emit_install_progress(
            &app,
            InstallProgressEvent {
                task_id,
                mod_name: detail.summary.name,
                item_kind: "mod".to_string(),
                phase: "error".to_string(),
                current_item: total_items,
                total_items,
                bytes_done: 0,
                bytes_total: None,
                files_done: 0,
                files_total: 0,
                speed_bps: 0.0,
                eta_seconds: None,
                message: Some(err.to_string()),
            },
        ),
    }
    install_op?;
    Ok(results)
}

#[tauri::command]
pub async fn inspect_local_archive(
    state: State<'_, AppState>,
    zip_path: String,
) -> AppResult<LocalMatchResult> {
    let root = require_spt_root(&state.db)?;
    let path = PathBuf::from(&zip_path);
    let archive = inspect_zip(&path)?;
    let rel_paths: Vec<String> = archive.files.iter().map(|f| f.rel_path.clone()).collect();
    let spt_version = resolve_effective_spt_version(&state.db, Some(&root));

    let (matched_mod, matched_version, match_confidence) = state
        .forge
        .match_local_archive(
            &state.db,
            &archive.file_name,
            &rel_paths,
            &DllIds::default(),
            spt_version.as_deref(),
        )
        .await
        .unwrap_or((None, None, "none".to_string()));

    let dependencies = match (&matched_mod, &matched_version, spt_version.as_deref()) {
        (Some(m), Some(v), Some(sv)) => state
            .forge
            .resolve_dependencies(&state.db, &m.id.to_string(), &v.version, sv)
            .await
            .unwrap_or_default(),
        _ => Vec::new(),
    };

    let existing_mod_id = match &matched_mod {
        Some(m) => state.db.find_mod_by_forge_id(m.id)?,
        None => None,
    };
    let conflicts = detect_conflicts(&state.db, &root, &rel_paths, existing_mod_id.as_deref())?;

    let spt_compat = matched_version
        .as_ref()
        .map(|v| check_version_spt_compat(v, spt_version.as_deref()))
        .unwrap_or("unknown")
        .to_string();

    Ok(LocalMatchResult {
        archive,
        matched_mod,
        matched_version,
        match_confidence,
        dependencies,
        conflicts,
        running: check_running_processes(),
        existing_mod_id,
        spt_compat,
    })
}

#[tauri::command]
pub async fn install_local_archive(
    app: AppHandle,
    state: State<'_, AppState>,
    zip_path: String,
    meta: InstallMetaInput,
    dependencies_to_install: Vec<ForgeDependencyItem>,
    overwrite_conflicts: bool,
) -> AppResult<Vec<InstallResult>> {
    let settings = state.db.load_settings()?;
    let root = require_spt_root(&state.db)?;
    let mut results = Vec::new();

    let mut ordered_deps = Vec::new();
    if !dependencies_to_install.is_empty() {
        let mut seen = HashSet::new();
        flatten_deps(&dependencies_to_install, &mut ordered_deps, &mut seen);
        ordered_deps.retain(|d| {
            d.latest_compatible_version
                .as_ref()
                .and_then(|v| v.link.as_ref())
                .is_some()
        });
    }
    let total_items = ordered_deps.len() + 1;
    let task_id = format!("local-{}", now_unix());
    let main_name = meta.name.clone();

    let dl_dir = staging_dir(&root, &format!("local-deps-{}", now_unix()));
    let op = async {
        if !ordered_deps.is_empty() {
            std::fs::create_dir_all(&dl_dir)?;
            for (idx, dep) in ordered_deps.into_iter().enumerate() {
                let current_item = idx + 1;
                let Some(dep_ver) = dep.latest_compatible_version else {
                    continue;
                };
                let Some(dep_url) = dep_ver.link else {
                    continue;
                };
                let dep_zip = dl_dir.join(format!("dep-{}-{}.zip", dep.id, dep_ver.id));
                let dep_name = dep.name.clone();
                state
                    .forge
                    .download_archive_with_progress(
                        &dep_url,
                        &dep_zip,
                        dep_ver.content_length,
                        |bytes_done, bytes_total, speed_bps, eta_seconds| {
                            emit_install_progress(
                                &app,
                                InstallProgressEvent {
                                    task_id: task_id.clone(),
                                    mod_name: dep_name.clone(),
                                    item_kind: "dep".to_string(),
                                    phase: "downloading".to_string(),
                                    current_item,
                                    total_items,
                                    bytes_done,
                                    bytes_total,
                                    files_done: 0,
                                    files_total: 0,
                                    speed_bps,
                                    eta_seconds,
                                    message: None,
                                },
                            );
                        },
                    )
                    .await?;
                let dep_detail = state.forge.get_mod_detail(&state.db, dep.id, false).await.ok();
                let dep_meta = InstallMetaInput {
                    item_kind: "mod".to_string(),
                    forge_id: Some(dep.id),
                    guid: dep.guid.clone(),
                    name: dep.name.clone(),
                    slug: Some(dep.slug.clone()),
                    author: dep_detail.as_ref().map(|d| d.summary.owner_name.clone()),
                    version: dep_ver.version.clone(),
                    version_id: Some(dep_ver.id),
                    summary: dep_detail.as_ref().and_then(|d| d.summary.teaser.clone()),
                    thumbnail_url: dep_detail.as_ref().and_then(|d| d.summary.thumbnail.clone()),
                    detail_url: dep_detail.as_ref().and_then(|d| d.summary.detail_url.clone()),
                    spt_constraint: None,
                    fika_compat: dep_ver.fika_compatibility.clone(),
                    source: "forge".to_string(),
                    dependencies: Vec::new(),
                };
                let existing = state.db.find_mod_by_forge_id(dep.id)?;
                let res = run_install_with_progress(
                    &app,
                    &state.db,
                    &root,
                    &dep_zip,
                    dep_meta,
                    overwrite_conflicts,
                    settings.keep_archive_backups,
                    existing,
                    &task_id,
                    &dep.name,
                    "dep",
                    current_item,
                    total_items,
                )
                .await?;
                results.push(res);
            }
        }

        let existing = match meta.forge_id {
            Some(fid) => state.db.find_mod_by_forge_id(fid)?,
            None => None,
        };
        let res = run_install_with_progress(
            &app,
            &state.db,
            &root,
            Path::new(&zip_path),
            meta,
            overwrite_conflicts,
            settings.keep_archive_backups,
            existing,
            &task_id,
            &main_name,
            "mod",
            total_items,
            total_items,
        )
        .await?;
        results.push(res);
        Ok::<(), AppError>(())
    }
    .await;

    let _ = std::fs::remove_dir_all(&dl_dir);
    match &op {
        Ok(()) => emit_install_progress(
            &app,
            InstallProgressEvent {
                task_id,
                mod_name: main_name,
                item_kind: "mod".to_string(),
                phase: "done".to_string(),
                current_item: total_items,
                total_items,
                bytes_done: 0,
                bytes_total: None,
                files_done: 0,
                files_total: 0,
                speed_bps: 0.0,
                eta_seconds: Some(0.0),
                message: None,
            },
        ),
        Err(err) => emit_install_progress(
            &app,
            InstallProgressEvent {
                task_id,
                mod_name: main_name,
                item_kind: "mod".to_string(),
                phase: "error".to_string(),
                current_item: total_items,
                total_items,
                bytes_done: 0,
                bytes_total: None,
                files_done: 0,
                files_total: 0,
                speed_bps: 0.0,
                eta_seconds: None,
                message: Some(err.to_string()),
            },
        ),
    }
    op?;
    Ok(results)
}

#[tauri::command]
pub async fn check_mod_updates(
    state: State<'_, AppState>,
    force_refresh: Option<bool>,
) -> AppResult<UpdatesResponse> {
    let root = require_spt_root(&state.db)?;
    let spt_version = resolve_effective_spt_version(&state.db, Some(&root))
        .ok_or_else(|| AppError::coded("NO_SPT_VERSION", "Could not determine SPT version."))?;
    state
        .forge
        .check_updates(&state.db, &spt_version, force_refresh.unwrap_or(false))
        .await
}

#[tauri::command]
pub fn get_forge_api_status(state: State<'_, AppState>) -> AppResult<ForgeApiStatus> {
    state.forge.api_status(&state.db)
}

#[tauri::command]
pub fn get_cache_stats(state: State<'_, AppState>) -> AppResult<CacheStats> {
    let backups_bytes = match require_spt_root(&state.db) {
        Ok(root) => dir_size(&backups_dir(&root)),
        Err(_) => 0,
    };
    let img_bytes = dir_size(&state.img_cache_dir);
    state.db.cache_stats(backups_bytes.saturating_add(img_bytes))
}

#[tauri::command]
pub fn clear_cache(state: State<'_, AppState>, clear_backups: bool) -> AppResult<CacheStats> {
    state.db.clear_api_cache()?;
    if state.img_cache_dir.is_dir() {
        let _ = std::fs::remove_dir_all(&state.img_cache_dir);
    }
    if clear_backups {
        if let Ok(root) = require_spt_root(&state.db) {
            let bdir = backups_dir(&root);
            if bdir.is_dir() {
                let _ = std::fs::remove_dir_all(&bdir);
            }
        }
    }
    get_cache_stats(state)
}

#[tauri::command]
pub fn open_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    target: String,
    source_id: Option<String>,
) -> AppResult<()> {
    let path = match target.as_str() {
        "spt_root" => require_spt_root(&state.db)?,
        "plugins" => require_spt_root(&state.db)?.join("BepInEx").join("plugins"),
        "server_mods" => require_spt_root(&state.db)?
            .join("SPT_Runtime")
            .join("user")
            .join("mods"),
        "app_data" => app
            .path()
            .app_data_dir()
            .map_err(|e| AppError::coded("PATH_ERROR", e.to_string()))?,
        "logs" => {
            let root = require_spt_root(&state.db)?;
            let from_source = source_id.as_deref().and_then(|sid| {
                scan_log_sources(&root)
                    .into_iter()
                    .find(|s| s.id == sid)
                    .and_then(|s| Path::new(&s.path).parent().map(Path::to_path_buf))
            });
            from_source.unwrap_or(root)
        }
        _ => {
            return Err(AppError::coded("INVALID_TARGET", "Unknown folder target."));
        }
    };

    if !path.is_dir() {
        return Err(AppError::coded(
            "NOT_FOUND",
            format!("Folder does not exist: {}", path.display()),
        ));
    }

    tauri_plugin_opener::open_path(path, None::<&str>)
        .map_err(|e| AppError::coded("OPEN_ERROR", e.to_string()))
}

#[tauri::command]
pub fn get_app_paths(app: AppHandle, state: State<'_, AppState>) -> AppResult<serde_json::Value> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::coded("PATH_ERROR", e.to_string()))?;
    let spt_root = state.db.load_settings()?.spt_root;
    let manager_folder = spt_root
        .as_deref()
        .map(|r| manager_dir(Path::new(r)).to_string_lossy().to_string());
    Ok(serde_json::json!({
        "appDataDir": data_dir.to_string_lossy(),
        "dbPath": state.db.db_path().to_string_lossy(),
        "sptRoot": spt_root,
        "managerFolder": manager_folder,
    }))
}

#[tauri::command]
pub fn get_mod_files_list(
    state: State<'_, AppState>,
    mod_id: String,
) -> AppResult<Vec<crate::models::ModFileRecord>> {
    state.db.get_mod_files(&mod_id)
}

/// Name with separators, case and any "Server" / "Client" suffix removed.
fn name_key(name: &str) -> String {
    strip_role_suffix(name)
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase()
}

/// Folds unlinked local entries that are the other half of a just-linked release into it.
///
/// Every DLL must be listed in the release. So that a bundled dependency is not swallowed,
/// the entry must also carry the release's GUID, or have a related name if it has no GUID.
fn absorb_sibling_halves(
    db: &Database,
    spt_root: &Path,
    target_id: &str,
    release_guid: Option<&str>,
    release_files: &HashSet<String>,
) -> AppResult<()> {
    let Some(target) = db.get_mod(target_id)? else {
        return Ok(());
    };
    if !target.enabled {
        return Ok(());
    }
    let key = name_key(&target.name);
    let folder_keys: Vec<String> = db
        .get_mod_files(target_id)?
        .iter()
        .filter_map(|f| f.rel_path.rsplit('/').next())
        .filter_map(|f| f.strip_suffix(".dll"))
        .map(name_key)
        .chain(std::iter::once(key))
        .filter(|k| k.len() >= 4)
        .collect();

    for other in db.list_mods()? {
        if other.id == target_id
            || other.forge_id.is_some()
            || other.source != "local"
            || !other.enabled
        {
            continue;
        }
        let paths: Vec<String> = db
            .get_mod_files(&other.id)?
            .into_iter()
            .map(|f| f.rel_path)
            .collect();
        let dlls: Vec<String> = normalize_paths(&paths)
            .into_iter()
            .filter(|p| p.ends_with(".dll"))
            .collect();
        if dlls.is_empty() || !dlls.iter().all(|d| release_files.contains(d)) {
            continue;
        }
        let same_guid = release_guid.and_then(|g| read_dll_ids(spt_root, &paths).is_mod(g));
        let related = same_guid.unwrap_or_else(|| {
            let other_key = name_key(&other.name);
            other_key.len() >= 4
                && folder_keys
                    .iter()
                    .any(|k| k.contains(&other_key) || other_key.contains(k.as_str()))
        });
        if related {
            db.merge_mods(target_id, &other.id)?;
        }
    }
    Ok(())
}

async fn absorb_halves_of(
    state: &AppState,
    root: &Path,
    target_id: &str,
    m: &ForgeModSummary,
    v: &ForgeModVersion,
) -> AppResult<()> {
    if let Some(tree) = state.forge.get_file_tree(&state.db, m.id, v.id).await? {
        let files = normalize_paths(&tree.files);
        absorb_sibling_halves(&state.db, root, target_id, m.guid.as_deref(), &files)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn relink_local_mod(
    state: State<'_, AppState>,
    mod_id: String,
) -> AppResult<RelinkModResult> {
    let root = require_spt_root(&state.db)?;
    let existing = state
        .db
        .get_mod(&mod_id)?
        .ok_or_else(|| AppError::coded("NOT_FOUND", "Mod is not installed."))?;
    let files = state.db.get_mod_files(&mod_id)?;
    let rel_paths: Vec<String> = files.into_iter().map(|f| f.rel_path).collect();
    let spt_version = resolve_effective_spt_version(&state.db, Some(&root));
    let files_base = if existing.enabled {
        root.clone()
    } else {
        disabled_mod_dir(&root, &mod_id)
    };
    let ids = read_dll_ids(&files_base, &rel_paths);
    // Imported folders have no version, and "unknown" must not end up in the search query.
    let synthetic_name = match existing.version.as_str() {
        "unknown" => format!("{}.zip", existing.name),
        version => format!("{}-{version}.zip", existing.name),
    };

    let (matched_mod, matched_version, confidence) = state
        .forge
        .match_local_archive(
            &state.db,
            &synthetic_name,
            &rel_paths,
            &ids,
            spt_version.as_deref(),
        )
        .await?;

    let (Some(m), Some(v)) = (matched_mod, matched_version) else {
        return Ok(RelinkModResult {
            matched: false,
            mod_record: None,
            confidence: "none".to_string(),
            missing_dependencies: Vec::new(),
        });
    };

    // The other half of this mod (plugin or server) may already be linked to the same entry.
    if let Some(other_id) = state.db.find_item_by_forge_id("mod", m.id)? {
        if other_id != mod_id {
            let other = state
                .db
                .get_mod(&other_id)?
                .ok_or_else(|| AppError::coded("NOT_FOUND", "Mod is not installed."))?;
            // Disabled files are stored per mod id, so only enabled entries can be combined.
            if !existing.enabled || !other.enabled {
                return Err(AppError::coded(
                    "MERGE_DISABLED",
                    "Enable both entries before combining them.",
                ));
            }
            state.db.merge_mods(&other_id, &mod_id)?;
            absorb_halves_of(&state, &root, &other_id, &m, &v).await?;
            return Ok(RelinkModResult {
                matched: true,
                mod_record: state.db.get_mod(&other_id)?,
                confidence,
                missing_dependencies: Vec::new(),
            });
        }
    }

    let raw_deps = match spt_version.as_deref() {
        Some(sv) => state
            .forge
            .resolve_dependencies(&state.db, &m.id.to_string(), &v.version, sv)
            .await
            .unwrap_or_default(),
        None => Vec::new(),
    };
    let dep_records: Vec<ModDependencyRecord> = raw_deps
        .iter()
        .map(|d| ModDependencyRecord {
            forge_id: Some(d.id),
            guid: d.guid.clone(),
            name: d.name.clone(),
        })
        .collect();
    let missing_dependencies: Vec<ForgeDependencyItem> = raw_deps
        .into_iter()
        .filter(|d| !d.already_installed && !d.conflict)
        .collect();

    state.db.relink_mod_metadata(
        &mod_id,
        m.id,
        m.guid.as_deref(),
        &m.name,
        &m.slug,
        &m.owner_name,
        &v.version,
        v.id,
        m.teaser.as_deref(),
        m.thumbnail.as_deref(),
        m.detail_url.as_deref(),
        v.spt_version_constraint.as_deref(),
        v.fika_compatibility.as_deref(),
        &dep_records,
    )?;

    absorb_halves_of(&state, &root, &mod_id, &m, &v).await?;

    Ok(RelinkModResult {
        matched: true,
        mod_record: state.db.get_mod(&mod_id)?,
        confidence,
        missing_dependencies,
    })
}

#[tauri::command]
pub fn list_profiles(state: State<'_, AppState>) -> AppResult<Vec<ModProfile>> {
    state.db.list_profiles()
}

#[tauri::command]
pub fn save_profile(
    state: State<'_, AppState>,
    name: String,
    description: Option<String>,
    mod_ids: Option<Vec<String>>,
) -> AppResult<ModProfile> {
    let is_snapshot = mod_ids.is_none();
    let installed = state.db.list_mods()?;
    let enabled_ids: Vec<String> = match mod_ids {
        Some(requested) => {
            let valid: HashSet<String> = installed.into_iter().map(|m| m.id).collect();
            let mut seen = HashSet::new();
            requested
                .into_iter()
                .filter(|id| valid.contains(id) && seen.insert(id.clone()))
                .collect()
        }
        None => installed
            .into_iter()
            .filter(|m| m.enabled)
            .map(|m| m.id)
            .collect(),
    };
    let saved = state
        .db
        .save_profile(&name, description.as_deref(), &enabled_ids)?;
    if is_snapshot {
        state.db.set_active_profile_id(Some(saved.id))?;
    }
    Ok(saved)
}

#[tauri::command]
pub fn update_profile(
    state: State<'_, AppState>,
    profile_id: i64,
    name: String,
    description: Option<String>,
    mod_ids: Vec<String>,
) -> AppResult<ModProfile> {
    let valid: HashSet<String> = state.db.list_mods()?.into_iter().map(|m| m.id).collect();
    let mut seen = HashSet::new();
    let clean_ids: Vec<String> = mod_ids
        .into_iter()
        .filter(|id| valid.contains(id) && seen.insert(id.clone()))
        .collect();
    state
        .db
        .update_profile(profile_id, &name, description.as_deref(), &clean_ids)
}

#[tauri::command]
pub fn delete_profile(state: State<'_, AppState>, profile_id: i64) -> AppResult<()> {
    state.db.delete_profile(profile_id)
}

#[tauri::command]
pub fn apply_profile(
    state: State<'_, AppState>,
    profile_id: i64,
) -> AppResult<ProfileSwitchResult> {
    let root = require_spt_root(&state.db)?;
    crate::spt::ensure_not_running()?;

    let profile = state
        .db
        .list_profiles()?
        .into_iter()
        .find(|p| p.id == profile_id)
        .ok_or_else(|| AppError::coded("NOT_FOUND", "Build not found."))?;
    let target: HashSet<String> = profile.enabled_mod_ids.into_iter().collect();
    let mods = state.db.list_mods()?;
    let installed_ids: HashSet<String> = mods.iter().map(|m| m.id.clone()).collect();
    let missing_count = target.iter().filter(|id| !installed_ids.contains(*id)).count();

    let mut disabled_count = 0usize;
    let mut enabled_count = 0usize;
    let mut moved_files = 0usize;
    let mut errors = Vec::new();

    // Disable first so files vacate paths before enabling mods in the target build.
    for m in &mods {
        if m.enabled && !target.contains(&m.id) {
            match toggle_mod(&state.db, &root, &m.id, false) {
                Ok(res) => {
                    disabled_count += 1;
                    moved_files += res.moved_files;
                }
                Err(e) => errors.push(format!("{}: {e}", m.name)),
            }
        }
    }
    for m in &mods {
        if !m.enabled && target.contains(&m.id) {
            match toggle_mod(&state.db, &root, &m.id, true) {
                Ok(res) => {
                    enabled_count += 1;
                    moved_files += res.moved_files;
                }
                Err(e) => errors.push(format!("{}: {e}", m.name)),
            }
        }
    }

    if errors.is_empty() {
        state.db.set_active_profile_id(Some(profile.id))?;
    }

    Ok(ProfileSwitchResult {
        profile_id: profile.id,
        profile_name: profile.name,
        enabled_count,
        disabled_count,
        moved_files,
        missing_count,
        errors,
    })
}

#[tauri::command]
pub fn export_modlist(state: State<'_, AppState>, dest_path: String) -> AppResult<usize> {
    let spt_root = state.db.load_settings()?.spt_root;
    let spt_version = spt_root
        .as_deref()
        .and_then(|r| resolve_effective_spt_version(&state.db, Some(Path::new(r))));
    let mods = state.db.list_mods()?;
    let entries: Vec<ExportedModEntry> = mods
        .into_iter()
        .map(|m| ExportedModEntry {
            item_kind: m.item_kind,
            forge_id: m.forge_id,
            guid: m.guid,
            name: m.name,
            version: m.version,
            version_id: m.version_id,
            enabled: m.enabled,
            source: m.source,
        })
        .collect();
    let count = entries.len();
    let payload = ModlistExport {
        schema: "stash-mod-manager/modlist@1".to_string(),
        exported_at: now_iso_utc(),
        spt_version,
        mods: entries,
    };
    let json = serde_json::to_string_pretty(&payload)?;
    std::fs::write(dest_path, json)?;
    Ok(count)
}

fn flatten_missing_deps(
    items: &[ForgeDependencyItem],
    seen: &mut HashSet<i64>,
    pack_mod_ids: &HashSet<i64>,
    out: &mut Vec<ForgeDependencyItem>,
) {
    for d in items {
        flatten_missing_deps(&d.dependencies, seen, pack_mod_ids, out);
        if !d.already_installed
            && !d.conflict
            && !pack_mod_ids.contains(&d.id)
            && seen.insert(d.id)
        {
            out.push(d.clone());
        }
    }
}

async fn resolve_import_plan(state: &AppState, raw_json: &str) -> AppResult<ImportModlistPlan> {
    let parsed = parse_import_payload(raw_json)?;
    let installed = state.db.list_mods()?;
    let spt_root = state.db.load_settings()?.spt_root;
    let current_spt = spt_root
        .as_deref()
        .and_then(|r| resolve_effective_spt_version(&state.db, Some(Path::new(r))))
        .or_else(|| parsed.spt_version.clone());

    let pack_mod_ids: HashSet<i64> = parsed
        .entries
        .iter()
        .filter(|e| e.item_kind == "mod")
        .filter_map(|e| e.forge_id)
        .collect();

    // Pre-fetch all un-installed Forge mods in batched requests (up to 40 IDs per call)
    // so importing large modpacks doesn't trigger per-mod rate-limit bursts.
    let mod_ids_to_fetch: Vec<i64> = parsed
        .entries
        .iter()
        .filter(|raw| {
            raw.item_kind == "mod"
                && raw.forge_id.is_some()
                && !installed.iter().any(|m| {
                    m.item_kind == raw.item_kind && m.forge_id == raw.forge_id
                })
        })
        .filter_map(|raw| raw.forge_id)
        .collect();

    let batch_mods = if !mod_ids_to_fetch.is_empty() {
        state
            .forge
            .get_mods_batch(&state.db, &mod_ids_to_fetch)
            .await?
    } else {
        std::collections::HashMap::new()
    };

    let mut items = Vec::with_capacity(parsed.entries.len());
    let mut deps_seen = HashSet::new();
    let mut dependencies = Vec::new();
    let mut dep_pairs: Vec<(String, String)> = Vec::new();
    let mut total_download_bytes: u64 = 0;

    for raw in parsed.entries {
        let match_installed = installed.iter().find(|m| {
            m.item_kind == raw.item_kind
                && raw.forge_id.is_some()
                && m.forge_id == raw.forge_id
        });
        if let Some(m) = match_installed {
            items.push(ImportModlistItem {
                entry: ExportedModEntry {
                    item_kind: raw.item_kind,
                    forge_id: raw.forge_id,
                    guid: m.guid.clone().or(raw.guid),
                    name: m.name.clone(),
                    version: m.version.clone(),
                    version_id: m.version_id,
                    enabled: m.enabled,
                    source: m.source.clone(),
                },
                status: "installed".to_string(),
                installed_mod_id: Some(m.id.clone()),
                reason: raw.reason,
                fika_compat: m.fika_compat.clone(),
                spt_compat: Some(m.spt_compat.clone()),
                content_length: None,
                error: None,
            });
            continue;
        }

        let Some(fid) = raw.forge_id else {
            items.push(ImportModlistItem {
                entry: ExportedModEntry {
                    item_kind: raw.item_kind,
                    forge_id: None,
                    guid: raw.guid,
                    name: raw.name,
                    version: raw.version,
                    version_id: None,
                    enabled: raw.enabled,
                    source: raw.source,
                },
                status: "local".to_string(),
                installed_mod_id: None,
                reason: raw.reason,
                fika_compat: None,
                spt_compat: None,
                content_length: None,
                error: None,
            });
            continue;
        };

        if raw.item_kind == "addon" {
            match state.forge.get_addon_detail(&state.db, fid, false).await {
                Ok(detail) => {
                    let chosen = if !parsed.is_pack {
                        raw.version_id
                            .and_then(|vid| detail.versions.iter().find(|v| v.id == vid))
                            .or_else(|| detail.versions.first())
                    } else {
                        detail.versions.first()
                    };
                    if let Some(v) = chosen {
                        total_download_bytes =
                            total_download_bytes.saturating_add(v.content_length.unwrap_or(0));
                        items.push(ImportModlistItem {
                            entry: ExportedModEntry {
                                item_kind: "addon".to_string(),
                                forge_id: Some(fid),
                                guid: None,
                                name: detail.summary.name,
                                version: v.version.clone(),
                                version_id: Some(v.id),
                                enabled: true,
                                source: "forge".to_string(),
                            },
                            status: "available".to_string(),
                            installed_mod_id: None,
                            reason: raw.reason,
                            fika_compat: None,
                            spt_compat: Some("unknown".to_string()),
                            content_length: v.content_length,
                            error: None,
                        });
                    } else {
                        items.push(ImportModlistItem {
                            entry: ExportedModEntry {
                                item_kind: "addon".to_string(),
                                forge_id: Some(fid),
                                guid: None,
                                name: detail.summary.name,
                                version: String::new(),
                                version_id: None,
                                enabled: true,
                                source: "forge".to_string(),
                            },
                            status: "incompatible".to_string(),
                            installed_mod_id: None,
                            reason: raw.reason,
                            fika_compat: None,
                            spt_compat: Some("unknown".to_string()),
                            content_length: None,
                            error: Some("No published addon version found.".to_string()),
                        });
                    }
                }
                Err(err) if ForgeClient::is_rate_limit_error(&err) => {
                    return Err(err);
                }
                Err(err) => {
                    items.push(ImportModlistItem {
                        entry: ExportedModEntry {
                            item_kind: "addon".to_string(),
                            forge_id: Some(fid),
                            guid: raw.guid,
                            name: raw.name,
                            version: raw.version,
                            version_id: None,
                            enabled: true,
                            source: "forge".to_string(),
                        },
                        status: "not_found".to_string(),
                        installed_mod_id: None,
                        reason: raw.reason,
                        fika_compat: None,
                        spt_compat: None,
                        content_length: None,
                        error: Some(err.to_string()),
                    });
                }
            }
            continue;
        }

        // Standard Forge mod: verified via batched lookup and matched against SPT SemVer strictly.
        match batch_mods.get(&fid) {
            Some((summary, versions)) => {
                let compat_ver = if current_spt.is_some() {
                    let pinned = if !parsed.is_pack {
                        raw.version_id.and_then(|vid| {
                            versions.iter().find(|v| {
                                v.id == vid
                                    && check_version_spt_compat(v, current_spt.as_deref())
                                        == "compatible"
                            })
                        })
                    } else {
                        None
                    };
                    pinned.or_else(|| {
                        versions.iter().find(|v| {
                            check_version_spt_compat(v, current_spt.as_deref()) == "compatible"
                        })
                    })
                } else {
                    versions.first()
                };

                if let Some(v) = compat_ver {
                    let compat = check_version_spt_compat(v, current_spt.as_deref());
                    let build_size = select_build_for_spt(v, current_spt.as_deref())
                        .and_then(|b| b.content_length)
                        .or(v.content_length);
                    total_download_bytes =
                        total_download_bytes.saturating_add(build_size.unwrap_or(0));

                    if current_spt.is_some() {
                        dep_pairs.push((fid.to_string(), v.version.clone()));
                    }

                    items.push(ImportModlistItem {
                        entry: ExportedModEntry {
                            item_kind: "mod".to_string(),
                            forge_id: Some(fid),
                            guid: summary.guid.clone(),
                            name: summary.name.clone(),
                            version: v.version.clone(),
                            version_id: Some(v.id),
                            enabled: true,
                            source: "forge".to_string(),
                        },
                        status: "available".to_string(),
                        installed_mod_id: None,
                        reason: raw.reason,
                        fika_compat: v.fika_compatibility.clone(),
                        spt_compat: Some(compat.to_string()),
                        content_length: build_size,
                        error: None,
                    });
                } else {
                    let fallback = versions.first();
                    items.push(ImportModlistItem {
                        entry: ExportedModEntry {
                            item_kind: "mod".to_string(),
                            forge_id: Some(fid),
                            guid: summary.guid.clone(),
                            name: summary.name.clone(),
                            version: fallback.map(|v| v.version.clone()).unwrap_or_default(),
                            version_id: None,
                            enabled: true,
                            source: "forge".to_string(),
                        },
                        status: "incompatible".to_string(),
                        installed_mod_id: None,
                        reason: raw.reason,
                        fika_compat: fallback.and_then(|v| v.fika_compatibility.clone()),
                        spt_compat: Some("incompatible".to_string()),
                        content_length: None,
                        error: Some(format!(
                            "No version matches SPT {}",
                            current_spt.as_deref().unwrap_or("unknown")
                        )),
                    });
                }
            }
            None => {
                items.push(ImportModlistItem {
                    entry: ExportedModEntry {
                        item_kind: "mod".to_string(),
                        forge_id: Some(fid),
                        guid: raw.guid,
                        name: raw.name,
                        version: raw.version,
                        version_id: None,
                        enabled: true,
                        source: "forge".to_string(),
                    },
                    status: "not_found".to_string(),
                    installed_mod_id: None,
                    reason: raw.reason,
                    fika_compat: None,
                    spt_compat: None,
                    content_length: None,
                    error: Some("Mod was not found on Forge.".to_string()),
                });
            }
        }
    }

    // Batch-resolve dependencies for all available mods in one (or a few) API calls.
    if let (Some(sv), false) = (current_spt.as_deref(), dep_pairs.is_empty()) {
        match state
            .forge
            .resolve_dependencies_batch(&state.db, &dep_pairs, sv)
            .await
        {
            Ok(dep_map) => {
                for (ident, ver) in &dep_pairs {
                    let pair = format!("{ident}:{ver}");
                    if let Some(raw_deps) = dep_map.get(&pair) {
                        flatten_missing_deps(
                            raw_deps,
                            &mut deps_seen,
                            &pack_mod_ids,
                            &mut dependencies,
                        );
                    }
                }
            }
            Err(err) if ForgeClient::is_rate_limit_error(&err) => {
                return Err(err);
            }
            Err(_) => {}
        }
    }

    for dep in &dependencies {
        if let Some(dv) = &dep.latest_compatible_version {
            total_download_bytes =
                total_download_bytes.saturating_add(dv.content_length.unwrap_or(0));
        }
    }

    Ok(ImportModlistPlan {
        pack_name: parsed.pack_name,
        spt_version: current_spt,
        fika_requested: parsed.fika_requested,
        items,
        dependencies,
        total_download_bytes,
        running: check_running_processes(),
    })
}

#[tauri::command]
pub async fn preview_import_modlist(
    state: State<'_, AppState>,
    src_path: String,
) -> AppResult<ImportModlistPlan> {
    let meta = std::fs::metadata(&src_path)?;
    if meta.len() > 256 * 1024 {
        return Err(AppError::coded(
            "INVALID_MODLIST",
            "Mod list JSON exceeds the 256 KB safety limit.",
        ));
    }
    let raw = std::fs::read_to_string(&src_path)?;
    resolve_import_plan(&state, &raw).await
}

#[tauri::command]
pub async fn preview_import_modlist_json(
    state: State<'_, AppState>,
    raw_json: String,
) -> AppResult<ImportModlistPlan> {
    resolve_import_plan(&state, &raw_json).await
}

#[tauri::command]
pub async fn search_forge_addons(
    state: State<'_, AppState>,
    query: Option<String>,
    mod_id: Option<i64>,
    sort: Option<String>,
    page: Option<u32>,
    per_page: Option<u32>,
) -> AppResult<ForgeAddonSearchResponse> {
    state
        .forge
        .search_addons(
            &state.db,
            query.as_deref(),
            mod_id,
            sort.as_deref(),
            page.unwrap_or(1),
            per_page.unwrap_or(24),
        )
        .await
}

#[tauri::command]
pub async fn get_forge_addon_detail(
    state: State<'_, AppState>,
    addon_id: i64,
    force_refresh: Option<bool>,
) -> AppResult<ForgeAddonDetail> {
    state
        .forge
        .get_addon_detail(&state.db, addon_id, force_refresh.unwrap_or(false))
        .await
}

#[tauri::command]
pub async fn install_forge_addon(
    app: AppHandle,
    state: State<'_, AppState>,
    addon_id: i64,
    version_id: Option<i64>,
    overwrite_conflicts: bool,
) -> AppResult<InstallResult> {
    let settings = state.db.load_settings()?;
    let root = require_spt_root(&state.db)?;
    let detail = state
        .forge
        .get_addon_detail(&state.db, addon_id, false)
        .await?;
    let version = match version_id {
        Some(vid) => detail
            .versions
            .iter()
            .find(|v| v.id == vid)
            .cloned()
            .or_else(|| detail.versions.first().cloned()),
        None => detail.versions.first().cloned(),
    }
    .ok_or_else(|| AppError::coded("NO_VERSION", "No downloadable version was found for this addon."))?;

    let download_url = version
        .link
        .clone()
        .ok_or_else(|| AppError::coded("NO_DOWNLOAD_URL", "Addon version has no download link."))?;

    let task_id = format!("addon-{addon_id}-{}", now_unix());
    let addon_name = detail.summary.name.clone();
    let dl_dir = staging_dir(&root, &format!("addon-{}-{}", addon_id, now_unix()));
    std::fs::create_dir_all(&dl_dir)?;
    let zip_path = dl_dir.join(format!("addon-{addon_id}-{}.zip", version.id));

    let res = async {
        state
            .forge
            .download_archive_with_progress(
                &download_url,
                &zip_path,
                version.content_length,
                |bytes_done, bytes_total, speed_bps, eta_seconds| {
                    emit_install_progress(
                        &app,
                        InstallProgressEvent {
                            task_id: task_id.clone(),
                            mod_name: addon_name.clone(),
                            item_kind: "addon".to_string(),
                            phase: "downloading".to_string(),
                            current_item: 1,
                            total_items: 1,
                            bytes_done,
                            bytes_total,
                            files_done: 0,
                            files_total: 0,
                            speed_bps,
                            eta_seconds,
                            message: None,
                        },
                    );
                },
            )
            .await?;
        let meta = InstallMetaInput {
            item_kind: "addon".to_string(),
            forge_id: Some(detail.summary.id),
            guid: None,
            name: detail.summary.name.clone(),
            slug: Some(detail.summary.slug.clone()),
            author: Some(detail.summary.owner_name.clone()),
            version: version.version.clone(),
            version_id: Some(version.id),
            summary: detail.summary.teaser.clone(),
            thumbnail_url: detail.summary.thumbnail.clone(),
            detail_url: detail.summary.detail_url.clone(),
            spt_constraint: version.mod_version_constraint.clone(),
            fika_compat: None,
            source: "forge".to_string(),
            dependencies: detail
                .summary
                .mod_id
                .map(|mid| {
                    vec![ModDependencyRecord {
                        forge_id: Some(mid),
                        guid: None,
                        name: detail
                            .summary
                            .parent_mod_name
                            .clone()
                            .unwrap_or_else(|| format!("Mod #{mid}")),
                    }]
                })
                .unwrap_or_default(),
        };
        let existing = state.db.find_item_by_forge_id("addon", addon_id)?;
        run_install_with_progress(
            &app,
            &state.db,
            &root,
            &zip_path,
            meta,
            overwrite_conflicts,
            settings.keep_archive_backups,
            existing,
            &task_id,
            &addon_name,
            "addon",
            1,
            1,
        )
        .await
    }
    .await;

    let _ = std::fs::remove_dir_all(&dl_dir);
    match &res {
        Ok(_) => emit_install_progress(
            &app,
            InstallProgressEvent {
                task_id,
                mod_name: addon_name,
                item_kind: "addon".to_string(),
                phase: "done".to_string(),
                current_item: 1,
                total_items: 1,
                bytes_done: 0,
                bytes_total: None,
                files_done: 0,
                files_total: 0,
                speed_bps: 0.0,
                eta_seconds: Some(0.0),
                message: None,
            },
        ),
        Err(err) => emit_install_progress(
            &app,
            InstallProgressEvent {
                task_id,
                mod_name: addon_name,
                item_kind: "addon".to_string(),
                phase: "error".to_string(),
                current_item: 1,
                total_items: 1,
                bytes_done: 0,
                bytes_total: None,
                files_done: 0,
                files_total: 0,
                speed_bps: 0.0,
                eta_seconds: None,
                message: Some(err.to_string()),
            },
        ),
    }
    res
}

#[tauri::command]
pub async fn get_forge_addon_file_tree(
    state: State<'_, AppState>,
    addon_id: i64,
    version_id: i64,
) -> AppResult<Option<crate::models::ForgeFileTree>> {
    state
        .forge
        .get_addon_file_tree(&state.db, addon_id, version_id)
        .await
}

#[tauri::command]
pub fn list_log_sources(state: State<'_, AppState>) -> AppResult<Vec<LogSourceInfo>> {
    let root = require_spt_root(&state.db)?;
    Ok(scan_log_sources(&root))
}

#[tauri::command]
pub fn read_log_source(
    state: State<'_, AppState>,
    source_id: String,
    max_lines: Option<usize>,
) -> AppResult<LogContentResponse> {
    let root = require_spt_root(&state.db)?;
    read_log_tail(&root, &source_id, max_lines.unwrap_or(600))
}

#[tauri::command]
pub fn clear_log_source(state: State<'_, AppState>, source_id: String) -> AppResult<()> {
    let root = require_spt_root(&state.db)?;
    clear_log_file(&root, &source_id)
}

#[tauri::command]
pub async fn check_app_update() -> AppResult<crate::updater::AppUpdateInfo> {
    crate::updater::check_for_app_update().await
}

#[tauri::command]
pub async fn download_and_install_app_update(
    app: AppHandle,
    installer_name: String,
    installer_url: String,
    checksum_url: String,
) -> AppResult<()> {
    let dl_dir = std::env::temp_dir().join("stash-mod-manager-update");
    let path = crate::updater::download_verified_installer(
        &installer_name,
        &installer_url,
        &checksum_url,
        &dl_dir,
    )
    .await?;
    crate::updater::spawn_installer(&path)?;
    // Close the manager shortly after launching NSIS so it can overwrite the running executable.
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(350));
        app.exit(0);
    });
    Ok(())
}

#[tauri::command]
pub async fn translate_texts(
    state: State<'_, AppState>,
    texts: Vec<String>,
    target_lang: String,
) -> AppResult<Vec<String>> {
    state
        .translator
        .translate_batch(&state.db, &texts, &target_lang)
        .await
}
