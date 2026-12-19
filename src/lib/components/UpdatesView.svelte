<script lang="ts">
  import { RefreshCw, ArrowUpCircle, CheckCircle2, AlertTriangle, Package, WifiOff } from "@lucide/svelte";
  import type { UpdateCheckEntry, UpdatesResponse } from "../api/backend";
  import type { Dict } from "../i18n/en";
  import { formatBytes, proxyForgeImg } from "../utils/format";

  let {
    dict,
    data,
    loading,
    updatingId,
    updatingAll,
    hasForgeMods,
    onCheck,
    onUpdateOne,
    onUpdateAll,
    onOpenForgeMod,
  }: {
    dict: Dict;
    data: UpdatesResponse | null;
    loading: boolean;
    updatingId: string | null;
    updatingAll: boolean;
    hasForgeMods: boolean;
    onCheck: (force: boolean) => void;
    onUpdateOne: (entry: UpdateCheckEntry) => void;
    onUpdateAll: () => void;
    onOpenForgeMod: (forgeId: number) => void;
  } = $props();

  let booted = $state(false);
  $effect(() => {
    if (!booted && hasForgeMods && !data && !loading) {
      booted = true;
      onCheck(false);
    }
  });

  const hasAny = $derived(
    data &&
      (data.updates.length > 0 ||
        data.blocked.length > 0 ||
        data.incompatible.length > 0 ||
        data.upToDate.length > 0)
  );
</script>

<div class="page">
  <header class="page-head">
    <div>
      <h1>{dict.updates.title}</h1>
      <p class="sub">{dict.updates.configKept}</p>
    </div>
    <div class="head-actions">
      {#if data && data.updates.length > 1}
        <button
          class="btn btn-primary"
          disabled={updatingAll || loading}
          onclick={onUpdateAll}
        >
          <ArrowUpCircle size={15} />
          <span>{updatingAll ? dict.updates.updatingAll : `${dict.updates.updateAll} (${data.updates.length})`}</span>
        </button>
      {/if}
      <button
        class="btn btn-secondary"
        disabled={loading || updatingAll}
        onclick={() => onCheck(true)}
      >
        <RefreshCw size={14} />
        <span>{loading ? dict.updates.checking : dict.updates.checkBtn}</span>
      </button>
    </div>
  </header>

  {#if data?.fromCache}
    <div class="cache-banner">
      <WifiOff size={14} />
      <span>{dict.updates.offlineBanner}</span>
    </div>
  {/if}

  <div class="scroll">
    {#if !hasForgeMods}
      <div class="state-box">
        <Package size={34} strokeWidth={1.5} />
        <h3>{dict.updates.noModsTitle}</h3>
        <p>{dict.updates.noModsBody}</p>
      </div>
    {:else if loading && !data}
      <div class="state-box">
        <p>{dict.updates.checking}</p>
      </div>
    {:else if !hasAny && data}
      <div class="state-box">
        <CheckCircle2 size={34} strokeWidth={1.5} />
        <h3>{dict.updates.emptyTitle}</h3>
        <p>{dict.updates.emptyBody}</p>
      </div>
    {:else if data}
      {#if data.updates.length > 0}
        <section class="group">
          <h2>{dict.updates.readySection} ({data.updates.length})</h2>
          <div class="rows">
            {#each data.updates as u (u.installedModId)}
              <div class="row">
                {#if u.thumbnailUrl}
                  <img class="thumb" src={proxyForgeImg(u.thumbnailUrl)} alt="" loading="lazy" referrerpolicy="no-referrer" />
                {:else}
                  <div class="thumb thumb-empty"><Package size={16} /></div>
                {/if}
                <div class="info">
                  <button class="name-btn" onclick={() => onOpenForgeMod(u.forgeId)}>
                    {u.name}
                  </button>
                  <div class="meta tabular">
                    <span>v{u.currentVersion}</span>
                    <span class="arrow">to</span>
                    <strong class="new-ver">v{u.targetVersion ?? "?"}</strong>
                    {#if u.contentLength}
                      <span class="muted">{formatBytes(u.contentLength)}</span>
                    {/if}
                  </div>
                </div>
                <button
                  class="btn btn-primary btn-sm"
                  disabled={updatingAll || updatingId === u.installedModId}
                  onclick={() => onUpdateOne(u)}
                >
                  {updatingId === u.installedModId ? dict.updates.updatingAll : dict.updates.updateBtn}
                </button>
              </div>
            {/each}
          </div>
        </section>
      {/if}

      {#if data.blocked.length > 0}
        <section class="group">
          <h2>{dict.updates.blockedSection} ({data.blocked.length})</h2>
          <div class="rows">
            {#each data.blocked as u (u.installedModId)}
              <div class="row">
                <AlertTriangle size={16} class="warn-icon" />
                <div class="info">
                  <button class="name-btn" onclick={() => onOpenForgeMod(u.forgeId)}>
                    {u.name}
                  </button>
                  <div class="meta tabular">
                    <span>v{u.currentVersion}</span>
                    {#if u.targetVersion}
                      <span>({u.targetVersion})</span>
                    {/if}
                    {#if u.reason}
                      <span class="muted">{u.reason}</span>
                    {/if}
                  </div>
                </div>
              </div>
            {/each}
          </div>
        </section>
      {/if}

      {#if data.incompatible.length > 0}
        <section class="group">
          <h2>{dict.updates.incompatibleSection} ({data.incompatible.length})</h2>
          <div class="rows">
            {#each data.incompatible as u (u.installedModId)}
              <div class="row">
                <div class="info">
                  <button class="name-btn" onclick={() => onOpenForgeMod(u.forgeId)}>
                    {u.name}
                  </button>
                  <div class="meta tabular">
                    <span>v{u.currentVersion}</span>
                    <span class="tag tag-fault">SPT {data.sptVersion}</span>
                  </div>
                </div>
              </div>
            {/each}
          </div>
        </section>
      {/if}

      {#if data.upToDate.length > 0}
        <section class="group">
          <h2>{dict.updates.upToDateSection} ({data.upToDate.length})</h2>
          <div class="rows compact">
            {#each data.upToDate as u (u.installedModId)}
              <div class="row">
                <div class="info-inline">
                  <button class="name-btn" onclick={() => onOpenForgeMod(u.forgeId)}>
                    {u.name}
                  </button>
                  <span class="muted tabular">v{u.currentVersion}</span>
                </div>
                <span class="tag tag-live">OK</span>
              </div>
            {/each}
          </div>
        </section>
      {/if}

      {#if data.unmatchedLocal.length > 0}
        <section class="group">
          <h2>{dict.updates.unmatchedSection} ({data.unmatchedLocal.length})</h2>
          <p class="local-list">{data.unmatchedLocal.join(", ")}</p>
        </section>
      {/if}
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
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    padding: 20px 26px 14px;
    flex-wrap: wrap;
  }

  h1 {
    margin: 0;
    font-size: 20px;
    font-weight: 600;
  }

  .sub {
    margin: 4px 0 0;
    font-size: 12.5px;
    color: var(--ink-muted);
  }

  .head-actions {
    display: flex;
    gap: 8px;
  }

  .cache-banner {
    margin: 0 26px 10px;
    padding: 7px 12px;
    border-radius: var(--radius-sm);
    background: var(--surface-plate);
    border: 1px solid var(--border-subtle);
    color: var(--ink-muted);
    font-size: 12px;
    display: flex;
    align-items: center;
    gap: 7px;
  }

  .scroll {
    flex: 1;
    overflow-y: auto;
    padding: 0 26px 28px;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .group h2 {
    margin: 0 0 8px;
    font-size: 13.5px;
    font-weight: 600;
    color: var(--ink-secondary);
  }

  .rows {
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background: var(--surface-plate);
    overflow: hidden;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 11px 15px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .row:last-child {
    border-bottom: 0;
  }

  .thumb {
    width: 60px;
    height: 36px;
    object-fit: cover;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .thumb-empty {
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--surface-chassis);
    color: var(--ink-muted);
  }

  .info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .info-inline {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .name-btn {
    font-size: 14px;
    font-weight: 500;
    color: var(--ink-primary);
    text-align: left;
  }

  .name-btn:hover {
    color: var(--accent);
  }

  .meta {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12.5px;
    color: var(--ink-secondary);
    flex-wrap: wrap;
  }

  .arrow {
    color: var(--ink-muted);
  }

  .new-ver {
    color: var(--accent);
  }

  .muted {
    color: var(--ink-muted);
  }

  .local-list {
    margin: 0;
    font-size: 13px;
    color: var(--ink-muted);
  }
</style>
