use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use pelite::FileMap;
use sysinfo::{ProcessesToUpdate, System};

use crate::error::{AppError, AppResult};
use crate::models::{RunningProcesses, SptInspection};

const CANDIDATE_SUBPATHS: &[&str] = &[
    "SPT",
    "Games\\SPT",
    "Games\\SPT-AKI",
    "SPT-AKI",
];

pub fn detect_spt_roots() -> Vec<SptInspection> {
    let mut found = Vec::new();
    let mut candidates = Vec::new();

    #[cfg(target_os = "windows")]
    {
        for drive in b'C'..=b'Z' {
            let root = format!("{}:\\", drive as char);
            if Path::new(&root).exists() {
                for sub in CANDIDATE_SUBPATHS {
                    candidates.push(PathBuf::from(format!("{root}{sub}")));
                }
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = CANDIDATE_SUBPATHS;
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join("SPT"));
            candidates.push(home.join("Games").join("SPT"));
        }
    }

    for c in candidates {
        if c.is_dir() {
            let info = inspect_spt_root(&c);
            if info.is_valid_spt4 || info.is_legacy_3x {
                found.push(info);
            }
        }
    }
    found
}

pub fn inspect_spt_root(path: &Path) -> SptInspection {
    let exists = path.is_dir();
    let runtime_dir = path.join("SPT_Runtime");
    let has_runtime = runtime_dir.is_dir();
    let server_exe = runtime_dir.join("SPT.Server.exe");
    let launcher_exe = runtime_dir.join("SPT.Launcher.exe");
    let server_core_dll = runtime_dir.join("SPTarkov.Server.Core.dll");
    let eft_exe = path.join("EscapeFromTarkov.exe");
    let has_server_exe = server_exe.is_file();
    let has_launcher_exe = launcher_exe.is_file();
    let has_eft_exe = eft_exe.is_file();
    let has_bepinex = path.join("BepInEx").is_dir();
    let has_user_mods = runtime_dir.join("user").join("mods").is_dir();

    let is_valid_spt4 = exists && has_runtime && has_server_exe && has_eft_exe;
    let is_legacy_3x = exists
        && !has_runtime
        && (path.join("SPT.Server.exe").is_file()
            || path.join("Aki.Server.exe").is_file()
            || path.join("user").join("mods").is_dir());

    let detected_version = read_pe_file_version(&server_exe)
        .or_else(|| read_pe_file_version(&server_core_dll));
    let tarkov_version = read_pe_file_version(&eft_exe);

    SptInspection {
        path: path.to_string_lossy().to_string(),
        exists,
        is_valid_spt4,
        is_legacy_3x,
        has_runtime,
        has_server_exe,
        has_launcher_exe,
        has_eft_exe,
        has_bepinex,
        has_user_mods,
        detected_version,
        tarkov_version,
    }
}

fn read_pe_file_version(path: &Path) -> Option<String> {
    if !path.is_file() {
        return None;
    }
    let map = FileMap::open(path).ok()?;
    let bytes = map.as_ref();

    // Try PE32+ (64-bit) first, then PE32 (32-bit).
    let version = pelite::pe64::PeFile::from_bytes(bytes)
        .ok()
        .and_then(|pe| {
            use pelite::pe64::Pe;
            pe.resources().ok()?.version_info().ok()?.fixed().map(|f| {
                let v = f.dwFileVersion;
                format_version(v.Major, v.Minor, v.Patch, v.Build)
            })
        })
        .or_else(|| {
            pelite::pe32::PeFile::from_bytes(bytes)
                .ok()
                .and_then(|pe| {
                    use pelite::pe32::Pe;
                    pe.resources().ok()?.version_info().ok()?.fixed().map(|f| {
                        let v = f.dwFileVersion;
                        format_version(v.Major, v.Minor, v.Patch, v.Build)
                    })
                })
        });

    version
}

fn format_version(major: u16, minor: u16, patch: u16, build: u16) -> String {
    if build == 0 {
        format!("{major}.{minor}.{patch}")
    } else {
        format!("{major}.{minor}.{patch}.{build}")
    }
}

/// Evaluate whether a Forge/SPT SemVer constraint matches an installed SPT version.
/// Returns `"compatible"`, `"incompatible"`, or `"unknown"`.
pub fn check_spt_compat(constraint: Option<&str>, spt_version: Option<&str>) -> &'static str {
    let (Some(raw_c), Some(raw_v)) = (constraint, spt_version) else {
        return "unknown";
    };
    let c = raw_c.trim();
    let v_str = raw_v.trim().trim_start_matches('v').trim_start_matches('V');
    if c.is_empty() || v_str.is_empty() {
        return "unknown";
    }
    let Ok(version) = parse_lenient_semver(v_str) else {
        return "unknown";
    };
    // Support space-separated ranges like ">=4.0.0 <4.1.0" as well as comma-separated and x/X wildcards.
    let normalized = normalize_semver_req(c);
    let Ok(req) = semver::VersionReq::parse(&normalized) else {
        return "unknown";
    };
    if req.matches(&version) {
        "compatible"
    } else {
        "incompatible"
    }
}

fn parse_lenient_semver(v: &str) -> Result<semver::Version, semver::Error> {
    if let Ok(parsed) = semver::Version::parse(v) {
        return Ok(parsed);
    }
    let parts: Vec<&str> = v.split('.').collect();
    if parts.len() == 2 {
        return semver::Version::parse(&format!("{}.{}.0", parts[0], parts[1]));
    }
    if parts.len() == 1 {
        return semver::Version::parse(&format!("{}.0.0", parts[0]));
    }
    semver::Version::parse(v)
}

fn normalize_semver_req(raw: &str) -> String {
    let trimmed = raw
        .trim()
        .replace('X', "x")
        .replace('*', "x");
    // Convert whitespace-separated comparator pairs (e.g. ">=4.0.0 <4.1.0") to comma-separated for semver crate.
    let tokens: Vec<&str> = trimmed.split([',', ' ']).filter(|s| !s.is_empty()).collect();
    let mut joined = Vec::new();
    for tok in tokens {
        let t = tok.trim_start_matches('v').trim_start_matches('V');
        if t.contains('x') {
            // "~4.1.x" -> "~4.1", "4.1.x" -> "4.1"
            let base = t
                .trim_start_matches('~')
                .trim_start_matches('^')
                .split('.')
                .take_while(|p| *p != "x")
                .collect::<Vec<_>>()
                .join(".");
            if !base.is_empty() {
                joined.push(if t.starts_with('~') {
                    format!("~{base}")
                } else if t.starts_with('^') {
                    format!("^{base}")
                } else {
                    base
                });
                continue;
            }
        }
        joined.push(t.to_string());
    }
    joined.join(", ")
}

pub fn check_running_processes() -> RunningProcesses {
    let mut running = RunningProcesses {
        server: false,
        launcher: false,
        game: false,
    };

    let Ok(mut sys) = System::new() else {
        return running;
    };
    sys.refresh_processes(ProcessesToUpdate::All, true);

    for process in sys.processes().values() {
        let name = process.name().to_string_lossy().to_ascii_lowercase();
        if name == "spt.server.exe" || name == "spt.server" {
            running.server = true;
        } else if name == "spt.launcher.exe" || name == "spt.launcher" {
            running.launcher = true;
        } else if name == "escapefromtarkov.exe" || name == "escapefromtarkov_be.exe" {
            running.game = true;
        }
    }
    running
}

pub fn ensure_not_running() -> AppResult<()> {
    let running = check_running_processes();
    if running.any() {
        return Err(AppError::coded(
            "PROCESS_RUNNING",
            format!("Close running processes first: {}", running.names().join(", ")),
        ));
    }
    Ok(())
}

pub fn launch_spt_server(spt_root: &Path) -> AppResult<()> {
    let runtime = spt_root.join("SPT_Runtime");
    let exe = runtime.join("SPT.Server.exe");
    if !exe.is_file() {
        return Err(AppError::coded(
            "MISSING_EXECUTABLE",
            "SPT_Runtime/SPT.Server.exe was not found in the selected SPT folder.",
        ));
    }
    spawn_detached(&exe, &runtime)
}

pub fn launch_spt_launcher(spt_root: &Path) -> AppResult<()> {
    let runtime = spt_root.join("SPT_Runtime");
    let exe = runtime.join("SPT.Launcher.exe");
    if !exe.is_file() {
        return Err(AppError::coded(
            "MISSING_EXECUTABLE",
            "SPT_Runtime/SPT.Launcher.exe was not found in the selected SPT folder.",
        ));
    }
    spawn_detached(&exe, &runtime)
}

fn spawn_detached(exe: &Path, cwd: &Path) -> AppResult<()> {
    let mut cmd = Command::new(exe);
    cmd.current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP so closing the manager leaves SPT running.
        // SPT.Server.exe is a console app, so CREATE_NEW_CONSOLE opens its own visible window.
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(CREATE_NEW_CONSOLE | CREATE_NEW_PROCESS_GROUP);
    }

    cmd.spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn detects_valid_spt4_structure() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("SPT_Runtime")).unwrap();
        std::fs::create_dir_all(dir.path().join("BepInEx")).unwrap();
        std::fs::write(dir.path().join("SPT_Runtime/SPT.Server.exe"), b"").unwrap();
        std::fs::write(dir.path().join("SPT_Runtime/SPT.Launcher.exe"), b"").unwrap();
        std::fs::write(dir.path().join("EscapeFromTarkov.exe"), b"").unwrap();

        let info = inspect_spt_root(dir.path());
        assert!(info.is_valid_spt4);
        assert!(!info.is_legacy_3x);
        assert!(info.has_bepinex);
        assert!(!info.has_user_mods);
    }

    #[test]
    fn detects_legacy_spt3_structure() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("user/mods")).unwrap();
        std::fs::write(dir.path().join("SPT.Server.exe"), b"").unwrap();

        let info = inspect_spt_root(dir.path());
        assert!(!info.is_valid_spt4);
        assert!(info.is_legacy_3x);
    }

    #[test]
    fn formats_version_without_trailing_zero_build() {
        assert_eq!(format_version(4, 1, 7, 0), "4.1.7");
        assert_eq!(format_version(0, 16, 9, 40743), "0.16.9.40743");
    }

    #[test]
    fn evaluates_spt_semver_ranges_strictly() {
        assert_eq!(check_spt_compat(Some("4.1.x"), Some("4.1.7")), "compatible");
        assert_eq!(check_spt_compat(Some("~4.1.0"), Some("4.1.7")), "compatible");
        assert_eq!(check_spt_compat(Some(">=4.0.0 <4.1.0"), Some("4.1.6")), "incompatible");
        assert_eq!(check_spt_compat(Some(">=4.0.0 <4.1.0"), Some("4.0.13")), "compatible");
        assert_eq!(check_spt_compat(Some("~4.0.0"), Some("4.1.7")), "incompatible");
        assert_eq!(check_spt_compat(Some("4.1.6"), Some("4.1.6")), "compatible");
        assert_eq!(check_spt_compat(None, Some("4.1.7")), "unknown");
    }
}
