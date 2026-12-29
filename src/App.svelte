<script lang="ts">
  import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { Upload, X, AlertTriangle } from "@lucide/svelte";

  import {
    api,
    type AppSettings,
    type AppUpdateInfo,
    type ConflictEntry,
    type ForgeApiStatus,
    type ForgeDependencyItem,
    type ImportModlistPlan,
    type InstallMetaInput,
    type InstallProgressEvent,
    type InstalledMod,
    type ModProfile,
    type RunningProcesses,
    type SptInspection,
    type UpdateCheckEntry,
    type UpdatesResponse,
  } from "./lib/api/backend";
  import { getDict, translateError, type Lang } from "./lib/i18n";

  import Sidebar, { type PageId } from "./lib/components/Sidebar.svelte";
  import WelcomeSetup from "./lib/components/WelcomeSetup.svelte";
  import LibraryView from "./lib/components/LibraryView.svelte";
  import DiscoverView from "./lib/components/DiscoverView.svelte";
  import ModDetailView from "./lib/components/ModDetailView.svelte";
  import AddonDetailView from "./lib/components/AddonDetailView.svelte";
  import UpdatesView from "./lib/components/UpdatesView.svelte";
  import LogsView from "./lib/components/LogsView.svelte";
  import SettingsView from "./lib/components/SettingsView.svelte";
  import InstallModal, { type InstallModalPayload } from "./lib/components/InstallModal.svelte";
  import AiPackModal from "./lib/components/AiPackModal.svelte";
  import Lightbox from "./lib/components/Lightbox.svelte";
  import ToastHost, { type ToastItem } from "./lib/components/ToastHost.svelte";
  import ProgressBar from "./lib/components/ProgressBar.svelte";
  import { formatBytes } from "./lib/utils/format";

  let settings = $state<AppSettings | null>(null);
  let inspection = $state<SptInspection | null>(null);
  let activePage = $state<PageId>("installed");
  let detailModId = $state<number | null>(null);
  let detailAddonId = $state<number | null>(null);

  let installedMods = $state<InstalledMod[]>([]);
  let profiles = $state<ModProfile[]>([]);
  let activeProfileId = $state<number | null>(null);
  let selectedProfileId = $state(0);
  let profilesInitialized = false;
  let buildBusy = $state(false);
  let conflicts = $state<ConflictEntry[]>([]);
  let running = $state<RunningProcesses>({ server: false, launcher: false, game: false });
  let forgeApiStatus = $state<ForgeApiStatus | null>(null);

  let importPlan = $state<ImportModlistPlan | null>(null);
  let importSelected = $state<Record<string, boolean>>({});
  let importSaveProfile = $state(false);
  let importProfileName = $state("");
  let importBusy = $state(false);
  let showAiPack = $state(false);
  let aiPackBusy = $state(false);
  let appUpdate = $state<AppUpdateInfo | null>(null);

  let updatesData = $state<UpdatesResponse | null>(null);
  let updatesLoading = $state(false);
  let updatingId = $state<string | null>(null);
  let updatingAll = $state(false);

  let busyModId = $state<string | null>(null);
  let quickInstallingKey = $state<string | null>(null);
  let installPayload = $state<InstallModalPayload | null>(null);
  let installBusy = $state(false);
  let installProgress = $state<InstallProgressEvent | null>(null);
  let progressClearTimer: number | null = null;
  let draggingZip = $state(false);

  let lightbox = $state<{ images: string[]; index: number } | null>(null);
  let toasts = $state<ToastItem[]>([]);
  let nextToastId = 1;

  const lang = $derived<Lang>(settings?.language === "ru" ? "ru" : "en");
  const dict = $derived(getDict(lang));
  const effectiveVersion = $derived(
    settings?.sptVersionOverride?.trim() || inspection?.detectedVersion || null
  );
  const activeConflictCount = $derived(conflicts.filter((c) => c.active).length);
  const hasForgeMods = $derived(installedMods.some((m) => m.itemKind === "mod" && m.forgeId !== null));

  const forgeLimitBanner = $derived.by<{ severity: "fault" | "warn"; text: string } | null>(() => {
    const st = forgeApiStatus;
    if (!st) return null;
    const nowSec = Math.floor(Date.now() / 1000);
    if (st.cooldownKind === "403" && st.cooldownUntil && st.cooldownUntil > nowSec) {
      const mins = Math.max(1, Math.ceil((st.cooldownUntil - nowSec) / 60));
      return {
        severity: "fault",
        text: dict.forgeLimit.cooldown403.replace("{mins}", String(mins)),
      };
    }
    if (st.cooldownKind === "429" && st.cooldownUntil && st.cooldownUntil > nowSec) {
      const mins = Math.max(1, Math.ceil((st.cooldownUntil - nowSec) / 60));
      return {
        severity: "warn",
        text: dict.forgeLimit.cooldown429.replace("{mins}", String(mins)),
      };
    }
    if (st.cooldownKind === "daily_guard" || st.uncachedLast24h >= st.dailyGuard) {
      return {
        severity: "fault",
        text: dict.forgeLimit.dailyGuard
          .replace("{used}", String(st.uncachedLast24h))
          .replace("{limit}", String(st.dailyLimit)),
      };
    }
    if (st.uncachedLast24h >= st.dailyWarn) {
      return {
        severity: "warn",
        text: dict.forgeLimit.dailyWarn
          .replace("{used}", String(st.uncachedLast24h))
          .replace("{limit}", String(st.dailyLimit))
          .replace("{guard}", String(st.dailyGuard)),
      };
    }
    return null;
  });

  function notify(kind: ToastItem["kind"], text: string) {
    const id = nextToastId++;
    toasts = [...toasts, { id, kind, text }];
    window.setTimeout(() => {
      toasts = toasts.filter((t) => t.id !== id);
    }, 4500);
  }

  function dismissToast(id: number) {
    toasts = toasts.filter((t) => t.id !== id);
  }

  async function refreshLibrary() {
    try {
      const [mods, confs, profs, freshSettings] = await Promise.all([
        api.listInstalledMods(),
        api.listConflicts(),
        api.listProfiles(),
        api.getSettings(),
      ]);
      installedMods = mods;
      conflicts = confs;
      profiles = profs;
      settings = freshSettings;
      const nextActive = freshSettings.activeProfileId ?? null;
      activeProfileId =
        nextActive && profs.some((p) => p.id === nextActive) ? nextActive : null;
      if (!profilesInitialized) {
        profilesInitialized = true;
        selectedProfileId = activeProfileId ?? 0;
      } else if (selectedProfileId > 0 && !profs.some((p) => p.id === selectedProfileId)) {
        selectedProfileId = activeProfileId ?? 0;
      }
    } catch (e) {
      notify("error", translateError(lang, e));
    }
  }

  async function refreshProcesses() {
    try {
      running = await api.getRunningProcesses();
    } catch {
      // ignore transient poll failures
    }
  }

  async function refreshForgeStatus() {
    try {
      forgeApiStatus = await api.getForgeApiStatus();
    } catch {
      // ignore transient poll failures
    }
  }

  async function boot() {
    try {
      const s = await api.getSettings();
      settings = s;
      if (s.sptRoot) {
        inspection = await api.inspectSptPath(s.sptRoot);
      }
      await Promise.all([refreshLibrary(), refreshProcesses(), refreshForgeStatus()]);
      // Silent one-shot update check on startup; ignores offline errors cleanly.
      api.checkAppUpdate().then((info) => (appUpdate = info)).catch(() => {});
    } catch (e) {
      notify("error", String(e));
    }
  }

  $effect(() => {
    boot();
    const timer = window.setInterval(refreshProcesses, 4000);
    const apiStatusTimer = window.setInterval(refreshForgeStatus, 10000);
    let unlisten: (() => void) | undefined;
    let unlistenProgress: (() => void) | undefined;

    listen<InstallProgressEvent>("install-progress", (event) => {
      const p = event.payload;
      if (progressClearTimer !== null) {
        window.clearTimeout(progressClearTimer);
        progressClearTimer = null;
      }
      if (p.phase === "error") {
        installProgress = null;
        return;
      }
      installProgress = p;
      if (p.phase === "done") {
        progressClearTimer = window.setTimeout(() => {
          installProgress = null;
          progressClearTimer = null;
        }, 1200);
      }
    })
      .then((fn) => {
        unlistenProgress = fn;
      })
      .catch(() => {});

    getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === "over" || event.payload.type === "enter") {
          draggingZip = true;
        } else if (event.payload.type === "leave") {
          draggingZip = false;
        } else if (event.payload.type === "drop") {
          draggingZip = false;
          const zip = event.payload.paths.find((p) => {
            const lower = p.toLowerCase();
            return lower.endsWith(".zip") || lower.endsWith(".7z");
          });
          const json = event.payload.paths.find((p) => p.toLowerCase().endsWith(".json"));
          if (settings?.onboardingDone) {
            if (zip) {
              handleLocalZipPath(zip);
            } else if (json) {
              handleImportModlistPath(json);
            }
          }
        }
      })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});

    return () => {
      window.clearInterval(timer);
      window.clearInterval(apiStatusTimer);
      if (progressClearTimer !== null) window.clearTimeout(progressClearTimer);
      unlisten?.();
      unlistenProgress?.();
    };
  });

  async function saveSettings(next: AppSettings) {
    const prevRoot = settings?.sptRoot ?? null;
    const prevOverride = settings?.sptVersionOverride ?? null;
    const saved = await api.saveSettings(next);
    settings = saved;
    if (saved.sptRoot) {
      inspection = await api.inspectSptPath(saved.sptRoot);
    }
    if (saved.sptRoot !== prevRoot || saved.sptVersionOverride !== prevOverride) {
      updatesData = null;
      await refreshLibrary();
    }
  }

  async function switchLanguage(nextLang: "en" | "ru") {
    if (!settings) return;
    await saveSettings({ ...settings, language: nextLang });
  }

  async function handleOnboardingComplete(saved: AppSettings) {
    settings = saved;
    if (saved.sptRoot) {
      inspection = await api.inspectSptPath(saved.sptRoot);
    }
    await refreshLibrary();
    activePage = "installed";
  }

  async function handleLaunchServer() {
    try {
      await api.launchServer();
      notify("info", dict.nav.serverRunning);
      window.setTimeout(refreshProcesses, 1000);
    } catch (e) {
      notify("error", translateError(lang, e));
    }
  }

  async function handleLaunchLauncher() {
    try {
      await api.launchLauncher();
      notify("info", dict.nav.launcherRunning);
      window.setTimeout(refreshProcesses, 1000);
    } catch (e) {
      notify("error", translateError(lang, e));
    }
  }

  async function handlePickZip() {
    const selected = await openDialog({
      multiple: false,
      filters: [{ name: "Mod archive", extensions: ["zip", "7z"] }],
    });
    if (typeof selected === "string" && selected) {
      await handleLocalZipPath(selected);
    }
  }

  async function handleLocalZipPath(zipPath: string) {
    try {
      const plan = await api.inspectLocalArchive(zipPath);
      installPayload = { kind: "local", plan };
    } catch (e) {
      notify("error", translateError(lang, e));
    }
  }

  async function handleRequestForgeInstall(modId: number, versionId: number) {
    quickInstallingKey = `mod:${modId}`;
    try {
      const plan = await api.getForgeInstallPlan(modId, versionId);
      installPayload = { kind: "forge", plan };
    } catch (e) {
      notify("error", translateError(lang, e));
    } finally {
      quickInstallingKey = null;
    }
  }

  async function handleQuickInstallAddon(addonId: number, versionId: number) {
    quickInstallingKey = `addon:${addonId}`;
    installBusy = true;
    try {
      const res = await api.installForgeAddon(addonId, versionId, true);
      await refreshLibrary();
      notify("success", `${dict.installModal.installSuccess}: ${res.modRecord.name}`);
    } catch (e) {
      notify("error", translateError(lang, e));
    } finally {
      installBusy = false;
      quickInstallingKey = null;
    }
  }

  async function handleConfirmForgeInstall(opts: {
    modId: number;
    versionId: number;
    installDeps: boolean;
    overwriteConflicts: boolean;
  }) {
    installBusy = true;
    try {
      const results = await api.installForgeMod(
        opts.modId,
        opts.versionId,
        opts.installDeps,
        opts.overwriteConflicts
      );
      installPayload = null;
      await refreshLibrary();
      updatesData = null;
      const last = results[results.length - 1];
      if (results.length > 1) {
        notify("success", `${dict.installModal.installSuccessMulti}: ${results.length}`);
      } else if (last) {
        notify("success", `${dict.installModal.installSuccess}: ${last.modRecord.name}`);
      }
    } catch (e) {
      notify("error", translateError(lang, e));
    } finally {
      installBusy = false;
    }
  }

  async function handleConfirmLocalInstall(opts: {
    zipPath: string;
    meta: InstallMetaInput;
    depsToInstall: ForgeDependencyItem[];
    overwriteConflicts: boolean;
  }) {
    installBusy = true;
    try {
      const results = await api.installLocalArchive(
        opts.zipPath,
        opts.meta,
        opts.depsToInstall,
        opts.overwriteConflicts
      );
      installPayload = null;
      await refreshLibrary();
      updatesData = null;
      const last = results[results.length - 1];
      if (results.length > 1) {
        notify("success", `${dict.installModal.installSuccessMulti}: ${results.length}`);
      } else if (last) {
        notify("success", `${dict.installModal.installSuccess}: ${last.modRecord.name}`);
      }
    } catch (e) {
      notify("error", translateError(lang, e));
    } finally {
      installBusy = false;
    }
  }

  async function handleToggleMod(modId: string, enabled: boolean) {
    busyModId = modId;
    try {
      await api.setModEnabled(modId, enabled);
      await refreshLibrary();
      notify("success", enabled ? dict.library.enabledToast : dict.library.disabledToast);
    } catch (e) {
      notify("error", translateError(lang, e));
    } finally {
      busyModId = null;
    }
  }

  async function handleRemoveMod(modId: string, removeConfigs: boolean) {
    busyModId = modId;
    try {
      const res = await api.removeMod(modId, removeConfigs);
      await refreshLibrary();
      updatesData = null;
      const note =
        res.preservedFiles.length > 0
          ? ` (${dict.library.preservedNote}: ${res.preservedFiles.length})`
          : "";
      notify("success", `${dict.library.removedToast}${note}`);
    } catch (e) {
      notify("error", translateError(lang, e));
    } finally {
      busyModId = null;
    }
  }

  async function handleCheckUpdates(force: boolean) {
    updatesLoading = true;
    try {
      updatesData = await api.checkModUpdates(force);
    } catch (e) {
      notify("error", translateError(lang, e));
    } finally {
      updatesLoading = false;
    }
  }

  async function handleUpdateOne(entry: UpdateCheckEntry) {
    if (!entry.targetVersionId) return;
    updatingId = entry.installedModId;
    try {
      await api.installForgeMod(entry.forgeId, entry.targetVersionId, true, true);
      await refreshLibrary();
      await handleCheckUpdates(true);
      notify("success", `${dict.updates.updatedToast}: ${entry.name}`);
    } catch (e) {
      notify("error", translateError(lang, e));
    } finally {
      updatingId = null;
    }
  }

  async function handleUpdateAll() {
    if (!updatesData || updatesData.updates.length === 0) return;
    updatingAll = true;
    try {
      for (const entry of updatesData.updates) {
        if (!entry.targetVersionId) continue;
        updatingId = entry.installedModId;
        await api.installForgeMod(entry.forgeId, entry.targetVersionId, true, true);
      }
      await refreshLibrary();
      await handleCheckUpdates(true);
      notify("success", dict.updates.updatedToast);
    } catch (e) {
      notify("error", translateError(lang, e));
    } finally {
      updatingId = null;
      updatingAll = false;
    }
  }

  async function handleRelinkMod(modId: string) {
    busyModId = modId;
    try {
      const res = await api.relinkLocalMod(modId);
      await refreshLibrary();
      if (!res.matched) {
        notify("info", dict.library.relinkNotFound);
      } else if (res.missingDependencies.length > 0) {
        const names = res.missingDependencies.map((d) => d.name).join(", ");
        notify("warn", `${dict.library.relinkSuccess}. ${dict.library.relinkMissingDeps} ${names}`);
      } else {
        notify("success", `${dict.library.relinkSuccess}: ${res.modRecord?.name ?? ""}`);
      }
    } catch (e) {
      notify("error", translateError(lang, e));
    } finally {
      busyModId = null;
    }
  }

  async function handleSetModVersion(modId: string, version: string) {
    try {
      await api.setModVersion(modId, version);
      await refreshLibrary();
      updatesData = null;
      notify("success", dict.library.versionUpdatedToast);
    } catch (e) {
      notify("error", translateError(lang, e));
    }
  }

  async function handleScanExistingMods() {
    try {
      return await api.scanExistingMods();
    } catch (e) {
      notify("error", translateError(lang, e));
      throw e;
    }
  }

  async function handleAdoptExistingMods(keys: string[]) {
    try {
      const res = await api.adoptExistingMods(keys);
      await refreshLibrary();
      updatesData = null;
      notify("success", `${dict.library.scanDoneToast}: ${res.adopted.length}`);
    } catch (e) {
      notify("error", translateError(lang, e));
      throw e;
    }
  }

  function formatBuildAppliedToast(res: {
    profileName: string;
    enabledCount: number;
    disabledCount: number;
    movedFiles: number;
    missingCount: number;
  }): string {
    const parts: string[] = [];
    if (res.enabledCount > 0) parts.push(`+${res.enabledCount} ${dict.library.filterEnabled.toLowerCase()}`);
    if (res.disabledCount > 0) parts.push(`−${res.disabledCount} ${dict.library.filterDisabled.toLowerCase()}`);
    const filesPart = `${dict.library.profileAppliedFiles}: ${res.movedFiles}`;
    const missingPart =
      res.missingCount > 0 ? `, ${dict.library.profileMissingHint}: ${res.missingCount}` : "";
    const detail = parts.length > 0 ? `${parts.join(", ")}, ${filesPart}` : filesPart;
    return `${dict.library.profileApplied}: ${res.profileName} (${detail}${missingPart})`;
  }

  async function handleSaveProfile(
    name: string,
    description: string | undefined,
    modIds: string[],
    applyAfter: boolean
  ) {
    buildBusy = true;
    try {
      const saved = await api.saveProfile(name, description, modIds);
      selectedProfileId = saved.id;
      if (applyAfter) {
        const res = await api.applyProfile(saved.id);
        await refreshLibrary();
        if (res.errors.length > 0) {
          notify("warn", `${res.profileName}: ${res.errors[0]}`);
        } else {
          notify("success", formatBuildAppliedToast(res));
        }
      } else {
        await refreshLibrary();
        notify("success", `${dict.library.profileSaved}: ${saved.name}`);
      }
    } catch (e) {
      notify("error", translateError(lang, e));
    } finally {
      buildBusy = false;
    }
  }

  async function handleUpdateProfile(
    profileId: number,
    name: string,
    description: string | undefined,
    modIds: string[],
    applyAfter: boolean
  ) {
    buildBusy = true;
    try {
      const updated = await api.updateProfile(profileId, name, description, modIds);
      selectedProfileId = updated.id;
      if (applyAfter) {
        const res = await api.applyProfile(updated.id);
        await refreshLibrary();
        if (res.errors.length > 0) {
          notify("warn", `${res.profileName}: ${res.errors[0]}`);
        } else {
          notify("success", formatBuildAppliedToast(res));
        }
      } else {
        await refreshLibrary();
        notify("success", `${dict.library.profileUpdated}: ${updated.name}`);
      }
    } catch (e) {
      notify("error", translateError(lang, e));
    } finally {
      buildBusy = false;
    }
  }

  async function handleApplyProfile(profileId: number) {
    buildBusy = true;
    try {
      const res = await api.applyProfile(profileId);
      selectedProfileId = res.profileId;
      await refreshLibrary();
      if (res.errors.length > 0) {
        notify("warn", `${res.profileName}: ${res.errors[0]}`);
      } else {
        notify("success", formatBuildAppliedToast(res));
      }
    } catch (e) {
      notify("error", translateError(lang, e));
    } finally {
      buildBusy = false;
    }
  }

  async function handleDeleteProfile(profileId: number) {
    buildBusy = true;
    try {
      await api.deleteProfile(profileId);
      if (selectedProfileId === profileId) selectedProfileId = 0;
      if (activeProfileId === profileId) activeProfileId = null;
      await refreshLibrary();
    } catch (e) {
      notify("error", translateError(lang, e));
    } finally {
      buildBusy = false;
    }
  }

  async function handleExportModlist() {
    const dest = await saveDialog({
      defaultPath: "spt-modlist.json",
      filters: [{ name: "JSON", extensions: ["json"] }],
    });
    if (!dest) return;
    try {
      const count = await api.exportModlist(dest);
      notify("success", `${dict.library.exportedToast} (${count})`);
    } catch (e) {
      notify("error", translateError(lang, e));
    }
  }

  function openImportPlan(plan: ImportModlistPlan) {
    const sel: Record<string, boolean> = {};
    for (const item of plan.items) {
      const key = `${item.entry.itemKind}-${item.entry.forgeId ?? item.entry.name}`;
      sel[key] = item.status === "available" && item.entry.forgeId !== null;
    }
    importSelected = sel;
    importProfileName = plan.packName ?? "";
    importSaveProfile = Boolean(plan.packName);
    importPlan = plan;
  }

  async function handleImportModlistPath(src: string) {
    try {
      const plan = await api.previewImportModlist(src);
      openImportPlan(plan);
    } catch (e) {
      notify("error", translateError(lang, e));
    }
  }

  async function handleImportModlist() {
    const src = await openDialog({
      multiple: false,
      filters: [{ name: "JSON", extensions: ["json"] }],
    });
    if (typeof src !== "string" || !src) return;
    await handleImportModlistPath(src);
  }

  async function handleValidateAiPack(raw: string) {
    aiPackBusy = true;
    try {
      const plan = await api.previewImportModlistJson(raw);
      showAiPack = false;
      openImportPlan(plan);
    } catch (e) {
      notify("error", translateError(lang, e));
    } finally {
      aiPackBusy = false;
    }
  }

  async function handleConfirmImport() {
    if (!importPlan) return;
    const toInstall = importPlan.items.filter((i) => {
      const key = `${i.entry.itemKind}-${i.entry.forgeId ?? i.entry.name}`;
      return i.status === "available" && i.entry.forgeId !== null && importSelected[key];
    });
    const wantedProfileName = importSaveProfile ? importProfileName.trim() : "";
    const packModIds: string[] = [];
    for (const item of importPlan.items) {
      if (item.installedModId) packModIds.push(item.installedModId);
    }
    importBusy = true;
    let okCount = 0;
    const failures: string[] = [];
    try {
      for (const item of toInstall) {
        try {
          if (item.entry.itemKind === "addon") {
            const res = await api.installForgeAddon(
              item.entry.forgeId!,
              item.entry.versionId ?? undefined,
              true
            );
            packModIds.push(res.modRecord.id);
          } else {
            const results = await api.installForgeMod(
              item.entry.forgeId!,
              item.entry.versionId ?? undefined,
              true,
              true
            );
            for (const r of results) packModIds.push(r.modRecord.id);
          }
          okCount += 1;
        } catch (e) {
          failures.push(`${item.entry.name}: ${translateError(lang, e)}`);
        }
      }
      if (wantedProfileName && packModIds.length > 0) {
        try {
          const saved = await api.saveProfile(wantedProfileName, undefined, [...new Set(packModIds)]);
          selectedProfileId = saved.id;
        } catch (e) {
          failures.push(translateError(lang, e));
        }
      }
      importPlan = null;
      await refreshLibrary();
      updatesData = null;
      if (failures.length > 0) {
        const summary = failures.slice(0, 3).join("; ");
        const more = failures.length > 3 ? ` (+${failures.length - 3})` : "";
        notify("warn", `${dict.library.importPartialWarn} (${okCount}/${toInstall.length}). ${summary}${more}`);
      } else {
        notify("success", `${dict.library.importDone}: ${okCount}`);
      }
    } finally {
      importBusy = false;
    }
  }

  async function handleInstallAddon(addonId: number, versionId: number) {
    installBusy = true;
    try {
      const res = await api.installForgeAddon(addonId, versionId, true);
      await refreshLibrary();
      notify("success", `${dict.installModal.installSuccess}: ${res.modRecord.name}`);
    } catch (e) {
      notify("error", translateError(lang, e));
    } finally {
      installBusy = false;
    }
  }

  function openForgeMod(forgeId: number) {
    detailAddonId = null;
    detailModId = forgeId;
    activePage = "discover";
  }

  function openForgeAddon(addonId: number) {
    detailModId = null;
    detailAddonId = addonId;
    activePage = "discover";
  }

  function handleNavigate(page: PageId) {
    if (page !== "discover" || detailModId !== null || detailAddonId !== null) {
      detailModId = null;
      detailAddonId = null;
    }
    activePage = page;
  }
</script>

<!-- An AI agent may have changed the library through the MCP server in the meantime. -->
<svelte:window onfocus={() => { if (settings?.sptRoot && !busyModId) void refreshLibrary(); }} />

{#if !settings}
  <div class="boot-screen"></div>
{:else if !settings.onboardingDone || !settings.sptRoot}
  <WelcomeSetup
    {dict}
    {lang}
    initialSettings={settings}
    onLanguageChange={switchLanguage}
    onComplete={handleOnboardingComplete}
  />
{:else}
  <div class="app-shell">
    <Sidebar
      {dict}
      {lang}
      {activePage}
      installedCount={installedMods.length}
      updatesCount={updatesData?.updates.length ?? 0}
      conflictCount={activeConflictCount}
      sptVersion={effectiveVersion}
      hasSptRoot={Boolean(settings.sptRoot)}
      appUpdateVersion={appUpdate?.updateAvailable ? appUpdate.latestVersion : null}
      {running}
      onNavigate={handleNavigate}
      onLanguageChange={switchLanguage}
      onLaunchServer={handleLaunchServer}
      onLaunchLauncher={handleLaunchLauncher}
    />

    <main class="workspace">
      {#if forgeLimitBanner}
        <div
          class="forge-limit-banner"
          class:is-fault={forgeLimitBanner.severity === "fault"}
          role="status"
        >
          <AlertTriangle size={14} />
          <span class="tabular">{forgeLimitBanner.text}</span>
        </div>
      {/if}
      <div class="workspace-body">
      {#if activePage === "installed"}
        <LibraryView
          {dict}
          {lang}
          mods={installedMods}
          {profiles}
          {activeProfileId}
          {selectedProfileId}
          {conflicts}
          {running}
          {busyModId}
          {buildBusy}
          onSelectProfile={(id) => (selectedProfileId = id)}
          onPickZip={handlePickZip}
          onOpenDiscover={() => handleNavigate("discover")}
          onOpenForgeMod={openForgeMod}
          onOpenForgeAddon={openForgeAddon}
          onToggleMod={handleToggleMod}
          onLoadDependents={api.getModDependents}
          onLoadFiles={api.getModFilesList}
          onRemoveMod={handleRemoveMod}
          onRelinkMod={handleRelinkMod}
          onSetVersion={handleSetModVersion}
          onSaveProfile={handleSaveProfile}
          onUpdateProfile={handleUpdateProfile}
          onApplyProfile={handleApplyProfile}
          onDeleteProfile={handleDeleteProfile}
          onExportModlist={handleExportModlist}
          onImportModlist={handleImportModlist}
          onOpenAiPack={() => (showAiPack = true)}
          onScanExisting={handleScanExistingMods}
          onAdoptExisting={handleAdoptExistingMods}
        />
      {:else if activePage === "discover"}
        {#if detailAddonId !== null}
          <AddonDetailView
            {dict}
            {lang}
            addonId={detailAddonId}
            autoTranslate={settings.autoTranslate !== false}
            installedAddon={installedMods.find((m) => m.itemKind === "addon" && m.forgeId === detailAddonId)}
            installing={installBusy}
            onBack={() => (detailAddonId = null)}
            onInstallAddon={handleInstallAddon}
            onOpenParentMod={openForgeMod}
            onOpenLightbox={(images, index) => (lightbox = { images, index })}
          />
        {:else if detailModId !== null}
          <ModDetailView
            {dict}
            {lang}
            modId={detailModId}
            autoTranslate={settings.autoTranslate !== false}
            installedMod={installedMods.find((m) => m.itemKind === "mod" && m.forgeId === detailModId)}
            installing={installBusy}
            onBack={() => (detailModId = null)}
            onRequestInstall={handleRequestForgeInstall}
            onOpenAddon={openForgeAddon}
            onOpenLightbox={(images, index) => (lightbox = { images, index })}
          />
        {:else}
          <DiscoverView
            {dict}
            {lang}
            sptVersion={effectiveVersion}
            defaultFikaOnly={settings.fikaOnly}
            autoTranslate={settings.autoTranslate !== false}
            {installedMods}
            {quickInstallingKey}
            onSelectMod={(id) => {
              detailAddonId = null;
              detailModId = id;
            }}
            onSelectAddon={(id) => {
              detailModId = null;
              detailAddonId = id;
            }}
            onQuickInstallMod={handleRequestForgeInstall}
            onQuickInstallAddon={handleQuickInstallAddon}
          />
        {/if}
      {:else if activePage === "updates"}
        <UpdatesView
          {dict}
          data={updatesData}
          loading={updatesLoading}
          {updatingId}
          {updatingAll}
          {hasForgeMods}
          onCheck={handleCheckUpdates}
          onUpdateOne={handleUpdateOne}
          onUpdateAll={handleUpdateAll}
          onOpenForgeMod={openForgeMod}
        />
      {:else if activePage === "logs"}
        <LogsView
          {dict}
          {lang}
          onNotify={notify}
        />
      {:else}
        <SettingsView
          {dict}
          {lang}
          {settings}
          {inspection}
          {appUpdate}
          onAppUpdateChange={(info) => (appUpdate = info)}
          onSaveSettings={saveSettings}
          onNotify={notify}
        />
      {/if}
      </div>
    </main>

    {#if draggingZip}
      <div class="drop-overlay">
        <div class="drop-frame">
          <Upload size={40} strokeWidth={1.6} />
          <h2>{dict.library.dropTitle}</h2>
          <p>{dict.library.dropHint}</p>
        </div>
      </div>
    {/if}
  </div>
{/if}

{#if installPayload}
  <InstallModal
    {dict}
    {lang}
    payload={installPayload}
    busy={installBusy}
    progress={installProgress}
    onCancel={() => !installBusy && (installPayload = null)}
    onConfirmForge={handleConfirmForgeInstall}
    onConfirmLocal={handleConfirmLocalInstall}
  />
{/if}

{#if installProgress && !installPayload}
  <div class="progress-dock" role="status" aria-live="polite">
    <ProgressBar {dict} {lang} progress={installProgress} compact />
  </div>
{/if}

{#if lightbox}
  <Lightbox
    images={lightbox.images}
    index={lightbox.index}
    onClose={() => (lightbox = null)}
    onChangeIndex={(i) => lightbox && (lightbox = { ...lightbox, index: i })}
  />
{/if}

{#if showAiPack}
  <AiPackModal
    {dict}
    {lang}
    sptVersion={effectiveVersion}
    defaultFikaOnly={settings?.fikaOnly ?? false}
    installedMods={installedMods}
    busy={aiPackBusy}
    onClose={() => !aiPackBusy && (showAiPack = false)}
    onValidateJson={handleValidateAiPack}
    onPickFile={() => {
      showAiPack = false;
      handleImportModlist();
    }}
  />
{/if}

{#if importPlan}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="modal-backdrop" onclick={() => !importBusy && (importPlan = null)}>
    <div class="modal-panel imp-modal" role="dialog" aria-modal="true" tabindex="-1" onclick={(e) => e.stopPropagation()}>
      <div class="imp-head">
        <div>
          <h2>{importPlan.packName || dict.library.importTitle}</h2>
          {#if importPlan.totalDownloadBytes > 0}
            <span class="imp-muted tabular">
              {dict.library.importEstSize}: {formatBytes(importPlan.totalDownloadBytes)}
            </span>
          {/if}
        </div>
        <button class="btn btn-ghost btn-icon" disabled={importBusy} onclick={() => (importPlan = null)} aria-label="Close">
          <X size={16} />
        </button>
      </div>
      <div class="imp-body">
        {#if importPlan.items.length === 0}
          <p class="imp-muted">{dict.library.importEmpty}</p>
        {:else}
          {#each importPlan.items as item (`${item.entry.itemKind}-${item.entry.forgeId ?? item.entry.name}`)}
            {@const key = `${item.entry.itemKind}-${item.entry.forgeId ?? item.entry.name}`}
            <div class="imp-row">
              <div class="imp-left">
                {#if item.status === "available" && item.entry.forgeId !== null}
                  <input type="checkbox" bind:checked={importSelected[key]} disabled={importBusy} />
                {/if}
                <div class="imp-info">
                  <div class="imp-title-line">
                    <strong>{item.entry.name}</strong>
                    {#if item.entry.version}
                      <span class="imp-muted tabular">v{item.entry.version}</span>
                    {/if}
                    {#if item.entry.itemKind === "addon"}
                      <span class="tag">{dict.library.addonBadge}</span>
                    {/if}
                  </div>
                  {#if item.reason}
                    <span class="imp-reason">{item.reason}</span>
                  {/if}
                  {#if item.error}
                    <span class="imp-err">{item.error}</span>
                  {/if}
                </div>
              </div>
              <div class="imp-tags">
                {#if importPlan.fikaRequested && item.status === "available" && item.entry.itemKind === "mod" && item.fikaCompat !== "compatible"}
                  <span class="tag tag-warn">{dict.library.importFikaMismatch}</span>
                {/if}
                {#if item.status === "installed"}
                  <span class="tag tag-live">{dict.library.importInstalled}</span>
                {:else if item.status === "available"}
                  <span class="tag tag-accent">{dict.library.importAvailable}</span>
                {:else if item.status === "incompatible"}
                  <span class="tag tag-fault">{dict.library.importIncompatible}</span>
                {:else if item.status === "not_found"}
                  <span class="tag tag-fault">{dict.library.importNotFound}</span>
                {:else}
                  <span class="tag">{dict.library.importLocalOnly}</span>
                {/if}
              </div>
            </div>
          {/each}
        {/if}

        {#if importPlan.dependencies.length > 0}
          <div class="imp-deps">
            <span class="imp-muted">{dict.library.importDepsLabel}:</span>
            <div class="imp-dep-list">
              {#each importPlan.dependencies as dep (dep.id)}
                <span class="tag">
                  {dep.name}
                  {#if dep.latestCompatibleVersion}
                    v{dep.latestCompatibleVersion.version}
                  {/if}
                </span>
              {/each}
            </div>
          </div>
        {/if}
      </div>
      <div class="imp-foot">
        <label class="imp-prof-toggle">
          <input type="checkbox" bind:checked={importSaveProfile} disabled={importBusy} />
          <span>{dict.library.importSaveProfile}</span>
        </label>
        {#if importSaveProfile}
          <input
            class="field imp-prof-input"
            type="text"
            bind:value={importProfileName}
            placeholder={dict.library.profileNamePlaceholder}
            disabled={importBusy}
          />
        {/if}
        <div class="imp-foot-btns">
          <button class="btn btn-secondary" disabled={importBusy} onclick={() => (importPlan = null)}>
            {dict.library.cancel}
          </button>
          <button
            class="btn btn-primary"
            disabled={importBusy || !importPlan.items.some((i) => i.status === "available" && importSelected[`${i.entry.itemKind}-${i.entry.forgeId ?? i.entry.name}`])}
            onclick={handleConfirmImport}
          >
            {importBusy ? dict.installModal.installing : dict.library.importInstallMissing}
          </button>
        </div>
      </div>
    </div>
  </div>
{/if}

<ToastHost {toasts} onDismiss={dismissToast} />

<style>
  .boot-screen {
    width: 100%;
    height: 100%;
    background: var(--surface-chassis);
  }

  .app-shell {
    position: relative;
    width: 100%;
    height: 100%;
    display: flex;
    overflow: hidden;
  }

  .workspace {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--surface-bench);
    overflow: hidden;
  }

  .workspace-body {
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }

  .drop-overlay {
    position: fixed;
    inset: 0;
    z-index: 80;
    background: rgba(15, 18, 16, 0.84);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 36px;
    pointer-events: none;
  }

  .drop-frame {
    width: 100%;
    max-width: 520px;
    padding: 48px 32px;
    border: 2px dashed var(--accent);
    border-radius: var(--radius-lg);
    background: var(--surface-plate);
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 10px;
    color: var(--accent);
  }

  .drop-frame h2 {
    margin: 0;
    font-size: 18px;
    font-weight: 600;
    color: var(--ink-primary);
  }

  .drop-frame p {
    margin: 0;
    font-size: 13px;
    color: var(--ink-secondary);
  }

  .imp-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 15px 20px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .imp-head h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
  }

  .imp-body {
    padding: 14px 20px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 55vh;
  }

  .imp-modal {
    width: min(680px, 94vw);
  }

  .imp-row {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
    padding: 9px 10px;
    background: var(--surface-bench);
    border-radius: var(--radius-sm);
    font-size: 13px;
  }

  .imp-left {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    min-width: 0;
  }

  .imp-left input[type="checkbox"] {
    margin-top: 3px;
  }

  .imp-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .imp-title-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .imp-reason {
    color: var(--ink-secondary);
    font-size: 12px;
  }

  .imp-err {
    color: var(--status-fault);
    font-size: 12px;
  }

  .imp-tags {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 6px;
    flex-shrink: 0;
  }

  .imp-deps {
    margin-top: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .imp-dep-list {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .imp-muted {
    color: var(--ink-muted);
    font-size: 12px;
  }

  .imp-foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 12px 20px;
    border-top: 1px solid var(--border-subtle);
    background: var(--surface-bench);
  }

  .imp-prof-toggle {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--ink-secondary);
    cursor: pointer;
    user-select: none;
  }

  .imp-prof-input {
    min-width: 180px;
    flex: 1;
  }

  .imp-foot-btns {
    display: flex;
    gap: 8px;
    margin-left: auto;
  }

  .progress-dock {
    position: fixed;
    right: 20px;
    bottom: 20px;
    z-index: 85;
    width: min(390px, calc(100vw - 40px));
  }

  .forge-limit-banner {
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 16px;
    font-size: 12.5px;
    background: var(--status-warn-soft);
    border-bottom: 1px solid color-mix(in srgb, var(--status-warn) 38%, transparent);
    color: var(--status-warn);
  }

  .forge-limit-banner.is-fault {
    background: var(--status-fault-soft);
    border-bottom-color: color-mix(in srgb, var(--status-fault) 42%, transparent);
    color: var(--status-fault);
  }
</style>
