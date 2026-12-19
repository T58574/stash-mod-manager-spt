import { en, type Dict } from "./en";
import { ru } from "./ru";

export type Lang = "en" | "ru";

const DICTS: Record<Lang, Dict> = { en, ru };

export function getDict(lang: string): Dict {
  return lang === "ru" ? DICTS.ru : DICTS.en;
}

export function translateError(lang: string, err: unknown): string {
  const dict = getDict(lang);
  if (err && typeof err === "object" && "code" in err) {
    const code = String((err as { code?: unknown }).code ?? "");
    const message = String((err as { message?: unknown }).message ?? "");
    const known = (dict.errors as Record<string, string | undefined>)[code];
    if (known) return known;
    return message || code;
  }
  return String(err ?? "Unknown error");
}
