<script lang="ts">
  import { Download, Package, FolderCheck } from "@lucide/svelte";
  import type { InstallProgressEvent } from "../api/backend";
  import type { Dict } from "../i18n/en";
  import { formatBytes, formatEta, formatSpeed } from "../utils/format";

  let {
    dict,
    lang,
    progress,
    compact = false,
  }: {
    dict: Dict;
    lang: string;
    progress: InstallProgressEvent;
    compact?: boolean;
  } = $props();

  const percent = $derived.by(() => {
    if (progress.phase === "done") return 100;
    if (progress.bytesTotal && progress.bytesTotal > 0) {
      return Math.min(100, Math.max(0, (progress.bytesDone / progress.bytesTotal) * 100));
    }
    if (progress.filesTotal > 0) {
      return Math.min(100, Math.max(0, (progress.filesDone / progress.filesTotal) * 100));
    }
    return null;
  });

  const phaseLabel = $derived.by(() => {
    if (progress.phase === "downloading") return dict.installModal.phaseDownloading;
    if (progress.phase === "extracting") return dict.installModal.phaseExtracting;
    if (progress.phase === "installing") return dict.installModal.phaseInstalling;
    if (progress.phase === "done") return dict.installModal.phaseDone;
    return progress.message ?? "";
  });

  const sizeText = $derived.by(() => {
    if (progress.bytesTotal && progress.bytesTotal > 0) {
      return `${formatBytes(progress.bytesDone)} / ${formatBytes(progress.bytesTotal)}`;
    }
    if (progress.bytesDone > 0) {
      return formatBytes(progress.bytesDone);
    }
    return "";
  });

  const filesText = $derived.by(() => {
    if (progress.filesTotal > 0 && (progress.phase === "extracting" || progress.phase === "installing")) {
      return `${progress.filesDone} / ${progress.filesTotal} ${dict.installModal.filesShort}`;
    }
    return "";
  });
</script>

<div class="progress-card" class:compact>
  <div class="progress-top">
    <div class="progress-title">
      {#if progress.phase === "downloading"}
        <Download size={14} class="phase-icon" />
      {:else if progress.phase === "extracting"}
        <Package size={14} class="phase-icon" />
      {:else}
        <FolderCheck size={14} class="phase-icon" />
      {/if}
      <span class="phase-text">{phaseLabel}</span>
      {#if progress.totalItems > 1}
        <span class="step-badge tabular">{progress.currentItem}/{progress.totalItems}</span>
      {/if}
      <span class="mod-name" title={progress.modName}>{progress.modName}</span>
    </div>
    {#if percent !== null}
      <span class="pct tabular">{Math.round(percent)}%</span>
    {/if}
  </div>

  <div class="track" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent !== null ? Math.round(percent) : undefined}>
    <div
      class="fill"
      class:indeterminate={percent === null}
      class:extracting={progress.phase === "extracting"}
      class:installing={progress.phase === "installing"}
      style:width={percent !== null ? `${percent}%` : undefined}
    ></div>
  </div>

  <div class="progress-meta tabular">
    <div class="meta-left">
      {#if sizeText}
        <span>{sizeText}</span>
      {/if}
      {#if filesText}
        <span class="sep">·</span>
        <span>{filesText}</span>
      {/if}
    </div>
    <div class="meta-right">
      {#if progress.speedBps > 0 && progress.phase !== "done"}
        <span>{formatSpeed(progress.speedBps, lang)}</span>
      {/if}
      {#if progress.etaSeconds !== null && progress.etaSeconds > 0 && progress.phase !== "done"}
        <span class="sep">·</span>
        <span>{dict.installModal.etaLabel}: {formatEta(progress.etaSeconds, lang)}</span>
      {/if}
    </div>
  </div>
</div>

<style>
  .progress-card {
    background: var(--surface-bench);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-md);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .progress-card.compact {
    background: var(--surface-plate);
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.48);
    border-left: 3px solid var(--accent);
  }

  .progress-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
  }

  .progress-title {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    font-size: 12.5px;
    color: var(--ink-primary);
  }

  .progress-title :global(.phase-icon) {
    color: var(--accent);
    flex-shrink: 0;
  }

  .phase-text {
    font-weight: 600;
    flex-shrink: 0;
  }

  .step-badge {
    font-size: 11px;
    font-weight: 600;
    padding: 1px 5px;
    border-radius: 3px;
    background: var(--accent-soft);
    color: var(--accent);
    flex-shrink: 0;
  }

  .mod-name {
    color: var(--ink-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }

  .pct {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--accent);
    flex-shrink: 0;
  }

  .track {
    position: relative;
    width: 100%;
    height: 7px;
    border-radius: 99px;
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
    overflow: hidden;
  }

  .fill {
    height: 100%;
    border-radius: 99px;
    background: linear-gradient(90deg, #b88135 0%, var(--accent) 100%);
    transition: width 110ms linear;
  }

  .fill.extracting {
    background: linear-gradient(90deg, #5d8da3 0%, var(--status-info) 100%);
  }

  .fill.installing {
    background: linear-gradient(90deg, #548f62 0%, var(--status-live) 100%);
  }

  .fill.indeterminate {
    width: 35% !important;
    animation: slide 1.25s var(--ease-in-out) infinite;
  }

  @keyframes slide {
    0% {
      transform: translateX(-110%);
    }
    100% {
      transform: translateX(300%);
    }
  }

  .progress-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: 11.5px;
    color: var(--ink-muted);
    flex-wrap: wrap;
  }

  .meta-left,
  .meta-right {
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .sep {
    opacity: 0.6;
  }
</style>
