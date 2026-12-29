<script lang="ts">
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { FolderOpen, RefreshCw, Trash2, ExternalLink, Download } from "@lucide/svelte";
  import {
    api,
    type AppSettings,
    type AppUpdateInfo,
    type CacheStats,
    type ForgeApiStatus,
    type SptInspection,
  } from "../api/backend";
  import type { Dict } from "../i18n/en";
  import { translateError } from "../i18n";
  import { formatBytes } from "../utils/format";
  import { renderSafeMarkdown } from "../utils/markdown";

  let {
    dict,
    lang,
    settings,
    inspection,
    appUpdate,
    onAppUpdateChange,
    onSaveSettings,
    onNotify,
  }: {
    dict: Dict;
    lang: string;
    settings: AppSettings;
    inspection: SptInspection | null;
    appUpdate: AppUpdateInfo | null;
    onAppUpdateChange: (info: AppUpdateInfo) => void;
    onSaveSettings: (next: AppSettings) => Promise<void>;
    onNotify: (kind: "success" | "error" | "info", text: string) => void;
  } = $props();

  let versionOverride = $state("");
  let cacheStats = $state<CacheStats | null>(null);
  let forgeStatus = $state<ForgeApiStatus | null>(null);
  let checkingApp = $state(false);
  let installingApp = $state(false);
  let loaded = $state(false);

  $effect(() => {
    if (!loaded) {
      loaded = true;
      versionOverride = settings.sptVersionOverride ?? "";
      refreshStats();
    }
  });

  async function refreshStats() {
    const [stats, status] = await Promise.all([
      api.getCacheStats().catch(() => null),
      api.getForgeApiStatus().catch(() => null),
    ]);
    cacheStats = stats;
    forgeStatus = status;
  }

  async function pickFolder() {
    const selected = await openDialog({ directory: true, multiple: false });
    if (typeof selected === "string" && selected) {
      const check = await api.inspectSptPath(selected);
      if (!check.isValidSpt4) {
        onNotify("error", dict.welcome.invalidPath);
        return;
      }
      await onSaveSettings({ ...settings, sptRoot: check.path });
      onNotify("success", dict.settings.savedToast);
    }
  }

  async function autoDetect() {
    const list = await api.autoDetectSpt();
    const valid = list.find((i) => i.isValidSpt4);
    if (!valid) {
      onNotify("info", dict.welcome.noDetected);
      return;
    }
    await onSaveSettings({ ...settings, sptRoot: valid.path });
    onNotify("success", dict.settings.savedToast);
  }

  async function saveOverride() {
    const cleaned = versionOverride.trim() || null;
    await onSaveSettings({ ...settings, sptVersionOverride: cleaned });
    onNotify("success", dict.settings.savedToast);
  }

  async function clearCache(clearBackups: boolean) {
    cacheStats = await api.clearCache(clearBackups);
    onNotify("success", dict.settings.clearedToast);
  }

  async function checkAppUpdate() {
    checkingApp = true;
    try {
      const info = await api.checkAppUpdate();
      onAppUpdateChange(info);
      if (!info.updateAvailable) {
        onNotify("info", `${dict.settings.appUpdateUpToDate} (v${info.currentVersion})`);
      }
    } catch (e) {
      onNotify("error", translateError(lang, e));
    } finally {
      checkingApp = false;
    }
  }

  async function installAppUpdate() {
    if (!appUpdate?.installerName || !appUpdate.installerUrl || !appUpdate.checksumUrl) return;
    installingApp = true;
    try {
      await api.downloadAndInstallAppUpdate(
        appUpdate.installerName,
        appUpdate.installerUrl,
        appUpdate.checksumUrl
      );
    } catch (e) {
      installingApp = false;
      onNotify("error", translateError(lang, e));
    }
  }

  async function openFolder(target: "spt_root" | "plugins" | "server_mods" | "app_data") {
    await api.openFolder(target).catch((e) => onNotify("error", translateError(lang, e)));
  }

  async function openExternal(url: string) {
    await openUrl(url).catch((e) => onNotify("error", String(e)));
  }
</script>

<div class="page">
  <header class="page-head">
    <h1>{dict.settings.title}</h1>
  </header>

  <div class="scroll">
    <section class="panel">
      <h2>{dict.settings.language}</h2>
      <div class="lang-row">
        <button
          class="btn"
          class:btn-primary={settings.language === "en"}
          class:btn-secondary={settings.language !== "en"}
          onclick={() => onSaveSettings({ ...settings, language: "en" })}
        >
          English
        </button>
        <button
          class="btn"
          class:btn-primary={settings.language === "ru"}
          class:btn-secondary={settings.language !== "ru"}
          onclick={() => onSaveSettings({ ...settings, language: "ru" })}
        >
          Русский
        </button>
      </div>
    </section>

    <section class="panel">
      <h2>{dict.settings.sptSection}</h2>
      <div class="field-group">
        <span class="label">{dict.settings.sptPath}</span>
        <div class="path-row">
          <input class="field flex-1" type="text" readonly value={settings.sptRoot ?? ""} />
          <button class="btn btn-secondary" onclick={pickFolder}>
            <FolderOpen size={15} />
            <span>{dict.settings.changeFolder}</span>
          </button>
          <button class="btn btn-ghost" onclick={autoDetect}>
            <RefreshCw size={14} />
            <span>{dict.settings.rescan}</span>
          </button>
        </div>
      </div>

      <div class="info-grid">
        <div class="info-cell">
          <span class="label">{dict.settings.detectedVer}</span>
          <strong class="tabular">{inspection?.detectedVersion ?? "—"}</strong>
        </div>
        <div class="info-cell">
          <span class="label">{dict.settings.tarkovVer}</span>
          <strong class="tabular">{inspection?.tarkovVersion ?? "—"}</strong>
        </div>
      </div>

      <div class="field-group">
        <label class="label" for="ver-override">{dict.settings.versionOverride}</label>
        <div class="path-row">
          <input
            id="ver-override"
            class="field override-input tabular"
            type="text"
            placeholder={inspection?.detectedVersion ?? "5.0.0"}
            bind:value={versionOverride}
          />
          <button class="btn btn-secondary" onclick={saveOverride}>OK</button>
        </div>
        <span class="hint">{dict.settings.versionOverrideHint}</span>
      </div>
    </section>

    <section class="panel">
      <h2>{dict.settings.catalogSection}</h2>

      <label class="check-row">
        <input
          type="checkbox"
          checked={settings.fikaOnly}
          onchange={(e) =>
            onSaveSettings({
              ...settings,
              fikaOnly: (e.currentTarget as HTMLInputElement).checked,
            })}
        />
        <span>{dict.settings.fikaDefault}</span>
      </label>

      {#if lang === "ru"}
        <label class="check-row">
          <input
            type="checkbox"
            checked={settings.autoTranslate !== false}
            onchange={(e) =>
              onSaveSettings({
                ...settings,
                autoTranslate: (e.currentTarget as HTMLInputElement).checked,
              })}
          />
          <span>{dict.settings.autoTranslateLabel}</span>
        </label>
      {/if}

      <label class="check-row">
        <input
          type="checkbox"
          checked={settings.keepArchiveBackups}
          onchange={(e) =>
            onSaveSettings({
              ...settings,
              keepArchiveBackups: (e.currentTarget as HTMLInputElement).checked,
            })}
        />
        <span>{dict.settings.keepBackups}</span>
      </label>

      {#if cacheStats}
        <div class="info-grid">
          <div class="info-cell">
            <span class="label">{dict.settings.apiCacheEntries}</span>
            <strong class="tabular">{cacheStats.apiEntries}</strong>
          </div>
          {#if forgeStatus}
            <div class="info-cell">
              <span class="label">{dict.settings.forgeDailyBudget}</span>
              <strong
                class="tabular"
                class:budget-warn={forgeStatus.uncachedLast24h >= forgeStatus.dailyWarn && forgeStatus.uncachedLast24h < forgeStatus.dailyGuard}
                class:budget-fault={forgeStatus.uncachedLast24h >= forgeStatus.dailyGuard || forgeStatus.cooldownKind === "403"}
              >
                {forgeStatus.uncachedLast24h} / {forgeStatus.dailyLimit}
              </strong>
            </div>
          {/if}
          <div class="info-cell">
            <span class="label">{dict.settings.backupSize}</span>
            <strong class="tabular">{formatBytes(cacheStats.backupsBytes)}</strong>
          </div>
          <div class="info-cell">
            <span class="label">{dict.settings.dbSize}</span>
            <strong class="tabular">{formatBytes(cacheStats.dbBytes)}</strong>
          </div>
        </div>
      {/if}

      <div class="btn-row">
        <button class="btn btn-secondary btn-sm" onclick={() => clearCache(false)}>
          <Trash2 size={14} />
          <span>{dict.settings.clearApiCache}</span>
        </button>
        <button class="btn btn-danger btn-sm" onclick={() => clearCache(true)}>
          <Trash2 size={14} />
          <span>{dict.settings.clearAllCache}</span>
        </button>
      </div>
    </section>

    <section class="panel">
      <h2>{dict.settings.foldersSection}</h2>
      <div class="btn-row wrap">
        <button class="btn btn-secondary btn-sm" onclick={() => openFolder("spt_root")}>
          <FolderOpen size={14} />
          <span>{dict.settings.openSpt}</span>
        </button>
        <button class="btn btn-secondary btn-sm" onclick={() => openFolder("plugins")}>
          <FolderOpen size={14} />
          <span>{dict.settings.openPlugins}</span>
        </button>
        <button class="btn btn-secondary btn-sm" onclick={() => openFolder("server_mods")}>
          <FolderOpen size={14} />
          <span>{dict.settings.openServerMods}</span>
        </button>
        <button class="btn btn-secondary btn-sm" onclick={() => openFolder("app_data")}>
          <FolderOpen size={14} />
          <span>{dict.settings.openData}</span>
        </button>
      </div>
    </section>

    <section class="panel">
      <h2>{dict.settings.appUpdateSection}</h2>
      <p class="hint">{dict.settings.appUpdateChecksumHint}</p>

      {#if appUpdate?.updateAvailable}
        <div class="upd-box">
          <div class="upd-head">
            <strong class="tabular">
              {dict.settings.appUpdateAvailable}: v{appUpdate.latestVersion}
            </strong>
            {#if appUpdate.installerSize}
              <span class="label tabular">{formatBytes(appUpdate.installerSize)}</span>
            {/if}
          </div>
          {#if appUpdate.releaseNotes}
            <div class="rich-doc upd-notes">{@html renderSafeMarkdown(appUpdate.releaseNotes)}</div>
          {/if}
          <div class="btn-row wrap">
            {#if appUpdate.installerUrl && appUpdate.checksumUrl && appUpdate.installerName}
              <button class="btn btn-primary btn-sm" disabled={installingApp} onclick={installAppUpdate}>
                <Download size={14} />
                <span>{installingApp ? dict.settings.appUpdateInstalling : dict.settings.appUpdateInstall}</span>
              </button>
            {/if}
            <button
              class="btn btn-secondary btn-sm"
              onclick={() => openExternal(appUpdate!.releaseUrl)}
            >
              <ExternalLink size={14} />
              <span>{dict.settings.appUpdateOpenRelease}</span>
            </button>
          </div>
        </div>
      {:else if appUpdate}
        <span class="tag tag-live tabular">{dict.settings.appUpdateUpToDate} (v{appUpdate.currentVersion})</span>
      {/if}

      <div class="btn-row">
        <button class="btn btn-secondary btn-sm" disabled={checkingApp || installingApp} onclick={checkAppUpdate}>
          <RefreshCw size={14} />
          <span>{checkingApp ? dict.settings.appUpdateChecking : dict.settings.appUpdateCheck}</span>
        </button>
      </div>
    </section>

    <section class="panel">
      <h2>{dict.settings.aboutSection}</h2>
      <p class="about-copy">{dict.settings.aboutText}</p>
      <div class="btn-row">
        <button
          class="btn btn-ghost btn-sm"
          onclick={() => openExternal("https://github.com/T58574/stash-mod-manager-spt")}
        >
          <ExternalLink size={14} />
          <span>{dict.settings.repoLink}</span>
        </button>
        <button
          class="btn btn-ghost btn-sm"
          onclick={() => openExternal("https://sp-mod.com/developers")}
        >
          <ExternalLink size={14} />
          <span>{dict.settings.forgeLink}</span>
        </button>
      </div>
    </section>
  </div>
</div>

<style>
  .page {
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .page-head {
    padding: 20px 26px 14px;
  }

  h1 {
    margin: 0;
    font-size: 20px;
    font-weight: 600;
  }

  .scroll {
    flex: 1;
    overflow-y: auto;
    padding: 0 26px 32px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    max-width: 780px;
  }

  .panel {
    background: var(--surface-plate);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    color: var(--ink-primary);
  }

  .lang-row {
    display: flex;
    gap: 8px;
  }

  .field-group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .label {
    font-size: 12px;
    color: var(--ink-muted);
  }

  .hint {
    font-size: 12px;
    color: var(--ink-muted);
  }

  .path-row {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .flex-1 {
    flex: 1;
  }

  .override-input {
    width: 180px;
  }

  .info-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  .info-cell {
    background: var(--surface-bench);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    padding: 9px 12px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .info-cell strong {
    font-size: 14px;
    color: var(--ink-primary);
  }

  .check-row {
    display: flex;
    align-items: center;
    gap: 9px;
    font-size: 13.5px;
    color: var(--ink-secondary);
    cursor: pointer;
  }

  .check-row input {
    accent-color: var(--accent);
    width: 15px;
    height: 15px;
  }

  .btn-row {
    display: flex;
    gap: 8px;
  }

  .btn-row.wrap {
    flex-wrap: wrap;
  }

  .about-copy {
    margin: 0;
    font-size: 13px;
    color: var(--ink-secondary);
  }

  .upd-box {
    background: var(--surface-bench);
    border: 1px solid rgba(214, 158, 74, 0.35);
    border-radius: var(--radius-sm);
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .upd-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .upd-notes {
    max-height: 200px;
    overflow-y: auto;
    font-size: 12.5px;
    padding-top: 6px;
    border-top: 1px solid var(--border-subtle);
  }

  .budget-warn {
    color: var(--status-warn);
  }

  .budget-fault {
    color: var(--status-fault);
  }
</style>
