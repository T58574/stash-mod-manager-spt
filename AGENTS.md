# Repository Instructions

- Follow [CONTRIBUTING.md](CONTRIBUTING.md) for commits, versioning, and releases.
- Whenever bumping a version or creating a `vX.Y.Z` tag, you MUST:
  1. Keep `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, and `src/lib/components/Sidebar.svelte` in sync.
  2. Update `CHANGELOG.md` with concrete, user-facing `Added` / `Changed` / `Fixed` / `Removed` bullets.
  3. Create an annotated git tag and GitHub Release whose notes match the `CHANGELOG.md` section (never vague messages like "release" or "updates").
- Keep all code, comments, commits, and docs free of local paths, usernames, hostnames, and secrets.
- Always sanitize untrusted external HTML/Markdown and lock image/download proxies to explicit HTTPS allowlists.
- Run `npm run check && npm run build` and `cargo test --manifest-path src-tauri/Cargo.toml --lib` before tagging a release.
