<script lang="ts">
  import {
    Layers,
    Compass,
    ArrowUpCircle,
    ScrollText,
    Settings,
    Server,
    Play,
  } from "@lucide/svelte";
  import type { Dict } from "../i18n/en";
  import type { RunningProcesses } from "../api/backend";

  export type PageId = "installed" | "discover" | "updates" | "logs" | "settings";

  let {
    dict,
    lang,
    activePage,
    installedCount,
    updatesCount,
    conflictCount,
    sptVersion,
    hasSptRoot,
    appUpdateVersion,
    running,
    onNavigate,
    onLanguageChange,
    onLaunchServer,
    onLaunchLauncher,
  }: {
    dict: Dict;
    lang: string;
    activePage: PageId;
    installedCount: number;
    updatesCount: number;
    conflictCount: number;
    sptVersion: string | null;
    hasSptRoot: boolean;
    appUpdateVersion: string | null;
    running: RunningProcesses;
    onNavigate: (page: PageId) => void;
    onLanguageChange: (next: "en" | "ru") => void;
    onLaunchServer: () => void;
    onLaunchLauncher: () => void;
  } = $props();

  const statusText = $derived.by(() => {
    if (running.game) return dict.nav.gameRunning;
    if (running.server) return dict.nav.serverRunning;
    if (running.launcher) return dict.nav.launcherRunning;
    if (!hasSptRoot) return dict.nav.noPath;
    return dict.nav.stopped;
  });

  const isAnyRunning = $derived(running.server || running.launcher || running.game);
</script>

<aside class="rail">
  <div class="brand">
    <svg class="brand-mark" viewBox="0 0 64 64" width="28" height="28" aria-hidden="true">
      <rect x="3" y="3" width="58" height="58" rx="12" fill="#1b201c" stroke="#39433c" stroke-width="3" />
      <path d="M15 24V15h9M49 24v-9h-9M15 40v9h9M49 40v9h-9" stroke="#d69e4a" stroke-width="4" stroke-linecap="square" fill="none" />
      <path d="M32 20l12 12-12 12-12-12z" stroke="#e4e6e0" stroke-width="3.5" fill="#d69e4a" fill-opacity="0.22" />
      <circle cx="32" cy="32" r="3.5" fill="#e4e6e0" />
    </svg>
    <div class="brand-text">
      <span class="brand-name">Stash Mod Manager</span>
      <span class="brand-sub tabular">{sptVersion ? `SPT ${sptVersion}` : "SPT 4.x / 5.x"}</span>
    </div>
  </div>

  <nav class="nav-list" aria-label="Main navigation">
    <button
      class="nav-item"
      class:active={activePage === "installed"}
      onclick={() => onNavigate("installed")}
    >
      <Layers size={17} />
      <span class="nav-label">{dict.nav.installed}</span>
      {#if conflictCount > 0}
        <span class="badge badge-warn tabular">{conflictCount}</span>
      {:else if installedCount > 0}
        <span class="badge tabular">{installedCount}</span>
      {/if}
    </button>

    <button
      class="nav-item"
      class:active={activePage === "discover"}
      onclick={() => onNavigate("discover")}
    >
      <Compass size={17} />
      <span class="nav-label">{dict.nav.discover}</span>
    </button>

    <button
      class="nav-item"
      class:active={activePage === "updates"}
      onclick={() => onNavigate("updates")}
    >
      <ArrowUpCircle size={17} />
      <span class="nav-label">{dict.nav.updates}</span>
      {#if updatesCount > 0}
        <span class="badge badge-accent tabular">{updatesCount}</span>
      {/if}
    </button>

    <button
      class="nav-item"
      class:active={activePage === "logs"}
      onclick={() => onNavigate("logs")}
    >
      <ScrollText size={17} />
      <span class="nav-label">{dict.nav.logs}</span>
    </button>

    <button
      class="nav-item"
      class:active={activePage === "settings"}
      onclick={() => onNavigate("settings")}
    >
      <Settings size={17} />
      <span class="nav-label">{dict.nav.settings}</span>
    </button>
  </nav>

  <div class="rail-footer">
    <div class="launch-panel">
      <div class="launch-status">
        <span class="dot" class:live={isAnyRunning}></span>
        <span class="status-label">{statusText}</span>
      </div>
      <div class="launch-btns">
        <button
          class="btn btn-secondary btn-sm launch-btn"
          disabled={!hasSptRoot}
          onclick={onLaunchServer}
          title="SPT_Runtime/SPT.Server.exe"
        >
          <Server size={14} />
          <span>{dict.nav.server}</span>
        </button>
        <button
          class="btn btn-primary btn-sm launch-btn"
          disabled={!hasSptRoot}
          onclick={onLaunchLauncher}
          title="SPT_Runtime/SPT.Launcher.exe"
        >
          <Play size={14} />
          <span>{dict.nav.launcher}</span>
        </button>
      </div>
    </div>

    <div class="footer-meta">
      <div class="lang-switch" role="group" aria-label="Language">
        <button
          class="lang-pill"
          class:selected={lang === "en"}
          onclick={() => onLanguageChange("en")}
        >
          EN
        </button>
        <button
          class="lang-pill"
          class:selected={lang === "ru"}
          onclick={() => onLanguageChange("ru")}
        >
          RU
        </button>
      </div>
      {#if appUpdateVersion}
        <button
          class="tag tag-accent tabular update-chip"
          onclick={() => onNavigate("settings")}
          title={dict.settings.appUpdateAvailable}
        >
          v{appUpdateVersion}
        </button>
      {:else}
        <span class="ver tabular">v0.6.0</span>
      {/if}
    </div>
  </div>
</aside>

<style>
  .rail {
    width: 226px;
    flex-shrink: 0;
    background: var(--surface-chassis);
    border-right: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    padding: 16px 12px 14px;
    gap: 20px;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 2px 6px;
  }

  .brand-mark {
    flex-shrink: 0;
  }

  .brand-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .brand-name {
    font-size: 13.5px;
    font-weight: 600;
    color: var(--ink-primary);
    line-height: 1.25;
    white-space: nowrap;
  }

  .brand-sub {
    font-size: 11.5px;
    color: var(--ink-muted);
    line-height: 1.3;
  }

  .nav-list {
    display: flex;
    flex-direction: column;
    gap: 3px;
    flex: 1;
  }

  .nav-item {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 36px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    font-size: 13.5px;
    font-weight: 500;
    color: var(--ink-secondary);
    text-align: left;
    transition: background-color 120ms ease, color 120ms ease;
  }

  .nav-item:hover {
    background: rgba(255, 255, 255, 0.04);
    color: var(--ink-primary);
  }

  .nav-item.active {
    background: var(--surface-plate);
    color: var(--ink-primary);
  }

  .nav-item.active::before {
    content: "";
    position: absolute;
    left: 0;
    top: 7px;
    bottom: 7px;
    width: 3px;
    border-radius: 2px;
    background: var(--accent);
  }

  .nav-label {
    flex: 1;
  }

  .badge {
    font-size: 11px;
    font-weight: 600;
    min-width: 20px;
    height: 19px;
    padding: 0 6px;
    border-radius: 3px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: var(--surface-elevated);
    color: var(--ink-secondary);
  }

  .badge-accent {
    background: var(--accent-soft);
    color: #e9be78;
  }

  .badge-warn {
    background: var(--status-warn-soft);
    color: #ebc077;
  }

  .rail-footer {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding-top: 12px;
    border-top: 1px solid var(--border-subtle);
  }

  .launch-panel {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
    border-radius: var(--radius-md);
    background: var(--surface-bench);
    border: 1px solid var(--border-subtle);
  }

  .launch-status {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    color: var(--ink-muted);
  }

  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: #556057;
    flex-shrink: 0;
  }

  .dot.live {
    background: var(--status-live);
    box-shadow: 0 0 0 3px rgba(111, 174, 126, 0.22);
  }

  .launch-btns {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }

  .launch-btn {
    padding: 0 6px;
  }

  .footer-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 2px;
  }

  .lang-switch {
    display: inline-flex;
    background: var(--surface-bench);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    padding: 2px;
  }

  .lang-pill {
    font-size: 11px;
    font-weight: 600;
    padding: 2px 8px;
    border-radius: 3px;
    color: var(--ink-muted);
  }

  .lang-pill.selected {
    background: var(--surface-elevated);
    color: var(--ink-primary);
  }

  .ver {
    font-size: 11.5px;
    color: var(--ink-muted);
  }

  .update-chip {
    cursor: pointer;
    height: 20px;
  }
</style>
