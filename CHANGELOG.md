# Changelog

All notable changes to Stash Mod Manager are documented in this file.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/).

## [0.6.1] - 2026-12-29

### Added
- Forge API rate-limit protection with a local 70 req/min pacer, persisted 429/403 cooldowns in SQLite, and a 2,300/2,500 daily uncached-request safety stop based on `cf-cache-status`. When paused, the app serves cached data and shows a status banner with the remaining cooldown time.
- 24-hour uncached Forge API usage counter (`Forge API (24h uncached)`) in **Settings -> Catalog & storage**.

### Changed
- Raised local API cache lifetimes to match Forge's Cloudflare caching window: 30 minutes for catalog lists and update checks (with a 5-minute floor on manual update refreshes), 2 hours for mod/addon details and dependencies (with a 2-minute refresh floor), and 24 hours for version file trees.
- Batched modpack and AI pack imports to fetch up to 40 mods per `/mods?filter[id]=...` call and up to 20 entries per `/mods/dependencies` call, cutting a 50-mod import from ~100 requests down to ~2-3.
- Capped local archive matching (`Match on Forge` and `.zip`/`.7z` inspection) to at most 10 API requests per archive by reading version lists straight from search results instead of calling `get_mod_detail` on every candidate.
- Derived `User-Agent` versions (`stash-mod-manager/0.6.1`) automatically from `Cargo.toml` across the Forge client, translator, and self-updater.

### Fixed
- Stopping immediately on HTTP 429 or 403 during batch imports and local archive matching instead of continuing through remaining entries.
- Unified dependency cache keys to numeric `mod_id` between install preview and install execution so installing a mod after previewing it reuses the cached dependency response.
- Sorted installed mod pairs before building `/mods/updates` cache keys so update checks stay deterministic.

## [0.6.0] - 2026-12-26

### Added
- **Full SPT 5.x (Unity 6 / IL2CPP) support**: added detection, filtering, and core file protection for SPT 5.0.0 alongside SPT 4.x (`SPT_Runtime` layout), including auto-detection of `SPT5` / `SPT 5` folders and dynamic `5.x` / `4.x` version badges during setup.
- **SPT branch & version filter groups in Discover**: grouped the catalog SPT filter into **Installed SPT**, **SPT branches** (`5.0.x`, `5.x`, `4.1.x`, `4.x`, etc.), and **Specific versions**, with automatic filter refresh when switching SPT folders or changing the version override in **Settings**.
- **Smart compatibility badges & default version selection**: **Mod Details** now auto-selects the newest version compatible with your active SPT installation and displays live compatibility badges; incompatible cards in **Discover** highlight their SPT constraint tag.

### Changed
- **Multi-build Forge download selection**: dual-target mod releases (such as `~4.1.0 || ~5.0.0` with separate SPT 4 and SPT 5 archives under one version) now automatically select the build matching your installed SPT version for downloads, size estimates, and AI pack / modlist imports instead of always picking the first build.
- **Filter-aware catalog cards**: **Discover** now selects each mod card's displayed version and quick-install target from the versions matching the active SPT filter rather than always taking the latest global release.
- **SPT 5.x Forge metadata & publisher defaults**: updated README, Forge listing copy, release workflow summary, and `scripts/forge-publisher` default constraint to `~4.1.0 || ~5.0.0`.
- **Updated User-Agent headers**: bumped Forge API, translator, and updater headers to `stash-mod-manager/0.6.0`.

### Fixed
- **SPT 5.0 core files (`sptushonka` / IL2CPP) could be surfaced or modified**: protected `BepInEx/patchers/sptushonka-prepatch.dll`, `BepInEx/plugins/sptushonka/`, `BepInEx/interop/`, `BepInEx/unity-libs/`, `dotnet/`, and Unity 6 / IL2CPP binaries (`GameAssembly.dll`, `baselib.dll`, `version.dll`, `dstorage*.dll`) from mod overwrites, **Scan folder**, and orphan directory cleanup.
- **Compound `||` SemVer constraints evaluated as unknown**: added full `||` OR-range and strict wildcard (`5.0.*`, `5.0.X`, `5.0`) support in SPT compatibility checks so multi-version Forge mods (e.g. `~4.1.0 || ~5.0.0`) resolve accurately across library badges, installs, and pack imports.
- **Orphaned mod folders left behind on uninstall**: removing a mod with **Also delete user-edited files and configs** now cleans up leftover mod folders containing only runtime-generated files (presets, configs) when no sibling `.dll` files remain.
- **Stale compatibility state after switching SPT folder**: changing the SPT path or version override in **Settings** now immediately refreshes installed mod compatibility checks and clears cached update results.

## [0.5.1] - 2026-12-25

### Added
- **Clear log button**: added a **Clear log** (`Сбросить лог`) button in **Logs** backed by an allowlisted `clear_log_source` command that safely truncates the currently selected log file to zero bytes.

### Changed
- **Language-scoped auto-translate setting**: the auto-translate toggle in **Settings** is now shown only when the interface language is Russian.
- **Updated User-Agent headers**: bumped Forge API, translator, and updater headers to `stash-mod-manager/0.5.1`.

### Fixed
- **Updates tab buttons did not work (`v?` target version)**: fixed Forge `/api/v0/mods/updates` response parsing to read `recommended_version` and `update_reason`, restoring target versions, **Update**, and **Update all**.
- **Auto-translation failed on large mod pages and falsely showed "Original"**: replaced the alphabetic batch separator (which Google Translate transliterated into Cyrillic) with a digits-only marker (`[[948271]]`), switched translation requests to `POST` form-urlencoded with binary-split fallback to avoid URL caps and HTTP 429 storms, and fixed **Mod/Addon** detail pages to only switch the toggle to **Original** when text actually changed.

## [0.5.0] - 2026-12-25

### Added
- **Live download, extraction, and install progress bars**: added real-time progress reporting with percentage, transferred/total bytes, file counts, smoothed speed (EMA), and ETA across Forge mod installs, dependency chains, local `.zip`/`.7z` installs, addons, updates, and pack imports. Progress renders inside **Install Modal** and in a floating bottom-right dock when running background/quick installs.
- **Auto-translation to Russian**: added automatic EN->RU translation (with SQLite caching, batching, and no API key required) for catalog card teasers, mod/addon descriptions, and version changelogs when the UI language is Russian. Markup, links, images, tabsets, and `<code>`/`<pre>` blocks are preserved untouched and re-sanitized through DOMPurify. Added a **Settings** toggle and a one-click **Original / Translate** button on mod and addon detail pages.

### Changed
- **Removed artificial mod size caps**: removed the hard download size cap (and 1 GB error message) in Forge downloads, replaced the fixed 300-second total request timeout with a 60-second per-read stall timeout so multi-GB downloads never abort mid-transfer, and removed the 2 GB single-file / 6 GB total uncompressed archive caps (raising entry limit to 100,000 while keeping zip-slip, symlink, and protected SPT core checks).
- **Updated User-Agent headers**: bumped Forge API, translator, and updater headers to `stash-mod-manager/0.5.0`.

### Fixed
- **Multiple app windows could be opened**: enforced single-instance mode via `tauri-plugin-single-instance`; launching a second copy now focuses and restores the existing window instead of spawning a duplicate process.
- **Catalog scroll position reset when returning from a mod card**: replaced single-frame scroll restoration with anchor-card + offset tracking (`data-catalog-key`), a `restoringScroll` guard that prevents spurious scroll events or unmount hooks from wiping saved position, and multi-frame `ResizeObserver` stabilization. Tabset selection in mod descriptions now stays intact when async auto-translation finishes.

## [0.4.5] - 2026-12-21

### Added
- **One-click catalog installs**: added a compact install/reinstall button directly on every mod and addon card in **Discover** so mods can be installed (with dependency and conflict preview) without leaving the catalog.
- **Persistent Builds editor**: reworked **Profiles** into **Builds** (`Сборки`) with persistent active-build tracking across tabs and restarts, live diff badges (`+N / -M`), missing-mod counts, an **In build** filter tab, confirmation before deleting a build, and a full **Build Editor** modal to create, rename, and customize mod membership with checkboxes, search, and **Save & apply**.
- **Russian category localization**: translated Forge catalog categories into Russian and sorted the dropdown alphabetically in the active language.
- **Mod details info sidebar**: added a sticky quick-facts sidebar (author, localized category, downloads, SPT range, size, updated date, license, and links) to **Mod** and **Addon** detail pages.

### Changed
- **Preserved catalog state**: Discover filters, sorting, search query, Mods/Addons tab, loaded batches, and scroll position now persist when opening a mod card or switching sidebar tabs and returning.
- **Cleaner Discover filter bar**: locked the **Search** button right next to the search input and removed the duplicate **Fika only** checkbox from the catalog bar (controlled centrally in **Settings**, with a subtle active indicator badge when enabled).
- **Redesigned mod detail layout & unified HTML descriptions**: centered the detail layout across wide monitors with a framed hero card, single-row horizontally scrollable Forge tabsets, and normalized sanitized HTML descriptions (strips author inline styles/colors/fonts, removes empty spacers, wraps wide tables, and highlights short subheadings and requirement callouts).
- **Build-scoped pack imports**: saving an imported JSON/AI pack as a build now records the pack's own mod IDs rather than unrelated enabled mods.
- **Updated User-Agent headers**: bumped Forge API and updater headers to `stash-mod-manager/0.4.5`.

### Fixed
- **Duplicate incompatible-server banner**: removed a stray duplicated incompatible-server warning banner rendered inside the **Installed** filter tabs.
- **Build selection & tabset reset bugs**: prevented `refreshLibrary` from overriding an explicit "No build selected" choice, handled duplicate build names cleanly on rename, prevented scroll clobbering during catalog unmount, and reset Forge tabset selection when switching between mod pages.

## [0.4.4] - 2026-12-19

### Added
- **Scan & import existing mods**: added a **Scan folder** button in **Installed Mods** (header and empty state) that scans `BepInEx/patchers`, `BepInEx/plugins`, and `SPT_Runtime/user/mods` for previously installed, untracked folders and loose `.dll` files. Protected SPT core files and already-tracked files are automatically skipped. Selected items are indexed in place by SHA-256 as local mods without moving or deleting files on disk, enabling toggle, removal, profiles, and **Match on Forge**.

### Changed
- **Unknown version display**: locally imported mods with an unknown version now display as `v?` instead of `vunknown` until edited or matched on Forge.
- **Updated User-Agent headers**: bumped Forge API and updater headers to `stash-mod-manager/0.4.4`.

## [0.4.3] - 2026-12-19

### Fixed
- **External browser links did not open**: added `opener:allow-default-urls` to Tauri capabilities so `http://` and `https://` links open in the default browser instead of failing silently.
- **Folder quick-open buttons failed with `Not allowed to open path`**: replaced raw frontend `openPath` calls with an allowlisted Rust `open_folder` command (`spt_root`, `plugins`, `server_mods`, `app_data`, `logs`), fixing folder opening in Settings and Logs without granting broad filesystem scope.
- **Companion root executables were stripped during mod installation**: archive normalization now preserves single-segment `.exe` and `.exe.config` files placed alongside `BepInEx/` or `SPT_Runtime/` (such as Server Value Modifier [SVM]'s `Greed.exe`), while still rejecting protected SPT core files and standalone executables without SPT folders.
- **Visible errors for Settings links**: link open errors in Settings are now reported via toast notifications instead of being silently ignored.

### Changed
- **Updated User-Agent headers**: bumped Forge API and updater headers to `stash-mod-manager/0.4.3`.

## [0.4.2] - 2026-12-19

### Fixed
- Removed duplicate `sevenz-rust2` dependency line in `src-tauri/Cargo.toml` that broke the `v0.4.1` release build (no `v0.4.1` GitHub Release was published).
- **Updated User-Agent headers**: bumped Forge API and updater headers to `stash-mod-manager/0.4.2`.

## [0.4.1] - 2026-12-19

### Added
- **`.7z` (7-Zip) archive support**: added pure-Rust `.7z` inspection and extraction via `sevenz-rust2` with magic-byte format detection, enforcing the same path-traversal, entry-count, size, and protected SPT core file checks as `.zip` archives. Both drag-and-drop and the local archive picker now accept `.7z` alongside `.zip`, and backups keep the original archive extension.

### Fixed
- **Mods packaged as `.7z` failed to install**: installing mods whose archives or dependencies are distributed as `.7z` (such as BigBrain, Waypoints, and SAIN via dependencies) previously failed with `Archive error: invalid Zip archive: Could not find EOCD`.
- **AI pack prompt search guidance**: updated the generated EN/RU prompt in **AI Pack** to filter Forge API searches by `filter[spt_version]` (and `filter[fika_compatibility]=true` when enabled), added clear web-browsing instructions for chat models (`https://sp-mod.com/mod/{id}/{slug}`), and removed a stray `fika=` line in the Russian prompt.
- **Partial pack install error reporting**: importing a pack now reports up to three failed items (plus a remaining count) instead of stopping the toast message at the first error, so a single broken upstream download link (such as an HTTP 404) no longer hides why other mods failed.

### Changed
- **Updated User-Agent headers**: bumped Forge API and updater headers to `stash-mod-manager/0.4.1`.

## [0.4.0] - 2026-12-19

### Added
- **AI Mod Pack Builder (`stash-mod-manager/pack@1`)**: added an **AI Pack** modal in Installed Mods that generates a tailored EN/RU prompt containing your detected SPT version, Fika preference, already-installed mods, Forge API endpoints, and strict anti-hallucination rules.
- **Paste & drag-and-drop JSON import**: paste raw or fenced ```` ```json ```` pack responses from any AI assistant (or drag-and-drop `.json` files straight into the window), with 256 KB / 100-entry limits, control-character sanitization, and deduplication.
- **Live Forge validation & profile creation**: ignores untrusted `version` / `versionId` fields in `pack@1`, resolves every `forgeId` live against Forge API with strict SPT SemVer checks, recursively collects missing required dependencies, estimates download size, flags missing/incompatible/non-Fika entries, and lets you select items and save the installed pack directly as a named profile.

### Changed
- **Forge-ready `.zip` release asset**: `.github/workflows/release.yml` now wraps the NSIS installer inside `Stash-Mod-Manager_<ver>_x64-setup.zip` alongside the raw `.exe` (for the built-in self-updater), records both hashes in `SHA256SUMS.txt`, and prints the `.zip` URL in the Forge summary card.
- **Updated User-Agent headers**: bumped Forge API and updater headers to `stash-mod-manager/0.4.0`.

## [0.3.1] - 2026-12-19

### Changed
- **Single Player Tushonka branding**: replaced "Tarkov" and "EFT" wording in documentation, package metadata, and EN/RU UI copy with Single Player Tushonka / game client phrasing (leaving executable filenames like `EscapeFromTarkov.exe` intact).
- **Updated User-Agent strings**: bumped Forge API and updater `User-Agent` headers to `stash-mod-manager/0.3.1`.
- **Release workflow summary**: polls VirusTotal for up to 5 minutes and prints a ready-to-paste Forge version summary (download URL, VirusTotal URL, SHA-256) to the GitHub Actions job summary.

### Added
- **Discover catalog screenshot**: added `docs/assets/discover-catalog.jpg` (`1908x1005`) and embedded it in `docs/FORGE_LISTING.md`.

## [0.3.0] - 2026-12-19

### Added
- **Self-updater via NSIS installer**: checks GitHub Releases on startup (quietly) and on demand in Settings, renders release notes, downloads the `*-setup.exe` installer from this repository's HTTPS releases, strictly verifies its SHA-256 against `SHA256SUMS.txt` before executing, and launches the installer.
- **Sidebar update indicator**: displays a clickable version badge in the sidebar footer when a newer release is available.
- **Automated release workflow**: added `.github/workflows/release.yml` to verify tag/config version parity, run frontend and Rust tests, build the Windows NSIS installer (`Stash-Mod-Manager_<ver>_x64-setup.exe`), generate `SHA256SUMS.txt`, upload to VirusTotal v3 (when `VIRUSTOTAL_API_KEY` repo secret is set), and publish the GitHub Release with verification stats.
- **Forge release assets & listing**: added cover art (`docs/assets/forge-cover.png`) and ready-to-publish English submission text (`docs/FORGE_LISTING.md`).

### Security
- Self-updater fails closed on missing or mismatched `SHA256SUMS.txt`, rejects non-HTTPS or unexpected redirect hosts, and validates installer filenames against path traversal.

## [0.2.2] - 2026-12-19

### Fixed
- **SQLite WAL migration after rebrand**: copy `-wal` and `-shm` sidecar files alongside `spt-mod-manager.sqlite` when migrating from `com.t58574.spt-mod-manager`, preventing settings and installed mod manifests stored in the WAL from being lost.
- **Database checkpointing**: run a passive WAL checkpoint on startup so database state flushes promptly to the main `.sqlite` file.

## [0.2.1] - 2026-12-19

### Changed
- **Rebrand to Stash Mod Manager**: renamed app title, package/crate names, Tauri identifier (`com.t58574.stash-mod-manager`), `User-Agent`, documentation, and repository link (`T58574/stash-mod-manager-spt`) to avoid colliding with the existing `SPT Mod Manager` on Forge.
- **Mod list schema**: exports `stash-mod-manager/modlist@1` while remaining backwards-compatible with `spt-mod-manager/modlist@1` on import.
- **Seamless local DB migration**: automatically copies an existing `com.t58574.spt-mod-manager/spt-mod-manager.sqlite` database on first launch so settings and installed mod manifests are preserved.

## [0.2.0] - 2026-12-19

### Added
- **Profiles**: save the current enabled/disabled mod set as a named profile (e.g. Solo, Fika), switch profiles with delta toggling, and delete profiles.
- **Shareable mod lists**: export installed mods to `spt-mod-manager/modlist@1` JSON without machine paths and import lists to install missing Forge entries in one batch.
- **Forge Addons**: browse and install Forge addons (`/api/v0/addons`) in Discover (`Mods / Addons` switcher) and from a mod's `Addons` tab, with verified file-tree preview and collision-free `item_kind` tracking.
- **Log & error viewer**: inspect the tail (last 200 KB) of `BepInEx/LogOutput.log`, `SPT_Runtime/user/logs/Launcher.log`, the newest server log, and EFT error logs with severity counts, filtering, and one-click error copy.
- **Match on Forge (re-link)**: match already-installed local mods against Forge without reinstalling, updating metadata/thumbnails and warning about missing required dependencies.
- **Set installed version**: manually override a tracked mod's version string directly from the library row.
- **SPT core file protection**: block mod archives from overwriting core Tarkov, BepInEx, or SPT runtime binaries (`EscapeFromTarkov.exe`, `UnityPlayer.dll`, `SPT_Runtime/SPTarkov.*.dll`, `BepInEx/core/**`, `BepInEx/plugins/spt/**`, `BepInEx/patchers/spt-prepatch.dll`).
- **Strict SemVer compatibility checks**: evaluate SPT ranges (`>=4.0.0 <4.1.0`, `~4.1.0`, `4.1.x`) strictly with `semver`. Flag incompatible enabled server mods in red (SPT 4 stops loading server mods on any mismatch) and require confirmation before installing mismatched versions.
- **Infinite scroll & batch size**: replace previous/next pagination in Discover with automatic infinite scroll (`IntersectionObserver`), `25 / 50` per-page selector, fallback `Load more` button, and a `Top` button.
- **Crash recovery screen**: catch fatal uncaught JS errors and show a Reload / Copy report panel instead of a blank window.

### Changed
- **Cover image framing**: render thumbnails with `object-fit: contain` inside matte `#121513` `16:10` frames so square logos and portrait covers are no longer cropped.
- **Download safety limits**: raised single-file limit to 2 GB and total archive/download limit to 2.5 GB/6 GB to support large map and asset addons.
- **Database schema**: automatic idempotent migration from v0.1.0 adding `item_kind` (`UNIQUE(item_kind, forge_id)`) and `profiles` while preserving all existing mods and file manifests.

### Fixed
- **Forge local archive matching**: removed `sort=-downloads` from archive matching queries so newer/smaller mods (such as `SPT PLATES Overhaul`) rank first instead of being buried behind high-download mods; added fallback queries derived from server mod folder and plugin DLL names.
- **Russian pluralization**: fixed file counts (`1 файл`, `2-4 файла`, `5+ файлов`).
- **Dead code warning**: wired `get_addon_file_tree` into the addon `Files` tab.

## [0.1.0] - 2026-12-19

### Added
- Initial release built with Rust, Tauri v2, and Svelte 5.
- Welcome setup wizard with EN/RU language toggle, automatic SPT 4.x folder detection, PE version reading, and install health checks.
- Manifest-tracked mod installation with SQLite + SHA-256 hashes, atomic enable/disable across `BepInEx/patchers`, `BepInEx/plugins`, and `SPT_Runtime/user/mods`, shared-folder safety, conflict detection, rollback, and user-edited config preservation.
- Forge API v0 catalog browser with disk caching, sanitized HTML descriptions (`ammonia` + `DOMPurify`), interactive `tabset` tabs, image lightbox, Markdown changelogs, dependency resolution, verified `file-tree`, and update checker.
- Drag-and-drop `.zip` installation with `zip-slip`, symlink, and legacy SPT 3.x rejection.
- Built-in launch controls for `SPT.Server.exe` and `SPT.Launcher.exe` with running-process protection.

### Fixed
- **Forge thumbnails**: added SSRF-locked `forgeimg` custom URI scheme protocol proxying and caching `https://files.sp-mod.com/` images with `Referer: https://sp-mod.com/` to resolve HTTP 403 hotlink blocks.
- **False offline banner**: fresh disk cache hits no longer report `from_cache = true`.
- **Self-update conflicts**: `detect_conflicts` no longer flags a mod's own files as untracked conflicts during updates.
