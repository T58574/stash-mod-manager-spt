//! Reads mod identifiers out of .NET DLLs without loading them.

use std::fs;
use std::path::Path;

const MAX_DLL_BYTES: u64 = 32 * 1024 * 1024;
const MAX_HINTS: usize = 20;

#[derive(Debug, Clone, Default)]
pub struct DllIds {
    /// `(guid, version)` pairs declared through `[BepInPlugin(guid, name, version)]`.
    pub declared: Vec<(String, String)>,
    /// GUID-like strings found in server DLLs. May include GUIDs of other mods.
    pub hints: Vec<String>,
}

impl DllIds {
    /// Whether these files identify themselves as the mod with this GUID.
    /// `None` means the files carry no usable identifier.
    pub fn is_mod(&self, guid: &str) -> Option<bool> {
        if !self.declared.is_empty() {
            return Some(self.declared.iter().any(|(g, _)| g.eq_ignore_ascii_case(guid)));
        }
        self.hints
            .iter()
            .any(|g| g.eq_ignore_ascii_case(guid))
            .then_some(true)
    }

    pub fn declared_version(&self, guid: &str) -> Option<&str> {
        self.declared
            .iter()
            .find(|(g, _)| g.eq_ignore_ascii_case(guid))
            .map(|(_, v)| v.as_str())
    }
}

/// Collects identifiers from every DLL in `rel_paths`, resolved against `base`.
pub fn read_dll_ids(base: &Path, rel_paths: &[String]) -> DllIds {
    let mut ids = DllIds::default();
    for rel in rel_paths {
        let lower = rel.replace('\\', "/").to_ascii_lowercase();
        if !lower.ends_with(".dll") {
            continue;
        }
        let path = base.join(rel);
        if fs::metadata(&path).map(|m| m.len() > MAX_DLL_BYTES).unwrap_or(true) {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        for found in declared_plugins(&bytes) {
            if !ids.declared.contains(&found) {
                ids.declared.push(found);
            }
        }
        if lower.starts_with("spt_runtime/user/mods/") {
            for hint in guid_strings(&bytes) {
                if !ids.hints.contains(&hint) {
                    ids.hints.push(hint);
                }
            }
        }
    }
    // Reverse-domain names ("com.author.mod") are the most likely GUIDs.
    ids.hints.sort_by_key(|h| h.matches('.').count() < 2);
    ids.hints.truncate(MAX_HINTS);
    ids
}

/// Finds attribute blobs: prolog `01 00`, then three length-prefixed strings (guid, name, version).
fn declared_plugins(bytes: &[u8]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for start in 0..bytes.len().saturating_sub(2) {
        if bytes[start] != 1 || bytes[start + 1] != 0 {
            continue;
        }
        let mut pos = start + 2;
        let Some(guid) = short_string(bytes, &mut pos) else {
            continue;
        };
        let Some(_name) = short_string(bytes, &mut pos) else {
            continue;
        };
        let Some(version) = short_string(bytes, &mut pos) else {
            continue;
        };
        let guid_ok = guid.len() >= 3
            && guid
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b' '));
        if guid_ok && looks_like_version(version) {
            out.push((guid.to_string(), version.to_string()));
        }
    }
    out
}

fn short_string<'a>(bytes: &'a [u8], pos: &mut usize) -> Option<&'a str> {
    let len = *bytes.get(*pos)? as usize;
    if len == 0 || len > 127 {
        return None;
    }
    let raw = bytes.get(*pos + 1..*pos + 1 + len)?;
    let text = std::str::from_utf8(raw).ok()?;
    if text.chars().any(char::is_control) {
        return None;
    }
    *pos += 1 + len;
    Some(text)
}

fn looks_like_version(text: &str) -> bool {
    let core = text.split(['-', '+']).next().unwrap_or("");
    let parts: Vec<&str> = core.split('.').collect();
    (2..=4).contains(&parts.len())
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Finds UTF-16 string literals shaped like a mod GUID.
fn guid_strings(bytes: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos + 1 < bytes.len() {
        let mut text = String::new();
        let mut end = pos;
        while end + 1 < bytes.len()
            && bytes[end + 1] == 0
            && (bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'.' | b'-' | b'_'))
        {
            text.push(bytes[end] as char);
            end += 2;
        }
        if text.is_empty() {
            pos += 1;
            continue;
        }
        if looks_like_guid(&text) {
            out.push(text);
        } else if text.len() > 1 && looks_like_guid(&text[1..]) {
            // The literal's length prefix can itself be a printable character.
            out.push(text[1..].to_string());
        }
        pos = end;
    }
    out
}

fn looks_like_guid(text: &str) -> bool {
    const FILE_ENDINGS: [&str; 9] = [
        "json", "jsonc", "dll", "bundle", "md", "txt", "png", "html", "log",
    ];
    let lower = text.to_ascii_lowercase();
    let parts: Vec<&str> = lower.split('.').collect();
    (2..=5).contains(&parts.len())
        && text.len() <= 80
        && parts.iter().all(|p| p.len() >= 2)
        && parts[0].bytes().all(|b| b.is_ascii_alphanumeric())
        && !FILE_ENDINGS.contains(&parts[parts.len() - 1])
        && !["system", "microsoft", "sptarkov"].contains(&parts[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blob(parts: &[&str]) -> Vec<u8> {
        let mut out = vec![0xff, 0x01, 0x00];
        for p in parts {
            out.push(p.len() as u8);
            out.extend(p.as_bytes());
        }
        out.extend([0, 0]);
        out
    }

    #[test]
    fn reads_plugin_attribute_and_server_guid() {
        assert_eq!(
            declared_plugins(&blob(&["com.author.mod", "My Mod", "1.2.0"])),
            vec![("com.author.mod".to_string(), "1.2.0".to_string())]
        );
        assert!(declared_plugins(&blob(&["com.author.mod", "My Mod", "text"])).is_empty());

        // 0x33 is the literal's length prefix and also the character '3'.
        let mut bytes = vec![0x00, 0x33];
        bytes.extend("com.author.server".encode_utf16().flat_map(u16::to_le_bytes));
        bytes.extend([1, 2]);
        bytes.extend("config.json".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(guid_strings(&bytes), vec!["com.author.server".to_string()]);
    }

    #[test]
    fn declared_plugins_decide_which_mod_files_belong_to() {
        let ids = DllIds {
            declared: vec![("com.a.one".into(), "1.0.0".into())],
            hints: vec!["com.a.two".into()],
        };
        assert_eq!(ids.is_mod("COM.A.ONE"), Some(true));
        assert_eq!(ids.is_mod("com.a.two"), Some(false));
        assert_eq!(DllIds::default().is_mod("com.a.one"), None);
    }
}
