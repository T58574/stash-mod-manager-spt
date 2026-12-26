# Forge Listing Draft (sp-mod.com)

Use this copy when submitting **Stash Mod Manager** as a **Mod** on [The Forge](https://sp-mod.com).

## Basic Fields
- **Name**: `Stash Mod Manager`
- **Slug**: `stash-mod-manager`
- **Type**: Mod (`Yes, continue as a mod`)
- **Teaser** (short summary):
  `Lightweight open-source mod manager for SPT 4.x / 5.x with Forge catalog browsing, manifest-tracked installs, instant toggles, builds, logs, and auto-updates.`
- **Source Code Link**: `https://github.com/T58574/stash-mod-manager-spt`
- **License**: MIT
- **SPT Version**: `~4.1.0 || ~5.0.0` (4.x / 5.x `SPT_Runtime` layout)
- **Cover Image**: `docs/assets/forge-cover.png` (1280x720)
- **Download Link**: `https://github.com/T58574/stash-mod-manager-spt/releases/latest` (point each Forge version entry to `Stash-Mod-Manager_<ver>_x64-setup.exe` from the matching GitHub Release)

## Description (Markdown / HTML)

```markdown
![Stash Mod Manager](https://raw.githubusercontent.com/T58574/stash-mod-manager-spt/main/docs/assets/forge-cover.png)

A fast, clean desktop mod manager for **Single Player Tushonka (SPT 4.x / 5.x)** built with **Rust, Tauri v2, and Svelte 5**.

Everything is tracked per file with SHA-256 hashes in a local SQLite database so installing, toggling, updating, or removing a mod never damages shared folders like `BepInEx/plugins/Realism/`.

![Discover catalog screenshot](https://raw.githubusercontent.com/T58574/stash-mod-manager-spt/main/docs/assets/discover-catalog.jpg)

## Features
- **Forge Catalog Built In**: Search and filter mods and addons by SPT version, category, and Fika compatibility. Infinite scroll (`25` / `50` per batch), uncropped cover framing, full sanitized HTML descriptions with working tabs, image lightbox, Markdown changelogs, dependency trees, and verified archive file previews.
- **Safe Manifest-Tracked Installs**: Records every file across `BepInEx/patchers`, `BepInEx/plugins`, `BepInEx/config`, and `SPT_Runtime/user/mods`. Blocks path traversal (`zip-slip`), symlinks, legacy SPT 3.x layouts, and overwrites of core SPT/client/BepInEx binaries.
- **Instant Enable / Disable & Profiles**: Atomically moves tracked files into `.modmanager/disabled/` on the same volume, warns when disabling a required dependency, detects file conflicts, and switches named profiles (Solo, Fika, testing).
- **Local `.zip` Drag & Drop + Forge Re-linking**: Drop any `.zip` archive into the window to normalize wrapper folders, check conflicts, match against Forge by relevance and file tree, and pull missing dependencies. Already-installed local mods can be matched later with **Match on Forge**.
- **Safe Updates & User Config Preservation**: Checks `/api/v0/mods/updates`, flags incompatible enabled server mods via strict SemVer range matching, and preserves user-edited files and configs (detected by SHA-256).
- **Shareable Mod Lists**: Export/import `stash-mod-manager/modlist@1` JSON lists with one-click installation of missing Forge entries.
- **Log & Error Viewer**: Inspect tails of `BepInEx/LogOutput.log`, `Launcher.log`, the newest server log, and client error logs with warning/error filters and one-click copy.
- **Bilingual UI (EN / RU)**: Switch between English and Russian at any time, including the first-run setup wizard.
- **Built-in Launch Controls**: Start `SPT.Server.exe` and `SPT.Launcher.exe` directly with live process status and mutation locks while SPT or the game client is running.
- **Verified Self-Updates**: Checks GitHub Releases, shows release notes, and verifies `SHA256SUMS.txt` before running the NSIS installer.

## Installation
1. Download `Stash-Mod-Manager_<version>_x64-setup.exe` from GitHub Releases.
2. Run the installer (Windows 10/11; WebView2 is preinstalled on Windows 11).
3. Because this is unsigned open-source indie software, Windows SmartScreen may show *"Windows protected your PC"*. Click **More info** -> **Run anyway**.
4. Verify the installer hash against `SHA256SUMS.txt` and check the VirusTotal link attached to every GitHub Release.

## Current Limitations
- Supports `.zip` and `.7z` archives (`.rar` is not supported).
- Targets SPT 4.x and 5.x (`SPT_Runtime` layout); legacy SPT 3.x is not supported.
- Windows 10/11 only for now.

## Privacy & Security
- Zero accounts, zero cloud sync, zero telemetry. All state and caches live locally in `%APPDATA%`.
- Mod descriptions are sanitized both in Rust (`ammonia`) and in the frontend (`DOMPurify`).
- Built-in `forgeimg` image proxy is restricted strictly to `https://files.sp-mod.com/`.

## Links
- Source Code & Issues: https://github.com/T58574/stash-mod-manager-spt
- Releases & VirusTotal links: https://github.com/T58574/stash-mod-manager-spt/releases
```

## Recommended Screenshots to Attach (4 shots)
1. **Installed mods**: `SPT PLATES Overhaul` + `SPT Realism Common Lib` with layer badges, profile bar, and Export/Import buttons.
2. **Discover catalog**: Grid showing uncropped `16:10` covers, filters, and `25 / 50` batch switcher.
3. **Mod detail & Install modal**: Sanitized HTML tabs, gallery strip, and automatic dependency resolution preview.
4. **Logs viewer**: Log source selector with warning/error counts and filter toggle.
