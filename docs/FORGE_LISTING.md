# Forge Listing Copy (sp-mod.com)

Listing fields and description for **Stash Mod Manager** on [The Forge](https://sp-mod.com/mod/3624/stash-mod-manager).

## Basic Fields
- Name: `Stash Mod Manager`
- Slug: `stash-mod-manager`
- Type: Mod (`Yes, continue as a mod`)
- Teaser:
  `Open-source desktop mod manager for SPT 4.x and 5.x. Built-in Forge catalog, per-file SHA-256 tracking, instant builds, .zip/.7z installs, and log viewer.`
- Source Code Link: `https://github.com/T58574/stash-mod-manager-spt`
- License: MIT
- Uses Forge API: Yes (`100` estimated requests per user in 24 hours)
- SPT Version: `~4.1.0 || ~5.0.0` (`SPT_Runtime` layout)
- Cover Image: `docs/assets/forge-cover.png` (1280x720)
- Download Link: `https://github.com/T58574/stash-mod-manager-spt/releases/latest` (each Forge version entry points to `Stash-Mod-Manager_<ver>_x64-setup.zip` from the matching GitHub Release)

## Description (Markdown)

```markdown
![Stash Mod Manager](https://raw.githubusercontent.com/T58574/stash-mod-manager-spt/main/docs/assets/forge-cover.png)

Desktop mod manager for **SPT 4.x and 5.x** (`SPT_Runtime` layout), built with Rust, Tauri v2, and Svelte 5.

Every installed file is indexed in a local SQLite database by SHA-256 hash. Toggling, updating, or removing a mod only touches files owned by that mod, so shared folders like `BepInEx/plugins/Realism/` stay intact and your edited configs survive updates.

![Discover catalog screenshot](https://raw.githubusercontent.com/T58574/stash-mod-manager-spt/main/docs/assets/discover-catalog.jpg)

## What it does

### Browse and install from Forge
Search mods and addons by SPT branch (`4.1.x`, `5.0.x`, exact version), category, and Fika compatibility. Mod pages render sanitized HTML descriptions with working tabs, image lightbox, Markdown changelogs, resolved dependency trees, and verified archive file previews. For dual-target releases (`~4.1.0 || ~5.0.0`), Stash picks the build matching your installed SPT version automatically.

### Track existing files and local archives
Drop `.zip` or `.7z` archives onto the window to inspect files, check conflicts, match the mod on Forge, and pull missing dependencies. Already have mods installed manually? **Scan folder** indexes untracked folders and DLLs across `BepInEx/patchers`, `BepInEx/plugins`, and `SPT_Runtime/user/mods` in place without moving them, and **Match on Forge** links them back for update checks.

### Builds, updates, and daily use
- **Instant toggles and builds**: disabling a mod moves its tracked files to `.modmanager/disabled/` on the same drive. Save named builds (Solo, Fika, testing) and switch between them in one click.
- **Updates with config protection**: checks `/api/v0/mods/updates` in a single batched call, flags incompatible server mods via strict SemVer ranges, and keeps user-modified configs.
- **AI pack and JSON mod lists**: export or import `stash-mod-manager/modlist@1` and `pack@1` JSON lists with live Forge validation, missing dependency resolution, and one-click install.
- **Logs and launch controls**: read `BepInEx/LogOutput.log`, `Launcher.log`, server logs, and client error logs with warning/error filtering. Launch `SPT.Server.exe` and `SPT.Launcher.exe` from the sidebar, with safety locks whenever the server or game is running.
- **English and Russian UI**: switch languages anytime, with optional cached EN-to-RU translation for Forge descriptions and changelogs.
- **Forge API friendly**: caches responses locally in SQLite (30m lists/updates, 2h mod details and dependencies, 24h file trees), batches pack lookups, paces requests under 70/min, stops on 429/403, and tracks your 24h uncached budget in Settings.

## Installation (Windows 10 / 11)
1. Download the `.zip` from Forge (or `Stash-Mod-Manager_<version>_x64-setup.exe` directly from [GitHub Releases](https://github.com/T58574/stash-mod-manager-spt/releases)) and run the installer.
2. Windows SmartScreen may warn on first launch because the binary is unsigned. Click **More info** -> **Run anyway**.
3. Every release includes `SHA256SUMS.txt` and a VirusTotal link. Built-in self-updates verify the installer SHA-256 before launching.

## Requirements and limits
- Windows 10/11 (WebView2 is preinstalled on Windows 11).
- SPT 4.x or 5.x (`SPT_Runtime` layout). Legacy SPT 3.x is not supported.
- Supports `.zip` and `.7z` archives (`.rar` is not supported).
- Blocks zip-slip paths, symlinks, and overwrites of SPT/BepInEx/Unity/IL2CPP core files.

## Privacy
No accounts, no cloud sync, no telemetry. All data and caches stay locally in `%APPDATA%`. Mod HTML is sanitized in Rust (`ammonia`) and the frontend (`DOMPurify`), and the built-in image proxy only allows `https://files.sp-mod.com/`.

## Links
- Source code and issue tracker: https://github.com/T58574/stash-mod-manager-spt
- Releases and checksums: https://github.com/T58574/stash-mod-manager-spt/releases
```
