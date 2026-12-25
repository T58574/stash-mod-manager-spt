<script lang="ts">
  import DOMPurify from "dompurify";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { isSafeHttpUrl, proxyForgeImg } from "../utils/format";

  type Segment =
    | { kind: "html"; html: string }
    | { kind: "tabset"; id: number; tabs: { title: string; html: string }[] };

  let {
    html,
    emptyText,
    resetKey = "",
    onImageClick,
  }: {
    html: string;
    emptyText: string;
    resetKey?: string | number;
    onImageClick: (src: string) => void;
  } = $props();

  let activeTabs = $state<Record<number, number>>({});
  let lastResetKey = $state<string | number>("");

  $effect(() => {
    // Reset selected tabset indices only when switching to a different mod/addon (not on translation updates).
    const key = resetKey === "" ? html : resetKey;
    if (key !== lastResetKey) {
      lastResetKey = key;
      activeTabs = {};
    }
  });

  function normalizeDocument(doc: Document) {
    // Drop empty spacer paragraphs and strip redundant consecutive <br> runs.
    for (const p of Array.from(doc.body.querySelectorAll("p"))) {
      const hasMedia = p.querySelector("img, table, pre, hr, details");
      const text = (p.textContent ?? "").replace(/\u00a0/g, " ").trim();
      if (!hasMedia && text.length === 0) {
        p.remove();
        continue;
      }
      // Collapse 3+ consecutive <br> tags into one.
      let brRun = 0;
      for (const child of Array.from(p.childNodes)) {
        if (child.nodeName === "BR") {
          brRun += 1;
          if (brRun > 1) child.remove();
        } else if (child.nodeType !== Node.TEXT_NODE || (child.textContent ?? "").trim().length > 0) {
          brRun = 0;
        }
      }
      // Promote short bold-only paragraphs to clean subheadings.
      if (
        p.children.length === 1 &&
        (p.firstElementChild?.tagName === "STRONG" || p.firstElementChild?.tagName === "B") &&
        (p.textContent ?? "").trim().length <= 60 &&
        (p.textContent ?? "").trim() === (p.firstElementChild.textContent ?? "").trim()
      ) {
        p.classList.add("doc-subhead");
        continue;
      }
      // Highlight short warning / requirement lines uniformly.
      const trimmed = text.toLowerCase();
      const isCallout =
        trimmed.startsWith("warning:") ||
        trimmed.startsWith("caution:") ||
        trimmed.startsWith("important:") ||
        trimmed.startsWith("note:") ||
        trimmed.startsWith("this mod requires") ||
        trimmed.startsWith("requires both client and server") ||
        trimmed.startsWith("attention:");
      if (isCallout && text.length <= 260) {
        p.classList.add("doc-callout");
      }
    }

    // Remove redundant consecutive <hr> separators.
    let prevHr = false;
    for (const node of Array.from(doc.body.childNodes)) {
      if (node instanceof HTMLElement && node.tagName === "HR") {
        if (prevHr) {
          node.remove();
        } else {
          prevHr = true;
        }
      } else if (node.nodeType !== Node.TEXT_NODE || (node.textContent ?? "").trim().length > 0) {
        prevHr = false;
      }
    }

    // Wrap wide tables in a horizontally scrollable container.
    for (const table of Array.from(doc.body.querySelectorAll("table"))) {
      if (table.parentElement?.classList.contains("doc-table-wrap")) continue;
      const wrap = doc.createElement("div");
      wrap.className = "doc-table-wrap";
      table.parentNode?.insertBefore(wrap, table);
      wrap.appendChild(table);
    }

    // Proxy Forge-hosted images through the allowlisted local image scheme.
    for (const img of Array.from(doc.querySelectorAll("img"))) {
      const orig = img.getAttribute("src");
      if (orig && isSafeHttpUrl(orig)) {
        const proxied = proxyForgeImg(orig);
        if (proxied !== orig) {
          img.setAttribute("data-orig-src", orig);
          img.setAttribute("src", proxied);
        }
      }
    }
  }

  function sanitizeFragment(fragment: string): string {
    const clean = DOMPurify.sanitize(fragment, {
      ALLOWED_URI_REGEXP: /^https?:\/\//i,
      ADD_ATTR: ["target", "rel", "loading", "referrerpolicy"],
      FORBID_TAGS: ["script", "iframe", "object", "embed", "style", "form", "font", "center"],
      FORBID_ATTR: ["style", "color", "bgcolor", "face", "size", "align"],
    });
    const doc = new DOMParser().parseFromString(clean, "text/html");
    normalizeDocument(doc);
    return doc.body.innerHTML;
  }

  const segments = $derived.by<Segment[]>(() => {
    if (!html || !html.trim()) return [];
    const doc = new DOMParser().parseFromString(html, "text/html");
    const out: Segment[] = [];
    let buffer: string[] = [];
    let tabsetId = 0;

    const flush = () => {
      const joined = buffer.join("").trim();
      if (joined) {
        const cleaned = sanitizeFragment(joined);
        if (cleaned.trim()) {
          out.push({ kind: "html", html: cleaned });
        }
      }
      buffer = [];
    };

    for (const node of Array.from(doc.body.childNodes)) {
      if (node instanceof HTMLElement && node.classList.contains("tabset")) {
        const panels = Array.from(node.querySelectorAll(":scope > .tab-panel"));
        const tabs = panels
          .map((panel, i) => {
            const titleEl = panel.querySelector(":scope > .tab-title");
            const contentEl = panel.querySelector(":scope > .tab-content");
            return {
              title: titleEl?.textContent?.trim() || `Tab ${i + 1}`,
              html: sanitizeFragment(contentEl?.innerHTML ?? panel.innerHTML),
            };
          })
          .filter((t) => t.html.trim().length > 0 || t.title.length > 0);

        if (tabs.length > 0) {
          flush();
          out.push({ kind: "tabset", id: tabsetId++, tabs });
          continue;
        }
      }
      buffer.push(node instanceof HTMLElement ? node.outerHTML : (node.textContent ?? ""));
    }
    flush();
    return out;
  });

  function handleClick(e: MouseEvent) {
    const target = e.target as HTMLElement | null;
    if (!target) return;
    if (target.tagName === "IMG") {
      const img = target as HTMLImageElement;
      const src = img.getAttribute("data-orig-src") ?? img.getAttribute("src");
      if (src && isSafeHttpUrl(src)) {
        e.preventDefault();
        onImageClick(src);
      }
      return;
    }
    const anchor = target.closest("a");
    if (anchor) {
      const href = anchor.getAttribute("href");
      e.preventDefault();
      if (href && isSafeHttpUrl(href)) {
        openUrl(href).catch(() => {});
      }
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="rich-doc" onclick={handleClick}>
  {#if segments.length === 0}
    <p class="empty">{emptyText}</p>
  {:else}
    {#each segments as seg, idx (idx)}
      {#if seg.kind === "html"}
        <div class="doc-card">{@html seg.html}</div>
      {:else}
        {@const active = activeTabs[seg.id] ?? 0}
        <div class="tabset-ui">
          <div class="tabset-bar" role="tablist">
            {#each seg.tabs as tab, tIdx (tIdx)}
              <button
                type="button"
                role="tab"
                aria-selected={active === tIdx}
                class="tabset-btn"
                class:active={active === tIdx}
                onclick={() => (activeTabs[seg.id] = tIdx)}
              >
                {tab.title}
              </button>
            {/each}
          </div>
          <div class="tabset-body" role="tabpanel">
            {@html seg.tabs[active]?.html ?? ""}
          </div>
        </div>
      {/if}
    {/each}
  {/if}
</div>

<style>
  .empty {
    color: var(--ink-muted);
    font-style: italic;
    margin: 0;
  }
</style>
