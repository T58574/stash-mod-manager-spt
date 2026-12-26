<script lang="ts">
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { FolderOpen, RefreshCw, CheckCircle2, XCircle, AlertTriangle } from "@lucide/svelte";
  import { api, type AppSettings, type SptInspection } from "../api/backend";
  import type { Dict } from "../i18n/en";

  let {
    dict,
    lang,
    initialSettings,
    onLanguageChange,
    onComplete,
  }: {
    dict: Dict;
    lang: "en" | "ru";
    initialSettings: AppSettings;
    onLanguageChange: (next: "en" | "ru") => void;
    onComplete: (settings: AppSettings) => void;
  } = $props();

  let detected = $state<SptInspection[]>([]);
  let scanning = $state(false);
  let sptPath = $state("");
  let inspection = $state<SptInspection | null>(null);
  let fikaOnly = $state(false);
  let initialized = $state(false);
  let errorMsg = $state<string | null>(null);

  $effect(() => {
    if (!initialized) {
      initialized = true;
      sptPath = initialSettings.sptRoot ?? "";
      fikaOnly = initialSettings.fikaOnly;
      runDetect();
    }
  });

  async function runDetect() {
    scanning = true;
    errorMsg = null;
    try {
      const list = await api.autoDetectSpt();
      detected = list;
      if (!sptPath && list.length > 0) {
        const firstValid = list.find((i) => i.isValidSpt4) ?? list[0];
        sptPath = firstValid.path;
        inspection = firstValid;
      } else if (sptPath) {
        inspection = await api.inspectSptPath(sptPath);
      }
    } catch (e) {
      errorMsg = String(e);
    } finally {
      scanning = false;
    }
  }

  async function inspectCurrent(path: string) {
    sptPath = path;
    errorMsg = null;
    if (!path.trim()) {
      inspection = null;
      return;
    }
    inspection = await api.inspectSptPath(path.trim());
  }

  async function pickFolder() {
    const selected = await openDialog({ directory: true, multiple: false });
    if (typeof selected === "string" && selected) {
      await inspectCurrent(selected);
    }
  }

  async function finish() {
    if (!inspection?.isValidSpt4) {
      errorMsg = dict.welcome.invalidPath;
      return;
    }
    const next: AppSettings = {
      ...initialSettings,
      language: lang,
      sptRoot: inspection.path,
      fikaOnly,
      onboardingDone: true,
    };
    const saved = await api.saveSettings(next);
    onComplete(saved);
  }
</script>

<div class="welcome-screen">
  <div class="welcome-card">
    <div class="top-row">
      <div class="brand-line">
        <svg viewBox="0 0 64 64" width="34" height="34" aria-hidden="true">
          <rect x="3" y="3" width="58" height="58" rx="12" fill="#1b201c" stroke="#39433c" stroke-width="3" />
          <path d="M15 24V15h9M49 24v-9h-9M15 40v9h9M49 40v9h-9" stroke="#d69e4a" stroke-width="4" stroke-linecap="square" fill="none" />
          <path d="M32 20l12 12-12 12-12-12z" stroke="#e4e6e0" stroke-width="3.5" fill="#d69e4a" fill-opacity="0.22" />
          <circle cx="32" cy="32" r="3.5" fill="#e4e6e0" />
        </svg>
        <div>
          <h1>{dict.welcome.title}</h1>
          <p class="subtitle">{dict.welcome.subtitle}</p>
        </div>
      </div>

      <div class="lang-toggle" role="group" aria-label={dict.welcome.language}>
        <button class="lang-opt" class:active={lang === "en"} onclick={() => onLanguageChange("en")}>
          English
        </button>
        <button class="lang-opt" class:active={lang === "ru"} onclick={() => onLanguageChange("ru")}>
          Русский
        </button>
      </div>
    </div>

    <div class="section">
      <div class="section-head">
        <span class="label">{dict.welcome.detected}</span>
        <button class="btn btn-ghost btn-sm" onclick={runDetect} disabled={scanning}>
          <RefreshCw size={13} />
          <span>{dict.welcome.rescan}</span>
        </button>
      </div>

      {#if detected.length > 0}
        <div class="detected-list">
          {#each detected as item (item.path)}
            <button
              class="detected-item"
              class:selected={sptPath === item.path}
              onclick={() => inspectCurrent(item.path)}
            >
              <div class="det-main">
                <span class="det-path">{item.path}</span>
                <span class="det-sub tabular">
                  {#if item.isLegacy3x}
                    SPT 3.x
                  {:else if item.detectedVersion}
                    SPT {item.detectedVersion}
                  {:else}
                    SPT 4.x / 5.x
                  {/if}
                </span>
              </div>
              {#if item.isValidSpt4}
                <span class="tag tag-live">
                  {item.detectedVersion ? `${item.detectedVersion.split(".")[0]}.x` : "4.x / 5.x"}
                </span>
              {:else}
                <span class="tag tag-warn">3.x</span>
              {/if}
            </button>
          {/each}
        </div>
      {:else if !scanning}
        <p class="muted-note">{dict.welcome.noDetected}</p>
      {/if}
    </div>

    <div class="section">
      <label class="label" for="welcome-spt-path">{dict.welcome.sptPath}</label>
      <div class="path-row">
        <input
          id="welcome-spt-path"
          class="field path-input"
          type="text"
          value={sptPath}
          placeholder="C:\SPT"
          oninput={(e) => inspectCurrent((e.currentTarget as HTMLInputElement).value)}
        />
        <button class="btn btn-secondary" onclick={pickFolder}>
          <FolderOpen size={15} />
          <span>{dict.welcome.browse}</span>
        </button>
      </div>
    </div>

    {#if inspection}
      <div class="checks-panel">
        <div class="checks-title">{dict.welcome.checksTitle}</div>
        <div class="checks-grid">
          <div class="check-item" class:ok={inspection.hasRuntime} class:bad={!inspection.hasRuntime}>
            {#if inspection.hasRuntime}<CheckCircle2 size={15} />{:else}<XCircle size={15} />{/if}
            <span>{dict.welcome.checkRuntime}</span>
          </div>
          <div class="check-item" class:ok={inspection.hasServerExe} class:bad={!inspection.hasServerExe}>
            {#if inspection.hasServerExe}<CheckCircle2 size={15} />{:else}<XCircle size={15} />{/if}
            <span>{dict.welcome.checkServer}</span>
          </div>
          <div class="check-item" class:ok={inspection.hasLauncherExe} class:bad={!inspection.hasLauncherExe}>
            {#if inspection.hasLauncherExe}<CheckCircle2 size={15} />{:else}<XCircle size={15} />{/if}
            <span>{dict.welcome.checkLauncher}</span>
          </div>
          <div class="check-item" class:ok={inspection.hasEftExe} class:bad={!inspection.hasEftExe}>
            {#if inspection.hasEftExe}<CheckCircle2 size={15} />{:else}<XCircle size={15} />{/if}
            <span>{dict.welcome.checkEft}</span>
          </div>
          <div class="check-item" class:ok={inspection.hasBepinex} class:bad={!inspection.hasBepinex}>
            {#if inspection.hasBepinex}<CheckCircle2 size={15} />{:else}<XCircle size={15} />{/if}
            <span>{dict.welcome.checkBepinex}</span>
          </div>
          <div class="check-item ok">
            <span class="ver-key">{dict.welcome.checkVersion}:</span>
            <strong class="tabular">{inspection.detectedVersion ?? "—"}</strong>
          </div>
        </div>

        {#if inspection.isLegacy3x}
          <div class="warn-line">
            <AlertTriangle size={15} />
            <span>{dict.welcome.legacyWarning}</span>
          </div>
        {/if}
      </div>
    {/if}

    <label class="checkbox-row">
      <input type="checkbox" bind:checked={fikaOnly} />
      <span>{dict.welcome.fikaLabel}</span>
    </label>

    {#if errorMsg}
      <div class="error-line">{errorMsg}</div>
    {/if}

    <div class="actions">
      <button
        class="btn btn-primary"
        disabled={!inspection?.isValidSpt4}
        onclick={finish}
      >
        {dict.welcome.continueBtn}
      </button>
    </div>
  </div>
</div>

<style>
  .welcome-screen {
    width: 100%;
    height: 100%;
    background: var(--surface-chassis);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 28px;
    overflow-y: auto;
  }

  .welcome-card {
    width: 100%;
    max-width: 680px;
    background: var(--surface-bench);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-lg);
    padding: 28px 30px;
    display: flex;
    flex-direction: column;
    gap: 22px;
    box-shadow: 0 28px 72px rgba(0, 0, 0, 0.45);
    animation: cardIn 260ms var(--ease-out);
  }

  .top-row {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }

  .brand-line {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  h1 {
    margin: 0;
    font-size: 20px;
    font-weight: 600;
    color: var(--ink-primary);
    line-height: 1.25;
  }

  .subtitle {
    margin: 4px 0 0;
    font-size: 13.5px;
    color: var(--ink-muted);
  }

  .lang-toggle {
    display: inline-flex;
    background: var(--surface-chassis);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    padding: 3px;
    gap: 2px;
  }

  .lang-opt {
    padding: 5px 12px;
    border-radius: 3px;
    font-size: 12.5px;
    font-weight: 500;
    color: var(--ink-muted);
  }

  .lang-opt.active {
    background: var(--surface-elevated);
    color: var(--ink-primary);
  }

  .section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .label {
    font-size: 13px;
    font-weight: 500;
    color: var(--ink-secondary);
  }

  .detected-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .detected-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--surface-plate);
    border: 1px solid var(--border-subtle);
    text-align: left;
    transition: border-color 140ms ease, background-color 140ms ease;
  }

  .detected-item:hover {
    background: var(--surface-elevated);
  }

  .detected-item.selected {
    border-color: var(--accent);
    background: rgba(214, 158, 74, 0.08);
  }

  .det-main {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .det-path {
    font-size: 13.5px;
    font-weight: 500;
    color: var(--ink-primary);
  }

  .det-sub {
    font-size: 12px;
    color: var(--ink-muted);
  }

  .muted-note {
    margin: 0;
    font-size: 13px;
    color: var(--ink-muted);
  }

  .path-row {
    display: flex;
    gap: 8px;
  }

  .path-input {
    flex: 1;
  }

  .checks-panel {
    background: var(--surface-plate);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .checks-title {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--ink-secondary);
  }

  .checks-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px 16px;
  }

  .check-item {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }

  .check-item.ok {
    color: var(--status-live);
  }

  .check-item.bad {
    color: var(--status-fault);
  }

  .ver-key {
    color: var(--ink-muted);
  }

  .check-item strong {
    color: var(--ink-primary);
  }

  .warn-line {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
    color: #ebc077;
    padding-top: 6px;
    border-top: 1px solid var(--border-subtle);
  }

  .checkbox-row {
    display: flex;
    align-items: center;
    gap: 9px;
    font-size: 13px;
    color: var(--ink-secondary);
    cursor: pointer;
  }

  .checkbox-row input {
    accent-color: var(--accent);
    width: 15px;
    height: 15px;
  }

  .error-line {
    font-size: 13px;
    color: #ed9690;
    background: var(--status-fault-soft);
    border: 1px solid rgba(209, 100, 92, 0.35);
    border-radius: var(--radius-sm);
    padding: 9px 12px;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    padding-top: 4px;
  }

  @keyframes cardIn {
    from {
      opacity: 0;
      transform: scale(0.97) translateY(8px);
    }
  }
</style>
