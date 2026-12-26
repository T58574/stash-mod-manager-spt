# Stash Mod Manager

Fast, lightweight desktop mod manager for Single Player Tushonka (SPT 4.x / 5.x), powered by the public [Forge API](https://sp-mod.com/developers).

Built with Rust, Tauri v2, and Svelte 5 for low memory footprint, safe manifest-tracked installs, and a clean interface without clutter.

## Features

- **Welcome setup & bilingual UI**: English and Russian interface with instant switching, automatic SPT folder detection, and installation health checks on first launch.
- **Manifest-tracked installs**: Every installed file across `BepInEx/patchers`, `BepInEx/plugins`, and `SPT_Runtime/user/mods` is recorded in SQLite with its SHA-256 hash so shared folders are never corrupted when toggling or removing a mod.
- **Instant enable / disable**: Moves tracked files atomically inside `.modmanager/disabled/` on the same volume, with dependency warnings and conflict checks.
- **Forge catalog browser**: Search and filter by SPT version, category, and Fika compatibility. Full mod view renders sanitized HTML descriptions with interactive tabs, image lightbox, Markdown changelogs, resolved dependencies, and verified archive file trees.
- **Local `.zip` drag-and-drop**: Normalizes single-folder wrapper archives, rejects path traversal (`zip-slip`), symlinks, and legacy 3.x layouts, and matches archives against Forge to fetch metadata, updates, and dependencies.
- **Safe updates & rollback**: Checks `/api/v0/mods/updates`, preserves user-edited configs (detected via SHA-256 and config paths), checks for running `SPT.Server.exe` / `EscapeFromTarkov.exe` before mutating files, and rolls back failed transactions.
- **Profiles & shareable mod lists**: Save/apply named mod profiles (e.g. Solo vs Fika) and export/import `stash-mod-manager/modlist@1` JSON lists (also reads legacy `spt-mod-manager/modlist@1`) with automatic Forge installation.
- **Forge Addons & re-linking**: Browse and install Forge addons (`/api/v0/addons`) without ID collisions, and match already-installed local mods back to Forge using relevance search and archive path fallbacks.
- **Log & error viewer**: Inspect tails of `BepInEx/LogOutput.log`, `SPT_Runtime/user/logs/Launcher.log`, newest server log, and client error logs with warning/error filtering and one-click copy.
- **Built-in launch controls**: Start `SPT.Server.exe` and `SPT.Launcher.exe` directly with live process status.
- **Verified self-updates**: Checks GitHub Releases for newer versions, verifies `SHA256SUMS.txt`, and launches the NSIS installer.
- **Core protection & SemVer checks**: Blocks mods from overwriting SPT/client/BepInEx core files, checks SemVer compatibility ranges strictly (flagging incompatible server mods), and supports manual version overrides.
- **Infinite scroll catalog**: Seamless `IntersectionObserver` browsing with `25 / 50` batch size (Forge API max `per_page` is 50) and uncropped `object-fit: contain` cover framing.

## Installation (Windows)

Download `Stash-Mod-Manager_<version>_x64-setup.exe` and `SHA256SUMS.txt` from [GitHub Releases](https://github.com/T58574/stash-mod-manager-spt/releases).
Each tagged release is built automatically by GitHub Actions (`.github/workflows/release.yml`), publishes SHA-256 checksums, and attaches a VirusTotal report link. Because the binary is unsigned, Windows SmartScreen may show a warning on first run (**More info** -> **Run anyway**).

See [docs/FORGE_LISTING.md](docs/FORGE_LISTING.md) for the ready-to-publish Forge submission copy.

## Limitations

- Supports `.zip` and `.7z` archives (`.rar` is not supported).
- Releases are tracked in [CHANGELOG.md](CHANGELOG.md). See [CONTRIBUTING.md](CONTRIBUTING.md) for release and tagging rules.

## Requirements

- Windows 10/11 (WebView2 runtime is preinstalled on Windows 11)
- SPT 4.x or 5.x (`SPT_Runtime` layout)

## Development

Prerequisites: Node.js 22+, Rust stable (MSVC toolchain on Windows), Visual Studio Build Tools with C++ desktop workload.

```bash
npm install
npm run check
npm run tauri dev
```

To build a release installer / binary:

```bash
npm run tauri build
```

To run Rust backend unit tests:

```bash
cd src-tauri
cargo test
```

## Privacy & Security

- All state, manifests, and caches are stored locally. No accounts or telemetry.
- HTML mod descriptions are sanitized in Rust (`ammonia`) before rendering; Markdown changelogs are sanitized with `DOMPurify`. External links open in the system browser only for `http`/`https`.
- Respects Forge API guidelines with disk caching and a descriptive `User-Agent`.

## License

MIT
