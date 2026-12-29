import { invoke } from "@tauri-apps/api/core";

export interface AppSettings {
  language: string;
  sptRoot: string | null;
  sptVersionOverride: string | null;
  fikaOnly: boolean;
  keepArchiveBackups: boolean;
  onboardingDone: boolean;
  autoTranslate?: boolean;
  activeProfileId?: number | null;
}

export interface InstallProgressEvent {
  taskId: string;
  modName: string;
  itemKind: string;
  phase: "downloading" | "extracting" | "installing" | "done" | "error";
  currentItem: number;
  totalItems: number;
  bytesDone: number;
  bytesTotal: number | null;
  filesDone: number;
  filesTotal: number;
  speedBps: number;
  etaSeconds: number | null;
  message: string | null;
}

export interface SptInspection {
  path: string;
  exists: boolean;
  isValidSpt4: boolean;
  isLegacy3x: boolean;
  hasRuntime: boolean;
  hasServerExe: boolean;
  hasLauncherExe: boolean;
  hasEftExe: boolean;
  hasBepinex: boolean;
  hasUserMods: boolean;
  detectedVersion: string | null;
  tarkovVersion: string | null;
}

export interface RunningProcesses {
  server: boolean;
  launcher: boolean;
  game: boolean;
}

export interface ModDependencyRecord {
  forgeId: number | null;
  guid: string | null;
  name: string;
}

export interface ModFileRecord {
  relPath: string;
  sha256: string;
  size: number;
  layer: string;
  isConfig: boolean;
}

export interface InstalledMod {
  id: string;
  itemKind: string;
  forgeId: number | null;
  guid: string | null;
  name: string;
  slug: string | null;
  author: string | null;
  version: string;
  versionId: number | null;
  summary: string | null;
  thumbnailUrl: string | null;
  detailUrl: string | null;
  sptConstraint: string | null;
  fikaCompat: string | null;
  layers: string[];
  fileCount: number;
  enabled: boolean;
  source: string;
  installedAt: string;
  updatedAt: string;
  dependencies: ModDependencyRecord[];
  conflicts: string[];
  sptCompat: string;
}

export interface ConflictEntry {
  relPath: string;
  modIds: string[];
  modNames: string[];
  active: boolean;
}

export interface ArchiveFileEntry {
  rawPath: string;
  relPath: string;
  size: number;
  layer: string;
  isConfig: boolean;
}

export interface ArchiveInspection {
  zipPath: string;
  fileName: string;
  files: ArchiveFileEntry[];
  totalBytes: number;
  layers: string[];
  wrapperStripped: string | null;
}

export interface InstallConflict {
  relPath: string;
  ownerModId: string | null;
  ownerModName: string | null;
  untrackedExisting: boolean;
}

export interface ForgeCategory {
  id: number;
  title: string;
  slug: string;
}

export interface ForgeSptVersion {
  id: number;
  version: string;
  modCount: number;
  colorClass: string | null;
}

export interface ForgeSourceLink {
  url: string;
  label: string;
}

export interface ForgeLicense {
  name: string;
  link: string | null;
}

export interface ForgeModBuild {
  id: number;
  link: string | null;
  contentLength: number | null;
  sptVersionConstraint: string | null;
  verificationStatus: string | null;
}

export interface ForgeModVersion {
  id: number;
  version: string;
  description: string | null;
  link: string | null;
  contentLength: number | null;
  sptVersionConstraint: string | null;
  downloads: number;
  fikaCompatibility: string | null;
  publishedAt: string | null;
  builds: ForgeModBuild[];
  sptCompat?: string;
}

export interface ForgeModSummary {
  id: number;
  guid: string | null;
  name: string;
  slug: string;
  teaser: string | null;
  thumbnail: string | null;
  downloads: number;
  endorsementsCount: number;
  favouritesCount: number;
  detailUrl: string | null;
  fikaCompatibility: boolean;
  featured: boolean;
  ownerName: string;
  ownerAvatar: string | null;
  category: ForgeCategory | null;
  publishedAt: string | null;
  updatedAt: string | null;
  latestVersion: ForgeModVersion | null;
}

export interface ForgeModDetail {
  summary: ForgeModSummary;
  descriptionHtml: string;
  imageUrls: string[];
  license: ForgeLicense | null;
  sourceCodeLinks: ForgeSourceLink[];
  versions: ForgeModVersion[];
  fromCache: boolean;
}

export interface ForgeSearchResponse {
  items: ForgeModSummary[];
  currentPage: number;
  lastPage: number;
  total: number;
  perPage: number;
  fromCache: boolean;
}

export interface ForgeFileTree {
  verifiedAt: string | null;
  fileCount: number;
  truncated: boolean;
  files: string[];
}

export interface ForgeDependencyVersion {
  id: number;
  version: string;
  link: string | null;
  contentLength: number | null;
  fikaCompatibility: string | null;
}

export interface ForgeDependencyItem {
  id: number;
  guid: string | null;
  name: string;
  slug: string;
  conflict: boolean;
  latestCompatibleVersion: ForgeDependencyVersion | null;
  dependencies: ForgeDependencyItem[];
  alreadyInstalled: boolean;
}

export interface LocalMatchResult {
  archive: ArchiveInspection;
  matchedMod: ForgeModSummary | null;
  matchedVersion: ForgeModVersion | null;
  matchConfidence: string;
  dependencies: ForgeDependencyItem[];
  conflicts: InstallConflict[];
  running: RunningProcesses;
  existingModId: string | null;
  sptCompat: string;
}

export interface ForgeInstallPlan {
  modDetail: ForgeModSummary;
  version: ForgeModVersion;
  dependencies: ForgeDependencyItem[];
  fileTree: ForgeFileTree | null;
  conflicts: InstallConflict[];
  running: RunningProcesses;
  existingModId: string | null;
  sptCompat: string;
}

export interface InstallMetaInput {
  itemKind?: string;
  forgeId: number | null;
  guid: string | null;
  name: string;
  slug: string | null;
  author: string | null;
  version: string;
  versionId: number | null;
  summary: string | null;
  thumbnailUrl: string | null;
  detailUrl: string | null;
  sptConstraint: string | null;
  fikaCompat: string | null;
  source: string;
  dependencies: ModDependencyRecord[];
}

export interface InstallResult {
  modRecord: InstalledMod;
  installedFiles: number;
  preservedFiles: string[];
}

export interface ToggleResult {
  modId: string;
  enabled: boolean;
  movedFiles: number;
  dependents: string[];
}

export interface UninstallResult {
  modId: string;
  removedFiles: number;
  preservedFiles: string[];
}

export interface DiskModCandidate {
  key: string;
  name: string;
  relRoot: string;
  layers: string[];
  fileCount: number;
  totalBytes: number;
  sampleFiles: string[];
}

export interface AdoptExistingResult {
  adopted: InstalledMod[];
  skipped: string[];
}

export interface UpdateCheckEntry {
  installedModId: string;
  forgeId: number;
  name: string;
  currentVersion: string;
  targetVersion: string | null;
  targetVersionId: number | null;
  downloadUrl: string | null;
  contentLength: number | null;
  changelog: string | null;
  sptConstraint: string | null;
  reason: string | null;
  thumbnailUrl: string | null;
}

export interface UpdatesResponse {
  sptVersion: string;
  updates: UpdateCheckEntry[];
  blocked: UpdateCheckEntry[];
  upToDate: UpdateCheckEntry[];
  incompatible: UpdateCheckEntry[];
  unmatchedLocal: string[];
  fromCache: boolean;
}

export interface CacheStats {
  apiEntries: number;
  backupsBytes: number;
  dbBytes: number;
}

export interface ForgeApiStatus {
  requestsLastMinute: number;
  minuteLimit: number;
  uncachedLast24h: number;
  dailyLimit: number;
  dailyGuard: number;
  dailyWarn: number;
  cooldownUntil: number | null;
  cooldownKind: string | null;
}

export interface AppPaths {
  appDataDir: string;
  dbPath: string;
  sptRoot: string | null;
  managerFolder: string | null;
}

export interface ForgeSearchParams {
  query?: string;
  sptVersion?: string;
  categoryId?: number;
  fikaOnly?: boolean;
  sort?: string;
  page?: number;
  perPage?: number;
}

export interface ModProfile {
  id: number;
  name: string;
  description: string | null;
  enabledModIds: string[];
  createdAt: string;
  updatedAt: string;
}

export interface ProfileSwitchResult {
  profileId: number;
  profileName: string;
  enabledCount: number;
  disabledCount: number;
  movedFiles: number;
  missingCount: number;
  errors: string[];
}

export interface ExportedModEntry {
  itemKind: string;
  forgeId: number | null;
  guid: string | null;
  name: string;
  version: string;
  versionId: number | null;
  enabled: boolean;
  source: string;
}

export interface ImportModlistItem {
  entry: ExportedModEntry;
  status: string;
  installedModId: string | null;
  reason: string | null;
  fikaCompat: string | null;
  sptCompat: string | null;
  contentLength: number | null;
  error: string | null;
}

export interface ImportModlistPlan {
  packName: string | null;
  sptVersion: string | null;
  fikaRequested: boolean | null;
  items: ImportModlistItem[];
  dependencies: ForgeDependencyItem[];
  totalDownloadBytes: number;
  running: RunningProcesses;
}

export interface ForgeAddonVersion {
  id: number;
  version: string;
  description: string | null;
  link: string | null;
  contentLength: number | null;
  modVersionConstraint: string | null;
  downloads: number;
  publishedAt: string | null;
}

export interface ForgeAddonSummary {
  id: number;
  name: string;
  slug: string;
  teaser: string | null;
  thumbnail: string | null;
  downloads: number;
  detailUrl: string | null;
  modId: number | null;
  parentModName: string | null;
  ownerName: string;
  isDetached: boolean;
  latestVersion: ForgeAddonVersion | null;
}

export interface ForgeAddonDetail {
  summary: ForgeAddonSummary;
  descriptionHtml: string;
  imageUrls: string[];
  license: ForgeLicense | null;
  sourceCodeLinks: ForgeSourceLink[];
  versions: ForgeAddonVersion[];
  fromCache: boolean;
}

export interface ForgeAddonSearchResponse {
  items: ForgeAddonSummary[];
  currentPage: number;
  lastPage: number;
  total: number;
  perPage: number;
  fromCache: boolean;
}

export interface LogSourceInfo {
  id: string;
  label: string;
  path: string;
  size: number;
  modifiedAt: number;
  exists: boolean;
}

export interface LogContentResponse {
  source: LogSourceInfo;
  lines: string[];
  truncated: boolean;
  errorCount: number;
  warnCount: number;
}

export interface RelinkModResult {
  matched: boolean;
  modRecord: InstalledMod | null;
  confidence: string;
  missingDependencies: ForgeDependencyItem[];
}

export interface AppUpdateInfo {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  releaseUrl: string;
  releaseNotes: string;
  publishedAt: string | null;
  installerName: string | null;
  installerUrl: string | null;
  installerSize: number | null;
  checksumUrl: string | null;
}

export const api = {
  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (settings: AppSettings) => invoke<AppSettings>("save_settings", { settings }),
  autoDetectSpt: () => invoke<SptInspection[]>("auto_detect_spt"),
  inspectSptPath: (path: string) => invoke<SptInspection>("inspect_spt_path", { path }),
  getRunningProcesses: () => invoke<RunningProcesses>("get_running_processes"),
  launchServer: () => invoke<void>("launch_server"),
  launchLauncher: () => invoke<void>("launch_launcher"),
  listInstalledMods: () => invoke<InstalledMod[]>("list_installed_mods"),
  scanExistingMods: () => invoke<DiskModCandidate[]>("scan_existing_mods"),
  adoptExistingMods: (keys: string[]) =>
    invoke<AdoptExistingResult>("adopt_existing_mods", { keys }),
  listConflicts: () => invoke<ConflictEntry[]>("list_conflicts"),
  getModDependents: (modId: string) => invoke<string[]>("get_mod_dependents", { modId }),
  getModFilesList: (modId: string) => invoke<ModFileRecord[]>("get_mod_files_list", { modId }),
  setModEnabled: (modId: string, enabled: boolean) =>
    invoke<ToggleResult>("set_mod_enabled", { modId, enabled }),
  removeMod: (modId: string, removeConfigs: boolean) =>
    invoke<UninstallResult>("remove_mod", { modId, removeConfigs }),
  getSptVersions: () => invoke<ForgeSptVersion[]>("get_spt_versions"),
  getForgeCategories: () => invoke<ForgeCategory[]>("get_forge_categories"),
  searchForgeMods: (params: ForgeSearchParams) =>
    invoke<ForgeSearchResponse>("search_forge_mods", { params }),
  getForgeModDetail: (modId: number, forceRefresh = false) =>
    invoke<ForgeModDetail>("get_forge_mod_detail", { modId, forceRefresh }),
  getForgeInstallPlan: (modId: number, versionId?: number) =>
    invoke<ForgeInstallPlan>("get_forge_install_plan", { modId, versionId }),
  installForgeMod: (
    modId: number,
    versionId: number | undefined,
    installDependencies: boolean,
    overwriteConflicts: boolean
  ) =>
    invoke<InstallResult[]>("install_forge_mod", {
      modId,
      versionId,
      installDependencies,
      overwriteConflicts,
    }),
  inspectLocalArchive: (zipPath: string) =>
    invoke<LocalMatchResult>("inspect_local_archive", { zipPath }),
  installLocalArchive: (
    zipPath: string,
    meta: InstallMetaInput,
    dependenciesToInstall: ForgeDependencyItem[],
    overwriteConflicts: boolean
  ) =>
    invoke<InstallResult[]>("install_local_archive", {
      zipPath,
      meta,
      dependenciesToInstall,
      overwriteConflicts,
    }),
  checkModUpdates: (forceRefresh = false) =>
    invoke<UpdatesResponse>("check_mod_updates", { forceRefresh }),
  getForgeApiStatus: () => invoke<ForgeApiStatus>("get_forge_api_status"),
  getCacheStats: () => invoke<CacheStats>("get_cache_stats"),
  clearCache: (clearBackups: boolean) => invoke<CacheStats>("clear_cache", { clearBackups }),
  getAppPaths: () => invoke<AppPaths>("get_app_paths"),
  openFolder: (
    target: "spt_root" | "plugins" | "server_mods" | "app_data" | "logs",
    sourceId?: string
  ) => invoke<void>("open_folder", { target, sourceId }),
  relinkLocalMod: (modId: string) => invoke<RelinkModResult>("relink_local_mod", { modId }),
  listProfiles: () => invoke<ModProfile[]>("list_profiles"),
  saveProfile: (name: string, description?: string, modIds?: string[]) =>
    invoke<ModProfile>("save_profile", { name, description, modIds }),
  updateProfile: (profileId: number, name: string, description: string | undefined, modIds: string[]) =>
    invoke<ModProfile>("update_profile", { profileId, name, description, modIds }),
  deleteProfile: (profileId: number) => invoke<void>("delete_profile", { profileId }),
  applyProfile: (profileId: number) => invoke<ProfileSwitchResult>("apply_profile", { profileId }),
  exportModlist: (destPath: string) => invoke<number>("export_modlist", { destPath }),
  previewImportModlist: (srcPath: string) =>
    invoke<ImportModlistPlan>("preview_import_modlist", { srcPath }),
  previewImportModlistJson: (rawJson: string) =>
    invoke<ImportModlistPlan>("preview_import_modlist_json", { rawJson }),
  searchForgeAddons: (params: {
    query?: string;
    modId?: number;
    sort?: string;
    page?: number;
    perPage?: number;
  }) =>
    invoke<ForgeAddonSearchResponse>("search_forge_addons", {
      query: params.query,
      modId: params.modId,
      sort: params.sort,
      page: params.page,
      perPage: params.perPage,
    }),
  getForgeAddonDetail: (addonId: number, forceRefresh = false) =>
    invoke<ForgeAddonDetail>("get_forge_addon_detail", { addonId, forceRefresh }),
  getForgeAddonFileTree: (addonId: number, versionId: number) =>
    invoke<ForgeFileTree | null>("get_forge_addon_file_tree", { addonId, versionId }),
  installForgeAddon: (addonId: number, versionId: number | undefined, overwriteConflicts: boolean) =>
    invoke<InstallResult>("install_forge_addon", { addonId, versionId, overwriteConflicts }),
  setModVersion: (modId: string, version: string) =>
    invoke<void>("set_mod_version", { modId, version }),
  listLogSources: () => invoke<LogSourceInfo[]>("list_log_sources"),
  readLogSource: (sourceId: string, maxLines = 600) =>
    invoke<LogContentResponse>("read_log_source", { sourceId, maxLines }),
  clearLogSource: (sourceId: string) =>
    invoke<void>("clear_log_source", { sourceId }),
  checkAppUpdate: () => invoke<AppUpdateInfo>("check_app_update"),
  downloadAndInstallAppUpdate: (
    installerName: string,
    installerUrl: string,
    checksumUrl: string
  ) =>
    invoke<void>("download_and_install_app_update", {
      installerName,
      installerUrl,
      checksumUrl,
    }),
  translateTexts: (texts: string[], targetLang: string) =>
    invoke<string[]>("translate_texts", { texts, targetLang }),
};
