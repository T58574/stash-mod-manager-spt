<script lang="ts">
  import {
    Plus,
    Search,
    Package,
    Trash2,
    FileText,
    ExternalLink,
    AlertTriangle,
    Link2,
    Download,
    Upload,
    Layers,
    Pencil,
    PackagePlus,
    FolderSearch,
    SlidersHorizontal,
    Check,
    Save,
    X,
  } from "@lucide/svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import type {
    ConflictEntry,
    DiskModCandidate,
    InstalledMod,
    ModFileRecord,
    ModProfile,
    RunningProcesses,
  } from "../api/backend";
  import type { Dict } from "../i18n/en";
  import { formatBytes, isSafeHttpUrl, pluralFiles, proxyForgeImg } from "../utils/format";

  type FilterKey = "all" | "enabled" | "disabled" | "build" | "conflicts";

  let {
    dict,
    lang,
    mods,
    profiles,
    activeProfileId,
    selectedProfileId,
    conflicts,
    running,
    busyModId,
    buildBusy,
    onSelectProfile,
    onPickZip,
    onOpenDiscover,
    onOpenForgeMod,
    onOpenForgeAddon,
    onToggleMod,
    onLoadDependents,
    onLoadFiles,
    onRemoveMod,
    onRelinkMod,
    onSetVersion,
    onSaveProfile,
    onUpdateProfile,
    onApplyProfile,
    onDeleteProfile,
    onExportModlist,
    onImportModlist,
    onOpenAiPack,
    onScanExisting,
    onAdoptExisting,
  }: {
    dict: Dict;
    lang: string;
    mods: InstalledMod[];
    profiles: ModProfile[];
    activeProfileId: number | null;
    selectedProfileId: number;
    conflicts: ConflictEntry[];
    running: RunningProcesses;
    busyModId: string | null;
    buildBusy: boolean;
    onSelectProfile: (profileId: number) => void;
    onPickZip: () => void;
    onOpenDiscover: () => void;
    onOpenForgeMod: (forgeId: number) => void;
    onOpenForgeAddon: (addonId: number) => void;
    onToggleMod: (modId: string, enabled: boolean) => void;
    onLoadDependents: (modId: string) => Promise<string[]>;
    onLoadFiles: (modId: string) => Promise<ModFileRecord[]>;
    onRemoveMod: (modId: string, removeConfigs: boolean) => void;
    onRelinkMod: (modId: string) => void;
    onSetVersion: (modId: string, version: string) => Promise<void>;
    onSaveProfile: (name: string, description: string | undefined, modIds: string[], applyAfter: boolean) => Promise<void>;
    onUpdateProfile: (profileId: number, name: string, description: string | undefined, modIds: string[], applyAfter: boolean) => Promise<void>;
    onApplyProfile: (profileId: number) => Promise<void>;
    onDeleteProfile: (profileId: number) => Promise<void>;
    onExportModlist: () => void;
    onImportModlist: () => void;
    onOpenAiPack: () => void;
    onScanExisting: () => Promise<DiskModCandidate[]>;
    onAdoptExisting: (keys: string[]) => Promise<void>;
  } = $props();

  let search = $state("");
  let filter = $state<FilterKey>("all");

  // Build editor modal state
  let buildModalMode = $state<"create" | "edit" | null>(null);
  let buildEditId = $state<number | null>(null);
  let buildDraftName = $state("");
  let buildDraftDesc = $state("");
  let buildDraftSearch = $state("");
  let buildDraftMods = $state<Record<string, boolean>>({});
  let buildSaving = $state(false);

  let disablePrompt = $state<{ mod: InstalledMod; dependents: string[] } | null>(null);
  let removePrompt = $state<InstalledMod | null>(null);
  let deleteBuildPrompt = $state<ModProfile | null>(null);
  let removeConfigs = $state(false);
  let filesModal = $state<{ mod: InstalledMod; files: ModFileRecord[] } | null>(null);
  let scanOpen = $state(false);
  let scanLoading = $state(false);
  let scanAdopting = $state(false);
  let scanCandidates = $state<DiskModCandidate[]>([]);
  let scanSelected = $state<Record<string, boolean>>({});
  const scanSelectedKeys = $derived(
    scanCandidates.filter((c) => scanSelected[c.key]).map((c) => c.key)
  );
  let versionPrompt = $state<InstalledMod | null>(null);
  let versionDraft = $state("");

  const activeConflicts = $derived(conflicts.filter((c) => c.active));
  const incompatServerMods = $derived(
    mods.filter(
      (m) => m.enabled && m.layers.includes("server") && m.sptCompat === "incompatible"
    )
  );
  const anyRunning = $derived(running.server || running.launcher || running.game);

  const installedIdSet = $derived(new Set(mods.map((m) => m.id)));
  const selectedProfile = $derived(
    profiles.find((p) => p.id === selectedProfileId) ?? null
  );
  const selectedBuildSet = $derived(
    new Set(selectedProfile?.enabledModIds ?? [])
  );

  const selectedBuildStats = $derived.by(() => {
    if (!selectedProfile) return null;
    const installedInBuild = selectedProfile.enabledModIds.filter((id) => installedIdSet.has(id));
    const missing = selectedProfile.enabledModIds.length - installedInBuild.length;
    const buildSet = new Set(installedInBuild);
    const toEnable = mods.filter((m) => buildSet.has(m.id) && !m.enabled).length;
    const toDisable = mods.filter((m) => !buildSet.has(m.id) && m.enabled).length;
    const exactMatch = toEnable === 0 && toDisable === 0;
    const isActive = activeProfileId === selectedProfile.id;
    return {
      installedCount: installedInBuild.length,
      totalSaved: selectedProfile.enabledModIds.length,
      missing,
      toEnable,
      toDisable,
      hasDiff: !exactMatch,
      isActive,
    };
  });

  const buildDraftSelectedIds = $derived(
    mods.filter((m) => buildDraftMods[m.id]).map((m) => m.id)
  );

  const buildModalFilteredMods = $derived.by(() => {
    const q = buildDraftSearch.trim().toLowerCase();
    if (!q) return mods;
    return mods.filter(
      (m) =>
        m.name.toLowerCase().includes(q) ||
        (m.author?.toLowerCase().includes(q) ?? false) ||
        (m.slug?.toLowerCase().includes(q) ?? false)
    );
  });

  const filteredMods = $derived.by(() => {
    const q = search.trim().toLowerCase();
    return mods.filter((m) => {
      if (filter === "enabled" && !m.enabled) return false;
      if (filter === "disabled" && m.enabled) return false;
      if (filter === "build" && selectedProfile && !selectedBuildSet.has(m.id)) return false;
      if (filter === "conflicts" && m.conflicts.length === 0) return false;
      if (!q) return true;
      return (
        m.name.toLowerCase().includes(q) ||
        (m.author?.toLowerCase().includes(q) ?? false) ||
        (m.slug?.toLowerCase().includes(q) ?? false)
      );
    });
  });

  $effect(() => {
    if (filter === "build" && !selectedProfile) {
      filter = "all";
    }
  });

  function layerLabel(layer: string): string {
    if (layer === "patcher") return dict.library.layerPatcher;
    if (layer === "plugin") return dict.library.layerPlugin;
    if (layer === "server") return dict.library.layerServer;
    if (layer === "config") return dict.library.layerConfig;
    return dict.library.layerOther;
  }

  function buildOptionLabel(p: ModProfile): string {
    const present = p.enabledModIds.filter((id) => installedIdSet.has(id)).length;
    const count =
      present === p.enabledModIds.length ? `${present}` : `${present}/${p.enabledModIds.length}`;
    const star = activeProfileId === p.id ? "● " : "";
    return `${star}${p.name} (${count})`;
  }

  function openCreateBuild() {
    buildModalMode = "create";
    buildEditId = null;
    buildDraftName = "";
    buildDraftDesc = "";
    buildDraftSearch = "";
    const map: Record<string, boolean> = {};
    for (const m of mods) map[m.id] = m.enabled;
    buildDraftMods = map;
  }

  function openEditBuild(p: ModProfile) {
    buildModalMode = "edit";
    buildEditId = p.id;
    buildDraftName = p.name;
    buildDraftDesc = p.description ?? "";
    buildDraftSearch = "";
    const set = new Set(p.enabledModIds);
    const map: Record<string, boolean> = {};
    for (const m of mods) map[m.id] = set.has(m.id);
    buildDraftMods = map;
  }

  function setAllBuildDraft(val: boolean) {
    const map: Record<string, boolean> = {};
    for (const m of mods) map[m.id] = val;
    buildDraftMods = map;
  }

  function copyCurrentEnabledToDraft() {
    const map: Record<string, boolean> = {};
    for (const m of mods) map[m.id] = m.enabled;
    buildDraftMods = map;
  }

  async function submitBuildModal(applyAfter: boolean) {
    const name = buildDraftName.trim();
    if (!name || buildSaving) return;
    const desc = buildDraftDesc.trim() || undefined;
    const ids = buildDraftSelectedIds;
    buildSaving = true;
    try {
      if (buildModalMode === "edit" && buildEditId !== null) {
        await onUpdateProfile(buildEditId, name, desc, ids, applyAfter);
      } else {
        await onSaveProfile(name, desc, ids, applyAfter);
      }
      buildModalMode = null;
    } finally {
      buildSaving = false;
    }
  }

  async function quickOverwriteSelectedBuild() {
    if (!selectedProfile || buildBusy) return;
    const enabledIds = mods.filter((m) => m.enabled).map((m) => m.id);
    await onUpdateProfile(
      selectedProfile.id,
      selectedProfile.name,
      selectedProfile.description ?? undefined,
      enabledIds,
      false
    );
  }

  async function requestToggle(mod: InstalledMod) {
    if (mod.enabled) {
      const deps = await onLoadDependents(mod.id);
      if (deps.length > 0) {
        disablePrompt = { mod, dependents: deps };
        return;
      }
    }
    onToggleMod(mod.id, !mod.enabled);
  }

  async function showFiles(mod: InstalledMod) {
    const files = await onLoadFiles(mod.id);
    filesModal = { mod, files };
  }

  function openExternal(url: string | null) {
    if (url && isSafeHttpUrl(url)) {
      openUrl(url).catch(() => {});
    }
  }

  async function openScanModal() {
    scanOpen = true;
    scanLoading = true;
    scanCandidates = [];
    scanSelected = {};
    try {
      const list = await onScanExisting();
      scanCandidates = list;
      const next: Record<string, boolean> = {};
      for (const item of list) next[item.key] = true;
      scanSelected = next;
    } catch {
      scanOpen = false;
    } finally {
      scanLoading = false;
    }
  }

  function setAllScanSelected(value: boolean) {
    const next: Record<string, boolean> = {};
    for (const item of scanCandidates) next[item.key] = value;
    scanSelected = next;
  }

  async function confirmAdoptScan() {
    if (scanSelectedKeys.length === 0 || scanAdopting) return;
    scanAdopting = true;
    try {
      await onAdoptExisting(scanSelectedKeys);
      scanOpen = false;
    } finally {
      scanAdopting = false;
    }
  }
</script>

<div class="page">
  <header class="page-head">
    <h1>{dict.library.title}</h1>
    <div class="head-actions">
      <button class="btn btn-secondary btn-sm" onclick={openScanModal} title={dict.library.scanTitle}>
        <FolderSearch size={14} />
        <span>{dict.library.scanBtn}</span>
      </button>
      <button class="btn btn-secondary btn-sm" onclick={onOpenAiPack} title={dict.library.aiPackTitle}>
        <PackagePlus size={14} />
        <span>{dict.library.aiPackBtn}</span>
      </button>
      <button class="btn btn-secondary btn-sm" onclick={onImportModlist} title={dict.library.importList}>
        <Upload size={14} />
        <span>{dict.library.importList}</span>
      </button>
      {#if mods.length > 0}
        <button class="btn btn-secondary btn-sm" onclick={onExportModlist} title={dict.library.exportList}>
          <Download size={14} />
          <span>{dict.library.exportList}</span>
        </button>
      {/if}
      <button class="btn btn-primary" onclick={onPickZip}>
        <Plus size={16} />
        <span>{dict.library.addZip}</span>
      </button>
    </div>
  </header>

  {#if mods.length > 0}
    <div class="build-bar">
      <span class="pf-label">
        <Layers size={14} />
        {dict.library.profilesLabel}
      </span>
      <select
        class="field pf-select"
        value={selectedProfileId}
        onchange={(e) => onSelectProfile(Number((e.currentTarget as HTMLSelectElement).value))}
      >
        <option value={0}>{dict.library.profileNone}</option>
        {#each profiles as p (p.id)}
          <option value={p.id}>{buildOptionLabel(p)}</option>
        {/each}
      </select>

      {#if selectedProfile && selectedBuildStats}
        {#if selectedBuildStats.hasDiff}
          <span class="tag tag-warn tabular" title={dict.library.profileDiffHint}>
            {#if selectedBuildStats.toEnable > 0}+{selectedBuildStats.toEnable}{/if}
            {#if selectedBuildStats.toEnable > 0 && selectedBuildStats.toDisable > 0} / {/if}
            {#if selectedBuildStats.toDisable > 0}−{selectedBuildStats.toDisable}{/if}
          </span>
        {:else if selectedBuildStats.isActive}
          <span class="tag tag-live">
            <Check size={11} />
            {dict.library.profileActive}
          </span>
        {/if}

        {#if selectedBuildStats.missing > 0}
          <span class="tag tag-fault tabular">
            {dict.library.profileMissingHint}: {selectedBuildStats.missing}
          </span>
        {/if}

        <button
          class="btn btn-sm"
          class:btn-primary={selectedBuildStats.hasDiff || !selectedBuildStats.isActive}
          class:btn-secondary={!selectedBuildStats.hasDiff && selectedBuildStats.isActive}
          disabled={buildBusy || (!selectedBuildStats.hasDiff && selectedBuildStats.isActive)}
          onclick={() => onApplyProfile(selectedProfile.id)}
        >
          {dict.library.applyProfile}
        </button>

        {#if selectedBuildStats.hasDiff}
          <button
            class="btn btn-secondary btn-sm"
            disabled={buildBusy}
            onclick={quickOverwriteSelectedBuild}
            title={dict.library.updateProfile}
          >
            <Save size={13} />
            <span>{dict.library.updateProfile}</span>
          </button>
        {/if}

        <button
          class="btn btn-ghost btn-sm"
          disabled={buildBusy}
          onclick={() => openEditBuild(selectedProfile)}
          title={dict.library.editProfile}
        >
          <SlidersHorizontal size={13} />
          <span>{dict.library.editProfile}</span>
        </button>

        <button
          class="btn btn-ghost btn-icon delete-btn"
          title={dict.library.deleteProfile}
          disabled={buildBusy}
          onclick={() => (deleteBuildPrompt = selectedProfile)}
        >
          <Trash2 size={14} />
        </button>
      {/if}

      <button class="btn btn-ghost btn-sm new-build-btn" disabled={buildBusy} onclick={openCreateBuild}>
        <Plus size={13} />
        <span>{dict.library.saveProfile}</span>
      </button>
    </div>
  {/if}

  {#if anyRunning}
    <div class="banner banner-warn">
      <AlertTriangle size={15} />
      <span>{dict.library.runningWarning}</span>
    </div>
  {/if}

  {#if incompatServerMods.length > 0}
    <div class="banner banner-fault">
      <AlertTriangle size={15} />
      <span>
        <strong class="tabular">{incompatServerMods.length}</strong>
        {dict.library.incompatServerBanner}
      </span>
    </div>
  {/if}

  {#if activeConflicts.length > 0}
    <div class="banner banner-warn">
      <AlertTriangle size={15} />
      <span>
        <strong class="tabular">{activeConflicts.length}</strong>
        {dict.library.conflictsBanner}
      </span>
      <button class="link-btn" onclick={() => (filter = "conflicts")}>
        {dict.library.filterConflicts}
      </button>
    </div>
  {/if}

  {#if mods.length > 0}
    <div class="toolbar">
      <div class="search-wrap">
        <Search size={15} />
        <input
          class="field search-input"
          type="text"
          bind:value={search}
          placeholder={dict.library.searchPlaceholder}
        />
      </div>
      <div class="filter-tabs">
        <button class="f-tab" class:active={filter === "all"} onclick={() => (filter = "all")}>
          {dict.library.filterAll}
          <span class="tabular count">{mods.length}</span>
        </button>
        <button class="f-tab" class:active={filter === "enabled"} onclick={() => (filter = "enabled")}>
          {dict.library.filterEnabled}
          <span class="tabular count">{mods.filter((m) => m.enabled).length}</span>
        </button>
        <button class="f-tab" class:active={filter === "disabled"} onclick={() => (filter = "disabled")}>
          {dict.library.filterDisabled}
          <span class="tabular count">{mods.filter((m) => !m.enabled).length}</span>
        </button>
        {#if selectedProfile && selectedBuildStats}
          <button class="f-tab" class:active={filter === "build"} onclick={() => (filter = "build")}>
            {dict.library.filterInBuild}
            <span class="tabular count">{selectedBuildStats.installedCount}</span>
          </button>
        {/if}
        {#if activeConflicts.length > 0}
          <button
            class="f-tab warn"
            class:active={filter === "conflicts"}
            onclick={() => (filter = "conflicts")}
          >
            {dict.library.filterConflicts}
          </button>
        {/if}
      </div>
    </div>
  {/if}

  <div class="page-scroll">
    {#if mods.length === 0}
      <div class="state-box">
        <Package size={36} strokeWidth={1.5} />
        <h3>{dict.library.emptyTitle}</h3>
        <p>{dict.library.emptyBody}</p>
        <div class="empty-actions">
          <button class="btn btn-primary" onclick={onOpenDiscover}>
            {dict.library.openDiscover}
          </button>
          <button class="btn btn-secondary" onclick={openScanModal}>
            <FolderSearch size={15} />
            <span>{dict.library.scanBtn}</span>
          </button>
          <button class="btn btn-secondary" onclick={onPickZip}>
            {dict.library.addZip}
          </button>
        </div>
      </div>
    {:else if filteredMods.length === 0}
      <div class="state-box">
        <p>{dict.library.noMatches}</p>
      </div>
    {:else}
      <div class="manifest-list">
        {#each filteredMods as mod (mod.id)}
          {@const inSelectedBuild = selectedProfile ? selectedBuildSet.has(mod.id) : false}
          <div class="manifest-row" class:disabled={!mod.enabled}>
            {#if mod.thumbnailUrl}
              <img class="row-thumb" src={proxyForgeImg(mod.thumbnailUrl)} alt="" loading="lazy" referrerpolicy="no-referrer" />
            {:else}
              <div class="row-thumb row-thumb-empty"><Package size={18} /></div>
            {/if}

            <div class="row-main">
              <div class="row-title-line">
                {#if mod.forgeId}
                  <button
                    class="mod-title-btn"
                    onclick={() =>
                      mod.itemKind === "addon"
                        ? onOpenForgeAddon(mod.forgeId!)
                        : onOpenForgeMod(mod.forgeId!)
                    }
                  >
                    {mod.name}
                  </button>
                {:else}
                  <span class="mod-title">{mod.name}</span>
                {/if}
                <span class="version-label tabular">{mod.version === "unknown" ? "v?" : `v${mod.version}`}</span>
                {#if selectedProfile && inSelectedBuild && !mod.enabled}
                  <span class="tag tag-warn">{dict.library.filterInBuild}</span>
                {/if}
                {#if mod.sptCompat === "incompatible" && mod.enabled}
                  <span class="tag tag-fault" title={mod.sptConstraint ?? ""}>
                    <AlertTriangle size={11} />
                    {dict.library.incompatBadge}
                  </span>
                {/if}
                {#if mod.conflicts.length > 0 && mod.enabled}
                  <span class="tag tag-warn">
                    <AlertTriangle size={11} />
                    {dict.library.conflictBadge}
                  </span>
                {/if}
              </div>

              <div class="row-meta">
                {#if mod.author}
                  <span class="meta-author">{mod.author}</span>
                {/if}
                {#if mod.itemKind === "addon"}
                  <span class="tag tag-accent">{dict.library.addonBadge}</span>
                {:else}
                  <span class="tag">{mod.source === "forge" ? dict.library.forgeBadge : dict.library.localBadge}</span>
                {/if}
                {#each mod.layers as layer (layer)}
                  <span class="tag tag-layer">{layerLabel(layer)}</span>
                {/each}
                <span class="meta-files tabular">{pluralFiles(mod.fileCount, lang)}</span>
              </div>
            </div>

            <div class="row-actions">
              {#if mod.source !== "forge" && mod.itemKind === "mod"}
                <button
                  class="btn btn-secondary btn-sm"
                  disabled={busyModId === mod.id || buildBusy}
                  onclick={() => onRelinkMod(mod.id)}
                  title={dict.library.relinkBtn}
                >
                  <Link2 size={13} />
                  <span>{dict.library.relinkBtn}</span>
                </button>
              {/if}
              <button
                class="btn btn-ghost btn-icon"
                title={dict.library.setVersion}
                onclick={() => {
                  versionDraft = mod.version;
                  versionPrompt = mod;
                }}
              >
                <Pencil size={14} />
              </button>
              <button
                class="btn btn-ghost btn-icon"
                title={dict.library.filesTitle}
                onclick={() => showFiles(mod)}
              >
                <FileText size={15} />
              </button>
              {#if mod.detailUrl}
                <button
                  class="btn btn-ghost btn-icon"
                  title={dict.library.openForge}
                  onclick={() => openExternal(mod.detailUrl)}
                >
                  <ExternalLink size={15} />
                </button>
              {/if}
              <button
                class="btn btn-ghost btn-icon delete-btn"
                title={dict.library.remove}
                disabled={busyModId === mod.id || buildBusy}
                onclick={() => {
                  removeConfigs = false;
                  removePrompt = mod;
                }}
              >
                <Trash2 size={15} />
              </button>
              <button
                type="button"
                role="switch"
                aria-checked={mod.enabled}
                aria-label={mod.enabled ? dict.library.disable : dict.library.enable}
                class="switch"
                disabled={busyModId === mod.id || buildBusy}
                onclick={() => requestToggle(mod)}
              ></button>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </div>
</div>

{#if buildModalMode}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="modal-backdrop" onclick={() => !buildSaving && (buildModalMode = null)}>
    <div class="modal-panel build-modal" role="dialog" aria-modal="true" tabindex="-1" onclick={(e) => e.stopPropagation()}>
      <div class="m-head">
        <h3>{buildModalMode === "edit" ? dict.library.buildEditorEditTitle : dict.library.buildEditorNewTitle}</h3>
        <button class="btn btn-ghost btn-icon" disabled={buildSaving} onclick={() => (buildModalMode = null)}>
          <X size={16} />
        </button>
      </div>
      <div class="m-body build-body">
        <p class="build-hint">{dict.library.buildEditorEmptyHint}</p>
        <div class="build-fields">
          <label class="b-field">
            <span>{dict.library.buildEditorNameLabel}</span>
            <input
              class="field"
              bind:value={buildDraftName}
              placeholder={dict.library.profileNamePlaceholder}
              disabled={buildSaving}
            />
          </label>
          <label class="b-field">
            <span>{dict.library.buildEditorDescLabel}</span>
            <input
              class="field"
              bind:value={buildDraftDesc}
              placeholder={dict.library.buildEditorDescPlaceholder}
              disabled={buildSaving}
            />
          </label>
        </div>

        <div class="build-mods-head">
          <span class="b-label">
            {dict.library.buildEditorModsLabel}
            <strong class="tabular">({buildDraftSelectedIds.length} / {mods.length})</strong>
          </span>
          <div class="build-quick-btns">
            <button type="button" class="btn btn-ghost btn-sm" onclick={copyCurrentEnabledToDraft}>
              {dict.library.buildEditorUseCurrent}
            </button>
            <button type="button" class="btn btn-ghost btn-sm" onclick={() => setAllBuildDraft(true)}>
              {dict.library.scanSelectAll}
            </button>
            <button type="button" class="btn btn-ghost btn-sm" onclick={() => setAllBuildDraft(false)}>
              {dict.library.scanSelectNone}
            </button>
          </div>
        </div>

        <div class="search-wrap build-search">
          <Search size={14} />
          <input
            class="field search-input"
            type="text"
            bind:value={buildDraftSearch}
            placeholder={dict.library.buildEditorSearchPlaceholder}
          />
        </div>

        <div class="build-mod-list">
          {#each buildModalFilteredMods as m (m.id)}
            <label class="build-mod-row">
              <input type="checkbox" bind:checked={buildDraftMods[m.id]} disabled={buildSaving} />
              <div class="bm-info">
                <span class="bm-name">{m.name}</span>
                <span class="bm-meta tabular">
                  v{m.version}{#if m.author} · {m.author}{/if}
                </span>
              </div>
              <span class="tag" class:tag-live={m.enabled}>
                {m.enabled ? dict.library.filterEnabled : dict.library.filterDisabled}
              </span>
            </label>
          {/each}
        </div>
      </div>
      <div class="m-foot">
        <button class="btn btn-secondary" disabled={buildSaving} onclick={() => (buildModalMode = null)}>
          {dict.library.cancel}
        </button>
        <button
          class="btn btn-secondary"
          disabled={buildSaving || !buildDraftName.trim()}
          onclick={() => submitBuildModal(false)}
        >
          {dict.library.buildEditorSaveOnly}
        </button>
        <button
          class="btn btn-primary"
          disabled={buildSaving || !buildDraftName.trim()}
          onclick={() => submitBuildModal(true)}
        >
          {dict.library.buildEditorSaveApply}
        </button>
      </div>
    </div>
  </div>
{/if}

{#if deleteBuildPrompt}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="modal-backdrop" onclick={() => (deleteBuildPrompt = null)}>
    <div class="modal-panel small-modal" onclick={(e) => e.stopPropagation()}>
      <div class="m-head">
        <h3>{dict.library.deleteProfile}</h3>
        <button class="btn btn-ghost btn-icon" onclick={() => (deleteBuildPrompt = null)}>
          <X size={16} />
        </button>
      </div>
      <div class="m-body">
        <p>{dict.library.deleteBuildConfirm} <strong>{deleteBuildPrompt.name}</strong>?</p>
      </div>
      <div class="m-foot">
        <button class="btn btn-secondary" onclick={() => (deleteBuildPrompt = null)}>
          {dict.library.cancel}
        </button>
        <button
          class="btn btn-danger"
          onclick={async () => {
            const target = deleteBuildPrompt!;
            deleteBuildPrompt = null;
            await onDeleteProfile(target.id);
          }}
        >
          {dict.library.remove}
        </button>
      </div>
    </div>
  </div>
{/if}

{#if disablePrompt}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="modal-backdrop" onclick={() => (disablePrompt = null)}>
    <div class="modal-panel small-modal" onclick={(e) => e.stopPropagation()}>
      <div class="m-head">
        <h3>{disablePrompt.mod.name}</h3>
        <button class="btn btn-ghost btn-icon" onclick={() => (disablePrompt = null)}>
          <X size={16} />
        </button>
      </div>
      <div class="m-body">
        <p>{dict.library.dependentsWarning}</p>
        <ul class="dep-ul">
          {#each disablePrompt.dependents as dep (dep)}
            <li>{dep}</li>
          {/each}
        </ul>
      </div>
      <div class="m-foot">
        <button class="btn btn-secondary" onclick={() => (disablePrompt = null)}>
          {dict.library.cancel}
        </button>
        <button
          class="btn btn-danger"
          onclick={() => {
            const target = disablePrompt!;
            disablePrompt = null;
            onToggleMod(target.mod.id, false);
          }}
        >
          {dict.library.disableAnyway}
        </button>
      </div>
    </div>
  </div>
{/if}

{#if removePrompt}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="modal-backdrop" onclick={() => (removePrompt = null)}>
    <div class="modal-panel small-modal" onclick={(e) => e.stopPropagation()}>
      <div class="m-head">
        <h3>{dict.library.removeTitle}</h3>
        <button class="btn btn-ghost btn-icon" onclick={() => (removePrompt = null)}>
          <X size={16} />
        </button>
      </div>
      <div class="m-body">
        <p>{dict.library.removeBody} <strong>{removePrompt.name}</strong>?</p>
        <label class="cfg-check">
          <input type="checkbox" bind:checked={removeConfigs} />
          <span>{dict.library.removeConfigsLabel}</span>
        </label>
      </div>
      <div class="m-foot">
        <button class="btn btn-secondary" onclick={() => (removePrompt = null)}>
          {dict.library.cancel}
        </button>
        <button
          class="btn btn-danger"
          onclick={() => {
            const target = removePrompt!;
            removePrompt = null;
            onRemoveMod(target.id, removeConfigs);
          }}
        >
          {dict.library.confirmRemove}
        </button>
      </div>
    </div>
  </div>
{/if}

{#if scanOpen}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="modal-backdrop" onclick={() => !scanAdopting && (scanOpen = false)}>
    <div class="modal-panel scan-modal" onclick={(e) => e.stopPropagation()}>
      <div class="m-head">
        <h3>{dict.library.scanTitle}</h3>
        <button
          class="btn btn-ghost btn-icon"
          disabled={scanAdopting}
          onclick={() => (scanOpen = false)}
        >
          <X size={16} />
        </button>
      </div>
      <div class="m-body scan-body">
        <p>{dict.library.scanBody}</p>
        {#if scanLoading}
          <div class="scan-status">{dict.library.scanLoading}</div>
        {:else if scanCandidates.length === 0}
          <div class="scan-status">{dict.library.scanEmpty}</div>
        {:else}
          <div class="scan-toolbar">
            <button type="button" class="btn btn-ghost btn-sm" onclick={() => setAllScanSelected(true)}>
              {dict.library.scanSelectAll}
            </button>
            <button type="button" class="btn btn-ghost btn-sm" onclick={() => setAllScanSelected(false)}>
              {dict.library.scanSelectNone}
            </button>
            <span class="scan-count tabular">{scanSelectedKeys.length} / {scanCandidates.length}</span>
          </div>
          <div class="scan-list">
            {#each scanCandidates as item (item.key)}
              <label class="scan-row">
                <input type="checkbox" bind:checked={scanSelected[item.key]} disabled={scanAdopting} />
                <div class="scan-info">
                  <div class="scan-name-line">
                    <strong>{item.name}</strong>
                    {#each item.layers as layer (layer)}
                      <span class="tag tag-layer">{layerLabel(layer)}</span>
                    {/each}
                  </div>
                  <code class="scan-path">{item.relRoot}</code>
                </div>
                <div class="scan-meta tabular">
                  <span>{pluralFiles(item.fileCount, lang)}</span>
                  <span>{formatBytes(item.totalBytes)}</span>
                </div>
              </label>
            {/each}
          </div>
        {/if}
      </div>
      <div class="m-foot">
        <button
          class="btn btn-secondary"
          disabled={scanAdopting}
          onclick={() => (scanOpen = false)}
        >
          {dict.library.cancel}
        </button>
        {#if scanCandidates.length > 0}
          <button
            class="btn btn-primary"
            disabled={scanAdopting || scanSelectedKeys.length === 0}
            onclick={confirmAdoptScan}
          >
            {scanAdopting
              ? dict.library.scanImporting
              : `${dict.library.scanImportSelected} (${scanSelectedKeys.length})`}
          </button>
        {/if}
      </div>
    </div>
  </div>
{/if}

{#if versionPrompt}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="modal-backdrop" onclick={() => (versionPrompt = null)}>
    <div class="modal-panel small-modal" onclick={(e) => e.stopPropagation()}>
      <div class="m-head">
        <h3>{dict.library.setVersionTitle}</h3>
        <button class="btn btn-ghost btn-icon" onclick={() => (versionPrompt = null)}>
          <X size={16} />
        </button>
      </div>
      <form
        onsubmit={async (e) => {
          e.preventDefault();
          if (!versionDraft.trim()) return;
          const target = versionPrompt!;
          versionPrompt = null;
          await onSetVersion(target.id, versionDraft.trim());
        }}
      >
        <div class="m-body">
          <p><strong>{versionPrompt.name}</strong></p>
          <input class="field tabular" style="width: 100%" bind:value={versionDraft} placeholder="1.0.0" />
        </div>
        <div class="m-foot">
          <button type="button" class="btn btn-secondary" onclick={() => (versionPrompt = null)}>
            {dict.library.cancel}
          </button>
          <button type="submit" class="btn btn-primary" disabled={!versionDraft.trim()}>
            {dict.library.setVersionSave}
          </button>
        </div>
      </form>
    </div>
  </div>
{/if}

{#if filesModal}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="modal-backdrop" onclick={() => (filesModal = null)}>
    <div class="modal-panel" onclick={(e) => e.stopPropagation()}>
      <div class="m-head">
        <h3>{filesModal.mod.name} — {dict.library.filesTitle} ({filesModal.files.length})</h3>
        <button class="btn btn-ghost btn-icon" onclick={() => (filesModal = null)}>
          <X size={16} />
        </button>
      </div>
      <div class="m-body files-body">
        {#each filesModal.files as f (f.relPath)}
          <div class="mf-row">
            <code>{f.relPath}</code>
            <span class="mf-meta tabular">{formatBytes(f.size)}</span>
          </div>
        {/each}
      </div>
      <div class="m-foot">
        <button class="btn btn-secondary" onclick={() => (filesModal = null)}>
          {dict.library.close}
        </button>
      </div>
    </div>
  </div>
{/if}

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
    gap: 16px;
    flex-wrap: wrap;
  }

  .head-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .build-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 26px 12px;
    padding: 8px 12px;
    border-radius: var(--radius-md);
    background: var(--surface-plate);
    border: 1px solid var(--border-subtle);
    flex-wrap: wrap;
  }

  .pf-label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    font-weight: 500;
    color: var(--ink-secondary);
  }

  .pf-select {
    min-height: 30px;
    height: 30px;
    min-width: 190px;
    font-size: 12.5px;
  }

  .new-build-btn {
    margin-left: auto;
  }

  h1 {
    margin: 0;
    font-size: 20px;
    font-weight: 600;
    color: var(--ink-primary);
  }

  .banner {
    margin: 0 26px 12px;
    padding: 9px 13px;
    border-radius: var(--radius-sm);
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }

  .banner-warn {
    background: var(--status-warn-soft);
    border: 1px solid rgba(216, 155, 66, 0.32);
    color: #f0cb8b;
  }

  .banner-fault {
    background: var(--status-fault-soft);
    border: 1px solid rgba(209, 100, 92, 0.38);
    color: #f2a19b;
  }

  .link-btn {
    margin-left: auto;
    color: var(--accent);
    text-decoration: underline;
    font-size: 12.5px;
    font-weight: 500;
  }

  .toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 0 26px 12px;
    flex-wrap: wrap;
  }

  .search-wrap {
    position: relative;
    display: flex;
    align-items: center;
    flex: 1;
    min-width: 220px;
    max-width: 360px;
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

  .filter-tabs {
    display: flex;
    gap: 4px;
    flex-wrap: wrap;
  }

  .f-tab {
    height: 30px;
    padding: 0 11px;
    border-radius: var(--radius-sm);
    font-size: 12.5px;
    font-weight: 500;
    color: var(--ink-muted);
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 1px solid transparent;
  }

  .f-tab:hover {
    color: var(--ink-primary);
    background: var(--surface-plate);
  }

  .f-tab.active {
    background: var(--surface-plate);
    border-color: var(--border-strong);
    color: var(--ink-primary);
  }

  .f-tab.warn {
    color: #ebc077;
  }

  .count {
    font-size: 11px;
    color: var(--ink-muted);
  }

  .page-scroll {
    flex: 1;
    overflow-y: auto;
    padding: 0 26px 26px;
  }

  .empty-actions {
    display: flex;
    gap: 10px;
    margin-top: 8px;
  }

  .manifest-list {
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background: var(--surface-plate);
    overflow: hidden;
  }

  .manifest-row {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--border-subtle);
    transition: background-color 120ms ease, opacity 150ms ease;
  }

  .manifest-row:last-child {
    border-bottom: 0;
  }

  @media (hover: hover) and (pointer: fine) {
    .manifest-row:hover {
      background: rgba(255, 255, 255, 0.025);
    }
  }

  .manifest-row.disabled {
    opacity: 0.6;
  }

  .row-thumb {
    width: 68px;
    height: 42px;
    object-fit: contain;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: #121513;
    flex-shrink: 0;
  }

  .row-thumb-empty {
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--ink-muted);
  }

  .row-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .row-title-line {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    flex-wrap: wrap;
  }

  .mod-title,
  .mod-title-btn {
    font-size: 14px;
    font-weight: 600;
    color: var(--ink-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .mod-title-btn:hover {
    color: var(--accent);
  }

  .version-label {
    font-size: 12px;
    color: var(--ink-muted);
  }

  .row-meta {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-wrap: wrap;
    font-size: 12px;
    color: var(--ink-muted);
  }

  .meta-author {
    color: var(--ink-secondary);
  }

  .tag-layer {
    background: var(--surface-bench);
  }

  .row-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .delete-btn:hover {
    color: #ed9690;
    background: var(--status-fault-soft);
  }

  .small-modal {
    max-width: 440px;
  }

  .build-modal {
    max-width: 660px;
  }

  .build-body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    max-height: 66vh;
  }

  .build-hint {
    margin: 0;
    font-size: 12.5px;
    color: var(--ink-muted);
  }

  .build-fields {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }

  .b-field {
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 12px;
    color: var(--ink-secondary);
  }

  .build-mods-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }

  .b-label {
    font-size: 12.5px;
    color: var(--ink-primary);
  }

  .build-quick-btns {
    display: flex;
    gap: 4px;
    flex-wrap: wrap;
  }

  .build-search {
    max-width: none;
  }

  .build-mod-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    overflow-y: auto;
    max-height: 300px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    padding: 6px;
    background: var(--surface-bench);
  }

  .build-mod-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 7px 9px;
    border-radius: var(--radius-sm);
    cursor: pointer;
    transition: background-color 110ms ease;
  }

  .build-mod-row:hover {
    background: rgba(255, 255, 255, 0.035);
  }

  .build-mod-row input {
    accent-color: var(--accent);
    width: 15px;
    height: 15px;
    flex-shrink: 0;
  }

  .bm-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .bm-name {
    font-size: 13px;
    font-weight: 500;
    color: var(--ink-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .bm-meta {
    font-size: 11.5px;
    color: var(--ink-muted);
  }

  .m-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 15px 18px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .m-head h3 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }

  .m-body {
    padding: 16px 18px;
    font-size: 13.5px;
    color: var(--ink-secondary);
    overflow-y: auto;
  }

  .m-body p {
    margin: 0 0 10px;
  }

  .m-foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 12px 18px;
    border-top: 1px solid var(--border-subtle);
    background: var(--surface-bench);
  }

  .dep-ul {
    margin: 0;
    padding-left: 18px;
    color: var(--ink-primary);
  }

  .cfg-check {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    font-size: 13px;
    color: var(--ink-primary);
  }

  .cfg-check input {
    accent-color: var(--accent);
    width: 15px;
    height: 15px;
  }

  .files-body {
    max-height: 55vh;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .mf-row {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    font-size: 12px;
    padding: 5px 8px;
    border-radius: 3px;
    background: var(--surface-bench);
  }

  .mf-row code {
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    color: var(--ink-secondary);
    overflow-wrap: anywhere;
  }

  .mf-meta {
    color: var(--ink-muted);
    white-space: nowrap;
  }

  .scan-modal {
    max-width: 680px;
  }

  .scan-body {
    display: flex;
    flex-direction: column;
    gap: 10px;
    max-height: 62vh;
  }

  .scan-status {
    padding: 20px 12px;
    text-align: center;
    color: var(--ink-muted);
    background: var(--surface-bench);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
  }

  .scan-toolbar {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .scan-count {
    margin-left: auto;
    font-size: 12px;
    color: var(--ink-muted);
  }

  .scan-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    overflow-y: auto;
    padding-right: 2px;
  }

  .scan-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 11px;
    border-radius: var(--radius-sm);
    background: var(--surface-bench);
    border: 1px solid var(--border-subtle);
    cursor: pointer;
  }

  .scan-row input {
    accent-color: var(--accent);
    width: 15px;
    height: 15px;
    flex-shrink: 0;
  }

  .scan-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .scan-name-line {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    color: var(--ink-primary);
    font-size: 13px;
  }

  .scan-path {
    font-size: 11.5px;
    color: var(--ink-muted);
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .scan-meta {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 2px;
    font-size: 11.5px;
    color: var(--ink-muted);
    white-space: nowrap;
  }

  @media (max-width: 680px) {
    .build-fields {
      grid-template-columns: 1fr;
    }
  }
</style>
