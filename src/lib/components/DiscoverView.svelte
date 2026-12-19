<script lang="ts">
  import { Search, Download, ArrowUp, Package, WifiOff } from "@lucide/svelte";
  import {
    api,
    type ForgeAddonSummary,
    type ForgeCategory,
    type ForgeModSummary,
    type ForgeSptVersion,
    type InstalledMod,
  } from "../api/backend";
  import type { Dict } from "../i18n/en";
  import { translateError } from "../i18n";
  import { formatNumber, minorBranch, proxyForgeImg } from "../utils/format";

  let {
    dict,
    lang,
    sptVersion,
    defaultFikaOnly,
    installedMods,
    onSelectMod,
    onSelectAddon,
  }: {
    dict: Dict;
    lang: string;
    sptVersion: string | null;
    defaultFikaOnly: boolean;
    installedMods: InstalledMod[];
    onSelectMod: (modId: number) => void;
    onSelectAddon: (addonId: number) => void;
  } = $props();

  let catalogTab = $state<"mods" | "addons">("mods");
  let query = $state("");
  let selectedSpt = $state("init");
  let categoryId = $state(0);
  let fikaOnly = $state(false);
  let sort = $state("-downloads");
  let perPage = $state(25);
  let page = $state(1);

  let categories = $state<ForgeCategory[]>([]);
  let sptVersions = $state<ForgeSptVersion[]>([]);
  let items = $state<ForgeModSummary[]>([]);
  let addons = $state<ForgeAddonSummary[]>([]);
  let total = $state(0);
  let lastPage = $state(1);
  let fromCache = $state(false);
  let loading = $state(false);
  let loadingMore = $state(false);
  let errorMsg = $state<string | null>(null);
  let booted = $state(false);
  let brokenThumbs = $state<Record<string, boolean>>({});
  let scrollEl = $state<HTMLDivElement | null>(null);
  let sentinelEl = $state<HTMLDivElement | null>(null);
  let showTopBtn = $state(false);

  const installedIds = $derived(
    new Set(
      installedMods
        .filter((m) => m.itemKind === "mod" && m.forgeId !== null)
        .map((m) => m.forgeId!)
    )
  );
  const installedAddonIds = $derived(
    new Set(
      installedMods
        .filter((m) => m.itemKind === "addon" && m.forgeId !== null)
        .map((m) => m.forgeId!)
    )
  );

  const minorVer = $derived(minorBranch(sptVersion));

  $effect(() => {
    if (!booted) {
      booted = true;
      fikaOnly = defaultFikaOnly;
      selectedSpt = minorVer ?? "all";
      Promise.all([
        api.getForgeCategories().catch(() => []),
        api.getSptVersions().catch(() => []),
      ]).then(([cats, vers]) => {
        categories = cats;
        sptVersions = vers;
      });
      loadPage(1);
    }
  });

  async function loadPage(targetPage: number, append = false) {
    if (append) {
      if (loading || loadingMore || page >= lastPage) return;
      loadingMore = true;
    } else {
      loading = true;
      errorMsg = null;
      if (scrollEl) scrollEl.scrollTop = 0;
    }
    try {
      if (catalogTab === "addons") {
        const res = await api.searchForgeAddons({
          query: query.trim() || undefined,
          sort,
          page: targetPage,
          perPage,
        });
        if (append) {
          const seen = new Set(addons.map((a) => a.id));
          addons = [...addons, ...res.items.filter((a) => !seen.has(a.id))];
        } else {
          addons = res.items;
        }
        items = [];
        page = res.currentPage;
        lastPage = Math.max(1, res.lastPage);
        total = res.total;
        fromCache = res.fromCache;
      } else {
        const res = await api.searchForgeMods({
          query: query.trim() || undefined,
          sptVersion: selectedSpt === "all" || selectedSpt === "init" ? undefined : selectedSpt,
          categoryId: categoryId > 0 ? categoryId : undefined,
          fikaOnly: fikaOnly || undefined,
          sort,
          page: targetPage,
          perPage,
        });
        if (append) {
          const seen = new Set(items.map((m) => m.id));
          items = [...items, ...res.items.filter((m) => !seen.has(m.id))];
        } else {
          items = res.items;
        }
        addons = [];
        page = res.currentPage;
        lastPage = Math.max(1, res.lastPage);
        total = res.total;
        fromCache = res.fromCache;
      }
    } catch (e) {
      if (!append) {
        errorMsg = translateError(lang, e);
        items = [];
        addons = [];
      }
    } finally {
      loading = false;
      loadingMore = false;
    }
  }

  $effect(() => {
    const sentinel = sentinelEl;
    const root = scrollEl;
    if (!sentinel || !root || page >= lastPage) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting) && !loading && !loadingMore && page < lastPage) {
          loadPage(page + 1, true);
        }
      },
      { root, rootMargin: "260px" }
    );
    observer.observe(sentinel);
    return () => observer.disconnect();
  });

  function onScroll() {
    showTopBtn = (scrollEl?.scrollTop ?? 0) > 520;
  }

  function scrollToTop() {
    scrollEl?.scrollTo({ top: 0, behavior: "smooth" });
  }

  function switchCatalog(next: "mods" | "addons") {
    if (catalogTab === next) return;
    catalogTab = next;
    page = 1;
    loadPage(1);
  }

  function handleSearch(e: Event) {
    e.preventDefault();
    loadPage(1);
  }
</script>

<div class="page">
  <header class="page-head">
    <h1>{dict.discover.title}</h1>
    <div class="cat-seg">
      <button class="cat-tab" class:active={catalogTab === "mods"} onclick={() => switchCatalog("mods")}>
        {dict.discover.tabMods}
      </button>
      <button class="cat-tab" class:active={catalogTab === "addons"} onclick={() => switchCatalog("addons")}>
        {dict.discover.tabAddons}
      </button>
    </div>
    {#if total > 0 && !loading}
      <span class="total-label tabular">{formatNumber(total)}</span>
    {/if}
  </header>

  <form class="filters" onsubmit={handleSearch}>
    <div class="search-wrap">
      <Search size={15} />
      <input
        class="field search-input"
        type="text"
        bind:value={query}
        placeholder={dict.discover.searchPlaceholder}
      />
    </div>

    {#if catalogTab === "mods"}
      <select class="field" bind:value={selectedSpt} onchange={() => loadPage(1)}>
        <option value="all">{dict.discover.sptAll}</option>
        {#if minorVer}
          <option value={minorVer}>{dict.discover.sptMinor} {minorVer}</option>
        {/if}
        {#if sptVersion}
          <option value={sptVersion}>{dict.discover.sptExact} {sptVersion}</option>
        {/if}
        {#each sptVersions.slice(0, 12) as v (v.id)}
          {#if v.version !== sptVersion}
            <option value={v.version}>{v.version}</option>
          {/if}
        {/each}
      </select>

      <select class="field" bind:value={categoryId} onchange={() => loadPage(1)}>
        <option value={0}>{dict.discover.categoryAll}</option>
        {#each categories as cat (cat.id)}
          <option value={cat.id}>{cat.title}</option>
        {/each}
      </select>
    {/if}

    <select class="field" bind:value={sort} onchange={() => loadPage(1)}>
      <option value="-downloads">{dict.discover.sortDownloads}</option>
      <option value="-updated_at">{dict.discover.sortUpdated}</option>
      <option value="-published_at">{dict.discover.sortPublished}</option>
      {#if catalogTab === "mods"}
        <option value="-endorsements_count">{dict.discover.sortEndorsements}</option>
      {/if}
    </select>

    <select
      class="field tabular"
      aria-label={dict.discover.perPageLabel}
      bind:value={perPage}
      onchange={() => loadPage(1)}
    >
      <option value={25}>25</option>
      <option value={50}>50</option>
    </select>

    {#if catalogTab === "mods"}
      <label class="fika-toggle">
        <input type="checkbox" bind:checked={fikaOnly} onchange={() => loadPage(1)} />
        <span>{dict.discover.fikaOnly}</span>
      </label>
    {/if}

    <button class="btn btn-secondary" type="submit">{dict.discover.searchBtn}</button>
  </form>

  {#if fromCache}
    <div class="cache-banner">
      <WifiOff size={14} />
      <span>{dict.discover.offlineBanner}</span>
    </div>
  {/if}

  <div class="page-scroll" bind:this={scrollEl} onscroll={onScroll}>
    {#if loading}
      <div class="grid">
        {#each Array(9) as _, i (i)}
          <div class="card skeleton">
            <div class="skel-img"></div>
            <div class="skel-line w-70"></div>
            <div class="skel-line w-45"></div>
            <div class="skel-line w-90"></div>
          </div>
        {/each}
      </div>
    {:else if errorMsg}
      <div class="state-box">
        <h3>{errorMsg}</h3>
        <button class="btn btn-secondary" onclick={() => loadPage(page)}>
          {dict.detail.refresh}
        </button>
      </div>
    {:else if (catalogTab === "mods" ? items.length : addons.length) === 0}
      <div class="state-box">
        <h3>{dict.discover.emptyTitle}</h3>
        <p>{dict.discover.emptyBody}</p>
      </div>
    {:else if catalogTab === "addons"}
      <div class="grid">
        {#each addons as addon (addon.id)}
          <button class="card" onclick={() => onSelectAddon(addon.id)}>
            <div class="card-media">
              {#if addon.thumbnail && !brokenThumbs[`a-${addon.id}`]}
                <img
                  src={proxyForgeImg(addon.thumbnail)}
                  alt=""
                  loading="lazy"
                  referrerpolicy="no-referrer"
                  onerror={() => (brokenThumbs[`a-${addon.id}`] = true)}
                />
              {:else}
                <div class="media-empty"><Package size={24} /></div>
              {/if}
              {#if installedAddonIds.has(addon.id)}
                <span class="corner-tag tag tag-live">{dict.discover.installedTag}</span>
              {/if}
            </div>

            <div class="card-body">
              <div class="card-title">{addon.name}</div>
              <div class="card-author">
                {addon.ownerName}{#if addon.parentModName} ({addon.parentModName}){/if}
              </div>
              <p class="card-teaser">{addon.teaser ?? ""}</p>
              <div class="card-foot">
                <span class="dl tabular">
                  <Download size={12} />
                  {formatNumber(addon.downloads)}
                </span>
                <div class="foot-tags">
                  <span class="tag tag-accent">{dict.library.addonBadge}</span>
                  {#if addon.latestVersion}
                    <span class="tag tabular">v{addon.latestVersion.version}</span>
                  {/if}
                </div>
              </div>
            </div>
          </button>
        {/each}
      </div>

      <div class="scroll-footer" bind:this={sentinelEl}>
        <span class="footer-count tabular">
          {dict.discover.showingOf} {addons.length} / {total}
        </span>
        {#if page < lastPage}
          <button
            class="btn btn-secondary btn-sm"
            disabled={loadingMore}
            onclick={() => loadPage(page + 1, true)}
          >
            {loadingMore ? dict.discover.loadingMore : dict.discover.loadMore}
          </button>
        {/if}
      </div>
    {:else}
      <div class="grid">
        {#each items as mod (mod.id)}
          <button class="card" onclick={() => onSelectMod(mod.id)}>
            <div class="card-media">
              {#if mod.thumbnail && !brokenThumbs[`m-${mod.id}`]}
                <img
                  src={proxyForgeImg(mod.thumbnail)}
                  alt=""
                  loading="lazy"
                  referrerpolicy="no-referrer"
                  onerror={() => (brokenThumbs[`m-${mod.id}`] = true)}
                />
              {:else}
                <div class="media-empty"><Package size={24} /></div>
              {/if}
              {#if installedIds.has(mod.id)}
                <span class="corner-tag tag tag-live">{dict.discover.installedTag}</span>
              {/if}
            </div>

            <div class="card-body">
              <div class="card-title">{mod.name}</div>
              <div class="card-author">{mod.ownerName}</div>
              <p class="card-teaser">{mod.teaser ?? ""}</p>
              <div class="card-foot">
                <span class="dl tabular">
                  <Download size={12} />
                  {formatNumber(mod.downloads)}
                </span>
                <div class="foot-tags">
                  {#if mod.fikaCompatibility}
                    <span class="tag tag-info">{dict.discover.fikaTag}</span>
                  {/if}
                  {#if mod.latestVersion?.sptVersionConstraint}
                    <span class="tag tabular">{mod.latestVersion.sptVersionConstraint}</span>
                  {/if}
                </div>
              </div>
            </div>
          </button>
        {/each}
      </div>

      <div class="scroll-footer" bind:this={sentinelEl}>
        <span class="footer-count tabular">
          {dict.discover.showingOf} {items.length} / {total}
        </span>
        {#if page < lastPage}
          <button
            class="btn btn-secondary btn-sm"
            disabled={loadingMore}
            onclick={() => loadPage(page + 1, true)}
          >
            {loadingMore ? dict.discover.loadingMore : dict.discover.loadMore}
          </button>
        {/if}
      </div>
    {/if}
  </div>

  {#if showTopBtn}
    <button class="btn btn-secondary btn-sm top-fab" onclick={scrollToTop} aria-label={dict.discover.backToTop}>
      <ArrowUp size={14} />
      <span>{dict.discover.backToTop}</span>
    </button>
  {/if}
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
    gap: 14px;
    padding: 20px 26px 12px;
  }

  .cat-seg {
    display: inline-flex;
    background: var(--surface-chassis);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    padding: 2px;
    gap: 2px;
  }

  .cat-tab {
    padding: 4px 12px;
    border-radius: 3px;
    font-size: 12.5px;
    font-weight: 500;
    color: var(--ink-muted);
  }

  .cat-tab.active {
    background: var(--surface-elevated);
    color: var(--ink-primary);
  }

  h1 {
    margin: 0;
    font-size: 20px;
    font-weight: 600;
  }

  .total-label {
    font-size: 13px;
    color: var(--ink-muted);
  }

  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding: 0 26px 14px;
    align-items: center;
  }

  .search-wrap {
    position: relative;
    display: flex;
    align-items: center;
    flex: 1;
    min-width: 220px;
    color: var(--ink-muted);
  }

  .search-wrap :global(svg) {
    position: absolute;
    left: 10px;
    pointer-events: none;
  }

  .search-input {
    width: 100%;
    padding-left: 32px;
  }

  .fika-toggle {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    color: var(--ink-secondary);
    padding: 0 6px;
    cursor: pointer;
    white-space: nowrap;
  }

  .fika-toggle input {
    accent-color: var(--status-info);
    width: 14px;
    height: 14px;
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

  .page-scroll {
    flex: 1;
    overflow-y: auto;
    padding: 0 26px 26px;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 14px;
  }

  .card {
    display: flex;
    flex-direction: column;
    text-align: left;
    background: var(--surface-plate);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    overflow: hidden;
    transition: border-color 140ms ease, transform 140ms var(--ease-out);
  }

  @media (hover: hover) and (pointer: fine) {
    .card:hover {
      border-color: var(--border-strong);
      transform: translateY(-2px);
    }
  }

  .card:active {
    transform: scale(0.985);
  }

  .card-media {
    position: relative;
    aspect-ratio: 16 / 10;
    background: #121513;
    border-bottom: 1px solid var(--border-subtle);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 6px;
    overflow: hidden;
  }

  .card-media img {
    max-width: 100%;
    max-height: 100%;
    width: auto;
    height: auto;
    object-fit: contain;
    border-radius: 3px;
    display: block;
  }

  .media-empty {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--ink-muted);
  }

  .corner-tag {
    position: absolute;
    top: 8px;
    right: 8px;
  }

  .card-body {
    padding: 12px 13px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex: 1;
  }

  .card-title {
    font-size: 14px;
    font-weight: 600;
    color: var(--ink-primary);
    line-height: 1.3;
    display: -webkit-box;
    -webkit-line-clamp: 1;
    line-clamp: 1;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .card-author {
    font-size: 12px;
    color: var(--ink-muted);
  }

  .card-teaser {
    margin: 4px 0 8px;
    font-size: 12.5px;
    line-height: 1.42;
    color: var(--ink-secondary);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    flex: 1;
  }

  .card-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-top: auto;
  }

  .dl {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    color: var(--ink-muted);
  }

  .foot-tags {
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .scroll-footer {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 14px;
    padding: 22px 0 10px;
  }

  .footer-count {
    font-size: 12.5px;
    color: var(--ink-muted);
  }

  .top-fab {
    position: fixed;
    right: 26px;
    bottom: 22px;
    z-index: 20;
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.48);
  }

  .page {
    position: relative;
  }

  .skeleton {
    pointer-events: none;
    padding-bottom: 14px;
  }

  .skel-img {
    aspect-ratio: 16 / 9;
    background: var(--surface-elevated);
    margin-bottom: 12px;
  }

  .skel-line {
    height: 12px;
    margin: 6px 13px;
    border-radius: 3px;
    background: var(--surface-elevated);
  }

  .w-70 {
    width: 70%;
  }
  .w-45 {
    width: 45%;
  }
  .w-90 {
    width: 86%;
  }
</style>
