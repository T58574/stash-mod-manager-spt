<script lang="ts">
  import { ArrowLeft, Download, ExternalLink, RefreshCw, Code2, Package, FileText, Languages } from "@lucide/svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api, type ForgeAddonDetail, type ForgeFileTree, type InstalledMod } from "../api/backend";
  import type { Dict } from "../i18n/en";
  import { translateError } from "../i18n";
  import { formatBytes, formatDate, formatNumber, isSafeHttpUrl, proxyForgeImg } from "../utils/format";
  import { renderSafeMarkdown } from "../utils/markdown";
  import { translateHtmlPreservingMarkup, translateSingleText } from "../utils/translate";
  import HtmlDescription from "./HtmlDescription.svelte";

  let {
    dict,
    lang,
    addonId,
    autoTranslate = true,
    installedAddon,
    installing,
    onBack,
    onInstallAddon,
    onOpenParentMod,
    onOpenLightbox,
  }: {
    dict: Dict;
    lang: string;
    addonId: number;
    autoTranslate?: boolean;
    installedAddon: InstalledMod | undefined;
    installing: boolean;
    onBack: () => void;
    onInstallAddon: (addonId: number, versionId: number) => void;
    onOpenParentMod: (modId: number) => void;
    onOpenLightbox: (images: string[], index: number) => void;
  } = $props();

  let detail = $state<ForgeAddonDetail | null>(null);
  let loading = $state(true);
  let errorMsg = $state<string | null>(null);
  let selectedVersionId = $state(0);
  let activeTab = $state<"overview" | "changelog" | "files">("overview");
  let fileTree = $state<ForgeFileTree | null>(null);
  let loadingFiles = $state(false);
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

  async function loadDetail(force = false) {
    loading = true;
    errorMsg = null;
    try {
      const res = await api.getForgeAddonDetail(addonId, force);
      detail = res;
      selectedVersionId = res.versions[0]?.id ?? 0;
      fileTree = null;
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

  $effect(() => {
    if (addonId !== loadedId) {
      loadedId = addonId;
      activeTab = "overview";
      loadDetail(false);
    }
  });

  async function runAddonTranslation(force = false) {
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
        await runAddonTranslation(true);
      }
    }
  }

  $effect(() => {
    if (detail && wantTranslation && !translationAttempted && translatedDescHtml === null && !translating) {
      runAddonTranslation(false);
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
    if (activeTab === "files" && detail && selectedVersion && fileTree === null && !loadingFiles) {
      loadingFiles = true;
      api
        .getForgeAddonFileTree(detail.summary.id, selectedVersion.id)
        .then((ft) => (fileTree = ft))
        .catch(() => (fileTree = null))
        .finally(() => (loadingFiles = false));
    }
  });

  function openExt(url: string | null | undefined) {
    if (url && isSafeHttpUrl(url)) openUrl(url).catch(() => {});
  }
</script>

<div class="page">
  <div class="top-bar">
    <button class="btn btn-ghost btn-sm" onclick={onBack}>
      <ArrowLeft size={15} />
      <span>{dict.detail.back}</span>
    </button>
    {#if detail}
      <div style="display:flex;align-items:center;gap:8px;">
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
        <div class="state-box"><p>{dict.detail.loading}</p></div>
      {:else if errorMsg}
        <div class="state-box">
          <h3>{errorMsg}</h3>
          <button class="btn btn-secondary" onclick={() => loadDetail(true)}>{dict.detail.refresh}</button>
        </div>
      {:else if detail}
        <section class="hero">
          <div class="hero-thumb">
            {#if detail.summary.thumbnail}
              <button class="thumb-btn" onclick={() => onOpenLightbox(gallery, 0)}>
                <img src={proxyForgeImg(detail.summary.thumbnail)} alt="" referrerpolicy="no-referrer" />
              </button>
            {:else}
              <div class="thumb-empty"><Package size={30} /></div>
            {/if}
          </div>

          <div class="hero-info">
            <div class="title-line">
              <h1>{detail.summary.name}</h1>
              <span class="tag tag-accent">{dict.library.addonBadge}</span>
              {#if installedAddon}
                <span class="tag tag-live tabular">{dict.detail.installedAs} v{installedAddon.version}</span>
              {/if}
            </div>

            <div class="meta-line">
              <span class="author">{detail.summary.ownerName}</span>
              {#if detail.summary.modId && detail.summary.parentModName}
                <button class="parent-link" onclick={() => onOpenParentMod(detail!.summary.modId!)}>
                  {dict.discover.addonFor}: {detail.summary.parentModName}
                </button>
              {:else if detail.summary.isDetached}
                <span class="tag">{dict.discover.addonDetached}</span>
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
                <select class="field ver-select tabular" bind:value={selectedVersionId}>
                  {#each detail.versions as v (v.id)}
                    <option value={v.id}>
                      v{v.version}
                      {v.contentLength ? ` (${formatBytes(v.contentLength)})` : ""}
                    </option>
                  {/each}
                </select>

                <button
                  class="btn btn-primary"
                  disabled={installing || !selectedVersion}
                  onclick={() => selectedVersion && onInstallAddon(detail!.summary.id, selectedVersion.id)}
                >
                  <Download size={15} />
                  <span>{installedAddon ? dict.detail.reinstall : dict.detail.install}</span>
                </button>
              {/if}
            </div>
          </div>
        </section>

        <div class="content-grid">
          <div class="content-main">
            <div class="tabs-bar" role="tablist">
              <button role="tab" aria-selected={activeTab === "overview"} class="tab" class:active={activeTab === "overview"} onclick={() => (activeTab = "overview")}>
                {dict.detail.tabOverview}
              </button>
              <button role="tab" aria-selected={activeTab === "changelog"} class="tab" class:active={activeTab === "changelog"} onclick={() => (activeTab = "changelog")}>
                {dict.detail.tabChangelog}
              </button>
              <button role="tab" aria-selected={activeTab === "files"} class="tab" class:active={activeTab === "files"} onclick={() => (activeTab = "files")}>
                {dict.detail.tabFiles}
              </button>
            </div>

            <div class="tab-panel-body">
              {#if activeTab === "overview"}
                <HtmlDescription
                  html={displayedDescHtml}
                  resetKey={detail.summary.id}
                  emptyText={dict.detail.emptyDescription}
                  onImageClick={(src) => {
                    const i = gallery.indexOf(src);
                    onOpenLightbox(i >= 0 ? gallery : [src, ...gallery], Math.max(0, i));
                  }}
                />
              {:else if activeTab === "files"}
                <div class="panel-box">
                  <h3><FileText size={14} /> <span>{dict.detail.fileTree}</span></h3>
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
              {:else if selectedVersion}
                <div class="panel-box">
                  <div class="cl-meta tabular">
                    <strong>v{selectedVersion.version}</strong>
                    {#if selectedVersion.publishedAt}
                      <span>{formatDate(selectedVersion.publishedAt, lang)}</span>
                    {/if}
                    {#if selectedVersion.modVersionConstraint}
                      <span class="tag">{selectedVersion.modVersionConstraint}</span>
                    {/if}
                  </div>
                  {#if selectedVersion.description}
                    <div class="rich-doc">{@html displayedChangelogHtml}</div>
                  {:else}
                    <p class="muted">{dict.detail.noChangelog}</p>
                  {/if}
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
                <div class="fact-row">
                  <dt>{dict.detail.infoDownloads}</dt>
                  <dd class="tabular">{formatNumber(detail.summary.downloads)}</dd>
                </div>
                {#if selectedVersion?.contentLength}
                  <div class="fact-row">
                    <dt>{dict.detail.infoSize}</dt>
                    <dd class="tabular">{formatBytes(selectedVersion.contentLength)}</dd>
                  </div>
                {/if}
                {#if selectedVersion?.publishedAt}
                  <div class="fact-row">
                    <dt>{dict.detail.infoUpdated}</dt>
                    <dd class="tabular">{formatDate(selectedVersion.publishedAt, lang)}</dd>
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
                  <button class="side-link-btn" onclick={() => openExt(detail!.summary.detailUrl)}>
                    <ExternalLink size={14} />
                    <span>{dict.detail.openOnForge}</span>
                  </button>
                {/if}
                {#each detail.sourceCodeLinks as link (link.url)}
                  <button class="side-link-btn" onclick={() => openExt(link.url)}>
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
  .page { height: 100%; display: flex; flex-direction: column; min-height: 0; }
  .top-bar { display: flex; align-items: center; justify-content: space-between; padding: 12px 26px; border-bottom: 1px solid var(--border-subtle); }
  .scroll { flex: 1; overflow-y: auto; padding: 20px 26px 40px; }
  .scroll-inner { width: 100%; max-width: 1120px; margin: 0 auto; display: flex; flex-direction: column; gap: 18px; }
  .hero { display: grid; grid-template-columns: 272px minmax(0, 1fr); gap: 22px; align-items: start; padding: 18px; border-radius: var(--radius-lg); background: var(--surface-plate); border: 1px solid var(--border-subtle); }
  .hero-thumb { aspect-ratio: 16 / 10; border-radius: var(--radius-md); border: 1px solid var(--border-strong); background: #121513; overflow: hidden; }
  .thumb-btn { width: 100%; height: 100%; display: flex; align-items: center; justify-content: center; padding: 6px; cursor: zoom-in; }
  .thumb-btn img { max-width: 100%; max-height: 100%; width: auto; height: auto; object-fit: contain; display: block; }
  .content-grid { display: grid; grid-template-columns: minmax(0, 1fr) 260px; gap: 20px; align-items: start; }
  .content-main { min-width: 0; display: flex; flex-direction: column; gap: 14px; }
  .info-side { position: sticky; top: 0; }
  .info-card { background: var(--surface-plate); border: 1px solid var(--border-subtle); border-radius: var(--radius-md); padding: 16px; display: flex; flex-direction: column; gap: 14px; }
  .info-card h3 { margin: 0; font-size: 12.5px; font-weight: 600; text-transform: uppercase; letter-spacing: 0.04em; color: var(--ink-muted); }
  .facts { margin: 0; display: flex; flex-direction: column; gap: 9px; }
  .fact-row { display: flex; justify-content: space-between; align-items: baseline; gap: 10px; font-size: 13px; padding-bottom: 7px; border-bottom: 1px solid var(--border-subtle); }
  .fact-row:last-child { padding-bottom: 0; border-bottom: 0; }
  .fact-row dt { color: var(--ink-muted); flex-shrink: 0; }
  .fact-row dd { margin: 0; color: var(--ink-primary); text-align: right; overflow-wrap: anywhere; }
  .side-links { display: flex; flex-direction: column; gap: 6px; padding-top: 8px; border-top: 1px solid var(--border-subtle); }
  .side-link-btn { display: flex; align-items: center; gap: 8px; padding: 7px 10px; border-radius: var(--radius-sm); font-size: 12.5px; color: var(--ink-secondary); background: var(--surface-bench); border: 1px solid var(--border-subtle); text-align: left; }
  .side-link-btn:hover { color: var(--accent); border-color: var(--border-strong); }
  .panel-box { background: var(--surface-plate); border: 1px solid var(--border-subtle); border-radius: var(--radius-md); padding: 18px 20px; }
  .panel-box h3 { margin: 0 0 12px; font-size: 14px; font-weight: 600; display: flex; align-items: center; gap: 6px; }
  .tree-scroll { max-height: 380px; overflow-y: auto; display: flex; flex-direction: column; gap: 4px; }
  .tree-line { font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 12px; color: var(--ink-secondary); padding: 4px 8px; background: var(--surface-bench); border-radius: 3px; overflow-wrap: anywhere; }
  .thumb-empty { width: 100%; height: 100%; display: flex; align-items: center; justify-content: center; color: var(--ink-muted); }
  .hero-info { display: flex; flex-direction: column; gap: 10px; min-width: 0; }
  .title-line { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  h1 { margin: 0; font-size: 23px; font-weight: 600; color: var(--ink-primary); }
  .meta-line { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; font-size: 13px; }
  .author { color: var(--ink-primary); font-weight: 500; }
  .parent-link { color: var(--accent); text-decoration: underline; text-decoration-color: rgba(214, 158, 74, 0.45); font-size: 13px; }
  .dl { display: inline-flex; align-items: center; gap: 4px; color: var(--ink-muted); }
  .teaser { margin: 0; font-size: 14px; color: var(--ink-secondary); }
  .cta-row { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; margin-top: 4px; }
  .ver-select { min-width: 180px; }
  .tabs-bar { display: flex; gap: 4px; border-bottom: 1px solid var(--border-subtle); overflow-x: auto; }
  .tab { flex-shrink: 0; white-space: nowrap; padding: 9px 16px; font-size: 13.5px; font-weight: 500; color: var(--ink-muted); border-bottom: 2px solid transparent; margin-bottom: -1px; }
  .tab.active { color: var(--accent); border-bottom-color: var(--accent); }
  .cl-meta { display: flex; align-items: center; gap: 12px; font-size: 13px; color: var(--ink-muted); margin-bottom: 14px; padding-bottom: 10px; border-bottom: 1px solid var(--border-subtle); }
  .cl-meta strong { color: var(--ink-primary); }
  .muted { color: var(--ink-muted); font-size: 13px; margin: 0; }
  @media (max-width: 1040px) { .content-grid { grid-template-columns: 1fr; } .info-side { position: static; } }
  @media (max-width: 820px) { .hero { grid-template-columns: 1fr; } }
</style>
