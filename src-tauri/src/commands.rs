use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tauri::{AppHandle, Manager, State};

use crate::archive::inspect_zip;
use crate::db::{now_unix, Database};
use crate::error::{AppError, AppResult};
use crate::forge::ForgeClient;
use crate::installer::{
    backups_dir, detect_conflicts, dir_size, install_from_zip, manager_dir, staging_dir,
    toggle_mod, uninstall_mod,
};
use crate::models::{
    AppSettings, CacheStats, ConflictEntry, ForgeCategory, ForgeDependencyItem, ForgeInstallPlan,
    ForgeModDetail, ForgeSearchParams, ForgeSearchResponse, ForgeSptVersion, InstallMetaInput,
    InstallResult, InstalledMod, LocalMatchResult, ModDependencyRecord, RunningProcesses,
    SptInspection, ToggleResult, UninstallResult, UpdatesResponse,
};
use crate::spt::{
    check_running_processes, detect_spt_roots, inspect_spt_root, launch_spt_launcher,
    launch_spt_server,
};

pub struct AppState {
    pub db: Arc<Database>,
    pub forge: ForgeClient,
    pub img_cache_dir: PathBuf,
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
    state.db.list_mods()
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
    state.forge.search_mods(&state.db, &params).await
}

#[tauri::command]
pub async fn get_forge_mod_detail(
    state: State<'_, AppState>,
    mod_id: i64,
    force_refresh: Option<bool>,
) -> AppResult<ForgeModDetail> {
    state
        .forge
        .get_mod_detail(&state.db, mod_id, force_refresh.unwrap_or(false))
        .await
}

#[tauri::command]
pub async fn get_forge_install_plan(
    state: State<'_, AppState>,
    mod_id: i64,
    version_id: Option<i64>,
) -> AppResult<ForgeInstallPlan> {
    let root = require_spt_root(&state.db)?;
    let detail = state.forge.get_mod_detail(&state.db, mod_id, false).await?;
    let version = match version_id {
        Some(vid) => detail
            .versions
            .iter()
            .find(|v| v.id == vid)
            .cloned()
            .or_else(|| detail.versions.first().cloned()),
        None => detail.versions.first().cloned(),
    }
    .ok_or_else(|| AppError::coded("NO_VERSION", "No downloadable version was found for this mod."))?;

    let spt_version = resolve_effective_spt_version(&state.db, Some(&root)).unwrap_or_default();
    let dependencies = if !spt_version.is_empty() {
        let ident = detail
            .summary
            .guid
            .clone()
            .unwrap_or_else(|| detail.summary.id.to_string());
        state
            .forge
            .resolve_dependencies(&state.db, &ident, &version.version, &spt_version)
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

    Ok(ForgeInstallPlan {
        mod_detail: detail.summary,
        version,
        dependencies,
        file_tree,
        conflicts,
        running: check_running_processes(),
        existing_mod_id,
    })
}

#[tauri::command]
pub async fn install_forge_mod(
    state: State<'_, AppState>,
    mod_id: i64,
    version_id: Option<i64>,
    install_dependencies: bool,
    overwrite_conflicts: bool,
) -> AppResult<Vec<InstallResult>> {
    let settings = state.db.load_settings()?;
    let root = require_spt_root(&state.db)?;
    let spt_version = resolve_effective_spt_version(&state.db, Some(&root)).unwrap_or_default();

    let detail = state.forge.get_mod_detail(&state.db, mod_id, false).await?;
    let version = match version_id {
        Some(vid) => detail
            .versions
            .iter()
            .find(|v| v.id == vid)
            .cloned()
            .or_else(|| detail.versions.first().cloned()),
        None => detail.versions.first().cloned(),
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

    let mut results = Vec::new();
    let dl_dir = staging_dir(&root, &format!("downloads-{}", now_unix()));
    std::fs::create_dir_all(&dl_dir)?;

    let install_op = async {
        if install_dependencies && !raw_deps.is_empty() {
            let mut ordered = Vec::new();
            let mut seen = HashSet::new();
            flatten_deps(&raw_deps, &mut ordered, &mut seen);

            for dep in ordered {
                let Some(dep_ver) = dep.latest_compatible_version else {
                    continue;
                };
                let Some(dep_url) = dep_ver.link else {
                    continue;
                };
                let zip_path = dl_dir.join(format!("dep-{}-{}.zip", dep.id, dep_ver.id));
                state.forge.download_archive(&dep_url, &zip_path).await?;
                let dep_detail = state.forge.get_mod_detail(&state.db, dep.id, false).await.ok();
                let dep_meta = InstallMetaInput {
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
                let res = install_from_zip(
                    &state.db,
                    &root,
                    &zip_path,
                    &dep_meta,
                    overwrite_conflicts,
                    settings.keep_archive_backups,
                    existing.as_deref(),
                )?;
                results.push(res);
            }
        }

        let download_url = version
            .builds
            .iter()
            .find_map(|b| b.link.clone())
            .or_else(|| version.link.clone())
            .ok_or_else(|| AppError::coded("NO_DOWNLOAD_URL", "Version has no download link."))?;

        let zip_path = dl_dir.join(format!("mod-{}-{}.zip", mod_id, version.id));
        state.forge.download_archive(&download_url, &zip_path).await?;

        let dep_records: Vec<ModDependencyRecord> = raw_deps
            .iter()
            .map(|d| ModDependencyRecord {
                forge_id: Some(d.id),
                guid: d.guid.clone(),
                name: d.name.clone(),
            })
            .collect();

        let meta = InstallMetaInput {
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
        let res = install_from_zip(
            &state.db,
            &root,
            &zip_path,
            &meta,
            overwrite_conflicts,
            settings.keep_archive_backups,
            existing.as_deref(),
        )?;
        results.push(res);
        Ok::<(), AppError>(())
    }
    .await;

    let _ = std::fs::remove_dir_all(&dl_dir);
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
        .match_local_archive(&state.db, &archive.file_name, &rel_paths, spt_version.as_deref())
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

    Ok(LocalMatchResult {
        archive,
        matched_mod,
        matched_version,
        match_confidence,
        dependencies,
        conflicts,
        running: check_running_processes(),
        existing_mod_id,
    })
}

#[tauri::command]
pub async fn install_local_archive(
    state: State<'_, AppState>,
    zip_path: String,
    meta: InstallMetaInput,
    dependencies_to_install: Vec<ForgeDependencyItem>,
    overwrite_conflicts: bool,
) -> AppResult<Vec<InstallResult>> {
    let settings = state.db.load_settings()?;
    let root = require_spt_root(&state.db)?;
    let mut results = Vec::new();

    let dl_dir = staging_dir(&root, &format!("local-deps-{}", now_unix()));
    let op = async {
        if !dependencies_to_install.is_empty() {
            std::fs::create_dir_all(&dl_dir)?;
            let mut ordered = Vec::new();
            let mut seen = HashSet::new();
            flatten_deps(&dependencies_to_install, &mut ordered, &mut seen);
            for dep in ordered {
                let Some(dep_ver) = dep.latest_compatible_version else {
                    continue;
                };
                let Some(dep_url) = dep_ver.link else {
                    continue;
                };
                let dep_zip = dl_dir.join(format!("dep-{}-{}.zip", dep.id, dep_ver.id));
                state.forge.download_archive(&dep_url, &dep_zip).await?;
                let dep_detail = state.forge.get_mod_detail(&state.db, dep.id, false).await.ok();
                let dep_meta = InstallMetaInput {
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
                let res = install_from_zip(
                    &state.db,
                    &root,
                    &dep_zip,
                    &dep_meta,
                    overwrite_conflicts,
                    settings.keep_archive_backups,
                    existing.as_deref(),
                )?;
                results.push(res);
            }
        }

        let existing = match meta.forge_id {
            Some(fid) => state.db.find_mod_by_forge_id(fid)?,
            None => None,
        };
        let res = install_from_zip(
            &state.db,
            &root,
            Path::new(&zip_path),
            &meta,
            overwrite_conflicts,
            settings.keep_archive_backups,
            existing.as_deref(),
        )?;
        results.push(res);
        Ok::<(), AppError>(())
    }
    .await;

    let _ = std::fs::remove_dir_all(&dl_dir);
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
