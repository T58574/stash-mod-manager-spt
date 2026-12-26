<script module lang="ts">
  import type {
    ForgeAddonSummary,
    ForgeCategory,
    ForgeModSummary,
    ForgeSptVersion,
  } from "../api/backend";

  interface DiscoverCache {
    booted: boolean;
    catalogTab: "mods" | "addons";
    query: string;
    selectedSpt: string;
    categoryId: number;
    fikaOnly: boolean;
    lastDefaultFikaOnly: boolean;
    lastAutoMinorVer: string | null;
    sort: string;
    perPage: number;
    page: number;
    categories: ForgeCategory[];
    sptVersions: ForgeSptVersion[];
    items: ForgeModSummary[];
    addons: ForgeAddonSummary[];
    total: number;
    lastPage: number;
    fromCache: boolean;
    brokenThumbs: Record<string, boolean>;
    scrollTop: number;
    anchorKey: string | null;
    anchorOffset: number;
  }

  const saved: DiscoverCache = {
    booted: false,
    catalogTab: "mods",
    query: "",
    selectedSpt: "init",
    categoryId: 0,
    fikaOnly: false,
    lastDefaultFikaOnly: false,
    lastAutoMinorVer: null,
    sort: "-downloads",
    perPage: 25,
    page: 1,
    categories: [],
    sptVersions: [],
    items: [],
    addons: [],
    total: 0,
    lastPage: 1,
    fromCache: false,
    brokenThumbs: {},
    scrollTop: 0,
    anchorKey: null,
    anchorOffset: 0,
  };
</script>

<script lang="ts">
  import { onDestroy } from "svelte";
  import { Search, Download, ArrowUp, Package, WifiOff, Check, Loader2 } from "@lucide/svelte";
  import {
    api,
    type InstalledMod,
  } from "../api/backend";
  import type { Dict } from "../i18n/en";
  import { translateError } from "../i18n";
  import { categoryLabel, formatNumber, minorBranch, proxyForgeImg } from "../utils/format";
  import { getCachedTranslation, shouldTranslateText, translateTexts } from "../utils/translate";

  let {
    dict,
    lang,
    sptVersion,
    defaultFikaOnly,
    autoTranslate = true,
    installedMods,
    quickInstallingKey = null,
    onSelectMod,
    onSelectAddon,
    onQuickInstallMod,
    onQuickInstallAddon,
  }: {
    dict: Dict;
    lang: string;
    sptVersion: string | null;
    defaultFikaOnly: boolean;
    autoTranslate?: boolean;
    installedMods: InstalledMod[];
    quickInstallingKey?: string | null;
    onSelectMod: (modId: number) => void;
    onSelectAddon: (addonId: number) => void;
    onQuickInstallMod: (modId: number, versionId: number) => void;
    onQuickInstallAddon: (addonId: number, versionId: number) => void;
  } = $props();

  let catalogTab = $state<"mods" | "addons">(saved.catalogTab);
  let query = $state(saved.query);
  let selectedSpt = $state(saved.selectedSpt);
  let categoryId = $state(saved.categoryId);
  let fikaOnly = $state(saved.fikaOnly);
  let sort = $state(saved.sort);
  let perPage = $state(saved.perPage);
  let page = $state(saved.page);

  let categories = $state<ForgeCategory[]>(saved.categories);
  let sptVersions = $state<ForgeSptVersion[]>(saved.sptVersions);
  let items = $state<ForgeModSummary[]>(saved.items);
  let addons = $state<ForgeAddonSummary[]>(saved.addons);
  let total = $state(saved.total);
  let lastPage = $state(saved.lastPage);
  let fromCache = $state(saved.fromCache);
  let loading = $state(false);
  let loadingMore = $state(false);
  let errorMsg = $state<string | null>(null);
  let brokenThumbs = $state<Record<string, boolean>>({ ...saved.brokenThumbs });
  let scrollEl = $state<HTMLDivElement | null>(null);
  let sentinelEl = $state<HTMLDivElement | null>(null);
  let showTopBtn = $state(saved.scrollTop > 520);
  let restoredScroll = false;
  let restoringScroll = false;
  let restoreCleanup: (() => void) | null = null;
  let translatedTeasers = $state<Record<string, string>>({});
  let inFlightTranslateKeys = new Set<string>();
  let destroyed = false;

  function teaserText(key: string, original: string | null | undefined): string {
    if (!original) return "";
    if (lang !== "ru" || !autoTranslate) return original;
    return translatedTeasers[key] ?? getCachedTranslation(original, lang) ?? original;
  }

  $effect(() => {
    if (lang !== "ru" || !autoTranslate) return;
    const entries =
      catalogTab === "mods"
        ? items.map((m) => ({ key: `m-${m.id}`, text: m.teaser ?? "" }))
        : addons.map((a) => ({ key: `a-${a.id}`, text: a.teaser ?? "" }));

    const pending: { key: string; text: string }[] = [];
    for (const entry of entries) {
      if (!entry.text || !shouldTranslateText(entry.text, lang)) continue;
      if (translatedTeasers[entry.key] || inFlightTranslateKeys.has(entry.key)) continue;
      const cached = getCachedTranslation(entry.text, lang);
      if (cached) {
        translatedTeasers[entry.key] = cached;
        continue;
      }
      pending.push(entry);
      inFlightTranslateKeys.add(entry.key);
    }
    if (pending.length === 0) return;

    translateTexts(
      pending.map((p) => p.text),
      lang
    )
      .then((res) => {
        if (destroyed) return;
        const next: Record<string, string> = {};
        for (let i = 0; i < pending.length; i++) {
          const val = res[i];
          if (val && val !== pending[i].text) {
            next[pending[i].key] = val;
          }
        }
        if (Object.keys(next).length > 0) {
          translatedTeasers = { ...translatedTeasers, ...next };
        }
      })
      .finally(() => {
        for (const p of pending) inFlightTranslateKeys.delete(p.key);
      });
  });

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

  const sptBranchOptions = $derived.by(() => {
    const out: string[] = [];
    const seen = new Set<string>();
    const add = (val: string | null) => {
      if (!val || val === minorVer || seen.has(val)) return;
      seen.add(val);
      out.push(val);
    };
    add("5.0.x");
    add("5.x");
    for (const v of sptVersions) {
      const m = minorBranch(v.version);
      if (m) add(m);
      const major = v.version.split(".")[0];
      if (major && /^\d+$/.test(major) && Number(major) >= 4) {
        add(`${major}.x`);
      }
      if (out.length >= 6) break;
    }
    return out;
  });

  const sortedCategories = $derived.by(() => {
    const locale = lang === "ru" ? "ru" : "en";
    return [...categories]
      .map((cat) => ({ cat, label: categoryLabel(cat, lang) }))
      .sort((a, b) => a.label.localeCompare(b.label, locale));
  });

  function persistState(includeScroll = true) {
    saved.catalogTab = catalogTab;
    saved.query = query;
    saved.selectedSpt = selectedSpt;
    saved.categoryId = categoryId;
    saved.fikaOnly = fikaOnly;
    saved.sort = sort;
    saved.perPage = perPage;
    saved.page = page;
    saved.categories = categories;
    saved.sptVersions = sptVersions;
    saved.items = items;
    saved.addons = addons;
    saved.total = total;
    saved.lastPage = lastPage;
    saved.fromCache = fromCache;
    saved.brokenThumbs = brokenThumbs;
    if (includeScroll && scrollEl && !restoringScroll) {
      saved.scrollTop = scrollEl.scrollTop;
    }
  }

  function captureAnchor(key: string) {
    if (!scrollEl) return;
    saved.scrollTop = scrollEl.scrollTop;
    const card = scrollEl.querySelector(`[data-catalog-key="${key}"]`) as HTMLElement | null;
    if (card) {
      const rootRect = scrollEl.getBoundingClientRect();
      const cardRect = card.getBoundingClientRect();
      saved.anchorKey = key;
      saved.anchorOffset = cardRect.top - rootRect.top;
    } else {
      saved.anchorKey = null;
      saved.anchorOffset = 0;
    }
  }

  function applySavedScroll(el: HTMLDivElement): boolean {
    const targetTop = saved.scrollTop;
    if (saved.anchorKey) {
      const card = el.querySelector(`[data-catalog-key="${saved.anchorKey}"]`) as HTMLElement | null;
      if (card) {
        const rootRect = el.getBoundingClientRect();
        const cardRect = card.getBoundingClientRect();
        const currentCardTopInScroll = el.scrollTop + (cardRect.top - rootRect.top);
        const desired = Math.max(0, currentCardTopInScroll - saved.anchorOffset);
        el.scrollTop = desired;
        showTopBtn = el.scrollTop > 520;
        const maxScroll = Math.max(0, el.scrollHeight - el.clientHeight);
        return Math.abs(el.scrollTop - Math.min(desired, maxScroll)) <= 2 && maxScroll >= desired - 2;
      }
    }
    el.scrollTop = targetTop;
    showTopBtn = el.scrollTop > 520;
    const maxScroll = Math.max(0, el.scrollHeight - el.clientHeight);
    return targetTop === 0 || (maxScroll >= targetTop - 2 && Math.abs(el.scrollTop - targetTop) <= 2);
  }

  function startScrollRestore(el: HTMLDivElement) {
    restoreCleanup?.();
    if (saved.scrollTop <= 0 && !saved.anchorKey) {
      restoredScroll = true;
      restoringScroll = false;
      return;
    }
    restoredScroll = true;
    restoringScroll = true;

    let finished = false;
    let rafId = 0;
    let timerId = 0;
    let ro: ResizeObserver | null = null;

    const finish = (keepCurrent: boolean) => {
      if (finished) return;
      finished = true;
      restoringScroll = false;
      if (rafId) cancelAnimationFrame(rafId);
      if (timerId) window.clearTimeout(timerId);
      ro?.disconnect();
      el.removeEventListener("wheel", onUserInteract);
      el.removeEventListener("pointerdown", onUserInteract);
      el.removeEventListener("touchstart", onUserInteract);
      el.removeEventListener("keydown", onUserInteract);
      if (keepCurrent) {
        saved.scrollTop = el.scrollTop;
        showTopBtn = el.scrollTop > 520;
      }
      restoreCleanup = null;
    };

    const onUserInteract = () => finish(true);

    const attempt = () => {
      if (finished || !scrollEl) return;
      const settled = applySavedScroll(scrollEl);
      if (settled && scrollEl.scrollHeight > scrollEl.clientHeight) {
        // Re-check once on the next frame in case grid/images adjust height right after mount.
        rafId = requestAnimationFrame(() => {
          if (finished || !scrollEl) return;
          applySavedScroll(scrollEl);
        });
      }
    };

    el.addEventListener("wheel", onUserInteract, { passive: true });
    el.addEventListener("pointerdown", onUserInteract, { passive: true });
    el.addEventListener("touchstart", onUserInteract, { passive: true });
    el.addEventListener("keydown", onUserInteract);

    // Apply synchronously and on subsequent layout frames while grid settles.
    attempt();
    rafId = requestAnimationFrame(() => {
      attempt();
      rafId = requestAnimationFrame(attempt);
    });

    const content = el.firstElementChild;
    if (content && typeof ResizeObserver !== "undefined") {
      ro = new ResizeObserver(() => attempt());
      ro.observe(content);
      ro.observe(el);
    }

    timerId = window.setTimeout(() => finish(false), 600);
    restoreCleanup = () => finish(false);
  }

  $effect(() => {
    if (!saved.booted) {
      saved.booted = true;
      saved.lastDefaultFikaOnly = defaultFikaOnly;
      saved.lastAutoMinorVer = minorVer;
      fikaOnly = defaultFikaOnly;
      selectedSpt = minorVer ?? "all";
      saved.fikaOnly = fikaOnly;
      saved.selectedSpt = selectedSpt;
      Promise.all([
        api.getForgeCategories().catch(() => []),
        api.getSptVersions().catch(() => []),
      ]).then(([cats, vers]) => {
        categories = cats;
        sptVersions = vers;
        persistState();
      });
      loadPage(1);
      return;
    }

    if (minorVer !== saved.lastAutoMinorVer) {
      saved.lastAutoMinorVer = minorVer;
      selectedSpt = minorVer ?? "all";
      saved.selectedSpt = selectedSpt;
      loadPage(1);
      return;
    }

    if (defaultFikaOnly !== saved.lastDefaultFikaOnly) {
      saved.lastDefaultFikaOnly = defaultFikaOnly;
      fikaOnly = defaultFikaOnly;
      saved.fikaOnly = fikaOnly;
      loadPage(1);
      return;
    }

    if (!restoredScroll && scrollEl && (items.length > 0 || addons.length > 0)) {
      startScrollRestore(scrollEl);
    }
  });

  // Persist filter draft on unmount without clobbering scrollTop while restore is in flight.
  onDestroy(() => {
    destroyed = true;
    const canSaveScroll = restoredScroll && !restoringScroll;
    restoreCleanup?.();
    persistState(canSaveScroll);
  });

  async function loadPage(targetPage: number, append = false) {
    if (append) {
      if (loading || loadingMore || page >= lastPage) return;
      loadingMore = true;
    } else {
      loading = true;
      errorMsg = null;
      restoreCleanup?.();
      restoringScroll = false;
      saved.scrollTop = 0;
      saved.anchorKey = null;
      saved.anchorOffset = 0;
      if (scrollEl) scrollEl.scrollTop = 0;
      showTopBtn = false;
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
      persistState();
    } catch (e) {
      if (!append) {
        errorMsg = translateError(lang, e);
        items = [];
        addons = [];
        persistState();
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
    if (restoringScroll) return;
    const top = scrollEl?.scrollTop ?? 0;
    saved.scrollTop = top;
    showTopBtn = top > 520;
  }

  function scrollToTop() {
    saved.anchorKey = null;
    saved.anchorOffset = 0;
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

  function openMod(modId: number) {
    restoreCleanup?.();
    restoringScroll = false;
    captureAnchor(`m-${modId}`);
    persistState(false);
    onSelectMod(modId);
  }

  function openAddon(addonId: number) {
    restoreCleanup?.();
    restoringScroll = false;
    captureAnchor(`a-${addonId}`);
    persistState(false);
    onSelectAddon(addonId);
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
    {#if catalogTab === "mods" && fikaOnly}
      <span class="tag tag-info">{dict.discover.fikaFilterActive}</span>
    {/if}
    {#if total > 0 && !loading}
      <span class="total-label tabular">{formatNumber(total)}</span>
    {/if}
  </header>

  <form class="filters" onsubmit={handleSearch}>
    <div class="search-group">
      <div class="search-wrap">
        <Search size={15} />
        <input
          class="field search-input"
          type="text"
          bind:value={query}
          oninput={() => (saved.query = query)}
          placeholder={dict.discover.searchPlaceholder}
        />
      </div>
      <button class="btn btn-secondary search-submit" type="submit">{dict.discover.searchBtn}</button>
    </div>

    <div class="filter-controls">
      {#if catalogTab === "mods"}
        <select class="field" bind:value={selectedSpt} onchange={() => loadPage(1)}>
          <option value="all">{dict.discover.sptAll}</option>
          {#if minorVer || sptVersion}
            <optgroup label={dict.discover.sptCurrentGroup}>
              {#if minorVer}
                <option value={minorVer}>{dict.discover.sptMinor} {minorVer}</option>
              {/if}
              {#if sptVersion}
                <option value={sptVersion}>{dict.discover.sptExact} {sptVersion}</option>
              {/if}
            </optgroup>
          {/if}
          {#if sptBranchOptions.length > 0}
            <optgroup label={dict.discover.sptBranchesGroup}>
              {#each sptBranchOptions as branch (branch)}
                <option value={branch}>{dict.discover.sptMinor} {branch}</option>
              {/each}
            </optgroup>
          {/if}
          {#if sptVersions.length > 0}
            <optgroup label={dict.discover.sptVersionsGroup}>
              {#each sptVersions.slice(0, 15) as v (v.id)}
                {#if v.version !== sptVersion}
                  <option value={v.version}>{v.version}</option>
                {/if}
              {/each}
            </optgroup>
          {/if}
        </select>

        <select class="field" bind:value={categoryId} onchange={() => loadPage(1)}>
          <option value={0}>{dict.discover.categoryAll}</option>
          {#each sortedCategories as { cat, label } (cat.id)}
            <option value={cat.id}>{label}</option>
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
    </div>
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
          {@const isInstalled = installedAddonIds.has(addon.id)}
          {@const busyKey = `addon:${addon.id}`}
          {@const isBusy = quickInstallingKey === busyKey}
          <article class="card" data-catalog-key={`a-${addon.id}`}>
            <button type="button" class="card-open" onclick={() => openAddon(addon.id)}>
              <div class="card-media">
                {#if addon.thumbnail && !brokenThumbs[`a-${addon.id}`]}
                  <img
                    src={proxyForgeImg(addon.thumbnail)}
                    alt=""
                    loading="lazy"
                    referrerpolicy="no-referrer"
                    onerror={() => {
                      brokenThumbs[`a-${addon.id}`] = true;
                      saved.brokenThumbs = brokenThumbs;
                    }}
                  />
                {:else}
                  <div class="media-empty"><Package size={24} /></div>
                {/if}
                {#if isInstalled}
                  <span class="corner-tag tag tag-live">{dict.discover.installedTag}</span>
                {/if}
              </div>

              <div class="card-main">
                <div class="card-title">{addon.name}</div>
                <div class="card-author">
                  {addon.ownerName}{#if addon.parentModName} ({addon.parentModName}){/if}
                </div>
                <p class="card-teaser">{teaserText(`a-${addon.id}`, addon.teaser)}</p>
              </div>
            </button>

            <div class="card-foot">
              <div class="foot-left">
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

              {#if addon.latestVersion}
                <button
                  type="button"
                  class="mini-install"
                  class:installed={isInstalled}
                  disabled={quickInstallingKey !== null}
                  title={isInstalled ? dict.detail.reinstall : dict.discover.quickInstall}
                  aria-label={`${isInstalled ? dict.detail.reinstall : dict.discover.quickInstall} ${addon.name}`}
                  onclick={(e) => {
                    e.stopPropagation();
                    onQuickInstallAddon(addon.id, addon.latestVersion!.id);
                  }}
                >
                  {#if isBusy}
                    <Loader2 size={13} class="spin" />
                  {:else if isInstalled}
                    <Check size={13} />
                  {:else}
                    <Download size={13} />
                  {/if}
                </button>
              {/if}
            </div>
          </article>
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
          {@const isInstalled = installedIds.has(mod.id)}
          {@const busyKey = `mod:${mod.id}`}
          {@const isBusy = quickInstallingKey === busyKey}
          <article class="card" data-catalog-key={`m-${mod.id}`}>
            <button type="button" class="card-open" onclick={() => openMod(mod.id)}>
              <div class="card-media">
                {#if mod.thumbnail && !brokenThumbs[`m-${mod.id}`]}
                  <img
                    src={proxyForgeImg(mod.thumbnail)}
                    alt=""
                    loading="lazy"
                    referrerpolicy="no-referrer"
                    onerror={() => {
                      brokenThumbs[`m-${mod.id}`] = true;
                      saved.brokenThumbs = brokenThumbs;
                    }}
                  />
                {:else}
                  <div class="media-empty"><Package size={24} /></div>
                {/if}
                {#if isInstalled}
                  <span class="corner-tag tag tag-live">{dict.discover.installedTag}</span>
                {/if}
              </div>

              <div class="card-main">
                <div class="card-title">{mod.name}</div>
                <div class="card-author">{mod.ownerName}</div>
                <p class="card-teaser">{teaserText(`m-${mod.id}`, mod.teaser)}</p>
              </div>
            </button>

            <div class="card-foot">
              <div class="foot-left">
                <span class="dl tabular">
                  <Download size={12} />
                  {formatNumber(mod.downloads)}
                </span>
                <div class="foot-tags">
                  {#if mod.fikaCompatibility}
                    <span class="tag tag-info">{dict.discover.fikaTag}</span>
                  {/if}
                  {#if mod.latestVersion?.sptVersionConstraint}
                    <span
                      class="tag tabular"
                      class:tag-fault={mod.latestVersion.sptCompat === "incompatible"}
                    >
                      {mod.latestVersion.sptVersionConstraint}
                    </span>
                  {/if}
                </div>
              </div>

              {#if mod.latestVersion}
                <button
                  type="button"
                  class="mini-install"
                  class:installed={isInstalled}
                  disabled={quickInstallingKey !== null}
                  title={isInstalled ? dict.detail.reinstall : dict.discover.quickInstall}
                  aria-label={`${isInstalled ? dict.detail.reinstall : dict.discover.quickInstall} ${mod.name}`}
                  onclick={(e) => {
                    e.stopPropagation();
                    onQuickInstallMod(mod.id, mod.latestVersion!.id);
                  }}
                >
                  {#if isBusy}
                    <Loader2 size={13} class="spin" />
                  {:else if isInstalled}
                    <Check size={13} />
                  {:else}
                    <Download size={13} />
                  {/if}
                </button>
              {/if}
            </div>
          </article>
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
    position: relative;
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
    flex-wrap: wrap;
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

  .search-group {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: 1 1 300px;
    min-width: 240px;
  }

  .search-wrap {
    position: relative;
    display: flex;
    align-items: center;
    flex: 1;
    min-width: 0;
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

  .search-submit {
    flex-shrink: 0;
  }

  .filter-controls {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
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
    overflow-anchor: none;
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

  .card-open {
    display: flex;
    flex-direction: column;
    text-align: left;
    flex: 1;
    width: 100%;
  }

  .card-open:active {
    opacity: 0.9;
  }

  .card-media {
    position: relative;
    aspect-ratio: 16 / 10;
    width: 100%;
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

  .card-main {
    padding: 12px 13px 6px;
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
    margin: 4px 0 4px;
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
    padding: 6px 13px 11px;
    margin-top: auto;
  }

  .foot-left {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    flex: 1;
    overflow: hidden;
  }

  .dl {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    color: var(--ink-muted);
    flex-shrink: 0;
  }

  .foot-tags {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    overflow: hidden;
  }

  .mini-install {
    width: 28px;
    height: 26px;
    flex-shrink: 0;
    border-radius: var(--radius-sm);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 1px solid rgba(214, 158, 74, 0.42);
    background: var(--accent-soft);
    color: var(--accent);
    transition: background-color 140ms ease, border-color 140ms ease, transform 120ms var(--ease-out), color 140ms ease;
  }

  @media (hover: hover) and (pointer: fine) {
    .mini-install:hover:not(:disabled) {
      background: var(--accent);
      border-color: var(--accent);
      color: var(--accent-ink);
    }
  }

  .mini-install:active:not(:disabled) {
    transform: scale(0.93);
  }

  .mini-install.installed {
    border-color: rgba(111, 174, 126, 0.38);
    background: var(--status-live-soft);
    color: #96cf9f;
  }

  @media (hover: hover) and (pointer: fine) {
    .mini-install.installed:hover:not(:disabled) {
      border-color: rgba(111, 174, 126, 0.65);
      background: rgba(111, 174, 126, 0.25);
      color: #c2e8c8;
    }
  }

  :global(.spin) {
    animation: spin 0.9s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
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
