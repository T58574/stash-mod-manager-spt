use std::time::Duration;

use reqwest::Client;
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::Url;

use crate::db::Database;
use crate::error::{AppError, AppResult};

const TRANSLATE_BASE_URL: &str = "https://translate.googleapis.com/translate_a/single";
const USER_AGENT: &str = "stash-mod-manager/0.5.0 (+https://github.com/T58574/stash-mod-manager-spt)";
const MAX_CHUNK_CHARS: usize = 2400;
const MAX_TEXTS_PER_CALL: usize = 120;
const SEPARATOR: &str = "\n\n<<<SPTMMSEP>>>\n\n";

#[derive(Clone)]
pub struct Translator {
    http: Client,
}

impl Translator {
    pub fn new() -> AppResult<Self> {
        let http = Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(15))
            .build()?;
        Ok(Self { http })
    }

    pub async fn translate_batch(
        &self,
        db: &Database,
        texts: &[String],
        target_lang: &str,
    ) -> AppResult<Vec<String>> {
        let target = match target_lang {
            "ru" => "ru",
            _ => return Ok(texts.to_vec()),
        };

        let mut results: Vec<String> = texts.to_vec();
        let mut uncached: Vec<(usize, String, String)> = Vec::new();

        for (idx, raw) in texts.iter().take(MAX_TEXTS_PER_CALL).enumerate() {
            let trimmed = raw.trim();
            if !needs_translation(trimmed, target) {
                continue;
            }
            let key = cache_key(target, trimmed);
            if let Ok(Some(cached)) = db.get_translation(&key) {
                results[idx] = preserve_edge_whitespace(raw, &cached);
            } else {
                uncached.push((idx, key, trimmed.to_string()));
            }
        }

        if uncached.is_empty() {
            return Ok(results);
        }

        // Pack short strings together to cut round-trips while keeping each chunk small.
        let mut chunks: Vec<Vec<(usize, String, String)>> = Vec::new();
        let mut current: Vec<(usize, String, String)> = Vec::new();
        let mut current_len: usize = 0;

        for item in uncached {
            let add_len = item.2.chars().count() + SEPARATOR.len();
            if !current.is_empty() && current_len + add_len > MAX_CHUNK_CHARS {
                chunks.push(current);
                current = Vec::new();
                current_len = 0;
            }
            current_len += add_len;
            current.push(item);
        }
        if !current.is_empty() {
            chunks.push(current);
        }

        for chunk in chunks {
            if chunk.len() == 1 {
                let (idx, key, text) = &chunk[0];
                if let Ok(translated) = self.translate_single(text, target).await {
                    if !translated.is_empty() {
                        let _ = db.set_translation(key, target, &translated);
                        results[*idx] = preserve_edge_whitespace(&texts[*idx], &translated);
                    }
                }
                continue;
            }

            let joined = chunk
                .iter()
                .map(|(_, _, t)| t.as_str())
                .collect::<Vec<_>>()
                .join(SEPARATOR);

            let batch_ok = match self.translate_single(&joined, target).await {
                Ok(joined_out) => {
                    let parts = split_translated_batch(&joined_out, chunk.len());
                    if let Some(parts) = parts {
                        for ((idx, key, _), translated) in chunk.iter().zip(parts.into_iter()) {
                            let clean = translated.trim();
                            if !clean.is_empty() {
                                let _ = db.set_translation(key, target, clean);
                                results[*idx] = preserve_edge_whitespace(&texts[*idx], clean);
                            }
                        }
                        true
                    } else {
                        false
                    }
                }
                Err(_) => false,
            };

            if !batch_ok {
                for (idx, key, text) in chunk {
                    if let Ok(translated) = self.translate_single(&text, target).await {
                        if !translated.is_empty() {
                            let _ = db.set_translation(&key, target, &translated);
                            results[idx] = preserve_edge_whitespace(&texts[idx], &translated);
                        }
                    }
                }
            }
        }

        Ok(results)
    }

    async fn translate_single(&self, text: &str, target_lang: &str) -> AppResult<String> {
        let mut url = Url::parse(TRANSLATE_BASE_URL)
            .map_err(|_| AppError::coded("TRANSLATE_ERROR", "Invalid translation endpoint."))?;
        url.query_pairs_mut()
            .append_pair("client", "gtx")
            .append_pair("sl", "auto")
            .append_pair("tl", target_lang)
            .append_pair("dt", "t")
            .append_pair("q", text);

        if url.scheme() != "https" || url.host_str() != Some("translate.googleapis.com") {
            return Err(AppError::coded(
                "UNSAFE_URL",
                "Translation endpoint must use HTTPS allowlist.",
            ));
        }

        let resp = self.http.get(url).send().await?;
        if !resp.status().is_success() {
            return Err(AppError::coded(
                "TRANSLATE_ERROR",
                format!("Translation API returned HTTP {}", resp.status()),
            ));
        }

        let json: Value = resp.json().await?;
        let Some(sentences) = json.get(0).and_then(|v| v.as_array()) else {
            return Err(AppError::coded(
                "TRANSLATE_ERROR",
                "Unexpected translation response format.",
            ));
        };

        let mut out = String::new();
        for seg in sentences {
            if let Some(piece) = seg.get(0).and_then(|v| v.as_str()) {
                out.push_str(piece);
            }
        }
        Ok(out.trim().to_string())
    }
}

fn cache_key(target_lang: &str, text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(target_lang.as_bytes());
    hasher.update([0u8]);
    hasher.update(text.as_bytes());
    hex::encode(hasher.finalize())
}

fn split_translated_batch(output: &str, expected: usize) -> Option<Vec<String>> {
    // Allow whitespace variance around the marker that machine translation may introduce.
    let marker = "<<<SPTMMSEP>>>";
    let parts: Vec<String> = output.split(marker).map(|s| s.trim().to_string()).collect();
    if parts.len() == expected {
        return Some(parts);
    }
    None
}

fn preserve_edge_whitespace(original: &str, translated: &str) -> String {
    let trimmed = original.trim();
    if trimmed.is_empty() {
        return original.to_string();
    }
    let Some(start) = original.find(trimmed) else {
        return translated.to_string();
    };
    let leading = &original[..start];
    let trailing = &original[start + trimmed.len()..];
    format!("{leading}{translated}{trailing}")
}

pub fn needs_translation(text: &str, target_lang: &str) -> bool {
    if text.len() < 2 {
        return false;
    }
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return false;
    }

    let mut latin = 0usize;
    let mut cyrillic = 0usize;
    for ch in text.chars() {
        if ch.is_ascii_alphabetic() {
            latin += 1;
        } else if ('\u{0400}'..='\u{04FF}').contains(&ch) {
            cyrillic += 1;
        }
    }

    let alpha_total = latin + cyrillic;
    if alpha_total == 0 {
        return false;
    }

    if target_lang == "ru" {
        // Skip strings that are already predominantly Cyrillic.
        if cyrillic > 0 && cyrillic * 10 >= alpha_total * 3 {
            return false;
        }
        // Skip tiny version/token strings like "v1", "OK", or single-word acronyms without spaces.
        if latin < 3 && !text.contains(' ') {
            return false;
        }
        return latin >= 2;
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_english_vs_russian_and_noise() {
        assert!(needs_translation("Adds realistic ballistics to SPT", "ru"));
        assert!(!needs_translation("Добавляет реалистичную баллистику в SPT", "ru"));
        assert!(!needs_translation("https://sp-mod.com/mod/123", "ru"));
        assert!(!needs_translation("v4.1.7", "ru"));
        assert!(!needs_translation("12345", "ru"));
        assert!(!needs_translation("OK", "ru"));
        assert!(!needs_translation("Adds realistic ballistics", "en"));
    }

    #[test]
    fn splits_batch_with_whitespace_variance() {
        let raw = "Привет <<<SPTMMSEP>>>\n\n Мир <<<SPTMMSEP>>> Тест";
        let parts = split_translated_batch(raw, 3).unwrap();
        assert_eq!(parts, vec!["Привет", "Мир", "Тест"]);
        assert!(split_translated_batch("Привет <<<SPTMMSEP>>> Мир", 3).is_none());
    }

    #[test]
    fn preserves_surrounding_whitespace() {
        assert_eq!(
            preserve_edge_whitespace("  Hello world \n", "Привет мир"),
            "  Привет мир \n"
        );
    }
}
