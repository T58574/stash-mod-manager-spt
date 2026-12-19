<script lang="ts">
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { Upload } from "@lucide/svelte";

  import {
    api,
    type AppSettings,
    type ConflictEntry,
    type ForgeDependencyItem,
    type InstallMetaInput,
    type InstalledMod,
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
  import UpdatesView from "./lib/components/UpdatesView.svelte";
  import SettingsView from "./lib/components/SettingsView.svelte";
  import InstallModal, { type InstallModalPayload } from "./lib/components/InstallModal.svelte";
  import Lightbox from "./lib/components/Lightbox.svelte";
  import ToastHost, { type ToastItem } from "./lib/components/ToastHost.svelte";

  let settings = $state<AppSettings | null>(null);
  let inspection = $state<SptInspection | null>(null);
  let activePage = $state<PageId>("installed");
  let detailModId = $state<number | null>(null);

  let installedMods = $state<InstalledMod[]>([]);
  let conflicts = $state<ConflictEntry[]>([]);
  let running = $state<RunningProcesses>({ server: false, launcher: false, game: false });

  let updatesData = $state<UpdatesResponse | null>(null);
  let updatesLoading = $state(false);
  let updatingId = $state<string | null>(null);
  let updatingAll = $state(false);

  let busyModId = $state<string | null>(null);
  let installPayload = $state<InstallModalPayload | null>(null);
  let installBusy = $state(false);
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
  const hasForgeMods = $derived(installedMods.some((m) => m.forgeId !== null));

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
      const [mods, confs] = await Promise.all([
        api.listInstalledMods(),
        api.listConflicts(),
      ]);
      installedMods = mods;
      conflicts = confs;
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

  async function boot() {
    try {
      const s = await api.getSettings();
      settings = s;
      if (s.sptRoot) {
        inspection = await api.inspectSptPath(s.sptRoot);
      }
      await Promise.all([refreshLibrary(), refreshProcesses()]);
    } catch (e) {
      notify("error", String(e));
    }
  }

  $effect(() => {
    boot();
    const timer = window.setInterval(refreshProcesses, 4000);
    let unlisten: (() => void) | undefined;

    getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === "over" || event.payload.type === "enter") {
          draggingZip = true;
        } else if (event.payload.type === "leave") {
          draggingZip = false;
        } else if (event.payload.type === "drop") {
          draggingZip = false;
          const zip = event.payload.paths.find((p) => p.toLowerCase().endsWith(".zip"));
          if (zip && settings?.onboardingDone) {
            handleLocalZipPath(zip);
          }
        }
      })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});

    return () => {
      window.clearInterval(timer);
      unlisten?.();
    };
  });

  async function saveSettings(next: AppSettings) {
    const saved = await api.saveSettings(next);
    settings = saved;
    if (saved.sptRoot) {
      inspection = await api.inspectSptPath(saved.sptRoot);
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
      filters: [{ name: "ZIP archive", extensions: ["zip"] }],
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
    try {
      const plan = await api.getForgeInstallPlan(modId, versionId);
      installPayload = { kind: "forge", plan };
    } catch (e) {
      notify("error", translateError(lang, e));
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

  function openForgeMod(forgeId: number) {
    detailModId = forgeId;
    activePage = "discover";
  }

  function handleNavigate(page: PageId) {
    if (page !== "discover") {
      detailModId = null;
    } else if (activePage === "discover" && detailModId !== null) {
      detailModId = null;
    }
    activePage = page;
  }
</script>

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
      {running}
      onNavigate={handleNavigate}
      onLanguageChange={switchLanguage}
      onLaunchServer={handleLaunchServer}
      onLaunchLauncher={handleLaunchLauncher}
    />

    <main class="workspace">
      {#if activePage === "installed"}
        <LibraryView
          {dict}
          mods={installedMods}
          {conflicts}
          {running}
          {busyModId}
          onPickZip={handlePickZip}
          onOpenDiscover={() => handleNavigate("discover")}
          onOpenForgeMod={openForgeMod}
          onToggleMod={handleToggleMod}
          onLoadDependents={api.getModDependents}
          onLoadFiles={api.getModFilesList}
          onRemoveMod={handleRemoveMod}
        />
      {:else if activePage === "discover"}
        {#if detailModId !== null}
          <ModDetailView
            {dict}
            {lang}
            modId={detailModId}
            installedMod={installedMods.find((m) => m.forgeId === detailModId)}
            installing={installBusy}
            onBack={() => (detailModId = null)}
            onRequestInstall={handleRequestForgeInstall}
            onOpenLightbox={(images, index) => (lightbox = { images, index })}
          />
        {:else}
          <DiscoverView
            {dict}
            {lang}
            sptVersion={effectiveVersion}
            defaultFikaOnly={settings.fikaOnly}
            {installedMods}
            onSelectMod={(id) => (detailModId = id)}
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
      {:else}
        <SettingsView
          {dict}
          {settings}
          {inspection}
          onSaveSettings={saveSettings}
          onNotify={notify}
        />
      {/if}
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
    payload={installPayload}
    busy={installBusy}
    onCancel={() => !installBusy && (installPayload = null)}
    onConfirmForge={handleConfirmForgeInstall}
    onConfirmLocal={handleConfirmLocalInstall}
  />
{/if}

{#if lightbox}
  <Lightbox
    images={lightbox.images}
    index={lightbox.index}
    onClose={() => (lightbox = null)}
    onChangeIndex={(i) => lightbox && (lightbox = { ...lightbox, index: i })}
  />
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
    background: var(--surface-bench);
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
</style>
