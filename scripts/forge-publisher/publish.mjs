#!/usr/bin/env node
/**
 * Standalone Forge Version Publisher for Stash Mod Manager.
 *
 * Forge's /api/v0 REST API is read-only (no write endpoints for versions), so
 * this script fetches the latest GitHub Release metadata (zip URL, exe name,
 * SHA-256, VirusTotal link, release notes), checks whether that version is
 * already published on Forge, and fills the authenticated Livewire form at
 * https://sp-mod.com/mod/<id>/version/create inside a persistent local browser
 * profile (using system Edge or Chrome — no bundled browser download needed).
 */

import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import readline from "node:readline/promises";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";

const DEFAULT_REPO = "T58574/stash-mod-manager-spt";
const DEFAULT_MOD_ID = "3624";
const DEFAULT_MOD_SLUG = "stash-mod-manager";
const DEFAULT_SPT_CONSTRAINT = "~4.1.0 || ~5.0.0";
const DEFAULT_FIKA = "Compatible";

function parseArgs(argv) {
  const opts = {
    repo: DEFAULT_REPO,
    modId: DEFAULT_MOD_ID,
    modSlug: DEFAULT_MOD_SLUG,
    sptConstraint: DEFAULT_SPT_CONSTRAINT,
    fika: DEFAULT_FIKA,
    version: null,
    browser: "auto",
    profile: defaultProfileDir(),
    submit: false,
    dryRun: false,
    waitForRelease: false,
    keepOpen: false,
  };

  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    const next = () => {
      const v = argv[++i];
      if (!v) throw new Error(`Missing value for flag ${a}`);
      return v;
    };
    if (a === "--version" || a === "-v") opts.version = next().replace(/^v/, "");
    else if (a === "--repo") opts.repo = next();
    else if (a === "--mod-id") opts.modId = next();
    else if (a === "--mod-slug") opts.modSlug = next();
    else if (a === "--spt") opts.sptConstraint = next();
    else if (a === "--fika") opts.fika = next();
    else if (a === "--browser") opts.browser = next();
    else if (a === "--profile") opts.profile = path.resolve(next());
    else if (a === "--submit") opts.submit = true;
    else if (a === "--dry-run") opts.dryRun = true;
    else if (a === "--wait") opts.waitForRelease = true;
    else if (a === "--keep-open") opts.keepOpen = true;
    else if (a === "--help" || a === "-h") {
      printHelp();
      process.exit(0);
    } else {
      throw new Error(`Unknown argument: ${a}. Use --help for usage.`);
    }
  }
  return opts;
}

function defaultProfileDir() {
  if (process.platform === "win32" && process.env.LOCALAPPDATA) {
    return path.join(process.env.LOCALAPPDATA, "stash-forge-publisher", "profile");
  }
  return path.join(os.homedir(), ".local", "share", "stash-forge-publisher", "profile");
}

function printHelp() {
  console.log(`Usage: node publish.mjs [options]

Options:
  --version <X.Y.Z>    Publish a specific GitHub release tag (default: latest)
  --spt <constraint>   SPT SemVer constraint (default: ${DEFAULT_SPT_CONSTRAINT})
  --fika <status>      Compatible | Incompatible | Compatibility Unknown (default: ${DEFAULT_FIKA})
  --submit             Submit automatically after verifying filled fields (no prompt)
  --dry-run            Fill form and verify values, then stop without submitting
  --wait               Wait up to 15 minutes for GitHub Release CI assets to appear
  --browser <name>     auto | msedge | chrome | chromium (default: auto)
  --profile <dir>      Persistent browser profile dir (default: OS app data)
  --repo <owner/name>  GitHub repository (default: ${DEFAULT_REPO})
  --mod-id <id>        Forge mod ID (default: ${DEFAULT_MOD_ID})
  --mod-slug <slug>    Forge mod slug (default: ${DEFAULT_MOD_SLUG})
  --keep-open          Keep browser open after finishing
`);
}

async function fetchJson(url, headers = {}, timeoutMs = 15_000) {
  const res = await fetch(url, {
    signal: AbortSignal.timeout(timeoutMs),
    headers: {
      "User-Agent": "stash-forge-publisher/1.0",
      Accept: "application/json",
      ...headers,
    },
  });
  if (!res.ok) {
    const err = new Error(`HTTP ${res.status} for ${url}`);
    err.status = res.status;
    throw err;
  }
  return res.json();
}

async function fetchText(url, timeoutMs = 15_000) {
  const res = await fetch(url, {
    signal: AbortSignal.timeout(timeoutMs),
    headers: { "User-Agent": "stash-forge-publisher/1.0" },
  });
  if (!res.ok) throw new Error(`HTTP ${res.status} for ${url}`);
  return res.text();
}

function parseSha256Sums(text, filename) {
  for (const line of text.split(/\r?\n/)) {
    const m = line.trim().match(/^([a-fA-F0-9]{64})\s+\*?(.+)$/);
    if (m && m[2].trim() === filename) {
      return m[1].toLowerCase();
    }
  }
  return null;
}

function parseAllSha256Sums(text) {
  const entries = [];
  for (const line of text.split(/\r?\n/)) {
    const m = line.trim().match(/^([a-fA-F0-9]{64})\s+\*?(.+)$/);
    if (m) {
      entries.push({ hash: m[1].toLowerCase(), name: m[2].trim() });
    }
  }
  return entries;
}

function readLocalChangelogSection(version) {
  try {
    const scriptDir = path.dirname(fileURLToPath(import.meta.url));
    const changelogPath = path.resolve(scriptDir, "..", "..", "CHANGELOG.md");
    const text = fs.readFileSync(changelogPath, "utf8");
    const escaped = version.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const re = new RegExp(`## \\[${escaped}\\][^\\n]*\\r?\\n([\\s\\S]*?)(?=\\r?\\n## \\[|$)`);
    const m = text.match(re);
    return m ? m[1].trim() : null;
  } catch {
    return null;
  }
}

async function resolveDirectFallback(opts) {
  if (!opts.version) return null;
  const version = opts.version.replace(/^v/, "").trim();
  const tag = `v${version}`;
  const baseDownload = `https://github.com/${opts.repo}/releases/download/${tag}`;
  const sumsText = await fetchText(`${baseDownload}/SHA256SUMS.txt`);
  const entries = parseAllSha256Sums(sumsText);
  const exeEntry = entries.find((e) => e.name.toLowerCase().endsWith("-setup.exe"));
  const zipEntry = entries.find((e) => e.name.toLowerCase().endsWith(".zip"));
  if (!exeEntry || !zipEntry) {
    throw new Error(`SHA256SUMS.txt for ${tag} is missing .exe or .zip entries.`);
  }
  const vtUrl = `https://www.virustotal.com/gui/file/${exeEntry.hash}`;
  const notes = readLocalChangelogSection(version) || `Release ${tag}`;
  const description = `${notes}\n\n### Verification\n- SHA-256 (\`${exeEntry.name}\`): \`${exeEntry.hash}\`\n- VirusTotal: [View report](${vtUrl})`;
  return {
    version,
    tag,
    releaseUrl: `https://github.com/${opts.repo}/releases/tag/${tag}`,
    zipUrl: `${baseDownload}/${zipEntry.name}`,
    zipName: zipEntry.name,
    exeName: exeEntry.name,
    exeSha256: exeEntry.hash,
    vtUrl,
    description,
  };
}

async function resolveReleaseData(opts) {
  const endpoint = opts.version
    ? `https://api.github.com/repos/${opts.repo}/releases/tags/v${opts.version}`
    : `https://api.github.com/repos/${opts.repo}/releases/latest`;
  const ghToken = process.env.GITHUB_TOKEN || process.env.GH_TOKEN;
  const ghHeaders = ghToken ? { Authorization: `Bearer ${ghToken}` } : {};

  const deadline = Date.now() + (opts.waitForRelease ? 15 * 60_000 : 0);
  let release = null;

  while (true) {
    try {
      const candidate = await fetchJson(endpoint, ghHeaders);
      const assets = candidate.assets ?? [];
      const hasZip = assets.some((a) => a.name.toLowerCase().endsWith(".zip"));
      const hasExe = assets.some((a) => a.name.toLowerCase().endsWith("-setup.exe"));
      const hasSums = assets.some((a) => a.name === "SHA256SUMS.txt");
      if (hasZip && hasExe && hasSums) {
        release = candidate;
        break;
      }
      if (Date.now() >= deadline) {
        throw new Error(
          `Release ${candidate.tag_name} is missing expected assets (need .zip, -setup.exe, SHA256SUMS.txt).`
        );
      }
      console.log(`Waiting for CI assets on ${candidate.tag_name}...`);
    } catch (err) {
      if (opts.version && (err.status === 403 || err.status === 429)) {
        console.warn(`GitHub API rate-limited (${err.message}); falling back to direct release assets + CHANGELOG.md...`);
        const direct = await resolveDirectFallback(opts);
        if (direct) return direct;
      }
      if (Date.now() >= deadline) throw err;
      console.log(`Waiting for GitHub release (${err.message})...`);
    }
    await sleep(20_000);
  }

  const version = String(release.tag_name).replace(/^v/, "").trim();
  const assets = release.assets ?? [];
  const zipAsset = assets.find((a) => a.name.toLowerCase().endsWith(".zip"));
  const exeAsset = assets.find((a) => a.name.toLowerCase().endsWith("-setup.exe"));
  const sumsAsset = assets.find((a) => a.name === "SHA256SUMS.txt");

  if (!zipAsset || !exeAsset || !sumsAsset) {
    throw new Error(`Could not find .zip / -setup.exe / SHA256SUMS.txt in ${release.tag_name}`);
  }

  const sumsText = await fetchText(sumsAsset.browser_download_url);
  const exeSha256 = parseSha256Sums(sumsText, exeAsset.name);
  if (!exeSha256) {
    throw new Error(`SHA256SUMS.txt does not contain a hash for ${exeAsset.name}`);
  }

  const rawBody = String(release.body ?? "").trim();
  // Drop a redundant top "## [X.Y.Z] - YYYY-MM-DD" heading since Forge displays the version title.
  const description = rawBody.replace(/^##\s*\[[^\]]+\][^\n]*\r?\n+/, "").trim() || `Release v${version}`;

  return {
    version,
    tag: release.tag_name,
    releaseUrl: release.html_url,
    zipUrl: zipAsset.browser_download_url,
    zipName: zipAsset.name,
    exeName: exeAsset.name,
    exeSha256,
    vtUrl: `https://www.virustotal.com/gui/file/${exeSha256}`,
    description,
  };
}

async function getPublishedForgeVersions(modId) {
  const data = await fetchJson(`https://sp-mod.com/api/v0/mod/${modId}/versions`);
  return (data.data ?? []).map((v) => String(v.version));
}

async function launchBrowser(opts) {
  fs.mkdirSync(opts.profile, { recursive: true });
  const candidates =
    opts.browser === "auto"
      ? process.platform === "win32"
        ? ["msedge", "chrome", "chromium"]
        : ["chrome", "chromium", "msedge"]
      : [opts.browser];

  let lastErr = null;
  for (const ch of candidates) {
    try {
      const launchOpts = {
        headless: false,
        viewport: { width: 1320, height: 900 },
      };
      if (ch !== "chromium") launchOpts.channel = ch;
      const ctx = await chromium.launchPersistentContext(opts.profile, launchOpts);
      console.log(`Launched browser: ${ch}`);
      return ctx;
    } catch (err) {
      lastErr = err;
    }
  }
  throw new Error(
    `Failed to launch any browser (${candidates.join(", ")}). ` +
      `Install Microsoft Edge or Google Chrome, or run "npx playwright-core install chromium". ` +
      `Last error: ${lastErr?.message ?? lastErr}`
  );
}

function isForgeAuthUrl(rawUrl) {
  try {
    const u = new URL(rawUrl);
    if (u.hostname !== "sp-mod.com") return true; // OAuth / external login provider (Discord, GitHub, etc.)
    const p = u.pathname.toLowerCase();
    return (
      p.startsWith("/login") ||
      p.startsWith("/register") ||
      p.startsWith("/forgot-password") ||
      p.startsWith("/reset-password") ||
      p.startsWith("/two-factor") ||
      p.startsWith("/email/verify") ||
      p.startsWith("/auth/") ||
      p.startsWith("/oauth") ||
      p.includes("/callback")
    );
  } catch {
    return true;
  }
}

async function isLoggedInOnPage(page) {
  const hasLoginBtn = await page
    .locator('nav a[href*="/login"], a[href="https://sp-mod.com/login"]')
    .count()
    .catch(() => 0);
  if (hasLoginBtn > 0) return false;

  const hasAuthMarkers = await page
    .locator(
      'input[name="version"], button[aria-label="Notifications"], a[href*="/version/create"], form[action*="/logout"]'
    )
    .count()
    .catch(() => 0);
  return hasAuthMarkers > 0;
}

async function ensureLoggedIn(page, createUrl) {
  await page.goto(createUrl, { waitUntil: "domcontentloaded" });
  await page.waitForTimeout(1500);

  if (!isForgeAuthUrl(page.url()) && (await isLoggedInOnPage(page))) {
    return;
  }

  console.log("\nNot logged in to Forge yet.");
  console.log("Please finish logging in inside the opened browser window (OAuth / 2FA supported).");
  console.log("Waiting up to 5 minutes...\n");

  const deadline = Date.now() + 5 * 60_000;
  let lastWaitLog = "";

  while (Date.now() < deadline) {
    if (page.isClosed()) {
      throw new Error("Browser window was closed before login completed.");
    }
    await sleep(1500);

    const curUrl = page.url();
    if (isForgeAuthUrl(curUrl)) {
      let host = curUrl;
      try {
        host = new URL(curUrl).hostname + new URL(curUrl).pathname;
      } catch {}
      if (host !== lastWaitLog) {
        lastWaitLog = host;
        console.log(`Waiting for login flow (${host})...`);
      }
      continue;
    }

    // Back on Forge (non-auth page): give redirects/Livewire a moment to settle.
    await page.waitForTimeout(1200);
    if (isForgeAuthUrl(page.url())) continue;

    // If Forge already redirected us to the create form after login, we're ready.
    const onCreateForm = (await page.locator('input[name="version"]').count().catch(() => 0)) > 0;
    if (onCreateForm) return;

    if (!(await isLoggedInOnPage(page))) {
      // Wait for user to click Log in and finish auth if they landed on the home page logged out.
      continue;
    }

    try {
      await page.goto(createUrl, { waitUntil: "domcontentloaded" });
      await page.waitForTimeout(1200);
      if ((await page.locator('input[name="version"]').count().catch(() => 0)) > 0) {
        return;
      }
    } catch (err) {
      const msg = String(err?.message ?? err);
      if (msg.includes("ERR_ABORTED") || msg.includes("interrupted by another navigation")) {
        // User or site triggered another redirect; keep waiting instead of crashing.
        continue;
      }
      throw err;
    }
  }
  throw new Error("Timed out waiting for Forge login.");
}

async function fillAndVerifyForm(page, rel, opts, primaryConstraint) {
  const versionInput = page.locator('input[name="version"]');
  await versionInput.waitFor({ state: "visible", timeout: 15_000 });

  // 1. Version number
  await versionInput.fill(rel.version);
  await versionInput.blur();

  // 2. Description (OverType Markdown editor synced with Alpine + Livewire)
  const descArea = page.locator('textarea[name="description"]');
  await descArea.waitFor({ state: "visible", timeout: 10_000 });
  await descArea.click();
  await descArea.fill(rel.description);
  await descArea.dispatchEvent("input");
  await descArea.dispatchEvent("change");
  await descArea.blur();

  // 3. Download link (.zip release asset)
  const linkInput = page.locator('input[name="link"]');
  await linkInput.fill(rel.zipUrl);
  await linkInput.blur();

  // 4. SPT version constraint (single build range; extra || ranges are added as separate builds)
  const sptInput = page.locator('input[name="sptVersionConstraint"]');
  await sptInput.fill(primaryConstraint);
  await sptInput.dispatchEvent("input");
  await page.waitForTimeout(700);
  await sptInput.blur();

  // 5. VirusTotal link + label
  const vtUrlInput = page.locator('input[name="virusTotalLinks.0.url"]');
  await vtUrlInput.fill(rel.vtUrl);
  await vtUrlInput.blur();

  const vtLabelInput = page.locator('input[name="virusTotalLinks.0.label"]');
  await vtLabelInput.fill(rel.exeName);
  await vtLabelInput.blur();

  // 6. Fika compatibility (Flux ui-select)
  const fikaBtn = page.locator('ui-select[wire\\:model="fikaCompatibilityStatus"] button').first();
  if ((await fikaBtn.count()) > 0) {
    await fikaBtn.click();
    await page.waitForTimeout(300);
    const opt = page
      .locator("ui-option, [role='option']")
      .filter({ hasText: new RegExp(`^\\s*${escapeRegex(opts.fika)}\\s*$`, "i") })
      .first();
    if ((await opt.count()) > 0) {
      await opt.click();
      await page.waitForTimeout(300);
    } else {
      console.warn(`Warning: could not find Fika option "${opts.fika}". Select it manually.`);
    }
  } else {
    console.warn("Warning: Fika compatibility dropdown not found; check it manually.");
  }

  // 7. Publish date -> Now
  const nowBtn = page.locator("main button", { hasText: /^\s*Now\s*$/ }).first();
  if ((await nowBtn.count()) > 0) {
    await nowBtn.click();
    await page.waitForTimeout(500);
  } else {
    console.warn('Warning: "Now" publish date button not found; set Publish Date manually.');
  }

  // Wait for Livewire blur/debounce syncs and honeypot elapsed-time check.
  await page.waitForTimeout(2500);

  // 8. Verify key values stuck in DOM.
  const actual = {
    version: await versionInput.inputValue(),
    descriptionLen: (await descArea.inputValue()).trim().length,
    link: await linkInput.inputValue(),
    spt: await sptInput.inputValue(),
    vtUrl: await vtUrlInput.inputValue(),
    vtLabel: await vtLabelInput.inputValue(),
    fikaText: (await fikaBtn.count()) > 0 ? (await fikaBtn.innerText()).trim() : "(missing)",
  };

  console.log("\n--- Filled Form Check ---");
  console.log(`Version:     ${actual.version}`);
  console.log(`Description: ${actual.descriptionLen} chars`);
  console.log(`Download:    ${actual.link}`);
  console.log(`SPT:         ${actual.spt}`);
  console.log(`VT URL:      ${actual.vtUrl}`);
  console.log(`VT Label:    ${actual.vtLabel}`);
  console.log(`Fika:        ${actual.fikaText}`);

  if (
    actual.version !== rel.version ||
    actual.descriptionLen === 0 ||
    actual.link !== rel.zipUrl ||
    actual.spt !== primaryConstraint ||
    actual.vtUrl !== rel.vtUrl
  ) {
    throw new Error("One or more form fields did not hold the expected value. Aborting submit.");
  }
}

async function addExtraBuild(page, rel, opts, constraint) {
  const versionsUrl = `https://sp-mod.com/mod/${opts.modId}/${opts.modSlug}#versions`;
  await page.goto(versionsUrl, { waitUntil: "domcontentloaded" });
  await page.waitForTimeout(2000);

  await page.locator("button", { hasText: /^\s*Add Build\s*$/ }).first().click();
  const modal = page.locator("dialog[open], [role='dialog']:visible").first();
  await modal.waitFor({ state: "visible", timeout: 10_000 });

  const linkInput = modal.locator('input[name="link"]');
  await linkInput.fill(rel.zipUrl);
  await linkInput.blur();

  const sptInput = modal.locator('input[name="sptVersionConstraint"]');
  await sptInput.fill(constraint);
  await sptInput.dispatchEvent("input");
  await page.waitForTimeout(800);
  await sptInput.blur();

  const vtUrl = modal.locator('input[name="virusTotalLinks.0.url"]');
  await vtUrl.fill(rel.vtUrl);
  await vtUrl.blur();

  const vtLabel = modal.locator('input[name="virusTotalLinks.0.label"]');
  await vtLabel.fill(rel.exeName);
  await vtLabel.blur();

  await page.waitForTimeout(1500);
  await modal.locator('button[type="submit"]').click();
  await page.waitForTimeout(4000);
  console.log(`Added extra build for SPT constraint "${constraint}".`);
}

async function askConfirm(question) {
  const rl = readline.createInterface({ input: process.stdin, output: process.stdout });
  try {
    const answer = await rl.question(question);
    return answer.trim().toLowerCase();
  } finally {
    rl.close();
  }
}

function escapeRegex(s) {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  console.log(`Checking GitHub Release for ${opts.repo}${opts.version ? ` (v${opts.version})` : " (latest)"}...`);
  const rel = await resolveReleaseData(opts);
  console.log(`Found release ${rel.tag}:`);
  console.log(`  ZIP: ${rel.zipUrl}`);
  console.log(`  VT:  ${rel.vtUrl}`);

  try {
    const existing = await getPublishedForgeVersions(opts.modId);
    if (existing.includes(rel.version)) {
      console.log(`\nVersion ${rel.version} is already published on Forge mod #${opts.modId}. Nothing to do.`);
      return;
    }
  } catch (err) {
    console.warn(
      `Warning: could not pre-check existing Forge versions (${err.message}); continuing in browser...`
    );
  }

  const sptConstraints = opts.sptConstraint
    .split("||")
    .map((s) => s.trim())
    .filter(Boolean);
  const primaryConstraint = sptConstraints[0] ?? opts.sptConstraint;
  const extraConstraints = sptConstraints.slice(1);

  const createUrl = `https://sp-mod.com/mod/${opts.modId}/version/create`;
  const ctx = await launchBrowser(opts);
  let keepOpen = opts.keepOpen;

  try {
    const page = ctx.pages()[0] ?? (await ctx.newPage());
    await ensureLoggedIn(page, createUrl);
    await fillAndVerifyForm(page, rel, opts, primaryConstraint);

    if (opts.dryRun) {
      console.log("\nDry run complete. Form is filled and left open for inspection.");
      keepOpen = true;
      await askConfirm("Press Enter to close the browser... ");
      return;
    }

    if (!opts.submit) {
      const ans = await askConfirm(
        `\nCheck the browser window. Press Enter to click "Create Version" for ${rel.version}, or type "n" to cancel: `
      );
      if (ans === "n" || ans === "no") {
        console.log("Cancelled. Nothing submitted.");
        keepOpen = false;
        return;
      }
    }

    const submitBtn = page.locator('main form button[type="submit"]', { hasText: /Create Version/i }).first();
    await submitBtn.click();
    console.log("Submitted. Waiting for Forge confirmation...");

    await page.waitForTimeout(4000);
    const bodyText = await page.locator("main").innerText().catch(() => "");
    const redirected = !page.url().includes("/version/create");

    if (!redirected) {
      // Surface validation errors if Forge stayed on the create page.
      console.warn("\nWarning: Forge remained on the create page. Check validation messages in the browser.");
      console.warn(bodyText.slice(0, 800));
      keepOpen = true;
      await askConfirm("Press Enter to close the browser after inspecting... ");
      process.exitCode = 1;
      return;
    }

    console.log(`\nSuccess! Redirected to: ${page.url()}`);

    for (const extra of extraConstraints) {
      await addExtraBuild(page, rel, opts, extra);
    }

    // Poll Forge read API briefly to confirm the version appears publicly.
    for (let i = 0; i < 3; i++) {
      const after = await getPublishedForgeVersions(opts.modId).catch(() => []);
      if (after.includes(rel.version)) {
        console.log(`Confirmed via Forge API: v${rel.version} is live on mod #${opts.modId}.`);
        break;
      }
      await sleep(3000);
    }
  } finally {
    if (!keepOpen) {
      await ctx.close().catch(() => {});
    }
  }
}

main().catch((err) => {
  console.error(`\nError: ${err.message}`);
  process.exitCode = 1;
});
