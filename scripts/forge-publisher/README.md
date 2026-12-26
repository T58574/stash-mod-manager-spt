# Forge Version Publisher

Standalone helper script for publishing a new **GitHub Release** of Stash Mod Manager to [The Forge](https://sp-mod.com/mod/3624/stash-mod-manager#versions).

## Why a browser script instead of REST API?
Forge's public API (`/api/v0/...`) is read-only. Creating a new mod version requires the authenticated Livewire web form (`/mod/3624/version/create`), including CSRF protection and form honeypot validation.

## Quick Start (Windows)
Double-click `scripts/publish-forge.cmd` (or run from PowerShell):

```powershell
# Interactive (fills everything, waits for Enter before clicking "Create Version")
.\scripts\publish-forge.cmd

# Wait for GitHub Actions CI assets right after pushing a tag, then auto-submit
.\scripts\publish-forge.cmd --wait --submit

# Preview filled form without submitting
.\scripts\publish-forge.cmd --dry-run

# Specific version or SPT range
.\scripts\publish-forge.cmd --version 0.6.0 --spt "~4.1.0 || ~5.0.0" --fika "Compatible"
```

## How It Works
1. Reads the target GitHub Release (`T58574/stash-mod-manager-spt`) for the `.zip` download URL, `-setup.exe` name, `SHA256SUMS.txt`, and changelog body.
2. Checks `GET https://sp-mod.com/api/v0/mod/3624/versions` and exits cleanly if that version is already published.
3. Launches your local **Microsoft Edge** (or Google Chrome / Chromium) using a persistent profile stored outside the repo (`%LOCALAPPDATA%\stash-forge-publisher\profile`).
   - On the first run, log in to Forge once in the opened browser window. Subsequent runs reuse that session.
4. Fills **Version Number**, **Description** (Markdown), **Download Link** (`.zip`), **SPT Version Constraint**, **VirusTotal URL** + **Label** (`.exe`), **Fika Compatibility**, and clicks **Now** for **Publish Date**.
5. Verifies the DOM values actually stuck before submitting.

## Privacy & Security
- Stores cookies only in your OS local app data folder (outside git).
- Never accepts or stores passwords/tokens.
- Uses `playwright-core` with your existing Edge/Chrome install (no bundled Chromium download).
