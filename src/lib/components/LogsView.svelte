<script lang="ts">
  import { RefreshCw, FolderOpen, Copy, AlertTriangle, Trash2 } from "@lucide/svelte";
  import {
    api,
    type LogContentResponse,
    type LogSourceInfo,
  } from "../api/backend";
  import type { Dict } from "../i18n/en";
  import { translateError } from "../i18n";
  import { formatBytes } from "../utils/format";

  let {
    dict,
    lang,
    onNotify,
  }: {
    dict: Dict;
    lang: string;
    onNotify: (kind: "success" | "error" | "info", text: string) => void;
  } = $props();

  let sources = $state<LogSourceInfo[]>([]);
  let selectedId = $state("");
  let content = $state<LogContentResponse | null>(null);
  let loading = $state(false);
  let onlyIssues = $state(false);
  let search = $state("");
  let booted = $state(false);

  function lineLevel(line: string): "error" | "warn" | "info" {
    const l = line.toLowerCase();
    if (
      l.includes("[error") ||
      l.includes("error:") ||
      l.includes("exception") ||
      l.includes("[fatal") ||
      l.includes("fail]")
    ) {
      return "error";
    }
    if (l.includes("[warn") || l.includes("warning:")) {
      return "warn";
    }
    return "info";
  }

  const visibleLines = $derived.by(() => {
    const lines = content?.lines ?? [];
    const q = search.trim().toLowerCase();
    return lines
      .map((text, idx) => ({ idx, text, level: lineLevel(text) }))
      .filter((row) => {
        if (onlyIssues && row.level === "info") return false;
        if (q && !row.text.toLowerCase().includes(q)) return false;
        return true;
      });
  });

  async function refreshSources(keepId?: string) {
    loading = true;
    try {
      const list = await api.listLogSources();
      sources = list;
      const pick =
        list.find((s) => s.id === (keepId ?? selectedId) && s.exists)?.id ??
        list.find((s) => s.exists)?.id ??
        list[0]?.id ??
        "";
      selectedId = pick;
      if (pick) {
        content = await api.readLogSource(pick, 600);
      } else {
        content = null;
      }
    } catch (e) {
      onNotify("error", translateError(lang, e));
    } finally {
      loading = false;
    }
  }

  async function selectSource(id: string) {
    selectedId = id;
    loading = true;
    try {
      content = await api.readLogSource(id, 600);
    } catch (e) {
      onNotify("error", translateError(lang, e));
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    if (!booted) {
      booted = true;
      refreshSources();
    }
  });

  async function copyErrors() {
    const lines = (content?.lines ?? []).filter((l) => lineLevel(l) !== "info");
    const payload = (lines.length > 0 ? lines : (content?.lines ?? []).slice(-60)).join("\n");
    if (!payload) return;
    await navigator.clipboard.writeText(payload).catch(() => {});
    onNotify("success", dict.logs.copiedToast);
  }

  function openLogsFolder() {
    api
      .openFolder("logs", selectedId || undefined)
      .catch((e) => onNotify("error", translateError(lang, e)));
  }

  async function clearSelectedLog() {
    if (!selectedId || !content?.source.exists) return;
    loading = true;
    try {
      await api.clearLogSource(selectedId);
      onNotify("success", dict.logs.clearedToast);
      await refreshSources(selectedId);
    } catch (e) {
      onNotify("error", translateError(lang, e));
      loading = false;
    }
  }
</script>

<div class="page">
  <header class="page-head">
    <h1>{dict.logs.title}</h1>
    <div class="head-actions">
      <button class="btn btn-secondary btn-sm" onclick={copyErrors} disabled={!content || content.lines.length === 0}>
        <Copy size={14} />
        <span>{dict.logs.copyErrors}</span>
      </button>
      <button class="btn btn-secondary btn-sm" onclick={openLogsFolder}>
        <FolderOpen size={14} />
        <span>{dict.logs.openFolder}</span>
      </button>
      <button class="btn btn-secondary btn-sm" onclick={() => refreshSources(selectedId)} disabled={loading}>
        <RefreshCw size={14} />
        <span>{dict.logs.refresh}</span>
      </button>
      <button
        class="btn btn-danger btn-sm"
        onclick={clearSelectedLog}
        disabled={loading || !content || !content.source.exists || content.source.size === 0}
      >
        <Trash2 size={14} />
        <span>{dict.logs.clearBtn}</span>
      </button>
    </div>
  </header>

  <div class="toolbar">
    <div class="source-pills">
      {#each sources as src (src.id)}
        <button
          class="src-pill"
          class:active={selectedId === src.id}
          class:missing={!src.exists}
          onclick={() => selectSource(src.id)}
        >
          <span>{src.label}</span>
          {#if src.exists}
            <span class="sz tabular">{formatBytes(src.size)}</span>
          {/if}
        </button>
      {/each}
    </div>

    <div class="filter-row">
      <input
        class="field log-search"
        type="text"
        bind:value={search}
        placeholder={dict.logs.searchPlaceholder}
      />
      <div class="seg">
        <button class="seg-btn" class:active={!onlyIssues} onclick={() => (onlyIssues = false)}>
          {dict.logs.filterAll}
        </button>
        <button class="seg-btn" class:active={onlyIssues} onclick={() => (onlyIssues = true)}>
          {dict.logs.filterIssues}
        </button>
      </div>
    </div>
  </div>

  {#if content && content.source.exists}
    <div class="stats-bar tabular">
      {#if content.errorCount > 0}
        <span class="tag tag-fault">
          <AlertTriangle size={11} />
          {content.errorCount} {dict.logs.errorsLabel}
        </span>
      {/if}
      {#if content.warnCount > 0}
        <span class="tag tag-warn">{content.warnCount} {dict.logs.warnsLabel}</span>
      {/if}
      {#if content.truncated}
        <span class="muted">{dict.logs.truncatedNote}</span>
      {/if}
    </div>
  {/if}

  <div class="log-wrap">
    {#if sources.length === 0}
      <div class="state-box"><p>{dict.logs.noSources}</p></div>
    {:else if !content || !content.source.exists || content.lines.length === 0}
      <div class="state-box"><p>{dict.logs.emptyFile}</p></div>
    {:else if visibleLines.length === 0}
      <div class="state-box"><p>{dict.logs.noMatches}</p></div>
    {:else}
      <div class="log-view">
        {#each visibleLines as row (row.idx)}
          <div class="log-line lv-{row.level}">{row.text}</div>
        {/each}
      </div>
    {/if}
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
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 20px 26px 12px;
    gap: 12px;
    flex-wrap: wrap;
  }

  h1 {
    margin: 0;
    font-size: 20px;
    font-weight: 600;
  }

  .head-actions {
    display: flex;
    gap: 8px;
  }

  .toolbar {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 0 26px 10px;
  }

  .source-pills {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .src-pill {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    height: 30px;
    padding: 0 11px;
    border-radius: var(--radius-sm);
    background: var(--surface-plate);
    border: 1px solid var(--border-subtle);
    font-size: 12.5px;
    color: var(--ink-secondary);
  }

  .src-pill.active {
    border-color: var(--accent);
    color: var(--ink-primary);
    background: var(--accent-soft);
  }

  .src-pill.missing {
    opacity: 0.55;
  }

  .sz {
    font-size: 11px;
    color: var(--ink-muted);
  }

  .filter-row {
    display: flex;
    gap: 10px;
    align-items: center;
    flex-wrap: wrap;
  }

  .log-search {
    flex: 1;
    min-width: 220px;
    max-width: 380px;
  }

  .seg {
    display: inline-flex;
    background: var(--surface-chassis);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    padding: 2px;
    gap: 2px;
  }

  .seg-btn {
    padding: 4px 10px;
    border-radius: 3px;
    font-size: 12px;
    font-weight: 500;
    color: var(--ink-muted);
  }

  .seg-btn.active {
    background: var(--surface-elevated);
    color: var(--ink-primary);
  }

  .stats-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 26px 8px;
    font-size: 12px;
  }

  .muted {
    color: var(--ink-muted);
  }

  .log-wrap {
    flex: 1;
    min-height: 0;
    padding: 0 26px 24px;
    display: flex;
    flex-direction: column;
  }

  .log-view {
    flex: 1;
    overflow: auto;
    background: var(--surface-chassis);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    padding: 10px 12px;
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-size: 12px;
    line-height: 1.5;
  }

  .log-line {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--ink-secondary);
    padding: 1px 4px;
    border-radius: 2px;
  }

  .log-line.lv-error {
    color: #f09e98;
    background: rgba(209, 100, 92, 0.12);
  }

  .log-line.lv-warn {
    color: #edc582;
    background: rgba(216, 155, 66, 0.08);
  }
</style>
