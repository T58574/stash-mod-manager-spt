import type { InstalledMod } from "../api/backend";

export function buildAiPackPrompt(opts: {
  sptVersion: string | null;
  fikaOnly: boolean;
  wishes: string;
  installedMods: InstalledMod[];
  lang: "en" | "ru";
}): string {
  const sptVer = opts.sptVersion?.trim() || "5.0.x";
  const fikaStr = opts.fikaOnly ? "true" : "false";
  const wishes = opts.wishes.trim();
  const installedList = opts.installedMods
    .filter((m) => m.forgeId !== null)
    .slice(0, 40)
    .map((m) => `- ${m.name} (${m.itemKind} #${m.forgeId})`)
    .join("\n");

  const fikaFilter = opts.fikaOnly ? "&filter[fika_compatibility]=true" : "";

  if (opts.lang === "ru") {
    return [
      `Подбери сборку модов для Single Player Tushonka (SPT ${sptVer}) с сайта Forge (https://sp-mod.com) и верни результат в формате \`stash-mod-manager/pack@1\`.`,
      "",
      "Параметры:",
      `- Версия SPT: ${sptVer}`,
      `- Требуется совместимость с Fika: ${opts.fikaOnly ? "да" : "необязательно"}`,
      wishes ? `- Пожелания: ${wishes}` : "- Пожелания: сбалансированная стабильная сборка",
      installedList
        ? `\nУже установлены (не дублируй):\n${installedList}`
        : "\nУже установленных модов с Forge нет.",
      "",
      "Где искать и проверять (выбери удобный способ):",
      "A) Если умеешь делать HTTP GET (Forge API v0, без ключа, per_page <= 50):",
      `- Поиск модов под SPT ${sptVer}: https://sp-mod.com/api/v0/mods?query=<q>&filter[spt_version]=${sptVer}${fikaFilter}&per_page=10&sort=-downloads&include=versions`,
      `- Карточка мода: https://sp-mod.com/api/v0/mod/{id}?include=versions`,
      `- Поиск аддонов: https://sp-mod.com/api/v0/addons?query=<q>&per_page=10`,
      `- Зависимости: https://sp-mod.com/api/v0/mods/dependencies?mods=<id>:<ver>&spt_version=${sptVer}`,
      "B) Если используешь обычный веб-поиск/браузер (чат-версия):",
      `- Ищи страницы вида https://sp-mod.com/mod/{id}/{slug} — число \`{id}\` в URL и есть \`forgeId\`.`,
      `- Проверяй на странице мода, что есть версия под SPT ${sptVer}${opts.fikaOnly ? " и совместимость с Fika" : ""} и рабочая ссылка на скачивание.`,
      "",
      "Правила:",
      `1. Каждый \`forgeId\` должен быть реальным числом с sp-mod.com (из API \`id\` или URL \`/mod/{id}/...\`), с версией под SPT ${sptVer}${opts.fikaOnly ? " и fika_compatibility=compatible" : ""}.`,
      "2. Не выдумывай ID, версии или названия. Если у тебя нет доступа к интернету/поиску, честно скажи об этом вместо генерации JSON.",
      "3. Не указывай `versionId` или `version` — менеджер сам выберет свежую совместимую версию и подтянет зависимости.",
      "4. В поле `reason` кратко (до 120 символов) объясни, зачем этот мод в сборке.",
      "",
      "Верни ТОЛЬКО один валидный JSON-блок формата (ID в примере фиктивные):",
      "```json",
      JSON.stringify(
        {
          schema: "stash-mod-manager/pack@1",
          name: "Short pack name",
          sptVersion: sptVer,
          fika: opts.fikaOnly,
          mods: [
            { forgeId: 12345, reason: "Short reason why this mod fits" },
            { forgeId: 67890, itemKind: "addon", reason: "Optional addon" },
          ],
        },
        null,
        2
      ),
      "```",
    ].join("\n");
  }

  return [
    `Curate a mod pack for Single Player Tushonka (SPT ${sptVer}) from Forge (https://sp-mod.com) and output \`stash-mod-manager/pack@1\` JSON.`,
    "",
    "Target setup:",
    `- SPT version: ${sptVer}`,
    `- Fika compatibility required: ${fikaStr}`,
    wishes ? `- Preferences: ${wishes}` : "- Preferences: balanced, stable mod pack",
    installedList
      ? `\nAlready installed (skip duplicates):\n${installedList}`
      : "\nNo Forge mods currently installed.",
    "",
    "Where to search and verify (pick whichever works for your tools):",
    "A) If you can make HTTP GET requests (public Forge API v0, no key, per_page <= 50):",
    `- Search mods for SPT ${sptVer}: https://sp-mod.com/api/v0/mods?query=<q>&filter[spt_version]=${sptVer}${fikaFilter}&per_page=10&sort=-downloads&include=versions`,
    `- Verify mod: https://sp-mod.com/api/v0/mod/{id}?include=versions`,
    `- Search addons: https://sp-mod.com/api/v0/addons?query=<q>&per_page=10`,
    `- Dependencies: https://sp-mod.com/api/v0/mods/dependencies?mods=<id>:<ver>&spt_version=${sptVer}`,
    "B) If you only have web search/browsing:",
    `- Search for pages matching https://sp-mod.com/mod/{id}/{slug} — the number \`{id}\` in the URL is \`forgeId\`.`,
    `- Confirm on the mod page that a published version matches SPT ${sptVer}${opts.fikaOnly ? " and Fika compatibility" : ""} with a working download link.`,
    "",
    "Verification gate:",
    `1. Every \`forgeId\` must be a real numeric ID from sp-mod.com (API \`id\` or URL \`/mod/{id}/...\`) with a published version matching SPT ${sptVer}${opts.fikaOnly ? " and fika_compatibility=compatible" : ""}.`,
    "2. Never guess or invent IDs. If you cannot search or reach Forge, state that clearly instead of outputting fake JSON.",
    "3. Omit `versionId` and `version` — Stash Mod Manager resolves the newest compatible version and required dependencies itself.",
    "4. Keep each `reason` brief (under 120 chars).",
    "",
    "Output ONLY one valid JSON code block matching this schema (IDs below are placeholders):",
    "```json",
    JSON.stringify(
      {
        schema: "stash-mod-manager/pack@1",
        name: "Short pack name",
        sptVersion: sptVer,
        fika: opts.fikaOnly,
        mods: [
          { forgeId: 12345, reason: "Short reason why this mod fits" },
          { forgeId: 67890, itemKind: "addon", reason: "Optional addon" },
        ],
      },
      null,
      2
    ),
    "```",
  ].join("\n");
}
