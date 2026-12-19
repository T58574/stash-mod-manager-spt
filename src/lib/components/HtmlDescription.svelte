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
    onImageClick,
  }: {
    html: string;
    emptyText: string;
    onImageClick: (src: string) => void;
  } = $props();

  let activeTabs = $state<Record<number, number>>({});

  function sanitizeFragment(fragment: string): string {
    const clean = DOMPurify.sanitize(fragment, {
      ALLOWED_URI_REGEXP: /^https?:\/\//i,
      ADD_ATTR: ["target", "rel", "loading", "referrerpolicy"],
      FORBID_TAGS: ["script", "iframe", "object", "embed", "style", "form"],
    });
    const doc = new DOMParser().parseFromString(clean, "text/html");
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
        out.push({ kind: "html", html: sanitizeFragment(joined) });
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
        <div>{@html seg.html}</div>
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
  }
</style>
