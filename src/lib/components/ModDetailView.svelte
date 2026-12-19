<script lang="ts">
  import {
    ArrowLeft,
    Download,
    ExternalLink,
    RefreshCw,
    Code2,
    Package,
    FileText,
    Images,
  } from "@lucide/svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import {
    api,
    type ForgeAddonSummary,
    type ForgeDependencyItem,
    type ForgeFileTree,
    type ForgeModDetail,
    type InstalledMod,
  } from "../api/backend";
  import type { Dict } from "../i18n/en";
  import { translateError } from "../i18n";
  import { formatBytes, formatDate, formatNumber, isSafeHttpUrl, proxyForgeImg } from "../utils/format";
  import { renderSafeMarkdown } from "../utils/markdown";
  import HtmlDescription from "./HtmlDescription.svelte";

  type TabId = "overview" | "changelog" | "files" | "addons";

  let {
    dict,
    lang,
    modId,
    installedMod,
    installing,
    onBack,
    onRequestInstall,
    onOpenAddon,
    onOpenLightbox,
  }: {
    dict: Dict;
    lang: string;
    modId: number;
    installedMod: InstalledMod | undefined;
    installing: boolean;
    onBack: () => void;
    onRequestInstall: (modId: number, versionId: number) => void;
    onOpenAddon: (addonId: number) => void;
    onOpenLightbox: (images: string[], index: number) => void;
  } = $props();

  let detail = $state<ForgeModDetail | null>(null);
  let loading = $state(true);
  let errorMsg = $state<string | null>(null);
  let activeTab = $state<TabId>("overview");
  let selectedVersionId = $state<number>(0);

  let deps = $state<ForgeDependencyItem[] | null>(null);
  let fileTree = $state<ForgeFileTree | null>(null);
  let modAddons = $state<ForgeAddonSummary[] | null>(null);
  let loadingFiles = $state(false);
  let loadingAddons = $state(false);
  let loadedId = $state(-1);

  const selectedVersion = $derived(
    detail?.versions.find((v) => v.id === selectedVersionId) ?? detail?.versions[0] ?? null
  );

  const gallery = $derived.by(() => {
    if (!detail) return [];
    const list: string[] = [];
    if (detail.summary.thumbnail && isSafeHttpUrl(detail.summary.thumbnail)) {
      list.push(detail.summary.thumbnail);
    }
    for (const u of detail.imageUrls) {
      if (!list.includes(u)) list.push(u);
    }
    return list;
  });

  const actionLabel = $derived.by(() => {
    if (!selectedVersion) return dict.detail.install;
    if (!installedMod) return dict.detail.install;
    if (installedMod.version === selectedVersion.version) return dict.detail.reinstall;
    return `${dict.detail.updateTo} v${selectedVersion.version}`;
  });

  async function loadDetail(forceRefresh = false) {
    loading = true;
    errorMsg = null;
    try {
      const res = await api.getForgeModDetail(modId, forceRefresh);
      detail = res;
      selectedVersionId = res.versions[0]?.id ?? 0;
      deps = null;
      fileTree = null;
      modAddons = null;
    } catch (e) {
      errorMsg = translateError(lang, e);
    } finally {
      loading = false;
    }
  }

  async function loadFilesAndDeps() {
    if (!detail || !selectedVersion) return;
    loadingFiles = true;
    try {
      const plan = await api.getForgeInstallPlan(detail.summary.id, selectedVersion.id);
      deps = plan.dependencies;
      fileTree = plan.fileTree;
    } catch {
      deps = [];
      fileTree = null;
    } finally {
      loadingFiles = false;
    }
  }

  $effect(() => {
    if (modId !== loadedId) {
      loadedId = modId;
      activeTab = "overview";
      loadDetail(false);
    }
  });

  $effect(() => {
    if (activeTab === "files" && detail && selectedVersion && deps === null && !loadingFiles) {
      loadFilesAndDeps();
    }
    if (activeTab === "addons" && detail && modAddons === null && !loadingAddons) {
      loadingAddons = true;
      api
        .searchForgeAddons({ modId: detail.summary.id, perPage: 24 })
        .then((r) => (modAddons = r.items))
        .catch(() => (modAddons = []))
        .finally(() => (loadingAddons = false));
    }
  });

  function handleImageClick(src: string) {
    const idx = gallery.indexOf(src);
    if (idx >= 0) {
      onOpenLightbox(gallery, idx);
    } else {
      onOpenLightbox([src, ...gallery], 0);
    }
  }

  function openExternal(url: string | null | undefined) {
    if (url && isSafeHttpUrl(url)) {
      openUrl(url).catch(() => {});
    }
  }

  function handleChangelogClick(e: MouseEvent) {
    const anchor = (e.target as HTMLElement | null)?.closest("a");
    if (anchor) {
      const href = anchor.getAttribute("href");
      e.preventDefault();
      if (href && isSafeHttpUrl(href)) {
        openUrl(href).catch(() => {});
      }
    }
  }
</script>

<div class="page">
  <div class="top-bar">
    <button class="btn btn-ghost btn-sm" onclick={onBack}>
      <ArrowLeft size={15} />
      <span>{dict.detail.back}</span>
    </button>
    {#if detail}
      <div class="top-right">
        {#if detail.fromCache}
          <span class="tag">{dict.detail.offlineCache}</span>
        {/if}
        <button class="btn btn-ghost btn-sm" onclick={() => loadDetail(true)}>
          <RefreshCw size={14} />
          <span>{dict.detail.refresh}</span>
        </button>
      </div>
    {/if}
  </div>

  <div class="scroll">
    {#if loading}
      <div class="state-box">
        <p>{dict.detail.loading}</p>
      </div>
    {:else if errorMsg}
      <div class="state-box">
        <h3>{errorMsg}</h3>
        <button class="btn btn-secondary" onclick={() => loadDetail(true)}>
          {dict.detail.refresh}
        </button>
      </div>
    {:else if detail}
      <section class="hero">
        <div class="hero-thumb">
          {#if detail.summary.thumbnail}
            <button class="thumb-btn" onclick={() => handleImageClick(detail!.summary.thumbnail!)}>
              <img src={proxyForgeImg(detail.summary.thumbnail)} alt="" referrerpolicy="no-referrer" />
            </button>
          {:else}
            <div class="thumb-empty"><Package size={30} /></div>
          {/if}
        </div>

        <div class="hero-info">
          <h1>{detail.summary.name}</h1>
          <div class="meta-line">
            <span class="author">{detail.summary.ownerName}</span>
            {#if detail.summary.category}
              <span class="tag">{detail.summary.category.title}</span>
            {/if}
            {#if detail.summary.fikaCompatibility}
              <span class="tag tag-info">{dict.detail.fikaCompatible}</span>
            {/if}
            <span class="dl tabular">
              <Download size={13} />
              {formatNumber(detail.summary.downloads)}
            </span>
          </div>

          {#if detail.summary.teaser}
            <p class="teaser">{detail.summary.teaser}</p>
          {/if}

          <div class="cta-row">
            {#if detail.versions.length > 0}
              <select
                class="field ver-select tabular"
                bind:value={selectedVersionId}
                onchange={() => {
                  deps = null;
                  fileTree = null;
                }}
              >
                {#each detail.versions as v (v.id)}
                  <option value={v.id}>
                    v{v.version}
                    {v.sptVersionConstraint ? ` (${v.sptVersionConstraint})` : ""}
                  </option>
                {/each}
              </select>

              <button
                class="btn btn-primary"
                disabled={installing || !selectedVersion}
                onclick={() => selectedVersion && onRequestInstall(detail!.summary.id, selectedVersion.id)}
              >
                <Download size={15} />
                <span>{actionLabel}</span>
              </button>
            {/if}

            {#if installedMod}
              <span class="tag tag-live tabular">
                {dict.detail.installedAs} v{installedMod.version}
              </span>
            {/if}
          </div>

          <div class="ext-links">
            {#if detail.summary.detailUrl}
              <button class="ext-btn" onclick={() => openExternal(detail!.summary.detailUrl)}>
                <ExternalLink size={13} />
                <span>{dict.detail.openOnForge}</span>
              </button>
            {/if}
            {#each detail.sourceCodeLinks as link (link.url)}
              <button class="ext-btn" onclick={() => openExternal(link.url)}>
                <Code2 size={13} />
                <span>{link.label || dict.detail.sourceCode}</span>
              </button>
            {/each}
            {#if detail.license}
              <span class="license-note">{dict.detail.license}: {detail.license.name}</span>
            {/if}
          </div>
        </div>
      </section>

      {#if gallery.length > 1}
        <div class="gallery-strip">
          <div class="gallery-label">
            <Images size={14} />
            <span>{dict.detail.gallery} ({gallery.length})</span>
          </div>
          <div class="gallery-row">
            {#each gallery as img, i (img)}
              <button class="gal-thumb" onclick={() => onOpenLightbox(gallery, i)}>
                <img src={proxyForgeImg(img)} alt="" loading="lazy" referrerpolicy="no-referrer" />
              </button>
            {/each}
          </div>
        </div>
      {/if}

      <div class="tabs-bar" role="tablist">
        <button
          role="tab"
          aria-selected={activeTab === "overview"}
          class="tab"
          class:active={activeTab === "overview"}
          onclick={() => (activeTab = "overview")}
        >
          {dict.detail.tabOverview}
        </button>
        <button
          role="tab"
          aria-selected={activeTab === "changelog"}
          class="tab"
          class:active={activeTab === "changelog"}
          onclick={() => (activeTab = "changelog")}
        >
          {dict.detail.tabChangelog}
        </button>
        <button
          role="tab"
          aria-selected={activeTab === "files"}
          class="tab"
          class:active={activeTab === "files"}
          onclick={() => (activeTab = "files")}
        >
          {dict.detail.tabFiles}
        </button>
        <button
          role="tab"
          aria-selected={activeTab === "addons"}
          class="tab"
          class:active={activeTab === "addons"}
          onclick={() => (activeTab = "addons")}
        >
          {dict.detail.tabAddons}
        </button>
      </div>

      <div class="tab-panel-body">
        {#if activeTab === "overview"}
          <HtmlDescription
            html={detail.descriptionHtml}
            emptyText={dict.detail.emptyDescription}
            onImageClick={handleImageClick}
          />
        {:else if activeTab === "changelog"}
          {#if selectedVersion}
            <div class="cl-meta tabular">
              <strong>v{selectedVersion.version}</strong>
              {#if selectedVersion.publishedAt}
                <span>{formatDate(selectedVersion.publishedAt, lang)}</span>
              {/if}
              {#if selectedVersion.contentLength}
                <span>{formatBytes(selectedVersion.contentLength)}</span>
              {/if}
              {#if selectedVersion.sptVersionConstraint}
                <span class="tag">{selectedVersion.sptVersionConstraint}</span>
              {/if}
            </div>
            {#if selectedVersion.description}
              <!-- svelte-ignore a11y_click_events_have_key_events -->
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div class="rich-doc" onclick={handleChangelogClick}>
                {@html renderSafeMarkdown(selectedVersion.description)}
              </div>
            {:else}
              <p class="muted">{dict.detail.noChangelog}</p>
            {/if}
          {/if}
        {:else if activeTab === "addons"}
          <div class="panel-box">
            <h3>{dict.detail.tabAddons}</h3>
            {#if loadingAddons}
              <p class="muted">...</p>
            {:else if !modAddons || modAddons.length === 0}
              <p class="muted">{dict.detail.noAddons}</p>
            {:else}
              <div class="list-rows">
                {#each modAddons as addon (addon.id)}
                  <button class="item-row addon-row" onclick={() => onOpenAddon(addon.id)}>
                    <span>{addon.name}</span>
                    <div class="item-right">
                      <span class="muted tabular">{formatNumber(addon.downloads)}</span>
                      {#if addon.latestVersion}
                        <span class="tag tabular">v{addon.latestVersion.version}</span>
                      {/if}
                    </div>
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        {:else}
          <div class="files-grid">
            <div class="panel-box">
              <h3>{dict.detail.dependencies}</h3>
              {#if loadingFiles}
                <p class="muted">...</p>
              {:else if !deps || deps.length === 0}
                <p class="muted">{dict.detail.noDependencies}</p>
              {:else}
                <div class="list-rows">
                  {#each deps as dep (dep.id)}
                    <div class="item-row">
                      <span>{dep.name}</span>
                      <div class="item-right">
                        {#if dep.latestCompatibleVersion}
                          <span class="muted tabular">v{dep.latestCompatibleVersion.version}</span>
                        {/if}
                        {#if dep.alreadyInstalled}
                          <span class="tag tag-live">{dict.detail.alreadyInstalled}</span>
                        {/if}
                      </div>
                    </div>
                  {/each}
                </div>
              {/if}
            </div>

            <div class="panel-box">
              <h3>
                <FileText size={14} />
                <span>{dict.detail.fileTree}</span>
                {#if fileTree}
                  <span class="muted tabular">({fileTree.fileCount})</span>
                {/if}
              </h3>
              {#if loadingFiles}
                <p class="muted">...</p>
              {:else if !fileTree || fileTree.files.length === 0}
                <p class="muted">{dict.detail.noFileTree}</p>
              {:else}
                <div class="tree-scroll">
                  {#each fileTree.files as f (f)}
                    <div class="tree-line">{f}</div>
                  {/each}
                </div>
              {/if}
            </div>
          </div>
        {/if}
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

  .top-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 26px 10px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .top-right {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .scroll {
    flex: 1;
    overflow-y: auto;
    padding: 20px 26px 36px;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .hero {
    display: grid;
    grid-template-columns: 280px minmax(0, 1fr);
    gap: 22px;
    align-items: start;
  }

  .hero-thumb {
    aspect-ratio: 16 / 10;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-strong);
    background: #121513;
    overflow: hidden;
  }

  .thumb-btn {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 6px;
    cursor: zoom-in;
  }

  .thumb-btn img {
    max-width: 100%;
    max-height: 100%;
    width: auto;
    height: auto;
    object-fit: contain;
    display: block;
  }

  .thumb-empty {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--ink-muted);
  }

  .hero-info {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  h1 {
    margin: 0;
    font-size: 24px;
    font-weight: 600;
    line-height: 1.22;
    color: var(--ink-primary);
  }

  .meta-line {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    font-size: 13px;
  }

  .author {
    color: var(--ink-primary);
    font-weight: 500;
  }

  .dl {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--ink-muted);
  }

  .teaser {
    margin: 0;
    font-size: 14px;
    color: var(--ink-secondary);
    max-width: 72ch;
    line-height: 1.5;
  }

  .cta-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    margin-top: 2px;
  }

  .ver-select {
    min-width: 170px;
  }

  .ext-links {
    display: flex;
    align-items: center;
    gap: 14px;
    flex-wrap: wrap;
    font-size: 12.5px;
    color: var(--ink-muted);
  }

  .ext-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: var(--ink-secondary);
  }

  .ext-btn:hover {
    color: var(--accent);
  }

  .gallery-strip {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .gallery-label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    font-weight: 500;
    color: var(--ink-muted);
  }

  .gallery-row {
    display: flex;
    gap: 8px;
    overflow-x: auto;
    padding-bottom: 4px;
  }

  .gal-thumb {
    width: 136px;
    height: 78px;
    flex-shrink: 0;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    overflow: hidden;
    background: var(--surface-chassis);
    cursor: zoom-in;
  }

  .gal-thumb:hover {
    border-color: var(--accent);
  }

  .gal-thumb img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    background: #121513;
    display: block;
  }

  .tabs-bar {
    display: flex;
    gap: 4px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .tab {
    padding: 9px 16px;
    font-size: 13.5px;
    font-weight: 500;
    color: var(--ink-muted);
    border-bottom: 2px solid transparent;
    margin-bottom: -1px;
  }

  .tab:hover {
    color: var(--ink-primary);
  }

  .tab.active {
    color: var(--accent);
    border-bottom-color: var(--accent);
  }

  .tab-panel-body {
    min-height: 180px;
  }

  .cl-meta {
    display: flex;
    align-items: center;
    gap: 12px;
    font-size: 13px;
    color: var(--ink-muted);
    margin-bottom: 12px;
  }

  .cl-meta strong {
    color: var(--ink-primary);
  }

  .files-grid {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .panel-box {
    background: var(--surface-plate);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    padding: 14px 16px;
  }

  .panel-box h3 {
    margin: 0 0 10px;
    font-size: 14px;
    font-weight: 600;
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .list-rows {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .item-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 13px;
    padding: 6px 10px;
    background: var(--surface-bench);
    border-radius: var(--radius-sm);
  }

  .item-right {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .tree-scroll {
    max-height: 360px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .tree-line {
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-size: 12px;
    color: var(--ink-secondary);
    padding: 4px 8px;
    background: var(--surface-bench);
    border-radius: 3px;
    overflow-wrap: anywhere;
  }

  .muted {
    color: var(--ink-muted);
    font-size: 13px;
    margin: 0;
  }

  .addon-row {
    width: 100%;
    text-align: left;
    color: var(--ink-primary);
  }

  .addon-row:hover {
    background: var(--surface-elevated);
  }

  @media (max-width: 900px) {
    .hero {
      grid-template-columns: 1fr;
    }
  }
</style>
