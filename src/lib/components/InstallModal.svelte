<script lang="ts">
  import { X, AlertTriangle, Package, FileText, ChevronDown, ChevronRight, Link2 } from "@lucide/svelte";
  import type {
    ForgeDependencyItem,
    ForgeInstallPlan,
    InstallMetaInput,
    InstallProgressEvent,
    LocalMatchResult,
  } from "../api/backend";
  import type { Dict } from "../i18n/en";
  import { formatBytes, proxyForgeImg } from "../utils/format";
  import ProgressBar from "./ProgressBar.svelte";

  export type InstallModalPayload =
    | { kind: "forge"; plan: ForgeInstallPlan }
    | { kind: "local"; plan: LocalMatchResult };

  let {
    dict,
    lang,
    payload,
    busy,
    progress = null,
    onCancel,
    onConfirmForge,
    onConfirmLocal,
  }: {
    dict: Dict;
    lang: string;
    payload: InstallModalPayload;
    busy: boolean;
    progress?: InstallProgressEvent | null;
    onCancel: () => void;
    onConfirmForge: (opts: {
      modId: number;
      versionId: number;
      installDeps: boolean;
      overwriteConflicts: boolean;
    }) => void;
    onConfirmLocal: (opts: {
      zipPath: string;
      meta: InstallMetaInput;
      depsToInstall: ForgeDependencyItem[];
      overwriteConflicts: boolean;
    }) => void;
  } = $props();

  let installDeps = $state(true);
  let overwriteConflicts = $state(false);
  let confirmIncompat = $state(false);
  let showFiles = $state(false);
  let localName = $state("");
  let localVersion = $state("1.0.0");
  let lastKey = $state("");

  function guessLocalMeta(fileName: string): { name: string; version: string } {
    const stem = fileName.replace(/\.zip$/i, "");
    const verMatch = stem.match(/[-_.]v?(\d+\.\d+(?:\.\d+)*)/i);
    const version = verMatch?.[1] ?? "1.0.0";
    const namePart = verMatch ? stem.slice(0, verMatch.index) : stem;
    const cleaned = namePart.replace(/[-_.]+/g, " ").trim() || stem;
    return { name: cleaned, version };
  }

  $effect(() => {
    const key =
      payload.kind === "forge"
        ? `f:${payload.plan.modDetail.id}:${payload.plan.version.id}`
        : `l:${payload.plan.archive.zipPath}`;
    if (key !== lastKey) {
      lastKey = key;
      installDeps = true;
      overwriteConflicts = false;
      confirmIncompat = false;
      showFiles = false;
      if (payload.kind === "local") {
        if (payload.plan.matchedMod && payload.plan.matchedVersion) {
          localName = payload.plan.matchedMod.name;
          localVersion = payload.plan.matchedVersion.version;
        } else {
          const g = guessLocalMeta(payload.plan.archive.fileName);
          localName = g.name;
          localVersion = g.version;
        }
      }
    }
  });

  function flattenMissing(items: ForgeDependencyItem[]): ForgeDependencyItem[] {
    const out: ForgeDependencyItem[] = [];
    const seen = new Set<number>();
    const walk = (list: ForgeDependencyItem[]) => {
      for (const item of list) {
        walk(item.dependencies);
        if (!item.alreadyInstalled && !item.conflict && !seen.has(item.id)) {
          seen.add(item.id);
          out.push(item);
        }
      }
    };
    walk(items);
    return out;
  }

  const allDeps = $derived(payload.plan.dependencies);
  const missingDeps = $derived(flattenMissing(allDeps));
  const conflicts = $derived(payload.plan.conflicts);
  const running = $derived(payload.plan.running);
  const runningNames = $derived(
    [
      running.server ? "SPT.Server.exe" : null,
      running.launcher ? "SPT.Launcher.exe" : null,
      running.game ? "EscapeFromTarkov.exe" : null,
    ].filter(Boolean) as string[]
  );
  const fileList = $derived(
    payload.kind === "forge"
      ? (payload.plan.fileTree?.files ?? [])
      : payload.plan.archive.files.map((f) => f.relPath)
  );
  const isIncompatible = $derived(payload.plan.sptCompat === "incompatible");
  const blockedByProcess = $derived(runningNames.length > 0);
  const blockedByConflict = $derived(conflicts.length > 0 && !overwriteConflicts);
  const blockedByIncompat = $derived(isIncompatible && !confirmIncompat);
  const canConfirm = $derived(!busy && !blockedByProcess && !blockedByConflict && !blockedByIncompat);

  function submit() {
    if (!canConfirm) return;
    if (payload.kind === "forge") {
      onConfirmForge({
        modId: payload.plan.modDetail.id,
        versionId: payload.plan.version.id,
        installDeps: installDeps && missingDeps.length > 0,
        overwriteConflicts,
      });
    } else {
      const m = payload.plan.matchedMod;
      const v = payload.plan.matchedVersion;
      const meta: InstallMetaInput = {
        forgeId: m?.id ?? null,
        guid: m?.guid ?? null,
        name: localName.trim() || payload.plan.archive.fileName,
        slug: m?.slug ?? null,
        author: m?.ownerName ?? null,
        version: localVersion.trim() || "1.0.0",
        versionId: v?.id ?? null,
        summary: m?.teaser ?? null,
        thumbnailUrl: m?.thumbnail ?? null,
        detailUrl: m?.detailUrl ?? null,
        sptConstraint: v?.sptVersionConstraint ?? null,
        fikaCompat: v?.fikaCompatibility ?? null,
        source: m ? "forge" : "local",
        dependencies: payload.plan.dependencies.map((d) => ({
          forgeId: d.id,
          guid: d.guid,
          name: d.name,
        })),
      };
      onConfirmLocal({
        zipPath: payload.plan.archive.zipPath,
        meta,
        depsToInstall: installDeps ? missingDeps : [],
        overwriteConflicts,
      });
    }
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && !busy && onCancel()} />

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="modal-backdrop" onclick={() => !busy && onCancel()}>
  <div class="modal-panel" role="dialog" aria-modal="true" tabindex="-1" onclick={(e) => e.stopPropagation()}>
    <div class="modal-head">
      <h2>{payload.kind === "forge" ? dict.installModal.titleForge : dict.installModal.titleLocal}</h2>
      <button class="btn btn-ghost btn-icon" disabled={busy} onclick={onCancel} aria-label="Close">
        <X size={17} />
      </button>
    </div>

    <div class="modal-body">
      {#if busy && progress}
        <ProgressBar {dict} {lang} {progress} />
      {/if}

      {#if payload.kind === "forge"}
        <div class="summary-row">
          {#if payload.plan.modDetail.thumbnail}
            <img class="thumb" src={proxyForgeImg(payload.plan.modDetail.thumbnail)} alt="" referrerpolicy="no-referrer" />
          {:else}
            <div class="thumb thumb-fallback"><Package size={20} /></div>
          {/if}
          <div class="summary-info">
            <div class="summary-name">{payload.plan.modDetail.name}</div>
            <div class="summary-meta tabular">
              <span>{payload.plan.modDetail.ownerName}</span>
              <span>v{payload.plan.version.version}</span>
              {#if payload.plan.version.contentLength}
                <span>{formatBytes(payload.plan.version.contentLength)}</span>
              {/if}
            </div>
          </div>
        </div>
      {:else}
        <div class="local-box">
          <div class="file-chip">
            <Package size={15} />
            <span>{payload.plan.archive.fileName}</span>
            <span class="muted tabular">({formatBytes(payload.plan.archive.totalBytes)})</span>
          </div>

          {#if payload.plan.matchedMod}
            <div class="match-banner ok">
              <Link2 size={15} />
              <span>
                {dict.installModal.matchedForge}: <strong>{payload.plan.matchedMod.name}</strong>
                ({payload.plan.matchConfidence === "exact" ? dict.installModal.exactMatch : dict.installModal.highMatch})
              </span>
            </div>
          {:else}
            <div class="match-banner muted">{dict.installModal.noMatch}</div>
          {/if}

          {#if payload.plan.archive.wrapperStripped}
            <div class="wrapper-note">
              {dict.installModal.wrapperStripped} <code>{payload.plan.archive.wrapperStripped}/</code>
            </div>
          {/if}

          <div class="edit-grid">
            <label class="edit-field">
              <span>{dict.installModal.modName}</span>
              <input class="field" bind:value={localName} />
            </label>
            <label class="edit-field">
              <span>{dict.installModal.modVersion}</span>
              <input class="field tabular" bind:value={localVersion} />
            </label>
          </div>
        </div>
      {/if}

      {#if blockedByProcess}
        <div class="alert alert-fault">
          <AlertTriangle size={16} />
          <div>
            <strong>{dict.installModal.runningBlock}</strong>
            <div>{runningNames.join(", ")}</div>
          </div>
        </div>
      {/if}

      {#if allDeps.length > 0}
        <div class="section-box">
          <div class="section-head">{dict.installModal.dependenciesTitle}</div>
          <div class="dep-list">
            {#each allDeps as dep (dep.id)}
              <div class="dep-row">
                <span class="dep-name">{dep.name}</span>
                {#if dep.latestCompatibleVersion}
                  <span class="tabular muted">v{dep.latestCompatibleVersion.version}</span>
                {/if}
                {#if dep.alreadyInstalled}
                  <span class="tag tag-live">{dict.detail.alreadyInstalled}</span>
                {:else if dep.conflict}
                  <span class="tag tag-fault">{dict.detail.conflictFlag}</span>
                {:else}
                  <span class="tag tag-accent">+</span>
                {/if}
              </div>
            {/each}
          </div>
          {#if missingDeps.length > 0}
            <label class="check-line">
              <input type="checkbox" bind:checked={installDeps} />
              <span>{dict.installModal.includeDeps} ({missingDeps.length})</span>
            </label>
          {:else}
            <div class="muted small">{dict.installModal.noMissingDeps}</div>
          {/if}
        </div>
      {/if}

      {#if isIncompatible}
        <div class="alert alert-fault">
          <AlertTriangle size={16} />
          <div class="conflict-col">
            <strong>{dict.installModal.incompatTitle}</strong>
            <span class="small">{dict.installModal.incompatHint}</span>
            <label class="check-line">
              <input type="checkbox" bind:checked={confirmIncompat} />
              <span>{dict.installModal.incompatConfirm}</span>
            </label>
          </div>
        </div>
      {/if}

      {#if conflicts.length > 0}
        <div class="alert alert-warn">
          <AlertTriangle size={16} />
          <div class="conflict-col">
            <strong>{dict.installModal.conflictsTitle} ({conflicts.length})</strong>
            <span class="small">{dict.installModal.conflictsHint}</span>
            <div class="conflict-paths">
              {#each conflicts.slice(0, 8) as c (c.relPath)}
                <div class="c-path">
                  <code>{c.relPath}</code>
                  <span class="c-owner">
                    {c.ownerModName ?? dict.installModal.untracked}
                  </span>
                </div>
              {/each}
            </div>
            <label class="check-line">
              <input type="checkbox" bind:checked={overwriteConflicts} />
              <span>{dict.installModal.overwriteLabel}</span>
            </label>
          </div>
        </div>
      {/if}

      {#if fileList.length > 0}
        <div class="section-box">
          <button class="files-toggle" onclick={() => (showFiles = !showFiles)}>
            {#if showFiles}<ChevronDown size={15} />{:else}<ChevronRight size={15} />{/if}
            <FileText size={14} />
            <span>{dict.installModal.filesPreview} ({fileList.length})</span>
          </button>
          {#if showFiles}
            <div class="file-scroll">
              {#each fileList as f (f)}
                <div class="file-line">{f}</div>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
    </div>

    <div class="modal-foot">
      <button class="btn btn-secondary" disabled={busy} onclick={onCancel}>
        {dict.library.cancel}
      </button>
      <button class="btn btn-primary" disabled={!canConfirm} onclick={submit}>
        {busy ? dict.installModal.installing : dict.installModal.confirmInstall}
      </button>
    </div>
  </div>
</div>

<style>
  .modal-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 16px 20px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .modal-head h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
  }

  .modal-body {
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    overflow-y: auto;
  }

  .modal-foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 14px 20px;
    border-top: 1px solid var(--border-subtle);
    background: var(--surface-bench);
  }

  .summary-row {
    display: flex;
    gap: 12px;
    align-items: center;
  }

  .thumb {
    width: 72px;
    height: 44px;
    object-fit: contain;
    background: #121513;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .thumb-fallback {
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--surface-chassis);
    color: var(--ink-muted);
  }

  .summary-info {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .summary-name {
    font-size: 15px;
    font-weight: 600;
  }

  .summary-meta {
    display: flex;
    gap: 10px;
    font-size: 12.5px;
    color: var(--ink-muted);
  }

  .local-box {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .file-chip {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: 13px;
    font-weight: 500;
    color: var(--ink-primary);
  }

  .match-banner {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    font-size: 12.5px;
  }

  .match-banner.ok {
    background: var(--status-live-soft);
    border: 1px solid rgba(111, 174, 126, 0.3);
    color: #b4dfbc;
  }

  .match-banner.muted {
    background: var(--surface-bench);
    border: 1px solid var(--border-subtle);
    color: var(--ink-muted);
  }

  .wrapper-note {
    font-size: 12px;
    color: var(--ink-muted);
  }

  .wrapper-note code {
    color: var(--accent);
  }

  .edit-grid {
    display: grid;
    grid-template-columns: 2fr 1fr;
    gap: 10px;
  }

  .edit-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--ink-secondary);
  }

  .section-box {
    background: var(--surface-bench);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    padding: 11px 13px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .section-head {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--ink-primary);
  }

  .dep-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .dep-row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }

  .dep-name {
    flex: 1;
    color: var(--ink-primary);
  }

  .check-line {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
    color: var(--ink-primary);
    cursor: pointer;
    padding-top: 2px;
  }

  .check-line input {
    accent-color: var(--accent);
    width: 15px;
    height: 15px;
  }

  .alert {
    display: flex;
    gap: 10px;
    padding: 11px 13px;
    border-radius: var(--radius-md);
    font-size: 12.5px;
    align-items: flex-start;
  }

  .alert-fault {
    background: var(--status-fault-soft);
    border: 1px solid rgba(209, 100, 92, 0.35);
    color: #f0a49e;
  }

  .alert-warn {
    background: var(--status-warn-soft);
    border: 1px solid rgba(216, 155, 66, 0.35);
    color: #f0cb8b;
  }

  .conflict-col {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .conflict-paths {
    display: flex;
    flex-direction: column;
    gap: 3px;
    max-height: 120px;
    overflow-y: auto;
  }

  .c-path {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    font-size: 11.5px;
  }

  .c-path code {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .c-owner {
    color: var(--ink-muted);
    white-space: nowrap;
  }

  .files-toggle {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    font-weight: 500;
    color: var(--ink-secondary);
    text-align: left;
  }

  .files-toggle:hover {
    color: var(--ink-primary);
  }

  .file-scroll {
    max-height: 170px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding-top: 4px;
    border-top: 1px solid var(--border-subtle);
  }

  .file-line {
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-size: 11.5px;
    color: var(--ink-muted);
    overflow-wrap: anywhere;
  }

  .muted {
    color: var(--ink-muted);
  }

  .small {
    font-size: 12px;
  }
</style>
