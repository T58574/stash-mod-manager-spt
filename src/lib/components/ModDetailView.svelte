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
    Languages,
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
  import {
    categoryLabel,
    formatBytes,
    formatDate,
    formatNumber,
    isSafeHttpUrl,
    proxyForgeImg,
  } from "../utils/format";
  import { renderSafeMarkdown } from "../utils/markdown";
  import { translateHtmlPreservingMarkup, translateSingleText } from "../utils/translate";
  import HtmlDescription from "./HtmlDescription.svelte";

  type TabId = "overview" | "changelog" | "files" | "addons";

  let {
    dict,
    lang,
    modId,
    autoTranslate = true,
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
    autoTranslate?: boolean;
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

  let showOriginal = $state(false);
  let translating = $state(false);
  let translationAttempted = $state(false);
  let translatedTeaser = $state<string | null>(null);
  let translatedDescHtml = $state<string | null>(null);
  let translatedChangelogs = $state<Record<number, string>>({});
  let translateSeq = 0;

  const isRu = $derived(lang === "ru");
  const wantTranslation = $derived(isRu && autoTranslate && !showOriginal);
  const displayedTeaser = $derived(
    !showOriginal && isRu && translatedTeaser ? translatedTeaser : detail?.summary.teaser ?? null
  );
  const displayedDescHtml = $derived(
    !showOriginal && isRu && translatedDescHtml ? translatedDescHtml : detail?.descriptionHtml ?? ""
  );
  const displayedChangelogHtml = $derived.by(() => {
    if (!selectedVersion?.description) return "";
    if (!showOriginal && isRu && translatedChangelogs[selectedVersion.id]) {
      return translatedChangelogs[selectedVersion.id];
    }
    return renderSafeMarkdown(selectedVersion.description);
  });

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
      const preferred =
        res.versions.find((v) => v.sptCompat === "compatible") ?? res.versions[0];
      selectedVersionId = preferred?.id ?? 0;
      deps = null;
      fileTree = null;
      modAddons = null;
      translatedTeaser = null;
      translatedDescHtml = null;
      translatedChangelogs = {};
      translationAttempted = false;
      showOriginal = false;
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

  async function runModTranslation(force = false) {
    if (!detail || lang !== "ru") return;
    if (!force && (translationAttempted || translatedDescHtml !== null || translating)) return;
    const seq = ++translateSeq;
    const targetDetail = detail;
    translationAttempted = true;
    translating = true;
    try {
      const [teaserOut, descOut] = await Promise.all([
        targetDetail.summary.teaser
          ? translateSingleText(targetDetail.summary.teaser, "ru")
          : Promise.resolve(""),
        targetDetail.descriptionHtml
          ? translateHtmlPreservingMarkup(targetDetail.descriptionHtml, "ru")
          : Promise.resolve(""),
      ]);
      if (seq !== translateSeq) return;
      if (teaserOut && teaserOut !== targetDetail.summary.teaser) {
        translatedTeaser = teaserOut;
      }
      if (descOut && descOut !== targetDetail.descriptionHtml) {
        translatedDescHtml = descOut;
      }
    } finally {
      if (seq === translateSeq) translating = false;
    }
  }

  async function toggleTranslation() {
    if (!isRu) return;
    if (!showOriginal && translatedDescHtml !== null) {
      showOriginal = true;
    } else {
      showOriginal = false;
      if (translatedDescHtml === null) {
        await runModTranslation(true);
      }
    }
  }

  $effect(() => {
    if (detail && wantTranslation && !translationAttempted && translatedDescHtml === null && !translating) {
      runModTranslation(false);
    }
  });

  $effect(() => {
    const ver = selectedVersion;
    if (
      activeTab === "changelog" &&
      ver &&
      ver.description &&
      isRu &&
      !showOriginal &&
      (autoTranslate || translatedDescHtml !== null) &&
      !translatedChangelogs[ver.id]
    ) {
      const rawHtml = renderSafeMarkdown(ver.description);
      const vid = ver.id;
      translateHtmlPreservingMarkup(rawHtml, "ru").then((out) => {
        if (detail && out) {
          translatedChangelogs = { ...translatedChangelogs, [vid]: out };
        }
      });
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
        {#if isRu}
          <button class="btn btn-ghost btn-sm" disabled={translating} onclick={toggleTranslation}>
            <Languages size={14} />
            <span>
              {#if translating}
                {dict.detail.translating}
              {:else if !showOriginal && translatedDescHtml !== null}
                {dict.detail.showOriginal}
              {:else}
                {dict.detail.showTranslated}
              {/if}
            </span>
          </button>
        {/if}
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
    <div class="scroll-inner">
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
            <div class="hero-head">
              <h1>{detail.summary.name}</h1>
              {#if installedMod}
                <span class="tag tag-live tabular">
                  {dict.detail.installedAs} v{installedMod.version}
                </span>
              {/if}
            </div>

            <div class="meta-line">
              <span class="author">{detail.summary.ownerName}</span>
              {#if detail.summary.category}
                <span class="tag">{categoryLabel(detail.summary.category, lang)}</span>
              {/if}
              {#if detail.summary.fikaCompatibility}
                <span class="tag tag-info">{dict.detail.fikaCompatible}</span>
              {/if}
              <span class="dl tabular">
                <Download size={13} />
                {formatNumber(detail.summary.downloads)}
              </span>
            </div>

            {#if displayedTeaser}
              <p class="teaser">{displayedTeaser}</p>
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

                {#if selectedVersion?.sptCompat === "compatible"}
                  <span class="tag tag-live">{dict.detail.compatOk}</span>
                {:else if selectedVersion?.sptCompat === "incompatible"}
                  <span class="tag tag-fault">{dict.detail.compatBad}</span>
                {/if}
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

        <div class="content-grid">
          <div class="content-main">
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
                  html={displayedDescHtml}
                  resetKey={detail.summary.id}
                  emptyText={dict.detail.emptyDescription}
                  onImageClick={handleImageClick}
                />
              {:else if activeTab === "changelog"}
                <div class="panel-box">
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
                        {@html displayedChangelogHtml}
                      </div>
                    {:else}
                      <p class="muted">{dict.detail.noChangelog}</p>
                    {/if}
                  {/if}
                </div>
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
          </div>

          <aside class="info-side">
            <div class="info-card">
              <h3>{dict.detail.infoPanelTitle}</h3>
              <dl class="facts">
                <div class="fact-row">
                  <dt>{dict.detail.infoAuthor}</dt>
                  <dd>{detail.summary.ownerName}</dd>
                </div>
                {#if detail.summary.category}
                  <div class="fact-row">
                    <dt>{dict.detail.infoCategory}</dt>
                    <dd>{categoryLabel(detail.summary.category, lang)}</dd>
                  </div>
                {/if}
                <div class="fact-row">
                  <dt>{dict.detail.infoDownloads}</dt>
                  <dd class="tabular">{formatNumber(detail.summary.downloads)}</dd>
                </div>
                {#if selectedVersion?.sptVersionConstraint}
                  <div class="fact-row">
                    <dt>{dict.detail.infoSpt}</dt>
                    <dd class="tabular">{selectedVersion.sptVersionConstraint}</dd>
                  </div>
                {/if}
                {#if selectedVersion?.contentLength}
                  <div class="fact-row">
                    <dt>{dict.detail.infoSize}</dt>
                    <dd class="tabular">{formatBytes(selectedVersion.contentLength)}</dd>
                  </div>
                {/if}
                {#if detail.summary.updatedAt || selectedVersion?.publishedAt}
                  <div class="fact-row">
                    <dt>{dict.detail.infoUpdated}</dt>
                    <dd class="tabular">
                      {formatDate(selectedVersion?.publishedAt ?? detail.summary.updatedAt, lang)}
                    </dd>
                  </div>
                {/if}
                {#if detail.license}
                  <div class="fact-row">
                    <dt>{dict.detail.infoLicense}</dt>
                    <dd>{detail.license.name}</dd>
                  </div>
                {/if}
              </dl>

              <div class="side-links">
                {#if detail.summary.detailUrl}
                  <button class="side-link-btn" onclick={() => openExternal(detail!.summary.detailUrl)}>
                    <ExternalLink size={14} />
                    <span>{dict.detail.openOnForge}</span>
                  </button>
                {/if}
                {#each detail.sourceCodeLinks as link (link.url)}
                  <button class="side-link-btn" onclick={() => openExternal(link.url)}>
                    <Code2 size={14} />
                    <span>{link.label || dict.detail.sourceCode}</span>
                  </button>
                {/each}
              </div>
            </div>
          </aside>
        </div>
      {/if}
    </div>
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
    padding: 12px 26px;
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
    padding: 20px 26px 40px;
  }

  .scroll-inner {
    width: 100%;
    max-width: 1120px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .hero {
    display: grid;
    grid-template-columns: 272px minmax(0, 1fr);
    gap: 22px;
    align-items: start;
    padding: 18px;
    border-radius: var(--radius-lg);
    background: var(--surface-plate);
    border: 1px solid var(--border-subtle);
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

  .hero-head {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  h1 {
    margin: 0;
    font-size: 24px;
    font-weight: 600;
    line-height: 1.2;
    color: var(--ink-primary);
  }

  .meta-line {
    display: flex;
    align-items: center;
    gap: 9px;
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
    line-height: 1.5;
  }

  .cta-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    margin-top: 4px;
  }

  .ver-select {
    min-width: 180px;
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
    width: 140px;
    height: 82px;
    flex-shrink: 0;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    overflow: hidden;
    background: var(--surface-chassis);
    cursor: zoom-in;
    transition: border-color 120ms ease;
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

  .content-grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 260px;
    gap: 20px;
    align-items: start;
  }

  .content-main {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .tabs-bar {
    display: flex;
    gap: 4px;
    border-bottom: 1px solid var(--border-subtle);
    overflow-x: auto;
  }

  .tab {
    flex-shrink: 0;
    white-space: nowrap;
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
    min-width: 0;
  }

  .info-side {
    position: sticky;
    top: 0;
  }

  .info-card {
    background: var(--surface-plate);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .info-card h3 {
    margin: 0;
    font-size: 12.5px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--ink-muted);
  }

  .facts {
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 9px;
  }

  .fact-row {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 10px;
    font-size: 13px;
    padding-bottom: 7px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .fact-row:last-child {
    padding-bottom: 0;
    border-bottom: 0;
  }

  .fact-row dt {
    color: var(--ink-muted);
    flex-shrink: 0;
  }

  .fact-row dd {
    margin: 0;
    color: var(--ink-primary);
    text-align: right;
    overflow-wrap: anywhere;
  }

  .side-links {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 8px;
    border-top: 1px solid var(--border-subtle);
  }

  .side-link-btn {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 10px;
    border-radius: var(--radius-sm);
    font-size: 12.5px;
    color: var(--ink-secondary);
    background: var(--surface-bench);
    border: 1px solid var(--border-subtle);
    text-align: left;
    transition: border-color 120ms ease, color 120ms ease;
  }

  .side-link-btn:hover {
    color: var(--accent);
    border-color: var(--border-strong);
  }

  .cl-meta {
    display: flex;
    align-items: center;
    gap: 12px;
    font-size: 13px;
    color: var(--ink-muted);
    margin-bottom: 14px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .cl-meta strong {
    color: var(--ink-primary);
  }

  .files-grid {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .panel-box {
    background: var(--surface-plate);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    padding: 18px 20px;
  }

  .panel-box h3 {
    margin: 0 0 12px;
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
    padding: 7px 11px;
    background: var(--surface-bench);
    border-radius: var(--radius-sm);
  }

  .item-right {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .tree-scroll {
    max-height: 380px;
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

  @media (max-width: 1040px) {
    .content-grid {
      grid-template-columns: 1fr;
    }

    .info-side {
      position: static;
    }
  }

  @media (max-width: 820px) {
    .hero {
      grid-template-columns: 1fr;
    }
  }
</style>
