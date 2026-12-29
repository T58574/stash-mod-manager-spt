use std::path::Path;
use std::process::Command;
use std::time::Duration;

use reqwest::Client;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use url::Url;

use crate::error::{AppError, AppResult};

const GITHUB_LATEST_URL: &str =
    "https://api.github.com/repos/T58574/stash-mod-manager-spt/releases/latest";
const ALLOWED_REPO_PREFIX: &str =
    "https://github.com/T58574/stash-mod-manager-spt/releases/download/";
const USER_AGENT: &str = concat!(
    "stash-mod-manager/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/T58574/stash-mod-manager-spt)"
);
const MAX_INSTALLER_BYTES: u64 = 150 * 1024 * 1024; // 150 MiB safety cap

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    pub release_notes: String,
    pub published_at: Option<String>,
    pub installer_name: Option<String>,
    pub installer_url: Option<String>,
    pub installer_size: Option<u64>,
    pub checksum_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    body: Option<String>,
    published_at: Option<String>,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

pub fn current_app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn is_newer_version(current: &str, candidate_tag: &str) -> bool {
    let cur = current.trim().trim_start_matches(['v', 'V']);
    let cand = candidate_tag.trim().trim_start_matches(['v', 'V']);
    match (Version::parse(cur), Version::parse(cand)) {
        (Ok(c), Ok(n)) => n > c,
        _ => false,
    }
}

pub fn is_allowed_installer_url(url: &str) -> bool {
    let Ok(parsed) = Url::parse(url) else {
        return false;
    };
    parsed.scheme() == "https" && parsed.as_str().starts_with(ALLOWED_REPO_PREFIX)
}

pub fn is_allowed_redirect_host(host: Option<&str>) -> bool {
    matches!(
        host,
        Some("github.com")
            | Some("objects.githubusercontent.com")
            | Some("release-assets.githubusercontent.com")
    )
}

pub fn parse_sha256sums(content: &str, target_file: &str) -> Option<String> {
    let target_lower = target_file.to_ascii_lowercase();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(rest) = parts.next() else {
            continue;
        };
        let fname = rest.trim_start_matches('*');
        if hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit())
            && fname.eq_ignore_ascii_case(&target_lower)
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn build_client() -> AppResult<Client> {
    Ok(Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(120))
        .build()?)
}

pub async fn check_for_app_update() -> AppResult<AppUpdateInfo> {
    let client = build_client()?;
    let resp = client
        .get(GITHUB_LATEST_URL)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| AppError::coded("NETWORK_OFFLINE", format!("GitHub check failed: {e}")))?;

    if !resp.status().is_success() {
        return Err(AppError::coded(
            "UPDATE_CHECK_FAILED",
            format!("GitHub API returned HTTP {}", resp.status()),
        ));
    }

    let release: GhRelease = resp.json().await?;
    let current = current_app_version().to_string();
    let latest = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();

    let update_available =
        !release.draft && !release.prerelease && is_newer_version(&current, &latest);

    let installer = release.assets.iter().find(|a| {
        let lower = a.name.to_ascii_lowercase();
        lower.ends_with("-setup.exe") && is_allowed_installer_url(&a.browser_download_url)
    });
    let checksum = release.assets.iter().find(|a| {
        a.name.eq_ignore_ascii_case("SHA256SUMS.txt")
            && is_allowed_installer_url(&a.browser_download_url)
    });

    Ok(AppUpdateInfo {
        current_version: current,
        latest_version: latest,
        update_available,
        release_url: release.html_url,
        release_notes: release.body.unwrap_or_default(),
        published_at: release.published_at,
        installer_name: installer.map(|a| a.name.clone()),
        installer_url: installer.map(|a| a.browser_download_url.clone()),
        installer_size: installer.map(|a| a.size),
        checksum_url: checksum.map(|a| a.browser_download_url.clone()),
    })
}

pub async fn download_verified_installer(
    installer_name: &str,
    installer_url: &str,
    checksum_url: &str,
    dest_dir: &Path,
) -> AppResult<std::path::PathBuf> {
    if !is_allowed_installer_url(installer_url) || !is_allowed_installer_url(checksum_url) {
        return Err(AppError::coded(
            "UNSAFE_URL",
            "Installer update URLs must point to this repository's GitHub Releases.",
        ));
    }
    if installer_name.contains(['/', '\\', ':', '\0'])
        || installer_name.contains("..")
        || !installer_name.to_ascii_lowercase().ends_with("-setup.exe")
    {
        return Err(AppError::coded("INVALID_INPUT", "Invalid installer filename."));
    }

    let client = build_client()?;

    // 1. Fetch SHA256SUMS.txt and require an exact hash match before writing/running anything.
    let sums_resp = client.get(checksum_url).send().await?;
    if !sums_resp.status().is_success() {
        return Err(AppError::coded(
            "CHECKSUM_UNAVAILABLE",
            format!("Could not fetch SHA256SUMS.txt (HTTP {}).", sums_resp.status()),
        ));
    }
    if sums_resp.url().scheme() != "https" || !is_allowed_redirect_host(sums_resp.url().host_str()) {
        return Err(AppError::coded(
            "UNSAFE_URL",
            "Checksum redirect pointed to an unexpected host.",
        ));
    }
    let sums_text = sums_resp.text().await?;
    let expected_hash = parse_sha256sums(&sums_text, installer_name).ok_or_else(|| {
        AppError::coded(
            "CHECKSUM_MISSING",
            format!("SHA256SUMS.txt does not contain a checksum for {installer_name}."),
        )
    })?;

    // 2. Download installer to a .part file while hashing on the fly.
    let mut resp = client
        .get(installer_url)
        .timeout(Duration::from_secs(300))
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(AppError::coded(
            "DOWNLOAD_FAILED",
            format!("Installer download failed (HTTP {}).", resp.status()),
        ));
    }
    if resp.url().scheme() != "https" || !is_allowed_redirect_host(resp.url().host_str()) {
        return Err(AppError::coded(
            "UNSAFE_URL",
            "Installer redirect pointed to an unexpected host.",
        ));
    }

    tokio::fs::create_dir_all(dest_dir).await?;
    let final_path = dest_dir.join(installer_name);
    let part_path = dest_dir.join(format!("{installer_name}.part"));
    let mut out = tokio::fs::File::create(&part_path).await?;
    let mut hasher = Sha256::new();
    let mut total: u64 = 0;

    while let Some(chunk) = resp.chunk().await? {
        total = total.saturating_add(chunk.len() as u64);
        if total > MAX_INSTALLER_BYTES {
            drop(out);
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err(AppError::coded(
                "DOWNLOAD_TOO_LARGE",
                "Installer exceeded safety size limit.",
            ));
        }
        hasher.update(&chunk);
        out.write_all(&chunk).await?;
    }
    out.flush().await?;
    drop(out);

    let actual_hash = hex::encode(hasher.finalize());
    if actual_hash != expected_hash {
        let _ = tokio::fs::remove_file(&part_path).await;
        return Err(AppError::coded(
            "CHECKSUM_MISMATCH",
            "Downloaded installer SHA-256 did not match SHA256SUMS.txt.",
        ));
    }

    tokio::fs::rename(&part_path, &final_path).await?;
    Ok(final_path)
}

pub fn spawn_installer(installer_path: &Path) -> AppResult<()> {
    let mut cmd = Command::new(installer_path);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_release_tags_cleanly() {
        assert!(is_newer_version("0.2.2", "v0.3.0"));
        assert!(is_newer_version("0.2.2", "0.2.3"));
        assert!(!is_newer_version("0.3.0", "v0.3.0"));
        assert!(!is_newer_version("0.3.0", "v0.2.9"));
        assert!(!is_newer_version("0.3.0", "not-a-version"));
    }

    #[test]
    fn validates_github_release_urls_strictly() {
        assert!(is_allowed_installer_url(
            "https://github.com/T58574/stash-mod-manager-spt/releases/download/v0.3.0/Stash.Mod.Manager_0.3.0_x64-setup.exe"
        ));
        assert!(!is_allowed_installer_url(
            "https://evil.example/Stash.Mod.Manager_0.3.0_x64-setup.exe"
        ));
        assert!(!is_allowed_installer_url(
            "http://github.com/T58574/stash-mod-manager-spt/releases/download/v0.3.0/app-setup.exe"
        ));
    }

    #[test]
    fn parses_sha256sums_lines() {
        let sample = "
            # generated
            aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa *Other.exe
            0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  Stash.Mod.Manager_0.3.0_x64-setup.exe
        ";
        assert_eq!(
            parse_sha256sums(sample, "Stash.Mod.Manager_0.3.0_x64-setup.exe"),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_string())
        );
        assert_eq!(parse_sha256sums(sample, "Missing.exe"), None);
    }
}
