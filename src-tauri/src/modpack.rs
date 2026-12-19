use std::collections::HashSet;

use serde::Deserialize;

use crate::error::{AppError, AppResult};
use crate::models::ModlistExport;

pub const PACK_SCHEMA_V1: &str = "stash-mod-manager/pack@1";
pub const MODLIST_SCHEMA_V1: &str = "stash-mod-manager/modlist@1";
pub const LEGACY_MODLIST_SCHEMA_V1: &str = "spt-mod-manager/modlist@1";

const MAX_PAYLOAD_BYTES: usize = 256 * 1024;
const MAX_PACK_ENTRIES: usize = 100;
const MAX_NAME_CHARS: usize = 80;
const MAX_REASON_CHARS: usize = 240;

#[derive(Debug, Clone)]
pub struct ParsedImportEntry {
    pub item_kind: String,
    pub forge_id: Option<i64>,
    pub guid: Option<String>,
    pub name: String,
    pub version: String,
    pub version_id: Option<i64>,
    pub enabled: bool,
    pub source: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedImportPayload {
    pub is_pack: bool,
    pub pack_name: Option<String>,
    pub spt_version: Option<String>,
    pub fika_requested: Option<bool>,
    pub entries: Vec<ParsedImportEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackHeader {
    schema: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPackEntry {
    forge_id: i64,
    #[serde(default)]
    item_kind: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPackPayload {
    schema: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    spt_version: Option<String>,
    #[serde(default)]
    fika: Option<bool>,
    mods: Vec<RawPackEntry>,
}

pub fn strip_markdown_fences(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("```") {
        // Drop optional language tag on the opening fence line (e.g. ```json).
        let after_lang = rest
            .find('\n')
            .map(|idx| &rest[idx + 1..])
            .unwrap_or(rest);
        if let Some(body) = after_lang.trim_end().strip_suffix("```") {
            return body.trim();
        }
    }
    trimmed
}

pub fn sanitize_text(input: &str, max_chars: usize) -> String {
    let cleaned: String = input
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(max_chars).collect()
}

fn normalize_item_kind(raw: Option<&str>) -> AppResult<String> {
    match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        None | Some("") | Some("mod") => Ok("mod".to_string()),
        Some("addon") => Ok("addon".to_string()),
        Some(other) => Err(AppError::coded(
            "INVALID_MODLIST",
            format!("Unsupported itemKind: {other}"),
        )),
    }
}

pub fn parse_import_payload(raw: &str) -> AppResult<ParsedImportPayload> {
    if raw.len() > MAX_PAYLOAD_BYTES {
        return Err(AppError::coded(
            "INVALID_MODLIST",
            "Mod list JSON exceeds the 256 KB safety limit.",
        ));
    }

    let cleaned = strip_markdown_fences(raw);
    if cleaned.is_empty() {
        return Err(AppError::coded("INVALID_MODLIST", "Mod list JSON is empty."));
    }

    let header: PackHeader = serde_json::from_str(cleaned)
        .map_err(|e| AppError::coded("INVALID_MODLIST", format!("Invalid JSON: {e}")))?;

    match header.schema.as_str() {
        PACK_SCHEMA_V1 => {
            let parsed: RawPackPayload = serde_json::from_str(cleaned)
                .map_err(|e| AppError::coded("INVALID_MODLIST", format!("Invalid pack@1 JSON: {e}")))?;
            if parsed.mods.len() > MAX_PACK_ENTRIES {
                return Err(AppError::coded(
                    "INVALID_MODLIST",
                    format!("Too many entries in pack (max {MAX_PACK_ENTRIES})."),
                ));
            }

            let mut seen = HashSet::new();
            let mut entries = Vec::with_capacity(parsed.mods.len());
            for item in parsed.mods {
                if item.forge_id <= 0 {
                    return Err(AppError::coded(
                        "INVALID_MODLIST",
                        format!("Invalid forgeId: {}", item.forge_id),
                    ));
                }
                let item_kind = normalize_item_kind(item.item_kind.as_deref())?;
                if !seen.insert((item_kind.clone(), item.forge_id)) {
                    continue;
                }
                let name = item
                    .name
                    .as_deref()
                    .map(|n| sanitize_text(n, MAX_NAME_CHARS))
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| format!("Forge #{0}", item.forge_id));
                let reason = item
                    .reason
                    .as_deref()
                    .map(|r| sanitize_text(r, MAX_REASON_CHARS))
                    .filter(|r| !r.is_empty());

                // Never trust version or versionId from pack@1; resolver fetches live Forge data.
                entries.push(ParsedImportEntry {
                    item_kind,
                    forge_id: Some(item.forge_id),
                    guid: None,
                    name,
                    version: String::new(),
                    version_id: None,
                    enabled: true,
                    source: "forge".to_string(),
                    reason,
                });
            }

            Ok(ParsedImportPayload {
                is_pack: true,
                pack_name: parsed
                    .name
                    .as_deref()
                    .map(|n| sanitize_text(n, MAX_NAME_CHARS))
                    .filter(|n| !n.is_empty()),
                spt_version: parsed
                    .spt_version
                    .as_deref()
                    .map(|v| sanitize_text(v, 32))
                    .filter(|v| !v.is_empty()),
                fika_requested: parsed.fika,
                entries,
            })
        }
        MODLIST_SCHEMA_V1 | LEGACY_MODLIST_SCHEMA_V1 => {
            let parsed: ModlistExport = serde_json::from_str(cleaned)
                .map_err(|e| AppError::coded("INVALID_MODLIST", format!("Invalid modlist JSON: {e}")))?;
            if parsed.mods.len() > MAX_PACK_ENTRIES {
                return Err(AppError::coded(
                    "INVALID_MODLIST",
                    format!("Too many entries in mod list (max {MAX_PACK_ENTRIES})."),
                ));
            }
            let mut seen = HashSet::new();
            let mut entries = Vec::with_capacity(parsed.mods.len());
            for item in parsed.mods {
                let item_kind = normalize_item_kind(Some(&item.item_kind))?;
                if let Some(fid) = item.forge_id {
                    if fid <= 0 {
                        return Err(AppError::coded(
                            "INVALID_MODLIST",
                            format!("Invalid forgeId: {fid}"),
                        ));
                    }
                    if !seen.insert((item_kind.clone(), fid)) {
                        continue;
                    }
                }
                entries.push(ParsedImportEntry {
                    item_kind,
                    forge_id: item.forge_id,
                    guid: item.guid,
                    name: sanitize_text(&item.name, MAX_NAME_CHARS),
                    version: sanitize_text(&item.version, 32),
                    version_id: item.version_id,
                    enabled: item.enabled,
                    source: sanitize_text(&item.source, 24),
                    reason: None,
                });
            }

            Ok(ParsedImportPayload {
                is_pack: false,
                pack_name: None,
                spt_version: parsed
                    .spt_version
                    .as_deref()
                    .map(|v| sanitize_text(v, 32))
                    .filter(|v| !v.is_empty()),
                fika_requested: None,
                entries,
            })
        }
        _ => Err(AppError::coded(
            "INVALID_MODLIST",
            "Unsupported mod list schema.",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fenced_pack_v1_and_deduplicates() {
        let raw = r#"
```json
{
  "schema": "stash-mod-manager/pack@1",
  "name": "Solo\nTactical",
  "sptVersion": "4.1.7",
  "fika": false,
  "mods": [
    { "forgeId": 100, "reason": "Core AI\toverhaul" },
    { "forgeId": 100, "reason": "duplicate" },
    { "forgeId": 200, "itemKind": "addon", "name": "Extra" }
  ]
}
```
"#;
        let parsed = parse_import_payload(raw).unwrap();
        assert!(parsed.is_pack);
        assert_eq!(parsed.pack_name.as_deref(), Some("Solo Tactical"));
        assert_eq!(parsed.spt_version.as_deref(), Some("4.1.7"));
        assert_eq!(parsed.fika_requested, Some(false));
        assert_eq!(parsed.entries.len(), 2);
        assert_eq!(parsed.entries[0].item_kind, "mod");
        assert_eq!(parsed.entries[0].forge_id, Some(100));
        assert_eq!(parsed.entries[0].reason.as_deref(), Some("Core AI overhaul"));
        assert_eq!(parsed.entries[0].version_id, None);
        assert_eq!(parsed.entries[1].item_kind, "addon");
        assert_eq!(parsed.entries[1].name, "Extra");
    }

    #[test]
    fn parses_legacy_and_current_modlist_v1() {
        let raw = r#"{
            "schema": "spt-mod-manager/modlist@1",
            "exportedAt": "2026-12-19T00:00:00Z",
            "sptVersion": "4.1.7",
            "mods": [
                {
                    "itemKind": "mod",
                    "forgeId": 3600,
                    "guid": "com.example.mod",
                    "name": "Test Mod",
                    "version": "1.0.0",
                    "versionId": 42,
                    "enabled": true,
                    "source": "forge"
                }
            ]
        }"#;
        let parsed = parse_import_payload(raw).unwrap();
        assert!(!parsed.is_pack);
        assert_eq!(parsed.entries.len(), 1);
        assert_eq!(parsed.entries[0].version_id, Some(42));
    }

    #[test]
    fn rejects_invalid_ids_kinds_and_oversized_payloads() {
        let bad_id = r#"{"schema":"stash-mod-manager/pack@1","mods":[{"forgeId":0}]}"#;
        assert_eq!(parse_import_payload(bad_id).unwrap_err().code(), "INVALID_MODLIST");

        let bad_kind = r#"{"schema":"stash-mod-manager/pack@1","mods":[{"forgeId":1,"itemKind":"exe"}]}"#;
        assert_eq!(parse_import_payload(bad_kind).unwrap_err().code(), "INVALID_MODLIST");

        let bad_schema = r#"{"schema":"other@9","mods":[]}"#;
        assert_eq!(parse_import_payload(bad_schema).unwrap_err().code(), "INVALID_MODLIST");

        let huge = "a".repeat(MAX_PAYLOAD_BYTES + 1);
        assert_eq!(parse_import_payload(&huge).unwrap_err().code(), "INVALID_MODLIST");
    }
}
