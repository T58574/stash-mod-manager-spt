use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::error::AppResult;
use crate::models::{LogContentResponse, LogSourceInfo};

const MAX_TAIL_BYTES: u64 = 200 * 1024;

pub fn list_log_sources(spt_root: &Path) -> Vec<LogSourceInfo> {
    let mut sources = Vec::new();

    // BepInEx client log
    let bep_log = spt_root.join("BepInEx").join("LogOutput.log");
    sources.push(describe_source("bepinex", "BepInEx/LogOutput.log", &bep_log));

    // Launcher log
    let launcher_log = spt_root
        .join("SPT_Runtime")
        .join("user")
        .join("logs")
        .join("Launcher.log");
    sources.push(describe_source(
        "launcher",
        "SPT Launcher",
        &launcher_log,
    ));

    // Newest SPT server log under user/logs (including nested server folders).
    let logs_dir = spt_root.join("SPT_Runtime").join("user").join("logs");
    if let Some(newest_server) = find_newest_server_log(&logs_dir) {
        let rel = newest_server
            .strip_prefix(&logs_dir)
            .map(|p| format!("Server: {}", p.to_string_lossy().replace('\\', "/")))
            .unwrap_or_else(|_| "Server log".to_string());
        sources.push(describe_source("server", &rel, &newest_server));
    }

    // Newest EscapeFromTarkov client error log if present.
    let eft_logs_dir = spt_root.join("Logs");
    if let Some(newest_eft) = find_newest_matching_log(&eft_logs_dir, "errors") {
        let name = newest_eft
            .file_name()
            .map(|n| format!("EFT: {}", n.to_string_lossy()))
            .unwrap_or_else(|| "EFT Errors".to_string());
        sources.push(describe_source("eft", &name, &newest_eft));
    }

    sources
}

pub fn read_log_tail(spt_root: &Path, source_id: &str, max_lines: usize) -> AppResult<LogContentResponse> {
    let sources = list_log_sources(spt_root);
    let source = sources
        .into_iter()
        .find(|s| s.id == source_id)
        .ok_or_else(|| crate::error::AppError::coded("NOT_FOUND", "Log source not found."))?;

    if !source.exists {
        return Ok(LogContentResponse {
            source,
            lines: Vec::new(),
            truncated: false,
            error_count: 0,
            warn_count: 0,
        });
    }

    let mut file = File::open(&source.path)?;
    let size = file.metadata()?.len();
    let truncated = size > MAX_TAIL_BYTES;
    if truncated {
        file.seek(SeekFrom::End(-(MAX_TAIL_BYTES as i64)))?;
    }

    let mut buf = Vec::new();
    file.read_to_end(&mut buf)?;
    let text = String::from_utf8_lossy(&buf);

    let mut lines: Vec<String> = text.lines().map(ToOwned::to_owned).collect();
    if truncated && !lines.is_empty() {
        // Drop partial leading line after seeking mid-file.
        lines.remove(0);
    }
    let cap = max_lines.clamp(50, 5000);
    if lines.len() > cap {
        let drop_n = lines.len() - cap;
        lines.drain(0..drop_n);
    }

    let mut error_count = 0usize;
    let mut warn_count = 0usize;
    for line in &lines {
        let lower = line.to_ascii_lowercase();
        if lower.contains("[error")
            || lower.contains("error:")
            || lower.contains("exception")
            || lower.contains("[fatal")
            || lower.contains("fail]")
        {
            error_count += 1;
        } else if lower.contains("[warn") || lower.contains("warning:") {
            warn_count += 1;
        }
    }

    Ok(LogContentResponse {
        source,
        lines,
        truncated,
        error_count,
        warn_count,
    })
}

pub fn clear_log_file(spt_root: &Path, source_id: &str) -> AppResult<()> {
    let sources = list_log_sources(spt_root);
    let source = sources
        .into_iter()
        .find(|s| s.id == source_id)
        .ok_or_else(|| crate::error::AppError::coded("NOT_FOUND", "Log source not found."))?;
    if !source.exists {
        return Ok(());
    }
    fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&source.path)?;
    Ok(())
}

fn describe_source(id: &str, label: &str, path: &Path) -> LogSourceInfo {
    let meta = fs::metadata(path).ok();
    let exists = meta.as_ref().map(|m| m.is_file()).unwrap_or(false);
    let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let modified_at = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    LogSourceInfo {
        id: id.to_string(),
        label: label.to_string(),
        path: path.to_string_lossy().to_string(),
        size,
        modified_at,
        exists,
    }
}

fn find_newest_server_log(dir: &Path) -> Option<PathBuf> {
    let mut best: Option<(u64, PathBuf)> = None;
    walk_logs(dir, 3, |path| {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !name.ends_with(".log") && !name.ends_with(".txt") {
            return;
        }
        if name == "launcher.log" {
            return;
        }
        let mtime = fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if best.as_ref().map(|(prev, _)| mtime > *prev).unwrap_or(true) {
            best = Some((mtime, path.to_path_buf()));
        }
    });
    best.map(|(_, p)| p)
}

fn find_newest_matching_log(dir: &Path, needle: &str) -> Option<PathBuf> {
    let mut best: Option<(u64, PathBuf)> = None;
    walk_logs(dir, 3, |path| {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !name.ends_with(".log") || !name.contains(needle) {
            return;
        }
        let mtime = fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if best.as_ref().map(|(prev, _)| mtime > *prev).unwrap_or(true) {
            best = Some((mtime, path.to_path_buf()));
        }
    });
    best.map(|(_, p)| p)
}

fn walk_logs(dir: &Path, depth: u8, mut cb: impl FnMut(&Path)) {
    fn inner(dir: &Path, depth: u8, cb: &mut impl FnMut(&Path)) {
        if depth == 0 || !dir.is_dir() {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                inner(&p, depth - 1, cb);
            } else if p.is_file() {
                cb(&p);
            }
        }
    }
    inner(dir, depth, &mut cb);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tail_and_counts_errors_and_warnings() {
        let dir = tempfile::tempdir().unwrap();
        let bep = dir.path().join("BepInEx");
        fs::create_dir_all(&bep).unwrap();
        fs::write(
            bep.join("LogOutput.log"),
            "[Info   :   BepInEx] Ready\n[Warning:  MyPlugin] Soft warn\n[Error  :  MyPlugin] Boom exception\n",
        )
        .unwrap();

        let res = read_log_tail(dir.path(), "bepinex", 50).unwrap();
        assert_eq!(res.lines.len(), 3);
        assert_eq!(res.warn_count, 1);
        assert_eq!(res.error_count, 1);

        clear_log_file(dir.path(), "bepinex").unwrap();
        let cleared = read_log_tail(dir.path(), "bepinex", 50).unwrap();
        assert!(cleared.lines.is_empty());
        assert_eq!(cleared.error_count, 0);
        assert_eq!(cleared.warn_count, 0);
    }
}
