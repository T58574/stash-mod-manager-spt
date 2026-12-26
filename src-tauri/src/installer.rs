use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use crate::archive::{
    classify_path, extract_to_staging_with_progress, is_protected_spt_core_file, sha256_file,
};
use crate::db::{now_iso_utc, now_unix, Database};
use crate::error::{AppError, AppResult};
use crate::models::{
    AdoptExistingResult, DiskModCandidate, InstallConflict, InstallMetaInput, InstallResult,
    InstalledMod, ModFileRecord, ToggleResult, UninstallResult,
};
use crate::spt::ensure_not_running;

const META_DIR: &str = ".modmanager";

pub fn manager_dir(spt_root: &Path) -> PathBuf {
    spt_root.join(META_DIR)
}

pub fn disabled_mod_dir(spt_root: &Path, mod_id: &str) -> PathBuf {
    manager_dir(spt_root).join("disabled").join(mod_id)
}

pub fn staging_dir(spt_root: &Path, tag: &str) -> PathBuf {
    manager_dir(spt_root).join("staging").join(tag)
}

pub fn backups_dir(spt_root: &Path) -> PathBuf {
    manager_dir(spt_root).join("backups")
}

struct ScannedCandidate {
    info: DiskModCandidate,
    rel_paths: Vec<String>,
}

fn collect_untracked_files_recursive(
    spt_root: &Path,
    dir: &Path,
    tracked_lower: &std::collections::HashSet<String>,
    depth: u8,
    out: &mut Vec<(String, u64)>,
) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let path = entry.path();
        if ft.is_dir() {
            collect_untracked_files_recursive(spt_root, &path, tracked_lower, depth - 1, out);
            continue;
        }
        if !ft.is_file() {
            continue;
        }
        let Ok(rel) = path.strip_prefix(spt_root) else {
            continue;
        };
        let rel_norm = rel.to_string_lossy().replace('\\', "/");
        let lower = rel_norm.to_ascii_lowercase();
        if lower.ends_with("/.ds_store")
            || lower.ends_with("/thumbs.db")
            || lower == ".ds_store"
            || lower == "thumbs.db"
            || is_protected_spt_core_file(&rel_norm)
            || tracked_lower.contains(&lower)
        {
            continue;
        }
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        out.push((rel_norm, size));
    }
}

fn scan_untracked_internal(
    db: &Database,
    spt_root: &Path,
) -> AppResult<Vec<ScannedCandidate>> {
    let tracked_lower: std::collections::HashSet<String> = db
        .file_owners_map(None)?
        .into_keys()
        .map(|k| k.replace('\\', "/").to_ascii_lowercase())
        .collect();

    let roots: [(&str, &str); 3] = [
        ("BepInEx/patchers", "patcher"),
        ("BepInEx/plugins", "plugin"),
        ("SPT_Runtime/user/mods", "server"),
    ];

    let mut out = Vec::new();
    for (root_rel, layer) in roots {
        let root_dir = spt_root.join(root_rel);
        if !root_dir.is_dir() {
            continue;
        }
        let Ok(entries) = fs::read_dir(&root_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let name_lower = name.to_ascii_lowercase();
            if name_lower == ".ds_store" || name_lower == "thumbs.db" {
                continue;
            }
            let path = entry.path();
            let rel_root = format!("{root_rel}/{name}");

            if ft.is_dir() {
                let mut files = Vec::new();
                collect_untracked_files_recursive(spt_root, &path, &tracked_lower, 16, &mut files);
                if files.is_empty() {
                    continue;
                }
                files.sort_by(|a, b| a.0.cmp(&b.0));
                let total_bytes = files.iter().map(|(_, s)| *s).sum();
                let rel_paths: Vec<String> = files.iter().map(|(p, _)| p.clone()).collect();
                let sample_files: Vec<String> = rel_paths.iter().take(5).cloned().collect();
                out.push(ScannedCandidate {
                    info: DiskModCandidate {
                        key: format!("dir:{rel_root}"),
                        name,
                        rel_root,
                        layers: vec![layer.to_string()],
                        file_count: rel_paths.len(),
                        total_bytes,
                        sample_files,
                    },
                    rel_paths,
                });
            } else if ft.is_file() {
                let lower = rel_root.to_ascii_lowercase();
                if !name_lower.ends_with(".dll")
                    || is_protected_spt_core_file(&rel_root)
                    || tracked_lower.contains(&lower)
                {
                    continue;
                }
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                let stem = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| name.clone());
                out.push(ScannedCandidate {
                    info: DiskModCandidate {
                        key: format!("file:{rel_root}"),
                        name: stem,
                        rel_root: rel_root.clone(),
                        layers: vec![layer.to_string()],
                        file_count: 1,
                        total_bytes: size,
                        sample_files: vec![rel_root.clone()],
                    },
                    rel_paths: vec![rel_root],
                });
            }
        }
    }

    out.sort_by(|a, b| {
        a.info
            .name
            .to_ascii_lowercase()
            .cmp(&b.info.name.to_ascii_lowercase())
            .then_with(|| a.info.rel_root.cmp(&b.info.rel_root))
    });
    Ok(out)
}

pub fn scan_untracked_mods(db: &Database, spt_root: &Path) -> AppResult<Vec<DiskModCandidate>> {
    Ok(scan_untracked_internal(db, spt_root)?
        .into_iter()
        .map(|c| c.info)
        .collect())
}

pub fn adopt_untracked_mods(
    db: &Database,
    spt_root: &Path,
    keys: &[String],
) -> AppResult<AdoptExistingResult> {
    let available: HashMap<String, ScannedCandidate> = scan_untracked_internal(db, spt_root)?
        .into_iter()
        .map(|c| (c.info.key.clone(), c))
        .collect();

    let mut adopted = Vec::new();
    let mut skipped = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for key in keys {
        if !seen.insert(key.clone()) {
            continue;
        }
        let Some(cand) = available.get(key) else {
            skipped.push(key.clone());
            continue;
        };

        let layer_tag = cand
            .info
            .layers
            .first()
            .map(String::as_str)
            .unwrap_or("mod");
        let slug = sanitize_slug(&cand.info.name);
        let base_slug = if slug.is_empty() {
            "mod".to_string()
        } else {
            slug.clone()
        };
        let base_id = format!("local-{base_slug}-{layer_tag}");
        let mut mod_id = base_id.clone();
        let mut suffix = 2usize;
        while db.get_mod(&mod_id)?.is_some() {
            mod_id = format!("{base_id}-{suffix}");
            suffix += 1;
        }

        let mut records = Vec::with_capacity(cand.rel_paths.len());
        let mut layers_set = BTreeSet::new();
        for rel in &cand.rel_paths {
            let full = spt_root.join(rel);
            if !full.is_file() {
                continue;
            }
            let sha256 = sha256_file(&full)?;
            let size = fs::metadata(&full).map(|m| m.len()).unwrap_or(0);
            let (layer, is_config) = classify_path(rel);
            if layer != "config" && layer != "other" {
                layers_set.insert(layer.to_string());
            }
            records.push(ModFileRecord {
                rel_path: rel.clone(),
                sha256,
                size,
                layer: layer.to_string(),
                is_config,
            });
        }
        if records.is_empty() {
            skipped.push(key.clone());
            continue;
        }

        let layers: Vec<String> = if layers_set.is_empty() {
            cand.info.layers.clone()
        } else {
            layers_set.into_iter().collect()
        };
        let now = now_iso_utc();
        let record = InstalledMod {
            id: mod_id.clone(),
            item_kind: "mod".to_string(),
            forge_id: None,
            guid: None,
            name: cand.info.name.clone(),
            slug: if slug.is_empty() { None } else { Some(slug) },
            author: None,
            version: "unknown".to_string(),
            version_id: None,
            summary: None,
            thumbnail_url: None,
            detail_url: None,
            spt_constraint: None,
            fika_compat: None,
            layers,
            file_count: records.len(),
            enabled: true,
            source: "local".to_string(),
            installed_at: now.clone(),
            updated_at: now,
            dependencies: Vec::new(),
            conflicts: Vec::new(),
            spt_compat: "unknown".to_string(),
        };

        db.upsert_mod_with_files(&record, &records, &[])?;
        if let Some(saved) = db.get_mod(&mod_id)? {
            adopted.push(saved);
        }
    }

    Ok(AdoptExistingResult { adopted, skipped })
}

pub fn detect_conflicts(
    db: &Database,
    spt_root: &Path,
    rel_paths: &[String],
    exclude_mod_id: Option<&str>,
) -> AppResult<Vec<InstallConflict>> {
    let other_owners = db.file_owners_map(exclude_mod_id)?;
    let self_owned: std::collections::HashSet<String> = match exclude_mod_id {
        Some(id) => db
            .get_mod_files(id)?
            .into_iter()
            .map(|f| f.rel_path.to_ascii_lowercase())
            .collect(),
        None => std::collections::HashSet::new(),
    };
    let mut conflicts = Vec::new();
    for rel in rel_paths {
        let lower = rel.to_ascii_lowercase();
        if let Some((owner_id, owner_name, _)) = other_owners.get(&lower) {
            conflicts.push(InstallConflict {
                rel_path: rel.clone(),
                owner_mod_id: Some(owner_id.clone()),
                owner_mod_name: Some(owner_name.clone()),
                untracked_existing: false,
            });
        } else if !self_owned.contains(&lower) && spt_root.join(rel).is_file() {
            conflicts.push(InstallConflict {
                rel_path: rel.clone(),
                owner_mod_id: None,
                owner_mod_name: None,
                untracked_existing: true,
            });
        }
    }
    Ok(conflicts)
}

pub fn make_mod_id(meta: &InstallMetaInput) -> String {
    let prefix = if meta.item_kind == "addon" {
        "addon"
    } else {
        "forge"
    };
    if let Some(fid) = meta.forge_id {
        return format!("{prefix}-{fid}");
    }
    if let Some(guid) = meta.guid.as_deref().filter(|g| !g.trim().is_empty()) {
        return format!("guid-{}", sanitize_slug(guid));
    }
    format!("local-{}", sanitize_slug(&meta.name))
}

fn sanitize_slug(input: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

#[allow(clippy::too_many_arguments)]
pub fn install_from_zip_with_progress(
    db: &Database,
    spt_root: &Path,
    zip_path: &Path,
    meta: &InstallMetaInput,
    overwrite_conflicts: bool,
    keep_backup: bool,
    existing_mod_id: Option<&str>,
    on_progress: &mut (dyn FnMut(&str, u64, u64, usize, usize) + Send),
) -> AppResult<InstallResult> {
    install_from_zip_inner(
        db,
        spt_root,
        zip_path,
        meta,
        overwrite_conflicts,
        keep_backup,
        existing_mod_id,
        true,
        Some(on_progress),
    )
}

#[allow(clippy::too_many_arguments)]
fn install_from_zip_inner(
    db: &Database,
    spt_root: &Path,
    zip_path: &Path,
    meta: &InstallMetaInput,
    overwrite_conflicts: bool,
    keep_backup: bool,
    existing_mod_id: Option<&str>,
    check_processes: bool,
    mut on_progress: Option<&mut (dyn FnMut(&str, u64, u64, usize, usize) + Send)>,
) -> AppResult<InstallResult> {
    if check_processes {
        ensure_not_running()?;
    }

    let mod_id = match existing_mod_id {
        Some(id) => id.to_string(),
        None => {
            if let Some(fid) = meta.forge_id {
                db.find_item_by_forge_id(&meta.item_kind, fid)?
                    .unwrap_or_else(|| make_mod_id(meta))
            } else if let Some(guid) = meta.guid.as_deref() {
                db.find_mod_by_guid(guid)?
                    .unwrap_or_else(|| make_mod_id(meta))
            } else {
                make_mod_id(meta)
            }
        }
    };

    let existing_mod = db.get_mod(&mod_id)?;
    let old_files: HashMap<String, ModFileRecord> = if existing_mod.is_some() {
        db.get_mod_files(&mod_id)?
            .into_iter()
            .map(|f| (f.rel_path.to_ascii_lowercase(), f))
            .collect()
    } else {
        HashMap::new()
    };
    let was_enabled = existing_mod.as_ref().map(|m| m.enabled).unwrap_or(true);

    let tx_tag = format!("{mod_id}-{}", now_unix());
    let stage = staging_dir(spt_root, &tx_tag);
    let rollback_dir = stage.join("__rollback__");
    let (_, staged_files) = match on_progress.as_deref_mut() {
        Some(cb) => {
            let mut extract_cb = |done: u64, total: u64, f_done: usize, f_total: usize| {
                cb("extracting", done, total, f_done, f_total);
            };
            extract_to_staging_with_progress(zip_path, &stage, Some(&mut extract_cb))?
        }
        None => extract_to_staging_with_progress(zip_path, &stage, None)?,
    };

    if let Some(core_hit) = staged_files
        .iter()
        .find(|f| crate::archive::is_protected_spt_core_file(&f.rel_path))
    {
        let _ = fs::remove_dir_all(&stage);
        return Err(AppError::coded(
            "PROTECTED_CORE_FILE",
            format!("Refusing to overwrite protected SPT core file: {}", core_hit.rel_path),
        ));
    }

    let rel_paths: Vec<String> = staged_files.iter().map(|f| f.rel_path.clone()).collect();
    let conflicts = detect_conflicts(db, spt_root, &rel_paths, Some(&mod_id))?;
    if !overwrite_conflicts && !conflicts.is_empty() {
        let _ = fs::remove_dir_all(&stage);
        return Err(AppError::coded(
            "CONFLICT",
            format!("{} file(s) already exist or belong to another mod.", conflicts.len()),
        ));
    }

    let mut applied_moves: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    let mut final_records: Vec<ModFileRecord> = Vec::with_capacity(staged_files.len());
    let mut preserved_files = Vec::new();
    let mut layers_set = BTreeSet::new();

    let target_base = if was_enabled {
        spt_root.to_path_buf()
    } else {
        disabled_mod_dir(spt_root, &mod_id)
    };

    let total_stage_bytes: u64 = staged_files.iter().map(|f| f.size).sum();
    let total_stage_files = staged_files.len();
    let mut moved_bytes: u64 = 0;

    let mut install_res = (|| -> AppResult<()> {
        if let Some(cb) = on_progress.as_deref_mut() {
            cb("installing", 0, total_stage_bytes, 0, total_stage_files);
        }
        for (idx, sf) in staged_files.iter().enumerate() {
            if sf.layer != "config" && sf.layer != "other" {
                layers_set.insert(sf.layer.clone());
            }
            let dest = target_base.join(&sf.rel_path);
            let old_rec = old_files.get(&sf.rel_path.to_ascii_lowercase());

            // Preserve user-edited configs or files modified compared to previous manifest hash.
            if dest.is_file() {
                let current_hash = sha256_file(&dest).unwrap_or_default();
                let user_modified = match old_rec {
                    Some(prev) => current_hash != prev.sha256,
                    None => sf.is_config,
                };
                if existing_mod.is_some() && (sf.is_config || user_modified) {
                    preserved_files.push(sf.rel_path.clone());
                    final_records.push(ModFileRecord {
                        rel_path: sf.rel_path.clone(),
                        sha256: current_hash,
                        size: fs::metadata(&dest).map(|m| m.len()).unwrap_or(sf.size),
                        layer: sf.layer.clone(),
                        is_config: sf.is_config,
                    });
                    moved_bytes = moved_bytes.saturating_add(sf.size);
                    if let Some(cb) = on_progress.as_deref_mut() {
                        cb("installing", moved_bytes, total_stage_bytes, idx + 1, total_stage_files);
                    }
                    continue;
                }
            }

            let backup_path = if dest.exists() {
                let bp = rollback_dir.join(&sf.rel_path);
                move_file(&dest, &bp)?;
                Some(bp)
            } else {
                None
            };

            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            move_file(&sf.staged_path, &dest)?;
            applied_moves.push((dest, backup_path));

            final_records.push(ModFileRecord {
                rel_path: sf.rel_path.clone(),
                sha256: sf.sha256.clone(),
                size: sf.size,
                layer: sf.layer.clone(),
                is_config: sf.is_config,
            });
            moved_bytes = moved_bytes.saturating_add(sf.size);
            if let Some(cb) = on_progress.as_deref_mut() {
                cb("installing", moved_bytes, total_stage_bytes, idx + 1, total_stage_files);
            }
        }

        // Remove obsolete unmodified files from the previous version when updating.
        let new_lower: std::collections::HashSet<String> = staged_files
            .iter()
            .map(|f| f.rel_path.to_ascii_lowercase())
            .collect();
        for (lower_path, old_rec) in &old_files {
            if !new_lower.contains(lower_path) {
                let old_path = target_base.join(&old_rec.rel_path);
                if old_path.is_file() {
                    let current_hash = sha256_file(&old_path).unwrap_or_default();
                    if old_rec.is_config || current_hash != old_rec.sha256 {
                        preserved_files.push(old_rec.rel_path.clone());
                        final_records.push(old_rec.clone());
                    } else {
                        let bp = rollback_dir.join(&old_rec.rel_path);
                        let _ = move_file(&old_path, &bp);
                        applied_moves.push((old_path.clone(), Some(bp)));
                        prune_empty_parents(&old_path, &target_base);
                    }
                }
            }
        }

        Ok(())
    })();

    if install_res.is_ok() {
        let layers = if layers_set.is_empty() {
            let mut fallback = BTreeSet::new();
            for sf in &staged_files {
                fallback.insert(sf.layer.clone());
            }
            fallback.into_iter().collect()
        } else {
            layers_set.into_iter().collect()
        };

        let now = now_iso_utc();
        let installed_at = existing_mod
            .as_ref()
            .map(|m| m.installed_at.clone())
            .unwrap_or_else(|| now.clone());

        let record = InstalledMod {
            id: mod_id.clone(),
            item_kind: meta.item_kind.clone(),
            forge_id: meta.forge_id,
            guid: meta.guid.clone(),
            name: meta.name.clone(),
            slug: meta.slug.clone(),
            author: meta.author.clone(),
            version: meta.version.clone(),
            version_id: meta.version_id,
            summary: meta.summary.clone(),
            thumbnail_url: meta.thumbnail_url.clone(),
            detail_url: meta.detail_url.clone(),
            spt_constraint: meta.spt_constraint.clone(),
            fika_compat: meta.fika_compat.clone(),
            layers,
            file_count: final_records.len(),
            enabled: was_enabled,
            source: meta.source.clone(),
            installed_at,
            updated_at: now,
            dependencies: meta.dependencies.clone(),
            conflicts: Vec::new(),
            spt_compat: "unknown".to_string(),
        };

        install_res = db.upsert_mod_with_files(&record, &final_records, &meta.dependencies);
    }

    if let Err(err) = install_res {
        // Roll back every file move we performed.
        for (dest, backup_opt) in applied_moves.into_iter().rev() {
            if let Some(bp) = backup_opt {
                if bp.exists() {
                    let _ = fs::remove_file(&dest);
                    let _ = move_file(&bp, &dest);
                }
            } else {
                let _ = fs::remove_file(&dest);
                prune_empty_parents(&dest, &target_base);
            }
        }
        let _ = fs::remove_dir_all(&stage);
        return Err(err);
    }

    if keep_backup {
        let bdir = backups_dir(spt_root);
        let _ = fs::create_dir_all(&bdir);
        let safe_ver = sanitize_slug(&meta.version);
        let ext = if crate::archive::is_sevenz_file(zip_path) {
            "7z"
        } else {
            "zip"
        };
        let backup_zip = bdir.join(format!("{mod_id}-{safe_ver}.{ext}"));
        let _ = fs::copy(zip_path, backup_zip);
    }

    let _ = fs::remove_dir_all(&stage);
    let mod_record = db
        .get_mod(&mod_id)?
        .ok_or_else(|| AppError::coded("DB_ERROR", "Installed mod could not be reloaded."))?;

    Ok(InstallResult {
        mod_record,
        installed_files: staged_files.len(),
        preserved_files,
    })
}

pub fn toggle_mod(
    db: &Database,
    spt_root: &Path,
    mod_id: &str,
    enable: bool,
) -> AppResult<ToggleResult> {
    toggle_mod_inner(db, spt_root, mod_id, enable, true)
}

fn toggle_mod_inner(
    db: &Database,
    spt_root: &Path,
    mod_id: &str,
    enable: bool,
    check_processes: bool,
) -> AppResult<ToggleResult> {
    if check_processes {
        ensure_not_running()?;
    }

    let m = db
        .get_mod(mod_id)?
        .ok_or_else(|| AppError::coded("NOT_FOUND", "Mod is not installed."))?;
    if m.enabled == enable {
        return Ok(ToggleResult {
            mod_id: mod_id.to_string(),
            enabled: enable,
            moved_files: 0,
            dependents: Vec::new(),
        });
    }

    let files = db.get_mod_files(mod_id)?;
    let disabled_root = disabled_mod_dir(spt_root, mod_id);
    let dependents = if !enable {
        db.enabled_dependents(mod_id)?
    } else {
        Vec::new()
    };

    if enable {
        // Ensure no other enabled mod currently owns any target path.
        let owners = db.file_owners_map(Some(mod_id))?;
        for f in &files {
            if f.is_config {
                continue;
            }
            if let Some((_, owner_name, true)) = owners.get(&f.rel_path.to_ascii_lowercase()) {
                return Err(AppError::coded(
                    "CONFLICT",
                    format!("Cannot enable: {} conflicts with {owner_name}.", f.rel_path),
                ));
            }
        }
    }

    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let res = (|| -> AppResult<()> {
        for f in &files {
            let live = spt_root.join(&f.rel_path);
            let stored = disabled_root.join(&f.rel_path);
            let (src, dst, prune_root) = if enable {
                (stored, live, disabled_root.as_path())
            } else {
                (live, stored, spt_root)
            };
            if src.is_file() {
                move_file(&src, &dst)?;
                moved.push((src.clone(), dst));
                prune_empty_parents(&src, prune_root);
            }
        }
        Ok(())
    })();

    if let Err(err) = res {
        for (src, dst) in moved.into_iter().rev() {
            let _ = move_file(&dst, &src);
        }
        return Err(err);
    }

    if enable {
        let _ = fs::remove_dir_all(&disabled_root);
    }

    db.set_mod_enabled(mod_id, enable)?;
    Ok(ToggleResult {
        mod_id: mod_id.to_string(),
        enabled: enable,
        moved_files: moved.len(),
        dependents,
    })
}

pub fn uninstall_mod(
    db: &Database,
    spt_root: &Path,
    mod_id: &str,
    remove_configs: bool,
) -> AppResult<UninstallResult> {
    uninstall_mod_inner(db, spt_root, mod_id, remove_configs, true)
}

fn uninstall_mod_inner(
    db: &Database,
    spt_root: &Path,
    mod_id: &str,
    remove_configs: bool,
    check_processes: bool,
) -> AppResult<UninstallResult> {
    if check_processes {
        ensure_not_running()?;
    }

    let m = db
        .get_mod(mod_id)?
        .ok_or_else(|| AppError::coded("NOT_FOUND", "Mod is not installed."))?;
    let files = db.get_mod_files(mod_id)?;
    let disabled_root = disabled_mod_dir(spt_root, mod_id);
    let base = if m.enabled {
        spt_root
    } else {
        disabled_root.as_path()
    };

    let mut removed_files = 0usize;
    let mut preserved_files = Vec::new();
    let other_owners = db.file_owners_map(Some(mod_id))?;

    for f in &files {
        let path = base.join(&f.rel_path);
        if !path.is_file() {
            continue;
        }
        // Never delete a path still claimed by another mod.
        if let Some((_, _, other_enabled)) = other_owners.get(&f.rel_path.to_ascii_lowercase()) {
            if *other_enabled == m.enabled {
                continue;
            }
        }
        if !remove_configs && f.is_config {
            preserved_files.push(f.rel_path.clone());
            continue;
        }
        if !remove_configs {
            let current_hash = sha256_file(&path).unwrap_or_default();
            if current_hash != f.sha256 {
                preserved_files.push(f.rel_path.clone());
                continue;
            }
        }
        fs::remove_file(&path)?;
        removed_files += 1;
        prune_empty_parents(&path, base);
    }

    if remove_configs {
        cleanup_orphaned_mod_dirs(base, &files, &other_owners, m.enabled);
    }

    if !m.enabled && preserved_files.is_empty() {
        let _ = fs::remove_dir_all(&disabled_root);
    }

    db.delete_mod(mod_id)?;
    Ok(UninstallResult {
        mod_id: mod_id.to_string(),
        removed_files,
        preserved_files,
    })
}

pub fn dir_size(path: &Path) -> u64 {
    let mut total = 0u64;
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            total = total.saturating_add(dir_size(&p));
        } else if let Ok(meta) = p.metadata() {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

fn move_file(src: &Path, dst: &Path) -> AppResult<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(_) => {
            fs::copy(src, dst)?;
            fs::remove_file(src)?;
            Ok(())
        }
    }
}

fn cleanup_orphaned_mod_dirs(
    base: &Path,
    removed_mod_files: &[crate::models::ModFileRecord],
    other_owners: &std::collections::HashMap<String, (String, String, bool)>,
    mod_enabled: bool,
) {
    const MOD_ROOTS: &[&str] = &["spt_runtime/user/mods/", "bepinex/plugins/"];
    let mut candidate_dirs: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();

    for f in removed_mod_files {
        let norm = f.rel_path.replace('\\', "/");
        let lower = norm.to_ascii_lowercase();
        for root in MOD_ROOTS {
            if let Some(rest) = lower.strip_prefix(root) {
                if let Some(slash) = rest.find('/') {
                    let top_lower = &rest[..slash];
                    if top_lower.is_empty() || top_lower == "spt" || top_lower == "sptushonka" {
                        continue;
                    }
                    let orig_top = &norm[root.len()..root.len() + slash];
                    let orig_prefix = &norm[..root.len()];
                    candidate_dirs.insert(format!("{orig_prefix}{orig_top}"));
                }
            }
        }
    }

    for rel_dir in candidate_dirs {
        let prefix_lower = format!("{}/", rel_dir.to_ascii_lowercase());
        let shared = other_owners
            .iter()
            .any(|(path, (_, _, other_enabled))| *other_enabled == mod_enabled && path.starts_with(&prefix_lower));
        if shared {
            continue;
        }

        let full_dir = base.join(&rel_dir);
        if !full_dir.is_dir() || dir_contains_dll(&full_dir) {
            continue;
        }

        let _ = fs::remove_dir_all(&full_dir);
    }
}

fn dir_contains_dll(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return true;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if dir_contains_dll(&p) {
                return true;
            }
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("dll"))
        {
            return true;
        }
    }
    false
}

fn prune_empty_parents(file_path: &Path, stop_root: &Path) {
    let protected: &[&str] = &[
        "bepinex",
        "bepinex/patchers",
        "bepinex/plugins",
        "bepinex/config",
        "spt_runtime",
        "spt_runtime/user",
        "spt_runtime/user/mods",
    ];

    let mut cur = file_path.parent();
    while let Some(dir) = cur {
        if dir == stop_root || !dir.starts_with(stop_root) {
            break;
        }
        if let Ok(rel) = dir.strip_prefix(stop_root) {
            let norm = rel.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
            if protected.contains(&norm.as_str()) {
                break;
            }
        }
        match fs::remove_dir(dir) {
            Ok(()) => cur = dir.parent(),
            Err(_) => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ModDependencyRecord;
    use std::io::Write;
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn build_zip(path: &Path, files: &[(&str, &[u8])]) {
        let f = fs::File::create(path).unwrap();
        let mut z = ZipWriter::new(f);
        for (name, data) in files {
            z.start_file(*name, SimpleFileOptions::default()).unwrap();
            z.write_all(data).unwrap();
        }
        z.finish().unwrap();
    }

    fn meta(forge_id: i64, name: &str, version: &str) -> InstallMetaInput {
        InstallMetaInput {
            item_kind: "mod".to_string(),
            forge_id: Some(forge_id),
            guid: Some(format!("com.test.{forge_id}")),
            name: name.to_string(),
            slug: Some(sanitize_slug(name)),
            author: Some("Tester".to_string()),
            version: version.to_string(),
            version_id: Some(forge_id * 10),
            summary: None,
            thumbnail_url: None,
            detail_url: None,
            spt_constraint: Some("4.1.x".to_string()),
            fika_compat: Some("compatible".to_string()),
            source: "forge".to_string(),
            dependencies: Vec::new(),
        }
    }

    #[test]
    fn toggle_preserves_sibling_mod_in_shared_folder() {
        let spt = tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();

        let z1 = spt.path().join("plates.zip");
        build_zip(
            &z1,
            &[
                ("BepInEx/plugins/Realism/plates.dll", b"plates"),
                ("SPT_Runtime/user/mods/plates-srv/srv.dll", b"srv"),
            ],
        );
        let z2 = spt.path().join("common.zip");
        build_zip(
            &z2,
            &[
                ("BepInEx/patchers/prepatch.dll", b"pre"),
                ("BepInEx/plugins/Realism/common.dll", b"common"),
            ],
        );

        let r1 = install_from_zip_inner(&db, spt.path(), &z1, &meta(3600, "Plates", "0.1.0"), false, false, None, false, None).unwrap();
        let _r2 = install_from_zip_inner(&db, spt.path(), &z2, &meta(3135, "CommonLib", "1.0.1"), false, false, None, false, None).unwrap();

        // Disable Plates: sibling common.dll inside BepInEx/plugins/Realism must remain untouched!
        let off = toggle_mod_inner(&db, spt.path(), &r1.mod_record.id, false, false).unwrap();
        assert!(!off.enabled);
        assert_eq!(off.moved_files, 2);
        assert!(!spt.path().join("BepInEx/plugins/Realism/plates.dll").exists());
        assert!(!spt.path().join("SPT_Runtime/user/mods/plates-srv/srv.dll").exists());
        assert!(spt.path().join("BepInEx/plugins/Realism/common.dll").exists());

        // Re-enable Plates.
        let on = toggle_mod_inner(&db, spt.path(), &r1.mod_record.id, true, false).unwrap();
        assert!(on.enabled);
        assert!(spt.path().join("BepInEx/plugins/Realism/plates.dll").exists());
        assert!(spt.path().join("SPT_Runtime/user/mods/plates-srv/srv.dll").exists());
    }

    #[test]
    fn update_preserves_user_modified_files() {
        let spt = tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();

        let z_v1 = spt.path().join("v1.zip");
        build_zip(
            &z_v1,
            &[
                ("BepInEx/plugins/MyMod/mod.dll", b"dll-v1"),
                ("SPT_Runtime/user/mods/mymod/settings.json", b"{\"hp\":100}"),
            ],
        );
        let r1 = install_from_zip_inner(&db, spt.path(), &z_v1, &meta(100, "MyMod", "1.0.0"), false, false, None, false, None).unwrap();

        // User edits settings.json.
        fs::write(spt.path().join("SPT_Runtime/user/mods/mymod/settings.json"), b"{\"hp\":250}").unwrap();

        let z_v2 = spt.path().join("v2.zip");
        build_zip(
            &z_v2,
            &[
                ("BepInEx/plugins/MyMod/mod.dll", b"dll-v2"),
                ("SPT_Runtime/user/mods/mymod/settings.json", b"{\"hp\":120}"),
            ],
        );
        let r2 = install_from_zip_inner(
            &db,
            spt.path(),
            &z_v2,
            &meta(100, "MyMod", "2.0.0"),
            false,
            false,
            Some(&r1.mod_record.id),
            false,
            None,
        )
        .unwrap();

        assert_eq!(fs::read(spt.path().join("BepInEx/plugins/MyMod/mod.dll")).unwrap(), b"dll-v2");
        assert_eq!(
            fs::read(spt.path().join("SPT_Runtime/user/mods/mymod/settings.json")).unwrap(),
            b"{\"hp\":250}"
        );
        assert!(r2.preserved_files.contains(&"SPT_Runtime/user/mods/mymod/settings.json".to_string()));
    }

    #[test]
    fn reports_dependents_when_disabling_dependency() {
        let spt = tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();

        let z_lib = spt.path().join("lib.zip");
        build_zip(&z_lib, &[("BepInEx/patchers/lib.dll", b"lib")]);
        let r_lib = install_from_zip_inner(&db, spt.path(), &z_lib, &meta(3135, "CommonLib", "1.0.1"), false, false, None, false, None).unwrap();

        let mut m = meta(3600, "Plates", "0.1.0");
        m.dependencies.push(ModDependencyRecord {
            forge_id: Some(3135),
            guid: Some("com.test.3135".to_string()),
            name: "CommonLib".to_string(),
        });
        let z_plates = spt.path().join("plates.zip");
        build_zip(&z_plates, &[("BepInEx/plugins/plates.dll", b"p")]);
        install_from_zip_inner(&db, spt.path(), &z_plates, &m, false, false, None, false, None).unwrap();

        let res = toggle_mod_inner(&db, spt.path(), &r_lib.mod_record.id, false, false).unwrap();
        assert_eq!(res.dependents, vec!["Plates".to_string()]);
    }

    #[test]
    fn scans_and_adopts_untracked_mods_safely() {
        let spt = tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();

        // Protected SPT 4.x and 5.x core files (must never be surfaced).
        fs::create_dir_all(spt.path().join("BepInEx/plugins/spt")).unwrap();
        fs::write(spt.path().join("BepInEx/plugins/spt/spt-core.dll"), b"core").unwrap();
        fs::create_dir_all(spt.path().join("BepInEx/plugins/sptushonka")).unwrap();
        fs::write(spt.path().join("BepInEx/plugins/sptushonka/sptushonka-core.dll"), b"core5").unwrap();
        fs::create_dir_all(spt.path().join("BepInEx/patchers")).unwrap();
        fs::write(spt.path().join("BepInEx/patchers/spt-prepatch.dll"), b"pre").unwrap();
        fs::write(spt.path().join("BepInEx/patchers/sptushonka-prepatch.dll"), b"pre5").unwrap();

        // Already-managed mod sharing a folder with an untracked sibling.
        let z_managed = spt.path().join("managed.zip");
        build_zip(
            &z_managed,
            &[("BepInEx/plugins/Shared/tracked.dll", b"tracked")],
        );
        install_from_zip_inner(
            &db,
            spt.path(),
            &z_managed,
            &meta(900, "Tracked", "1.0.0"),
            false,
            false,
            None,
            false,
            None,
        )
        .unwrap();
        fs::write(spt.path().join("BepInEx/plugins/Shared/extra.dll"), b"extra").unwrap();

        // Untracked loose DLL + same-named plugin & server mod folders.
        fs::write(spt.path().join("BepInEx/plugins/DrakiaXYZ-BigBrain.dll"), b"bb").unwrap();
        fs::write(spt.path().join("BepInEx/plugins/README.txt"), b"ignore").unwrap();
        fs::create_dir_all(spt.path().join("BepInEx/plugins/InfiniteEverything")).unwrap();
        fs::write(
            spt.path().join("BepInEx/plugins/InfiniteEverything/ie.dll"),
            b"ie-client",
        )
        .unwrap();
        fs::create_dir_all(spt.path().join("SPT_Runtime/user/mods/InfiniteEverything")).unwrap();
        fs::write(
            spt.path().join("SPT_Runtime/user/mods/InfiniteEverything/server.dll"),
            b"ie-server",
        )
        .unwrap();

        let found = scan_untracked_mods(&db, spt.path()).unwrap();
        let keys: Vec<&str> = found.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(
            keys,
            vec![
                "file:BepInEx/plugins/DrakiaXYZ-BigBrain.dll",
                "dir:BepInEx/plugins/InfiniteEverything",
                "dir:SPT_Runtime/user/mods/InfiniteEverything",
                "dir:BepInEx/plugins/Shared",
            ]
        );
        // Only the untracked sibling file is included for Shared.
        let shared = found.iter().find(|c| c.name == "Shared").unwrap();
        assert_eq!(shared.file_count, 1);
        assert_eq!(shared.sample_files, vec!["BepInEx/plugins/Shared/extra.dll"]);

        // Adopt valid candidates plus a forged key outside scan roots.
        let to_adopt = vec![
            "file:BepInEx/plugins/DrakiaXYZ-BigBrain.dll".to_string(),
            "dir:BepInEx/plugins/InfiniteEverything".to_string(),
            "dir:SPT_Runtime/user/mods/InfiniteEverything".to_string(),
            "file:EscapeFromTarkov.exe".to_string(),
        ];
        let res = adopt_untracked_mods(&db, spt.path(), &to_adopt).unwrap();
        assert_eq!(res.adopted.len(), 3);
        assert_eq!(res.skipped, vec!["file:EscapeFromTarkov.exe".to_string()]);
        // Files stay in place on disk.
        assert!(spt.path().join("BepInEx/plugins/DrakiaXYZ-BigBrain.dll").is_file());
        assert!(spt.path().join("SPT_Runtime/user/mods/InfiniteEverything/server.dll").is_file());

        // Re-scan no longer reports adopted mods.
        let remaining = scan_untracked_mods(&db, spt.path()).unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].name, "Shared");
    }

    #[test]
    fn uninstall_with_remove_configs_cleans_untracked_runtime_files_without_dll() {
        let spt = tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();

        let z = spt.path().join("sain.zip");
        build_zip(
            &z,
            &[
                ("SPT_Runtime/user/mods/FakeMod/FakeMod.dll", b"dll"),
                ("SPT_Runtime/user/mods/FakeMod/config.json", b"{}"),
            ],
        );
        let r = install_from_zip_inner(
            &db,
            spt.path(),
            &z,
            &meta(791, "FakeMod", "1.0.0"),
            false,
            false,
            None,
            false,
            None,
        )
        .unwrap();

        // Simulate runtime-created files not present in the original archive.
        let runtime_file = spt.path().join("SPT_Runtime/user/mods/FakeMod/Presets/MyPreset.json");
        fs::create_dir_all(runtime_file.parent().unwrap()).unwrap();
        fs::write(&runtime_file, b"{\"custom\":true}").unwrap();

        uninstall_mod_inner(&db, spt.path(), &r.mod_record.id, true, false).unwrap();
        assert!(!spt.path().join("SPT_Runtime/user/mods/FakeMod").exists());
    }

    #[test]
    fn uninstall_with_remove_configs_preserves_dir_with_untracked_dll() {
        let spt = tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();

        let z = spt.path().join("shared.zip");
        build_zip(&z, &[("BepInEx/plugins/SharedDir/a.dll", b"a")]);
        let r = install_from_zip_inner(
            &db,
            spt.path(),
            &z,
            &meta(792, "ModA", "1.0.0"),
            false,
            false,
            None,
            false,
            None,
        )
        .unwrap();

        // Sibling untracked DLL in same folder must survive.
        let other_dll = spt.path().join("BepInEx/plugins/SharedDir/b.dll");
        fs::write(&other_dll, b"b").unwrap();

        uninstall_mod_inner(&db, spt.path(), &r.mod_record.id, true, false).unwrap();
        assert!(other_dll.is_file());
    }
}
