# Contributing & Release Guidelines

## Commits
Use [Conventional Commits](https://www.conventionalcommits.org/):
- `feat(scope): summary` for new features
- `fix(scope): summary` for bug fixes
- `chore(scope): summary` for maintenance and bumps
- `docs(scope): summary` for documentation

Keep commits atomic and never commit machine-specific paths, personal usernames, tokens, or `.env` files.

## Versioning & Releases (required for every tag)
Every release tag (`vX.Y.Z`) must clearly state what was added, changed, and fixed in plain user-facing bullets:

1. Update version in `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, and `src/lib/components/Sidebar.svelte`.
2. Add a dated `## [X.Y.Z] - YYYY-MM-DD` section to `CHANGELOG.md` grouped under `Added`, `Changed`, `Fixed`, and `Removed` (only concrete user-visible changes, no vague "misc fixes").
3. Verify checks pass:
   - `npm run check && npm run build`
   - `cargo test --manifest-path src-tauri/Cargo.toml --lib`
4. Create an annotated git tag with a short summary header and bulleted notes matching `CHANGELOG.md`:
   ```bash
   git tag -a vX.Y.Z -m "vX.Y.Z" -m "- Added: ..." -m "- Fixed: ..."
   git push origin main --tags
   ```
5. GitHub Actions (`.github/workflows/release.yml`) automatically verifies version parity, runs tests, builds `Stash-Mod-Manager_<X.Y.Z>_x64-setup.exe`, generates `SHA256SUMS.txt`, submits the installer to VirusTotal (when `VIRUSTOTAL_API_KEY` repo secret is configured), and publishes the GitHub Release with verification stats.

> Tip: Add a free VirusTotal API key as the `VIRUSTOTAL_API_KEY` repository secret (Settings -> Secrets and variables -> Actions) to enable automatic malware scan summaries on every release tag.
