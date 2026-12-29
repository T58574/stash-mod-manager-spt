use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub language: String,
    pub spt_root: Option<String>,
    pub spt_version_override: Option<String>,
    pub fika_only: bool,
    pub keep_archive_backups: bool,
    pub onboarding_done: bool,
    #[serde(default = "default_true")]
    pub auto_translate: bool,
    #[serde(default)]
    pub active_profile_id: Option<i64>,
}

fn default_true() -> bool {
    true
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: "en".to_string(),
            spt_root: None,
            spt_version_override: None,
            fika_only: false,
            keep_archive_backups: false,
            onboarding_done: false,
            auto_translate: true,
            active_profile_id: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallProgressEvent {
    pub task_id: String,
    pub mod_name: String,
    pub item_kind: String,
    pub phase: String,
    pub current_item: usize,
    pub total_items: usize,
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub files_done: usize,
    pub files_total: usize,
    pub speed_bps: f64,
    pub eta_seconds: Option<f64>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SptInspection {
    pub path: String,
    pub exists: bool,
    pub is_valid_spt4: bool,
    pub is_legacy_3x: bool,
    pub has_runtime: bool,
    pub has_server_exe: bool,
    pub has_launcher_exe: bool,
    pub has_eft_exe: bool,
    pub has_bepinex: bool,
    pub has_user_mods: bool,
    pub detected_version: Option<String>,
    pub tarkov_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningProcesses {
    pub server: bool,
    pub launcher: bool,
    pub game: bool,
}

impl RunningProcesses {
    pub fn any(&self) -> bool {
        self.server || self.launcher || self.game
    }

    pub fn names(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.server {
            out.push("SPT.Server.exe");
        }
        if self.launcher {
            out.push("SPT.Launcher.exe");
        }
        if self.game {
            out.push("EscapeFromTarkov.exe");
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModDependencyRecord {
    pub forge_id: Option<i64>,
    pub guid: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModFileRecord {
    pub rel_path: String,
    pub sha256: String,
    pub size: u64,
    pub layer: String,
    pub is_config: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledMod {
    pub id: String,
    #[serde(default = "default_item_kind")]
    pub item_kind: String,
    pub forge_id: Option<i64>,
    pub guid: Option<String>,
    pub name: String,
    pub slug: Option<String>,
    pub author: Option<String>,
    pub version: String,
    pub version_id: Option<i64>,
    pub summary: Option<String>,
    pub thumbnail_url: Option<String>,
    pub detail_url: Option<String>,
    pub spt_constraint: Option<String>,
    pub fika_compat: Option<String>,
    pub layers: Vec<String>,
    pub file_count: usize,
    pub enabled: bool,
    pub source: String,
    pub installed_at: String,
    pub updated_at: String,
    pub dependencies: Vec<ModDependencyRecord>,
    pub conflicts: Vec<String>,
    #[serde(default = "default_unknown")]
    pub spt_compat: String,
}

fn default_item_kind() -> String {
    "mod".to_string()
}

fn default_unknown() -> String {
    "unknown".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictEntry {
    pub rel_path: String,
    pub mod_ids: Vec<String>,
    pub mod_names: Vec<String>,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveFileEntry {
    pub raw_path: String,
    pub rel_path: String,
    pub size: u64,
    pub layer: String,
    pub is_config: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveInspection {
    pub zip_path: String,
    pub file_name: String,
    pub files: Vec<ArchiveFileEntry>,
    pub total_bytes: u64,
    pub layers: Vec<String>,
    pub wrapper_stripped: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallConflict {
    pub rel_path: String,
    pub owner_mod_id: Option<String>,
    pub owner_mod_name: Option<String>,
    pub untracked_existing: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalMatchResult {
    pub archive: ArchiveInspection,
    pub matched_mod: Option<ForgeModSummary>,
    pub matched_version: Option<ForgeModVersion>,
    pub match_confidence: String,
    pub dependencies: Vec<ForgeDependencyItem>,
    pub conflicts: Vec<InstallConflict>,
    pub running: RunningProcesses,
    pub existing_mod_id: Option<String>,
    #[serde(default = "default_unknown")]
    pub spt_compat: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub mod_record: InstalledMod,
    pub installed_files: usize,
    pub preserved_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToggleResult {
    pub mod_id: String,
    pub enabled: bool,
    pub moved_files: usize,
    pub dependents: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallResult {
    pub mod_id: String,
    pub removed_files: usize,
    pub preserved_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskModCandidate {
    pub key: String,
    pub name: String,
    pub rel_root: String,
    pub layers: Vec<String>,
    pub file_count: usize,
    pub total_bytes: u64,
    pub sample_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdoptExistingResult {
    pub adopted: Vec<InstalledMod>,
    pub skipped: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeSearchParams {
    pub query: Option<String>,
    pub spt_version: Option<String>,
    pub category_id: Option<i64>,
    pub fika_only: Option<bool>,
    pub sort: Option<String>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeCategory {
    pub id: i64,
    pub title: String,
    pub slug: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeSptVersion {
    pub id: i64,
    pub version: String,
    pub mod_count: i64,
    pub color_class: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeSourceLink {
    pub url: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeLicense {
    pub name: String,
    pub link: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeModBuild {
    pub id: i64,
    pub link: Option<String>,
    pub content_length: Option<u64>,
    pub spt_version_constraint: Option<String>,
    pub verification_status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeModVersion {
    pub id: i64,
    pub version: String,
    pub description: Option<String>,
    pub link: Option<String>,
    pub content_length: Option<u64>,
    pub spt_version_constraint: Option<String>,
    pub downloads: i64,
    pub fika_compatibility: Option<String>,
    pub published_at: Option<String>,
    pub builds: Vec<ForgeModBuild>,
    #[serde(default = "default_unknown")]
    pub spt_compat: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeModSummary {
    pub id: i64,
    pub guid: Option<String>,
    pub name: String,
    pub slug: String,
    pub teaser: Option<String>,
    pub thumbnail: Option<String>,
    pub downloads: i64,
    pub endorsements_count: i64,
    pub favourites_count: i64,
    pub detail_url: Option<String>,
    pub fika_compatibility: bool,
    pub featured: bool,
    pub owner_name: String,
    pub owner_avatar: Option<String>,
    pub category: Option<ForgeCategory>,
    pub published_at: Option<String>,
    pub updated_at: Option<String>,
    pub latest_version: Option<ForgeModVersion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeModDetail {
    pub summary: ForgeModSummary,
    pub description_html: String,
    pub image_urls: Vec<String>,
    pub license: Option<ForgeLicense>,
    pub source_code_links: Vec<ForgeSourceLink>,
    pub versions: Vec<ForgeModVersion>,
    pub from_cache: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeSearchResponse {
    pub items: Vec<ForgeModSummary>,
    pub current_page: u32,
    pub last_page: u32,
    pub total: u64,
    pub per_page: u32,
    pub from_cache: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeFileTree {
    pub verified_at: Option<String>,
    pub file_count: usize,
    pub truncated: bool,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeDependencyVersion {
    pub id: i64,
    pub version: String,
    pub link: Option<String>,
    pub content_length: Option<u64>,
    pub fika_compatibility: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeDependencyItem {
    pub id: i64,
    pub guid: Option<String>,
    pub name: String,
    pub slug: String,
    pub conflict: bool,
    pub latest_compatible_version: Option<ForgeDependencyVersion>,
    pub dependencies: Vec<ForgeDependencyItem>,
    pub already_installed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckEntry {
    pub installed_mod_id: String,
    pub forge_id: i64,
    pub name: String,
    pub current_version: String,
    pub target_version: Option<String>,
    pub target_version_id: Option<i64>,
    pub download_url: Option<String>,
    pub content_length: Option<u64>,
    pub changelog: Option<String>,
    pub spt_constraint: Option<String>,
    pub reason: Option<String>,
    pub thumbnail_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatesResponse {
    pub spt_version: String,
    pub updates: Vec<UpdateCheckEntry>,
    pub blocked: Vec<UpdateCheckEntry>,
    pub up_to_date: Vec<UpdateCheckEntry>,
    pub incompatible: Vec<UpdateCheckEntry>,
    pub unmatched_local: Vec<String>,
    pub from_cache: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallMetaInput {
    #[serde(default = "default_item_kind")]
    pub item_kind: String,
    pub forge_id: Option<i64>,
    pub guid: Option<String>,
    pub name: String,
    pub slug: Option<String>,
    pub author: Option<String>,
    pub version: String,
    pub version_id: Option<i64>,
    pub summary: Option<String>,
    pub thumbnail_url: Option<String>,
    pub detail_url: Option<String>,
    pub spt_constraint: Option<String>,
    pub fika_compat: Option<String>,
    pub source: String,
    pub dependencies: Vec<ModDependencyRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeInstallPlan {
    pub mod_detail: ForgeModSummary,
    pub version: ForgeModVersion,
    pub dependencies: Vec<ForgeDependencyItem>,
    pub file_tree: Option<ForgeFileTree>,
    pub conflicts: Vec<InstallConflict>,
    pub running: RunningProcesses,
    pub existing_mod_id: Option<String>,
    #[serde(default = "default_unknown")]
    pub spt_compat: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheStats {
    pub api_entries: usize,
    pub backups_bytes: u64,
    pub db_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeApiStatus {
    pub requests_last_minute: usize,
    pub minute_limit: usize,
    pub uncached_last_24h: usize,
    pub daily_limit: usize,
    pub daily_guard: usize,
    pub daily_warn: usize,
    pub cooldown_until: Option<u64>,
    pub cooldown_kind: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModProfile {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub enabled_mod_ids: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSwitchResult {
    pub profile_id: i64,
    pub profile_name: String,
    pub enabled_count: usize,
    pub disabled_count: usize,
    #[serde(default)]
    pub moved_files: usize,
    #[serde(default)]
    pub missing_count: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportedModEntry {
    pub item_kind: String,
    pub forge_id: Option<i64>,
    pub guid: Option<String>,
    pub name: String,
    pub version: String,
    pub version_id: Option<i64>,
    pub enabled: bool,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModlistExport {
    pub schema: String,
    pub exported_at: String,
    pub spt_version: Option<String>,
    pub mods: Vec<ExportedModEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportModlistItem {
    pub entry: ExportedModEntry,
    pub status: String,
    pub installed_mod_id: Option<String>,
    pub reason: Option<String>,
    pub fika_compat: Option<String>,
    pub spt_compat: Option<String>,
    pub content_length: Option<u64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportModlistPlan {
    pub pack_name: Option<String>,
    pub spt_version: Option<String>,
    pub fika_requested: Option<bool>,
    pub items: Vec<ImportModlistItem>,
    pub dependencies: Vec<ForgeDependencyItem>,
    pub total_download_bytes: u64,
    pub running: RunningProcesses,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeAddonSummary {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub teaser: Option<String>,
    pub thumbnail: Option<String>,
    pub downloads: i64,
    pub detail_url: Option<String>,
    pub mod_id: Option<i64>,
    pub parent_mod_name: Option<String>,
    pub owner_name: String,
    pub is_detached: bool,
    pub latest_version: Option<ForgeAddonVersion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeAddonVersion {
    pub id: i64,
    pub version: String,
    pub description: Option<String>,
    pub link: Option<String>,
    pub content_length: Option<u64>,
    pub mod_version_constraint: Option<String>,
    pub downloads: i64,
    pub published_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeAddonDetail {
    pub summary: ForgeAddonSummary,
    pub description_html: String,
    pub image_urls: Vec<String>,
    pub license: Option<ForgeLicense>,
    pub source_code_links: Vec<ForgeSourceLink>,
    pub versions: Vec<ForgeAddonVersion>,
    pub from_cache: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeAddonSearchResponse {
    pub items: Vec<ForgeAddonSummary>,
    pub current_page: u32,
    pub last_page: u32,
    pub total: u64,
    pub per_page: u32,
    pub from_cache: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogSourceInfo {
    pub id: String,
    pub label: String,
    pub path: String,
    pub size: u64,
    pub modified_at: u64,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogContentResponse {
    pub source: LogSourceInfo,
    pub lines: Vec<String>,
    pub truncated: bool,
    pub error_count: usize,
    pub warn_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelinkModResult {
    pub matched: bool,
    pub mod_record: Option<InstalledMod>,
    pub confidence: String,
    pub missing_dependencies: Vec<ForgeDependencyItem>,
}
