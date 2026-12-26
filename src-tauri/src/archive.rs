use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use sevenz_rust2::{ArchiveReader, Password};
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use crate::error::{AppError, AppResult};
use crate::models::{ArchiveFileEntry, ArchiveInspection};

const MAX_ENTRIES: usize = 100_000;

#[derive(Debug, Clone)]
pub struct StagedFile {
    pub rel_path: String,
    pub staged_path: PathBuf,
    pub sha256: String,
    pub size: u64,
    pub layer: String,
    pub is_config: bool,
}

const RESERVED_WINDOWS_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

pub fn sanitize_entry_path(raw: &str) -> AppResult<Option<String>> {
    if raw.contains('\0') {
        return Err(AppError::coded("ZIP_SLIP", "Archive contains a null byte in a path."));
    }
    let normalized = raw.replace('\\', "/");
    if normalized.starts_with('/') {
        return Err(AppError::coded("ZIP_SLIP", format!("Archive contains an absolute path: {raw}")));
    }
    if normalized.contains(':') {
        return Err(AppError::coded("ZIP_SLIP", format!("Archive contains a drive letter or stream path: {raw}")));
    }

    let mut clean_parts = Vec::new();
    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err(AppError::coded("ZIP_SLIP", format!("Archive contains path traversal: {raw}")));
        }
        let stem = part.split('.').next().unwrap_or(part).to_ascii_uppercase();
        if RESERVED_WINDOWS_NAMES.contains(&stem.as_str()) {
            return Err(AppError::coded("ZIP_SLIP", format!("Archive contains a reserved Windows filename: {raw}")));
        }
        clean_parts.push(part);
    }

    if clean_parts.is_empty() {
        return Ok(None);
    }
    Ok(Some(clean_parts.join("/")))
}

fn is_ignored_metadata(clean: &str) -> bool {
    let lower = clean.to_ascii_lowercase();
    lower.starts_with("__macosx/")
        || lower == "__macosx"
        || lower.ends_with("/.ds_store")
        || lower == ".ds_store"
        || lower.ends_with("/thumbs.db")
        || lower == "thumbs.db"
}

fn is_canonical_root(segment: &str) -> Option<&'static str> {
    let lower = segment.to_ascii_lowercase();
    match lower.as_str() {
        "bepinex" => Some("BepInEx"),
        "spt_runtime" => Some("SPT_Runtime"),
        _ => None,
    }
}

fn is_top_level_doc_file(parts: &[&str]) -> bool {
    if parts.len() != 1 {
        return false;
    }
    let lower = parts[0].to_ascii_lowercase();
    lower.ends_with(".txt")
        || lower.ends_with(".md")
        || lower.starts_with("readme")
        || lower.starts_with("license")
        || lower.starts_with("changelog")
}

/// Companion executables placed at the SPT root alongside `BepInEx/` or `SPT_Runtime/`
/// (for example SVM's `Greed.exe`). Protected core files are intentionally kept so the
/// installer rejects them with `PROTECTED_CORE_FILE` instead of silently ignoring them.
fn is_root_companion_file(parts: &[&str]) -> bool {
    if parts.len() != 1 {
        return false;
    }
    let lower = parts[0].to_ascii_lowercase();
    lower.ends_with(".exe") || lower.ends_with(".exe.config")
}

/// Normalize archive entries to SPT 4.x / 5.x relative paths (`BepInEx/...` or `SPT_Runtime/...`).
/// Returns `(normalized_entries, wrapper_stripped)`.
fn normalize_entries(raw_entries: &[(String, u64)]) -> AppResult<(Vec<ArchiveFileEntry>, Option<String>)> {
    let filtered: Vec<&(String, u64)> = raw_entries
        .iter()
        .filter(|(p, _)| !is_ignored_metadata(p))
        .collect();

    if filtered.is_empty() {
        return Err(AppError::coded("ARCHIVE_EMPTY", "Archive contains no installable files."));
    }

    let mut strip_prefix: Vec<String> = Vec::new();
    let mut found_spt4 = false;

    for depth in 0..=3 {
        let mut has_canonical = false;
        let mut has_legacy_3x = false;
        let mut wrapper_candidates: BTreeSet<String> = BTreeSet::new();

        for (p, _) in &filtered {
            let parts: Vec<&str> = p.split('/').collect();
            if parts.len() <= depth {
                continue;
            }
            let slice = &parts[depth..];
            if is_canonical_root(slice[0]).is_some() && slice.len() > 1 {
                has_canonical = true;
            } else if slice.len() >= 2
                && slice[0].eq_ignore_ascii_case("user")
                && slice[1].eq_ignore_ascii_case("mods")
            {
                has_legacy_3x = true;
            } else if slice.len() >= 2 {
                wrapper_candidates.insert(slice[0].to_string());
            } else if !is_top_level_doc_file(slice) {
                wrapper_candidates.insert(slice[0].to_string());
            }
        }

        if has_canonical {
            found_spt4 = true;
            break;
        }
        if has_legacy_3x {
            return Err(AppError::coded(
                "LEGACY_SPT3",
                "This archive uses the legacy SPT 3.x layout (user/mods without SPT_Runtime).",
            ));
        }

        if wrapper_candidates.len() == 1 {
            let next = wrapper_candidates.into_iter().next().unwrap();
            strip_prefix.push(next);
        } else {
            break;
        }
    }

    if !found_spt4 {
        return Err(AppError::coded(
            "UNSUPPORTED_LAYOUT",
            "Could not find BepInEx/ or SPT_Runtime/ folders in this archive.",
        ));
    }

    let wrapper_stripped = if strip_prefix.is_empty() {
        None
    } else {
        Some(strip_prefix.join("/"))
    };

    let mut out = Vec::new();
    for (raw_path, size) in filtered {
        let parts: Vec<&str> = raw_path.split('/').collect();
        if parts.len() <= strip_prefix.len() {
            continue;
        }
        let matches_prefix = strip_prefix
            .iter()
            .zip(parts.iter())
            .all(|(p, seg)| seg.eq_ignore_ascii_case(p));
        if !matches_prefix {
            continue;
        }
        let rest = &parts[strip_prefix.len()..];
        let rel_path = if let Some(canon_root) = is_canonical_root(rest[0]) {
            if rest.len() < 2 {
                continue;
            }
            let mut normalized_parts = Vec::with_capacity(rest.len());
            normalized_parts.push(canon_root);
            normalized_parts.extend_from_slice(&rest[1..]);
            normalized_parts.join("/")
        } else if is_root_companion_file(rest) {
            rest[0].to_string()
        } else {
            continue;
        };
        let (layer, is_config) = classify_path(&rel_path);

        out.push(ArchiveFileEntry {
            raw_path: raw_path.clone(),
            rel_path,
            size: *size,
            layer: layer.to_string(),
            is_config,
        });
    }

    if out.is_empty() {
        return Err(AppError::coded(
            "ARCHIVE_EMPTY",
            "No BepInEx/ or SPT_Runtime/ files were found in this archive.",
        ));
    }

    out.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    Ok((out, wrapper_stripped))
}

pub fn is_protected_spt_core_file(rel_path: &str) -> bool {
    let lower = rel_path.replace('\\', "/").to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "escapefromtarkov.exe"
            | "escapefromtarkov_be.exe"
            | "unityplayer.dll"
            | "unitycrashhandler64.exe"
            | "gameassembly.dll"
            | "baselib.dll"
            | "version.dll"
            | "dstorage.dll"
            | "dstoragecore.dll"
            | "winhttp.dll"
            | "doorstop_config.ini"
            | ".doorstop_version"
            | "uninstall.exe"
            | "spt_runtime/spt.server.exe"
            | "spt_runtime/spt.launcher.exe"
            | "spt_runtime/spt.server.dll"
            | "bepinex/patchers/spt-prepatch.dll"
            | "bepinex/patchers/sptushonka-prepatch.dll"
    ) || lower.starts_with("bepinex/core/")
        || lower.starts_with("bepinex/plugins/spt/")
        || lower.starts_with("bepinex/plugins/sptushonka/")
        || lower.starts_with("bepinex/interop/")
        || lower.starts_with("bepinex/unity-libs/")
        || lower.starts_with("dotnet/")
        || (lower.starts_with("spt_runtime/sptarkov.") && lower.ends_with(".dll"))
}

pub fn classify_path(rel_path: &str) -> (&'static str, bool) {
    let lower = rel_path.to_ascii_lowercase();
    let is_config = lower.starts_with("bepinex/config/")
        || lower.contains("/user_templates/")
        || lower.ends_with(".user.json");

    let layer = if lower.starts_with("bepinex/patchers/") {
        "patcher"
    } else if lower.starts_with("bepinex/plugins/") {
        "plugin"
    } else if lower.starts_with("bepinex/config/") {
        "config"
    } else if lower.starts_with("spt_runtime/user/mods/") {
        "server"
    } else {
        "other"
    };
    (layer, is_config)
}

pub fn collect_layers(files: &[ArchiveFileEntry]) -> Vec<String> {
    let mut set = BTreeSet::new();
    for f in files {
        if f.layer != "config" && f.layer != "other" {
            set.insert(f.layer.clone());
        }
    }
    if set.is_empty() {
        for f in files {
            set.insert(f.layer.clone());
        }
    }
    set.into_iter().collect()
}

const SEVENZ_MAGIC: &[u8; 6] = b"7z\xBC\xAF\x27\x1C";

pub fn is_sevenz_file(path: &Path) -> bool {
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    let mut header = [0u8; 6];
    f.read_exact(&mut header).is_ok() && &header == SEVENZ_MAGIC
}

pub fn inspect_zip(zip_path: &Path) -> AppResult<ArchiveInspection> {
    let raw_entries = if is_sevenz_file(zip_path) {
        inspect_sevenz_entries(zip_path)?
    } else {
        inspect_zip_entries(zip_path)?
    };

    let (files, wrapper_stripped) = normalize_entries(&raw_entries)?;
    let total_bytes = files.iter().map(|f| f.size).sum();
    let layers = collect_layers(&files);
    let file_name = zip_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();

    Ok(ArchiveInspection {
        zip_path: zip_path.to_string_lossy().to_string(),
        file_name,
        files,
        total_bytes,
        layers,
        wrapper_stripped,
    })
}

fn inspect_zip_entries(zip_path: &Path) -> AppResult<Vec<(String, u64)>> {
    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file)?;
    if archive.len() > MAX_ENTRIES {
        return Err(AppError::coded("ZIP_TOO_LARGE", "Archive contains too many entries."));
    }

    let mut raw_entries = Vec::new();

    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        if let Some(mode) = entry.unix_mode() {
            if (mode & 0o170000) == 0o120000 {
                return Err(AppError::coded("ZIP_SYMLINK", "Archive contains a symbolic link, which is not allowed."));
            }
        }
        if entry.is_dir() {
            continue;
        }
        let name = entry.name()?.into_owned();
        let Some(clean) = sanitize_entry_path(&name)? else {
            continue;
        };
        raw_entries.push((clean, entry.size()));
    }
    Ok(raw_entries)
}

fn inspect_sevenz_entries(path: &Path) -> AppResult<Vec<(String, u64)>> {
    let reader = ArchiveReader::open(path, Password::empty())?;
    let files = &reader.archive().files;
    if files.len() > MAX_ENTRIES {
        return Err(AppError::coded("ZIP_TOO_LARGE", "Archive contains too many entries."));
    }

    let mut raw_entries = Vec::new();

    for entry in files {
        if entry.is_directory || entry.is_anti_item {
            continue;
        }
        let Some(clean) = sanitize_entry_path(entry.name())? else {
            continue;
        };
        raw_entries.push((clean, entry.size));
    }
    Ok(raw_entries)
}

#[cfg(test)]
pub fn extract_to_staging(zip_path: &Path, staging_dir: &Path) -> AppResult<(ArchiveInspection, Vec<StagedFile>)> {
    extract_to_staging_with_progress(zip_path, staging_dir, None)
}

pub fn extract_to_staging_with_progress(
    zip_path: &Path,
    staging_dir: &Path,
    mut on_progress: Option<&mut (dyn FnMut(u64, u64, usize, usize) + Send)>,
) -> AppResult<(ArchiveInspection, Vec<StagedFile>)> {
    let inspection = inspect_zip(zip_path)?;
    if staging_dir.exists() {
        fs::remove_dir_all(staging_dir)?;
    }
    fs::create_dir_all(staging_dir)?;

    let wanted: std::collections::HashMap<String, &ArchiveFileEntry> = inspection
        .files
        .iter()
        .map(|f| (f.raw_path.clone(), f))
        .collect();
    let expected_bytes = inspection.total_bytes;
    let expected_files = inspection.files.len();

    if let Some(cb) = on_progress.as_deref_mut() {
        cb(0, expected_bytes, 0, expected_files);
    }

    let staged = if is_sevenz_file(zip_path) {
        extract_sevenz_wanted(
            zip_path,
            staging_dir,
            &wanted,
            expected_bytes,
            expected_files,
            on_progress,
        )?
    } else {
        extract_zip_wanted(
            zip_path,
            staging_dir,
            &wanted,
            expected_bytes,
            expected_files,
            on_progress,
        )?
    };

    Ok((inspection, staged))
}

fn stream_entry_to_file(
    reader: &mut dyn Read,
    meta: &ArchiveFileEntry,
    staging_dir: &Path,
    total_written: &mut u64,
    expected_bytes: u64,
    files_done: usize,
    expected_files: usize,
    on_progress: &mut Option<&mut (dyn FnMut(u64, u64, usize, usize) + Send)>,
) -> AppResult<StagedFile> {
    let dest = staging_dir.join(&meta.rel_path);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut out = File::create(&dest)?;
    let mut hasher = Sha256::new();
    let mut written: u64 = 0;
    let mut buf = [0u8; 65_536];

    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        written = written.saturating_add(n as u64);
        *total_written = total_written.saturating_add(n as u64);
        hasher.update(&buf[..n]);
        io::Write::write_all(&mut out, &buf[..n])?;
        if let Some(cb) = on_progress.as_deref_mut() {
            cb(*total_written, expected_bytes.max(*total_written), files_done, expected_files);
        }
    }

    Ok(StagedFile {
        rel_path: meta.rel_path.clone(),
        staged_path: dest,
        sha256: hex::encode(hasher.finalize()),
        size: written,
        layer: meta.layer.clone(),
        is_config: meta.is_config,
    })
}

fn extract_zip_wanted(
    zip_path: &Path,
    staging_dir: &Path,
    wanted: &std::collections::HashMap<String, &ArchiveFileEntry>,
    expected_bytes: u64,
    expected_files: usize,
    mut on_progress: Option<&mut (dyn FnMut(u64, u64, usize, usize) + Send)>,
) -> AppResult<Vec<StagedFile>> {
    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file)?;
    let mut total_written: u64 = 0;
    let mut files_done: usize = 0;
    let mut staged = Vec::with_capacity(wanted.len());

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name()?.into_owned();
        let Some(clean) = sanitize_entry_path(&name)? else {
            continue;
        };
        let Some(meta) = wanted.get(&clean) else {
            continue;
        };
        staged.push(stream_entry_to_file(
            &mut entry,
            meta,
            staging_dir,
            &mut total_written,
            expected_bytes,
            files_done,
            expected_files,
            &mut on_progress,
        )?);
        files_done += 1;
        if let Some(cb) = on_progress.as_deref_mut() {
            cb(total_written, expected_bytes.max(total_written), files_done, expected_files);
        }
    }

    staged.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    Ok(staged)
}

fn extract_sevenz_wanted(
    path: &Path,
    staging_dir: &Path,
    wanted: &std::collections::HashMap<String, &ArchiveFileEntry>,
    expected_bytes: u64,
    expected_files: usize,
    mut on_progress: Option<&mut (dyn FnMut(u64, u64, usize, usize) + Send)>,
) -> AppResult<Vec<StagedFile>> {
    let mut reader = ArchiveReader::open(path, Password::empty())?;
    let mut total_written: u64 = 0;
    let mut files_done: usize = 0;
    let mut staged = Vec::with_capacity(wanted.len());
    let mut extract_err: Option<AppError> = None;

    let res = reader.for_each_entries(|entry, data| {
        if entry.is_directory || entry.is_anti_item {
            return Ok(true);
        }
        let clean = match sanitize_entry_path(entry.name()) {
            Ok(Some(c)) => c,
            Ok(None) => return Ok(true),
            Err(e) => {
                extract_err = Some(e);
                return Ok(false);
            }
        };
        let Some(meta) = wanted.get(&clean) else {
            return Ok(true);
        };
        match stream_entry_to_file(
            data,
            meta,
            staging_dir,
            &mut total_written,
            expected_bytes,
            files_done,
            expected_files,
            &mut on_progress,
        ) {
            Ok(sf) => {
                files_done += 1;
                if let Some(cb) = on_progress.as_deref_mut() {
                    cb(total_written, expected_bytes.max(total_written), files_done, expected_files);
                }
                staged.push(sf);
                Ok(true)
            }
            Err(e) => {
                extract_err = Some(e);
                Ok(false)
            }
        }
    });

    if let Some(e) = extract_err {
        let _ = fs::remove_dir_all(staging_dir);
        return Err(e);
    }
    res.map_err(|e| {
        let _ = fs::remove_dir_all(staging_dir);
        AppError::from(e)
    })?;

    staged.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    Ok(staged)
}

pub fn sha256_file(path: &Path) -> AppResult<String> {
    let mut f = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65_536];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let f = File::create(path).unwrap();
        let mut z = ZipWriter::new(f);
        for (name, data) in entries {
            z.start_file(*name, SimpleFileOptions::default()).unwrap();
            z.write_all(data).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn rejects_zip_slip_and_drive_letters() {
        assert!(sanitize_entry_path("../evil.dll").is_err());
        assert!(sanitize_entry_path("BepInEx/../../evil.dll").is_err());
        assert!(sanitize_entry_path("/etc/passwd").is_err());
        assert!(sanitize_entry_path("C:/Windows/win.ini").is_err());
        assert!(sanitize_entry_path("BepInEx/plugins/CON.dll").is_err());
        assert!(sanitize_entry_path("BepInEx/plugins/ok.dll:ads").is_err());
        assert_eq!(
            sanitize_entry_path("BepInEx\\plugins\\Realism\\mod.dll").unwrap(),
            Some("BepInEx/plugins/Realism/mod.dll".to_string())
        );
    }

    #[test]
    fn normalizes_wrapped_spt4_archive() {
        let dir = tempdir().unwrap();
        let zip_path = dir.path().join("wrapped.zip");
        make_zip(
            &zip_path,
            &[
                ("MyMod-1.0.0/BepInEx/plugins/Realism/test.dll", b"abc"),
                ("MyMod-1.0.0/SPT_Runtime/user/mods/my-mod/mod.dll", b"xyz"),
                ("MyMod-1.0.0/README.md", b"hi"),
            ],
        );

        let info = inspect_zip(&zip_path).unwrap();
        assert_eq!(info.wrapper_stripped.as_deref(), Some("MyMod-1.0.0"));
        assert_eq!(info.files.len(), 2);
        assert_eq!(info.files[0].rel_path, "BepInEx/plugins/Realism/test.dll");
        assert_eq!(info.files[1].rel_path, "SPT_Runtime/user/mods/my-mod/mod.dll");
        assert_eq!(info.layers, vec!["plugin".to_string(), "server".to_string()]);
    }

    #[test]
    fn rejects_legacy_spt3_layout() {
        let dir = tempdir().unwrap();
        let zip_path = dir.path().join("legacy.zip");
        make_zip(&zip_path, &[("user/mods/old-mod/package.json", b"{}")]);

        let err = inspect_zip(&zip_path).unwrap_err();
        assert_eq!(err.code(), "LEGACY_SPT3");
    }

    #[test]
    fn extracts_and_hashes_cleanly() {
        let dir = tempdir().unwrap();
        let zip_path = dir.path().join("mod.zip");
        let staging = dir.path().join("staging");
        make_zip(
            &zip_path,
            &[("BepInEx/patchers/prepatch.dll", b"hello-world")],
        );

        let (_, staged) = extract_to_staging(&zip_path, &staging).unwrap();
        assert_eq!(staged.len(), 1);
        assert_eq!(staged[0].layer, "patcher");
        assert_eq!(staged[0].size, 11);
        assert_eq!(staged[0].sha256, sha256_file(&staged[0].staged_path).unwrap());
    }

    #[test]
    fn preserves_root_companion_executables_like_svm_greed() {
        let dir = tempdir().unwrap();
        let zip_path = dir.path().join("svm.zip");
        make_zip(
            &zip_path,
            &[
                ("Greed.exe", b"MZ-greed"),
                ("SPT_Runtime/user/mods/[SVM] Server Value Modifier/ServerValueModifier.dll", b"svm"),
                ("README.md", b"docs"),
            ],
        );

        let info = inspect_zip(&zip_path).unwrap();
        let rels: Vec<&str> = info.files.iter().map(|f| f.rel_path.as_str()).collect();
        assert_eq!(
            rels,
            vec![
                "Greed.exe",
                "SPT_Runtime/user/mods/[SVM] Server Value Modifier/ServerValueModifier.dll",
            ]
        );
        assert_eq!(info.layers, vec!["server".to_string()]);
    }

    #[test]
    fn rejects_standalone_exe_without_spt_folders() {
        let dir = tempdir().unwrap();
        let zip_path = dir.path().join("tool.zip");
        make_zip(&zip_path, &[("RandomTool.exe", b"MZ")]);

        let err = inspect_zip(&zip_path).unwrap_err();
        assert_eq!(err.code(), "UNSUPPORTED_LAYOUT");
    }

    #[test]
    fn preserves_wrapped_root_companion_executable() {
        let dir = tempdir().unwrap();
        let zip_path = dir.path().join("svm-wrapped.zip");
        make_zip(
            &zip_path,
            &[
                ("SVM-2.2.3/Greed.exe", b"MZ-greed"),
                ("SVM-2.2.3/Greed.exe.config", b"<configuration/>"),
                ("SVM-2.2.3/SPT_Runtime/user/mods/SVM/ServerValueModifier.dll", b"svm"),
                ("SVM-2.2.3/README.txt", b"docs"),
            ],
        );

        let info = inspect_zip(&zip_path).unwrap();
        assert_eq!(info.wrapper_stripped.as_deref(), Some("SVM-2.2.3"));
        let rels: Vec<&str> = info.files.iter().map(|f| f.rel_path.as_str()).collect();
        assert_eq!(
            rels,
            vec![
                "Greed.exe",
                "Greed.exe.config",
                "SPT_Runtime/user/mods/SVM/ServerValueModifier.dll",
            ]
        );
    }

    #[test]
    fn identifies_protected_spt_core_files() {
        assert!(is_protected_spt_core_file("BepInEx/core/BepInEx.dll"));
        assert!(is_protected_spt_core_file("BepInEx/plugins/spt/spt-core.dll"));
        assert!(is_protected_spt_core_file("BepInEx/patchers/spt-prepatch.dll"));
        // SPT 5.0 (Unity 6 / IL2CPP / sptushonka) core files
        assert!(is_protected_spt_core_file("BepInEx/plugins/sptushonka/sptushonka-core.dll"));
        assert!(is_protected_spt_core_file("BepInEx/patchers/sptushonka-prepatch.dll"));
        assert!(is_protected_spt_core_file("BepInEx/interop/Assembly-CSharp.dll"));
        assert!(is_protected_spt_core_file("BepInEx/unity-libs/UnityEngine.dll"));
        assert!(is_protected_spt_core_file("GameAssembly.dll"));
        assert!(is_protected_spt_core_file("dotnet/coreclr.dll"));
        assert!(is_protected_spt_core_file("SPT_Runtime/SPT.Server.exe"));
        assert!(is_protected_spt_core_file("SPT_Runtime/SPTarkov.Server.Core.dll"));
        assert!(!is_protected_spt_core_file("BepInEx/plugins/Realism/spt-plates-overhaul.dll"));
        assert!(!is_protected_spt_core_file("SPT_Runtime/user/mods/my-mod/my-mod.dll"));
    }
}
