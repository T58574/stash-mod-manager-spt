# Stash Mod Manager

Desktop mod manager for Single Player Tushonka (SPT 4.x and 5.x), built with Rust, Tauri v2, and Svelte 5 on top of the public [Forge API](https://sp-mod.com/developers).

Every installed file is indexed in a local SQLite database by SHA-256 hash. Toggling, updating, or removing a mod only touches files owned by that mod, keeping shared folders and edited configs intact.

## What it does

### Forge catalog and installs
Browse and search mods and addons by SPT branch (`4.1.x`, `5.0.x`, exact version), category, and Fika compatibility with infinite scroll (`25` / `50` per batch). Mod pages render sanitized HTML descriptions with working tabs, image lightbox, Markdown changelogs, resolved dependency trees, and verified file previews. Dual-target releases (`~4.1.0 || ~5.0.0`) automatically select the build matching your installed SPT version.

### Local archives and existing mods
Drop `.zip` or `.7z` archives onto the window to inspect files, check conflicts, match the mod on Forge, and pull missing dependencies. **Scan folder** indexes already-installed untracked folders and DLLs across `BepInEx/patchers`, `BepInEx/plugins`, and `SPT_Runtime/user/mods` in place without moving them, and **Match on Forge** links them back for update checks.

### Builds, updates, and tooling
- **Instant toggles and builds**: disabling a mod moves its tracked files to `.modmanager/disabled/` on the same volume, with dependency warnings and conflict checks. Save named builds (Solo, Fika, testing) and switch in one click.
- **Updates with config protection**: checks `/api/v0/mods/updates` in a single batched call, flags incompatible server mods via strict SemVer checks, preserves user-edited configs, and rolls back failed installs.
- **Shareable lists and AI packs**: export/import `stash-mod-manager/modlist@1` and `pack@1` JSON lists with live Forge validation, batched lookups, and automatic dependency resolution.
- **Logs and launch controls**: read tails of `BepInEx/LogOutput.log`, `Launcher.log`, server logs, and client error logs with warning/error filters and one-click copy. Launch `SPT.Server.exe` and `SPT.Launcher.exe` directly with process locks while SPT or the game is running.
- **Bilingual UI (EN / RU)**: switch interface languages at any time, with optional cached EN-to-RU translation for Forge descriptions and changelogs.
- **Forge API rate-limit safety**: caches responses in SQLite (30m lists/updates, 2h mod details and dependencies, 24h file trees), paces requests under 70/min, pauses on HTTP 429/403, and tracks the 24h uncached budget in Settings.
- **Verified self-updates**: checks GitHub Releases, verifies `SHA256SUMS.txt`, and launches the NSIS installer.

## AI agents (MCP)

`stash-mod-manager.exe --mcp` runs a [Model Context Protocol](https://modelcontextprotocol.io) server over stdio, without a window. It shares its library with the app and can run while the app is open. Choose the SPT folder in the app first.

Claude Code:

```bash
claude mcp add --scope user stash-mod-manager -- "<path to>\stash-mod-manager.exe" --mcp
```

Other clients:

```json
{
  "mcpServers": {
    "stash-mod-manager": {
      "command": "<path to>\\stash-mod-manager.exe",
      "args": ["--mcp"]
    }
  }
}
```

Agents can list, search, install, update, toggle, match and remove mods, switch builds, and read logs. The same checks apply as in the app: no file changes while the game, server or launcher is running, and no overwriting of conflicting files unless requested. Add `--read-only` to offer only the tools that change nothing.

## Installation (Windows)

Download `Stash-Mod-Manager_<version>_x64-setup.exe` and `SHA256SUMS.txt` from [GitHub Releases](https://github.com/T58574/stash-mod-manager-spt/releases) (or the `.zip` from [The Forge](https://sp-mod.com/mod/3624/stash-mod-manager)).

Each tagged release is built by GitHub Actions (`.github/workflows/release.yml`), publishes SHA-256 checksums, and attaches a VirusTotal report link. Because the binary is unsigned, Windows SmartScreen may warn on first run (**More info** -> **Run anyway**).

See [docs/FORGE_LISTING.md](docs/FORGE_LISTING.md) for the Forge listing copy.

## Requirements and limits

- Windows 10/11 (WebView2 runtime is preinstalled on Windows 11).
- SPT 4.x or 5.x (`SPT_Runtime` layout). Legacy SPT 3.x is not supported.
- Supports `.zip` and `.7z` archives (`.rar` is not supported).
- Blocks zip-slip paths, symlinks, and overwrites of SPT, BepInEx, and Unity/IL2CPP core files.
- Releases are tracked in [CHANGELOG.md](CHANGELOG.md). See [CONTRIBUTING.md](CONTRIBUTING.md) for release and tagging rules.

## Development

Prerequisites: Node.js 22+, Rust stable (MSVC toolchain on Windows), Visual Studio Build Tools with C++ desktop workload.

```bash
npm install
npm run check
npm run tauri dev
```

Build a release installer:

```bash
npm run tauri build
```

Run Rust unit tests:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --lib
```

## Privacy and security

All state, manifests, and caches stay locally in `%APPDATA%` with no accounts or telemetry. Mod HTML is sanitized in Rust (`ammonia`) and in the frontend (`DOMPurify`), external links only allow `http`/`https`, and the built-in image proxy is locked to `https://files.sp-mod.com/`.

## License

MIT
