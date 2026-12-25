import DOMPurify from "dompurify";
import { api } from "../api/backend";

const memCache = new Map<string, string>();
const SKIP_TAGS = new Set(["CODE", "PRE", "SCRIPT", "STYLE", "KBD", "SAMP"]);

function cacheKey(lang: string, text: string): string {
  return `${lang}\0${text.trim()}`;
}

export function getCachedTranslation(text: string | null | undefined, lang: string): string | null {
  if (!text || lang !== "ru") return null;
  const hit = memCache.get(cacheKey(lang, text));
  return hit ?? null;
}

export function shouldTranslateText(text: string | null | undefined, lang: string): boolean {
  if (!text || lang !== "ru") return false;
  const trimmed = text.trim();
  if (trimmed.length < 2) return false;
  const lower = trimmed.toLowerCase();
  if (lower.startsWith("http://") || lower.startsWith("https://")) return false;

  let latin = 0;
  let cyrillic = 0;
  for (let i = 0; i < trimmed.length; i++) {
    const code = trimmed.charCodeAt(i);
    if ((code >= 65 && code <= 90) || (code >= 97 && code <= 122)) {
      latin += 1;
    } else if (code >= 0x0400 && code <= 0x04ff) {
      cyrillic += 1;
    }
  }
  const total = latin + cyrillic;
  if (total === 0) return false;
  if (cyrillic > 0 && cyrillic * 10 >= total * 3) return false;
  if (latin < 3 && !trimmed.includes(" ")) return false;
  return latin >= 2;
}

export async function translateTexts(texts: string[], lang: string): Promise<string[]> {
  if (lang !== "ru" || texts.length === 0) return texts;

  const out = [...texts];
  const pendingIdx: number[] = [];
  const pendingTexts: string[] = [];

  for (let i = 0; i < texts.length; i++) {
    const raw = texts[i];
    if (!shouldTranslateText(raw, lang)) continue;
    const key = cacheKey(lang, raw);
    const cached = memCache.get(key);
    if (cached !== undefined) {
      out[i] = preserveWhitespace(raw, cached);
    } else {
      pendingIdx.push(i);
      pendingTexts.push(raw.trim());
    }
  }

  if (pendingTexts.length === 0) return out;

  // Backend caps per-call batch size; split cleanly if a mod description has many text nodes.
  const BATCH_SIZE = 150;
  for (let offset = 0; offset < pendingTexts.length; offset += BATCH_SIZE) {
    const slice = pendingTexts.slice(offset, offset + BATCH_SIZE);
    const idxSlice = pendingIdx.slice(offset, offset + BATCH_SIZE);
    try {
      const translated = await api.translateTexts(slice, lang);
      for (let j = 0; j < slice.length; j++) {
        const res = translated[j];
        if (typeof res === "string" && res.trim().length > 0) {
          const clean = res.trim();
          memCache.set(cacheKey(lang, slice[j]), clean);
          out[idxSlice[j]] = preserveWhitespace(texts[idxSlice[j]], clean);
        }
      }
    } catch {
      // Leave original text untouched when translation service is unreachable or throttled.
    }
  }

  return out;
}

export async function translateSingleText(text: string | null | undefined, lang: string): Promise<string> {
  if (!text || !shouldTranslateText(text, lang)) return text ?? "";
  const [res] = await translateTexts([text], lang);
  return res ?? text;
}

export async function translateHtmlPreservingMarkup(html: string, lang: string): Promise<string> {
  if (!html || !html.trim() || lang !== "ru") return html;

  const doc = new DOMParser().parseFromString(html, "text/html");
  const walker = doc.createTreeWalker(doc.body, NodeFilter.SHOW_TEXT);
  const nodes: Text[] = [];
  const rawTexts: string[] = [];

  let current = walker.nextNode();
  while (current) {
    const textNode = current as Text;
    const parent = textNode.parentElement;
    if (parent && !hasSkippedAncestor(parent)) {
      const val = textNode.nodeValue ?? "";
      if (shouldTranslateText(val, lang)) {
        nodes.push(textNode);
        rawTexts.push(val);
      }
    }
    current = walker.nextNode();
  }

  if (nodes.length === 0) return html;

  const translated = await translateTexts(rawTexts, lang);
  let changed = 0;
  for (let i = 0; i < nodes.length; i++) {
    if (translated[i] && translated[i] !== rawTexts[i]) {
      nodes[i].nodeValue = translated[i];
      changed += 1;
    }
  }
  if (changed === 0) return html;

  return DOMPurify.sanitize(doc.body.innerHTML, {
    ALLOWED_URI_REGEXP: /^https?:\/\//i,
    ADD_ATTR: ["target", "rel", "loading", "referrerpolicy", "data-orig-src", "class"],
    FORBID_TAGS: ["script", "iframe", "object", "embed", "style", "form", "font", "center"],
    FORBID_ATTR: ["style", "color", "bgcolor", "face", "size", "align"],
  });
}

function hasSkippedAncestor(el: HTMLElement): boolean {
  let node: HTMLElement | null = el;
  while (node) {
    if (SKIP_TAGS.has(node.tagName)) return true;
    node = node.parentElement;
  }
  return false;
}

function preserveWhitespace(original: string, translatedTrimmed: string): string {
  const trimmed = original.trim();
  if (!trimmed) return original;
  const start = original.indexOf(trimmed);
  if (start < 0) return translatedTrimmed;
  return `${original.slice(0, start)}${translatedTrimmed}${original.slice(start + trimmed.length)}`;
}
