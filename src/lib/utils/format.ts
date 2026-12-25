export function formatBytes(bytes: number | null | undefined): string {
  if (!bytes || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let val = bytes;
  let idx = 0;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx++;
  }
  return idx === 0 ? `${Math.round(val)} B` : `${val.toFixed(val >= 100 ? 0 : 1)} ${units[idx]}`;
}

export function formatSpeed(bytesPerSec: number | null | undefined, lang: string): string {
  if (!bytesPerSec || bytesPerSec <= 0) return "—";
  const base = formatBytes(bytesPerSec);
  return lang === "ru" ? `${base}/с` : `${base}/s`;
}

export function formatEta(seconds: number | null | undefined, lang: string): string {
  if (seconds === null || seconds === undefined || !Number.isFinite(seconds) || seconds < 0) {
    return "—";
  }
  const s = Math.max(0, Math.round(seconds));
  if (s === 0) return lang === "ru" ? "готово" : "done";
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const rem = s % 60;
  if (lang === "ru") {
    if (h > 0) return `~${h} ч ${m} мин`;
    if (m > 0) return `~${m} мин ${rem} с`;
    return `~${rem} с`;
  }
  if (h > 0) return `~${h}h ${m}m`;
  if (m > 0) return `~${m}m ${rem}s`;
  return `~${rem}s`;
}

export function formatNumber(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}k`;
  return String(n);
}

export function formatDate(iso: string | null | undefined, lang: string): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso.slice(0, 10);
  return d.toLocaleDateString(lang === "ru" ? "ru-RU" : "en-US", {
    year: "numeric",
    month: "short",
    day: "numeric",
  });
}

export function minorBranch(version: string | null | undefined): string | null {
  if (!version) return null;
  const parts = version.trim().split(".");
  if (parts.length < 2) return null;
  return `${parts[0]}.${parts[1]}.x`;
}

export function isSafeHttpUrl(url: string): boolean {
  try {
    const u = new URL(url);
    return u.protocol === "https:" || u.protocol === "http:";
  } catch {
    return false;
  }
}

export function proxyForgeImg(url: string | null | undefined): string {
  if (!url) return "";
  try {
    const u = new URL(url);
    if (u.protocol === "https:" && u.hostname === "files.sp-mod.com") {
      return `http://forgeimg.localhost/?u=${encodeURIComponent(url)}`;
    }
  } catch {
    return "";
  }
  return url;
}

export function pluralFiles(count: number, lang: string): string {
  if (lang !== "ru") return count === 1 ? "1 file" : `${count} files`;
  const mod100 = Math.abs(count) % 100;
  const mod10 = Math.abs(count) % 10;
  if (mod100 >= 11 && mod100 <= 14) return `${count} файлов`;
  if (mod10 === 1) return `${count} файл`;
  if (mod10 >= 2 && mod10 <= 4) return `${count} файла`;
  return `${count} файлов`;
}

const RU_CATEGORY_LABELS: Record<string, string> = {
  audio: "Аудио",
  bots: "Боты",
  clothing: "Одежда",
  equipment: "Снаряжение",
  hideout: "Убежище",
  items: "Предметы",
  locales: "Локализация",
  locations: "Локации",
  models: "Модели",
  other: "Прочее",
  overhauls: "Переработки",
  quests: "Квесты",
  retextures: "Ретекстуры",
  scripting: "Скрипты",
  tools: "Инструменты",
  traders: "Торговцы",
  ui: "Интерфейс",
  weapons: "Оружие",
  ammo: "Патроны",
  ammunition: "Патроны",
  gameplay: "Геймплей",
  misc: "Разное",
  maps: "Карты",
  gear: "Экипировка",
};

export function categoryLabel(
  cat: { slug?: string | null; title: string },
  lang: string
): string {
  if (lang !== "ru") return cat.title;
  const slugKey = cat.slug?.trim().toLowerCase() ?? "";
  if (slugKey && RU_CATEGORY_LABELS[slugKey]) {
    return RU_CATEGORY_LABELS[slugKey];
  }
  const titleKey = cat.title.trim().toLowerCase();
  return RU_CATEGORY_LABELS[titleKey] ?? cat.title;
}
