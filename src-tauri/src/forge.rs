use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use ammonia::Builder as AmmoniaBuilder;
use reqwest::Client;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use url::Url;

use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::models::{
    ForgeAddonDetail, ForgeAddonSearchResponse, ForgeAddonSummary, ForgeAddonVersion,
    ForgeCategory, ForgeDependencyItem, ForgeDependencyVersion, ForgeFileTree, ForgeLicense,
    ForgeModBuild, ForgeModDetail, ForgeModSummary, ForgeModVersion, ForgeSearchParams,
    ForgeSearchResponse, ForgeSourceLink, ForgeSptVersion, UpdateCheckEntry, UpdatesResponse,
};

const BASE_URL: &str = "https://sp-mod.com/api/v0";
const USER_AGENT: &str = "stash-mod-manager/0.6.0 (+https://github.com/T58574/stash-mod-manager-spt)";
const FORGE_REFERER: &str = "https://sp-mod.com/";
const MAX_IMAGE_BYTES: usize = 15 * 1024 * 1024;

const TTL_STATIC_SECS: u64 = 6 * 3600;
const TTL_LIST_SECS: u64 = 5 * 60;
const TTL_DETAIL_SECS: u64 = 15 * 60;

#[derive(Clone)]
pub struct ForgeClient {
    http: Client,
    download_http: Client,
}

impl ForgeClient {
    pub fn new() -> AppResult<Self> {
        let http = Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()?;
        // Dedicated client without a total request timeout so multi-GB downloads never abort mid-transfer.
        let download_http = Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(60))
            .build()?;
        Ok(Self { http, download_http })
    }

    async fn get_json_cached(
        &self,
        db: &Database,
        cache_key: &str,
        url: &str,
        ttl_secs: u64,
        force_refresh: bool,
    ) -> AppResult<(Value, bool)> {
        if !force_refresh {
            if let Some((payload, fresh)) = db.get_cache(cache_key, ttl_secs)? {
                if fresh {
                    if let Ok(json) = serde_json::from_str::<Value>(&payload) {
                        return Ok((json, false));
                    }
                }
            }
        }

        match self.http.get(url).send().await {
            Ok(resp) => {
                let status = resp.status();
                if status.as_u16() == 429 {
                    if let Some((payload, _)) = db.get_cache(cache_key, u64::MAX)? {
                        if let Ok(json) = serde_json::from_str::<Value>(&payload) {
                            return Ok((json, true));
                        }
                    }
                    return Err(AppError::coded(
                        "RATE_LIMITED",
                        "Forge API rate limit reached. Try again shortly.",
                    ));
                }
                let text = resp.text().await?;
                if !status.is_success() {
                    return Err(AppError::coded(
                        "FORGE_HTTP_ERROR",
                        format!("Forge API returned HTTP {status}"),
                    ));
                }
                let json: Value = serde_json::from_str(&text)?;
                if json.get("success").and_then(|v| v.as_bool()) == Some(false) {
                    let msg = json
                        .get("message")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Forge API rejected the request.");
                    return Err(AppError::coded("FORGE_API_ERROR", msg));
                }
                let _ = db.set_cache(cache_key, &text);
                Ok((json, false))
            }
            Err(err) => {
                // Fall back to stale cache when offline.
                if let Some((payload, _)) = db.get_cache(cache_key, u64::MAX)? {
                    if let Ok(json) = serde_json::from_str::<Value>(&payload) {
                        return Ok((json, true));
                    }
                }
                Err(AppError::coded(
                    "NETWORK_OFFLINE",
                    format!("Could not reach Forge API: {err}"),
                ))
            }
        }
    }

    pub async fn get_spt_versions(&self, db: &Database) -> AppResult<Vec<ForgeSptVersion>> {
        let url = format!("{BASE_URL}/spt/versions?per_page=30&sort=-version");
        let (json, _) = self
            .get_json_cached(db, "spt_versions", &url, TTL_STATIC_SECS, false)
            .await?;
        let mut out = Vec::new();
        if let Some(arr) = json.get("data").and_then(|v| v.as_array()) {
            for v in arr {
                let Some(id) = v.get("id").and_then(|x| x.as_i64()) else {
                    continue;
                };
                let Some(version) = v.get("version").and_then(|x| x.as_str()) else {
                    continue;
                };
                out.push(ForgeSptVersion {
                    id,
                    version: version.to_string(),
                    mod_count: v.get("mod_count").and_then(|x| x.as_i64()).unwrap_or(0),
                    color_class: v
                        .get("color_class")
                        .and_then(|x| x.as_str())
                        .map(ToOwned::to_owned),
                });
            }
        }
        Ok(out)
    }

    pub async fn get_categories(&self, db: &Database) -> AppResult<Vec<ForgeCategory>> {
        let url = format!("{BASE_URL}/mod-categories?per_page=50&sort=title");
        let (json, _) = self
            .get_json_cached(db, "mod_categories", &url, TTL_STATIC_SECS, false)
            .await?;
        let mut out = Vec::new();
        if let Some(arr) = json.get("data").and_then(|v| v.as_array()) {
            for c in arr {
                if let Some(cat) = parse_category(c) {
                    out.push(cat);
                }
            }
        }
        Ok(out)
    }

    pub async fn search_mods(
        &self,
        db: &Database,
        params: &ForgeSearchParams,
    ) -> AppResult<ForgeSearchResponse> {
        let page = params.page.unwrap_or(1).max(1);
        let per_page = params.per_page.unwrap_or(24).clamp(1, 50);
        let sort = params.sort.as_deref().unwrap_or("-downloads");

        let mut qs = vec![
            ("include", "versions,category".to_string()),
            ("page", page.to_string()),
            ("per_page", per_page.to_string()),
            ("sort", sort.to_string()),
        ];

        if let Some(q) = params.query.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            qs.push(("query", q.to_string()));
        }
        let spt_filter = params
            .spt_version
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "all");
        if let Some(v) = spt_filter {
            qs.push(("filter[spt_version]", v.to_string()));
        }
        if let Some(cid) = params.category_id {
            if cid > 0 {
                qs.push(("filter[category_id]", cid.to_string()));
            }
        }
        if params.fika_only == Some(true) {
            qs.push(("filter[fika_compatibility]", "true".to_string()));
        }

        let url = build_url(&format!("{BASE_URL}/mods"), &qs);
        let cache_key = format!("mods:{url}");
        let (json, from_cache) = self
            .get_json_cached(db, &cache_key, &url, TTL_LIST_SECS, false)
            .await?;

        let items: Vec<ForgeModSummary> = json
            .get("data")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| parse_mod_summary_for_filter(item, spt_filter))
                    .collect()
            })
            .unwrap_or_default();

        let meta = json.get("meta");
        let current_page = meta
            .and_then(|m| m.get("current_page"))
            .and_then(|v| v.as_u64())
            .unwrap_or(page as u64) as u32;
        let last_page = meta
            .and_then(|m| m.get("last_page"))
            .and_then(|v| v.as_u64())
            .unwrap_or(1) as u32;
        let total = meta
            .and_then(|m| m.get("total"))
            .and_then(|v| v.as_u64())
            .unwrap_or(items.len() as u64);

        Ok(ForgeSearchResponse {
            items,
            current_page,
            last_page,
            total,
            per_page,
            from_cache,
        })
    }

    pub async fn get_mod_detail(
        &self,
        db: &Database,
        mod_id: i64,
        force_refresh: bool,
    ) -> AppResult<ForgeModDetail> {
        let url = format!("{BASE_URL}/mod/{mod_id}?include=versions,license,category,source_code_links");
        let cache_key = format!("mod_detail:{mod_id}");
        let (json, from_cache) = self
            .get_json_cached(db, &cache_key, &url, TTL_DETAIL_SECS, force_refresh)
            .await?;
        let data = json
            .get("data")
            .ok_or_else(|| AppError::coded("FORGE_API_ERROR", "Missing mod data payload."))?;
        let summary = parse_mod_summary(data)
            .ok_or_else(|| AppError::coded("FORGE_API_ERROR", "Invalid mod summary payload."))?;
        let raw_html = data
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let (description_html, image_urls) = sanitize_mod_html(raw_html);
        let versions = parse_versions(data.get("versions"));

        let license = data.get("license").and_then(|l| {
            let name = l.get("name").and_then(|v| v.as_str())?;
            Some(ForgeLicense {
                name: name.to_string(),
                link: l.get("link").and_then(|v| v.as_str()).map(ToOwned::to_owned),
            })
        });

        let source_code_links = data
            .get("source_code_links")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|s| {
                        let url = s.get("url").and_then(|v| v.as_str())?;
                        if !is_safe_http_url(url) {
                            return None;
                        }
                        let label = s
                            .get("label")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        Some(ForgeSourceLink {
                            url: url.to_string(),
                            label,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        Ok(ForgeModDetail {
            summary,
            description_html,
            image_urls,
            license,
            source_code_links,
            versions,
            from_cache,
        })
    }

    pub async fn get_file_tree(
        &self,
        db: &Database,
        mod_id: i64,
        version_id: i64,
    ) -> AppResult<Option<ForgeFileTree>> {
        let url = format!("{BASE_URL}/mod/{mod_id}/versions/{version_id}/file-tree");
        let cache_key = format!("file_tree:{mod_id}:{version_id}");
        let res = self
            .get_json_cached(db, &cache_key, &url, TTL_STATIC_SECS, false)
            .await;
        let Ok((json, _)) = res else {
            return Ok(None);
        };
        let Some(data) = json.get("data") else {
            return Ok(None);
        };
        let files = data
            .get("files")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|s| s.as_str().map(ToOwned::to_owned))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        Ok(Some(ForgeFileTree {
            verified_at: data
                .get("verified_at")
                .and_then(|v| v.as_str())
                .map(ToOwned::to_owned),
            file_count: data
                .get("file_count")
                .and_then(|v| v.as_u64())
                .unwrap_or(files.len() as u64) as usize,
            truncated: data
                .get("truncated")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            files,
        }))
    }

    pub async fn resolve_dependencies(
        &self,
        db: &Database,
        mod_identifier: &str,
        version: &str,
        spt_version: &str,
    ) -> AppResult<Vec<ForgeDependencyItem>> {
        if spt_version.trim().is_empty() {
            return Ok(Vec::new());
        }
        let pair = format!("{mod_identifier}:{version}");
        let url = build_url(
            &format!("{BASE_URL}/mods/dependencies"),
            &[
                ("mods", pair.clone()),
                ("spt_version", spt_version.to_string()),
            ],
        );
        let cache_key = format!("deps:{pair}:{spt_version}");
        let (json, _) = self
            .get_json_cached(db, &cache_key, &url, TTL_DETAIL_SECS, false)
            .await?;

        let (installed_ids, installed_guids) = db.installed_forge_ids_and_guids()?;
        let data = json.get("data").and_then(|v| v.as_object());
        let list = data
            .and_then(|m| m.get(&pair).or_else(|| m.values().next()))
            .and_then(|v| v.as_array());

        let items = list
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| parse_dep_item(v, &installed_ids, &installed_guids))
                    .collect()
            })
            .unwrap_or_default();
        Ok(items)
    }

    pub async fn check_updates(
        &self,
        db: &Database,
        spt_version: &str,
        force_refresh: bool,
    ) -> AppResult<UpdatesResponse> {
        let installed = db.list_mods()?;
        let mut pairs = Vec::new();
        let mut by_forge_id: HashMap<i64, (String, String, Option<String>)> = HashMap::new();
        let mut unmatched_local = Vec::new();

        for m in &installed {
            if m.item_kind == "mod" {
                if let Some(fid) = m.forge_id {
                    pairs.push(format!("{fid}:{}", m.version));
                    by_forge_id.insert(fid, (m.id.clone(), m.name.clone(), m.thumbnail_url.clone()));
                } else {
                    unmatched_local.push(m.name.clone());
                }
            }
        }

        if pairs.is_empty() {
            return Ok(UpdatesResponse {
                spt_version: spt_version.to_string(),
                updates: Vec::new(),
                blocked: Vec::new(),
                up_to_date: Vec::new(),
                incompatible: Vec::new(),
                unmatched_local,
                from_cache: false,
            });
        }

        let mods_param = pairs.join(",");
        let url = build_url(
            &format!("{BASE_URL}/mods/updates"),
            &[
                ("mods", mods_param.clone()),
                ("spt_version", spt_version.to_string()),
            ],
        );
        let cache_key = format!("updates:{spt_version}:{mods_param}");
        let (json, from_cache) = self
            .get_json_cached(db, &cache_key, &url, TTL_LIST_SECS, force_refresh)
            .await?;

        let data = json.get("data").unwrap_or(&Value::Null);
        let updates = parse_update_bucket(data.get("updates"), &by_forge_id, true);
        let blocked = parse_update_bucket(data.get("blocked_updates"), &by_forge_id, true);
        let up_to_date = parse_update_bucket(data.get("up_to_date"), &by_forge_id, false);
        let incompatible =
            parse_update_bucket(data.get("incompatible_with_spt"), &by_forge_id, false);

        Ok(UpdatesResponse {
            spt_version: spt_version.to_string(),
            updates,
            blocked,
            up_to_date,
            incompatible,
            unmatched_local,
            from_cache,
        })
    }

    pub async fn match_local_archive(
        &self,
        db: &Database,
        file_name: &str,
        file_paths: &[String],
        spt_version: Option<&str>,
    ) -> AppResult<(Option<ForgeModSummary>, Option<ForgeModVersion>, String)> {
        let local_set: HashSet<String> = file_paths
            .iter()
            .map(|p| p.replace('\\', "/").to_ascii_lowercase())
            .collect();

        let queries = build_match_queries(file_name, file_paths);
        if queries.is_empty() {
            return Ok((None, None, "none".to_string()));
        }

        let mut seen_ids: HashSet<i64> = HashSet::new();
        let mut best: Option<(ForgeModSummary, ForgeModVersion, f64)> = None;
        let fname_lower = file_name.to_ascii_lowercase();

        for query in queries {
            // Keep Forge's default relevance order (never sort=-downloads, which buries newer mods).
            let url = build_url(
                &format!("{BASE_URL}/mods"),
                &[
                    ("include", "versions,category".to_string()),
                    ("query", query),
                    ("page", "1".to_string()),
                    ("per_page", "8".to_string()),
                ],
            );
            let cache_key = format!("match:{url}");
            let Ok((json, _)) = self
                .get_json_cached(db, &cache_key, &url, TTL_LIST_SECS, false)
                .await
            else {
                continue;
            };
            let candidates: Vec<ForgeModSummary> = json
                .get("data")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(parse_mod_summary).collect())
                .unwrap_or_default();

            for cand in candidates.into_iter().take(8) {
                if !seen_ids.insert(cand.id) {
                    continue;
                }
                let Ok(detail) = self.get_mod_detail(db, cand.id, false).await else {
                    continue;
                };
                let mut versions_to_check = Vec::new();
                for v in &detail.versions {
                    if fname_lower.contains(&v.version.to_ascii_lowercase()) {
                        versions_to_check.push(v);
                    }
                }
                if versions_to_check.is_empty() {
                    for v in detail.versions.iter().take(3) {
                        if spt_version.is_none() || versions_to_check.len() < 3 {
                            versions_to_check.push(v);
                        }
                    }
                }

                for v in versions_to_check.into_iter().take(3) {
                    if let Ok(Some(tree)) = self.get_file_tree(db, detail.summary.id, v.id).await {
                        if !tree.files.is_empty() {
                            let remote_set: HashSet<String> = tree
                                .files
                                .iter()
                                .map(|p| p.replace('\\', "/").to_ascii_lowercase())
                                .collect();
                            let overlap = local_set.intersection(&remote_set).count();
                            let denom = local_set.len().max(remote_set.len()).max(1);
                            let score = overlap as f64 / denom as f64;
                            if score >= 0.5
                                && best
                                    .as_ref()
                                    .map(|(_, _, prev)| score > *prev)
                                    .unwrap_or(true)
                            {
                                best = Some((detail.summary.clone(), v.clone(), score));
                                if score >= 0.99 {
                                    return Ok((Some(detail.summary), Some(v.clone()), "exact".to_string()));
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some((m, v, score)) = best {
            let confidence = if score >= 0.99 { "exact" } else { "high" };
            return Ok((Some(m), Some(v), confidence.to_string()));
        }

        Ok((None, None, "none".to_string()))
    }

    pub async fn search_addons(
        &self,
        db: &Database,
        query: Option<&str>,
        mod_id: Option<i64>,
        sort: Option<&str>,
        page: u32,
        per_page: u32,
    ) -> AppResult<ForgeAddonSearchResponse> {
        let mut qs = vec![
            ("include", "versions,mod".to_string()),
            ("page", page.max(1).to_string()),
            ("per_page", per_page.clamp(1, 50).to_string()),
            ("sort", sort.unwrap_or("-downloads").to_string()),
        ];
        if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
            qs.push(("query", q.to_string()));
        }
        if let Some(mid) = mod_id {
            if mid > 0 {
                qs.push(("filter[mod_id]", mid.to_string()));
            }
        }
        let url = build_url(&format!("{BASE_URL}/addons"), &qs);
        let cache_key = format!("addons:{url}");
        let (json, from_cache) = self
            .get_json_cached(db, &cache_key, &url, TTL_LIST_SECS, false)
            .await?;

        let items: Vec<ForgeAddonSummary> = json
            .get("data")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(parse_addon_summary).collect())
            .unwrap_or_default();

        let meta = json.get("meta");
        Ok(ForgeAddonSearchResponse {
            current_page: meta
                .and_then(|m| m.get("current_page"))
                .and_then(|v| v.as_u64())
                .unwrap_or(page as u64) as u32,
            last_page: meta
                .and_then(|m| m.get("last_page"))
                .and_then(|v| v.as_u64())
                .unwrap_or(1) as u32,
            total: meta
                .and_then(|m| m.get("total"))
                .and_then(|v| v.as_u64())
                .unwrap_or(items.len() as u64),
            per_page: per_page.clamp(1, 50),
            items,
            from_cache,
        })
    }

    pub async fn get_addon_detail(
        &self,
        db: &Database,
        addon_id: i64,
        force_refresh: bool,
    ) -> AppResult<ForgeAddonDetail> {
        let url = format!("{BASE_URL}/addon/{addon_id}?include=versions,mod,license,source_code_links");
        let cache_key = format!("addon_detail:{addon_id}");
        let (json, from_cache) = self
            .get_json_cached(db, &cache_key, &url, TTL_DETAIL_SECS, force_refresh)
            .await?;
        let data = json
            .get("data")
            .ok_or_else(|| AppError::coded("FORGE_API_ERROR", "Missing addon data payload."))?;
        let summary = parse_addon_summary(data)
            .ok_or_else(|| AppError::coded("FORGE_API_ERROR", "Invalid addon summary payload."))?;
        let raw_html = data
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let (description_html, image_urls) = sanitize_mod_html(raw_html);
        let versions = parse_addon_versions(data.get("versions"));
        let license = data.get("license").and_then(|l| {
            let name = l.get("name").and_then(|v| v.as_str())?;
            Some(ForgeLicense {
                name: name.to_string(),
                link: l.get("link").and_then(|v| v.as_str()).map(ToOwned::to_owned),
            })
        });
        let source_code_links = data
            .get("source_code_links")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|s| {
                        let url = s.get("url").and_then(|v| v.as_str())?;
                        if !is_safe_http_url(url) {
                            return None;
                        }
                        Some(ForgeSourceLink {
                            url: url.to_string(),
                            label: s.get("label").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        Ok(ForgeAddonDetail {
            summary,
            description_html,
            image_urls,
            license,
            source_code_links,
            versions,
            from_cache,
        })
    }

    pub async fn get_addon_file_tree(
        &self,
        db: &Database,
        addon_id: i64,
        version_id: i64,
    ) -> AppResult<Option<ForgeFileTree>> {
        let url = format!("{BASE_URL}/addon/{addon_id}/versions/{version_id}/file-tree");
        let cache_key = format!("addon_file_tree:{addon_id}:{version_id}");
        let Ok((json, _)) = self
            .get_json_cached(db, &cache_key, &url, TTL_STATIC_SECS, false)
            .await
        else {
            return Ok(None);
        };
        let Some(data) = json.get("data") else {
            return Ok(None);
        };
        let files = data
            .get("files")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(|s| s.as_str().map(ToOwned::to_owned)).collect::<Vec<_>>())
            .unwrap_or_default();
        Ok(Some(ForgeFileTree {
            verified_at: data.get("verified_at").and_then(|v| v.as_str()).map(ToOwned::to_owned),
            file_count: data.get("file_count").and_then(|v| v.as_u64()).unwrap_or(files.len() as u64) as usize,
            truncated: data.get("truncated").and_then(|v| v.as_bool()).unwrap_or(false),
            files,
        }))
    }

    pub async fn download_archive_with_progress<F>(
        &self,
        url: &str,
        dest_path: &Path,
        known_size: Option<u64>,
        mut on_progress: F,
    ) -> AppResult<u64>
    where
        F: FnMut(u64, Option<u64>, f64, Option<f64>) + Send,
    {
        if !url.starts_with("https://") {
            return Err(AppError::coded(
                "UNSAFE_URL",
                "Only HTTPS download URLs are permitted.",
            ));
        }

        let mut resp = self.download_http.get(url).send().await?;

        if !resp.status().is_success() {
            return Err(AppError::coded(
                "DOWNLOAD_FAILED",
                format!("Download failed with HTTP {}", resp.status()),
            ));
        }
        if !resp.url().as_str().starts_with("https://") {
            return Err(AppError::coded(
                "UNSAFE_URL",
                "Download redirected to a non-HTTPS URL.",
            ));
        }

        if let Some(ct) = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
        {
            if ct.to_ascii_lowercase().contains("text/html") {
                return Err(AppError::coded(
                    "DOWNLOAD_FAILED",
                    "Download URL returned an HTML page instead of an archive.",
                ));
            }
        }

        let bytes_total = resp
            .content_length()
            .filter(|&n| n > 0)
            .or_else(|| known_size.filter(|&n| n > 0));

        if let Some(parent) = dest_path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let part_path = dest_path.with_extension("part");
        let mut out = tokio::fs::File::create(&part_path).await?;
        let mut total: u64 = 0;

        let start = Instant::now();
        let mut last_emit = start;
        let mut last_bytes: u64 = 0;
        let mut ema_speed: f64 = 0.0;

        on_progress(0, bytes_total, 0.0, None);

        while let Some(chunk) = resp.chunk().await? {
            total = total.saturating_add(chunk.len() as u64);
            out.write_all(&chunk).await?;

            let now = Instant::now();
            let dt = now.duration_since(last_emit).as_secs_f64();
            if dt >= 0.12 {
                let instant_speed = total.saturating_sub(last_bytes) as f64 / dt;
                ema_speed = if ema_speed <= 0.0 {
                    instant_speed
                } else {
                    ema_speed * 0.65 + instant_speed * 0.35
                };
                let eta = bytes_total
                    .filter(|&t| t > total && ema_speed > 1.0)
                    .map(|t| (t - total) as f64 / ema_speed);
                on_progress(total, bytes_total, ema_speed, eta);
                last_emit = now;
                last_bytes = total;
            }
        }
        out.flush().await?;
        drop(out);

        tokio::fs::rename(&part_path, dest_path).await?;
        let elapsed = start.elapsed().as_secs_f64().max(0.001);
        let final_speed = if ema_speed > 0.0 {
            ema_speed
        } else {
            total as f64 / elapsed
        };
        on_progress(total, Some(bytes_total.unwrap_or(total)), final_speed, Some(0.0));
        Ok(total)
    }

    /// Fetch and disk-cache images strictly from `https://files.sp-mod.com/` with the Forge Referer.
    pub async fn fetch_forge_image(
        &self,
        cache_dir: &Path,
        raw_url: &str,
    ) -> AppResult<(Vec<u8>, String)> {
        let parsed = Url::parse(raw_url)
            .map_err(|_| AppError::coded("UNSAFE_URL", "Invalid image URL."))?;
        if parsed.scheme() != "https" || parsed.host_str() != Some("files.sp-mod.com") {
            return Err(AppError::coded(
                "UNSAFE_URL",
                "Image proxy only permits https://files.sp-mod.com/ URLs.",
            ));
        }

        let key = hex::encode(Sha256::digest(parsed.as_str().as_bytes()));
        let bin_path = cache_dir.join(format!("{key}.bin"));
        let ct_path = cache_dir.join(format!("{key}.ct"));
        if bin_path.is_file() {
            if let (Ok(bytes), Ok(ct)) = (
                tokio::fs::read(&bin_path).await,
                tokio::fs::read_to_string(&ct_path).await,
            ) {
                let ct_clean = ct.trim().to_string();
                if !bytes.is_empty() && ct_clean.starts_with("image/") {
                    return Ok((bytes, ct_clean));
                }
            }
        }

        let mut resp = self
            .http
            .get(parsed.as_str())
            .header(reqwest::header::REFERER, FORGE_REFERER)
            .timeout(Duration::from_secs(20))
            .send()
            .await?;

        if !resp.status().is_success() {
            return Err(AppError::coded(
                "IMAGE_FETCH_FAILED",
                format!("Image returned HTTP {}", resp.status()),
            ));
        }
        if resp.url().scheme() != "https" {
            return Err(AppError::coded(
                "UNSAFE_URL",
                "Image redirected to a non-HTTPS URL.",
            ));
        }

        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("image/png")
            .split(';')
            .next()
            .unwrap_or("image/png")
            .trim()
            .to_ascii_lowercase();

        if !content_type.starts_with("image/") {
            return Err(AppError::coded(
                "IMAGE_FETCH_FAILED",
                "Remote URL did not return an image content type.",
            ));
        }

        let mut buf = Vec::new();
        while let Some(chunk) = resp.chunk().await? {
            if buf.len().saturating_add(chunk.len()) > MAX_IMAGE_BYTES {
                return Err(AppError::coded(
                    "IMAGE_FETCH_FAILED",
                    "Image exceeded size limit.",
                ));
            }
            buf.extend_from_slice(&chunk);
        }

        let _ = tokio::fs::create_dir_all(cache_dir).await;
        let _ = tokio::fs::write(&bin_path, &buf).await;
        let _ = tokio::fs::write(&ct_path, &content_type).await;
        Ok((buf, content_type))
    }
}

pub fn sanitize_mod_html(raw: &str) -> (String, Vec<String>) {
    let allowed_tags: HashSet<&'static str> = [
        "h1", "h2", "h3", "h4", "h5", "h6", "p", "div", "span", "br", "hr", "ul", "ol", "li", "a",
        "img", "table", "thead", "tbody", "tr", "th", "td", "strong", "b", "em", "i", "u", "s",
        "del", "code", "pre", "blockquote", "details", "summary", "figure", "figcaption", "sup",
        "sub",
    ]
    .into_iter()
    .collect();

    let allowed_schemes: HashSet<&'static str> = ["http", "https"].into_iter().collect();

    let mut tag_attrs: HashMap<&'static str, HashSet<&'static str>> = HashMap::new();
    tag_attrs.insert("a", ["href", "title"].into_iter().collect());
    tag_attrs.insert(
        "img",
        ["src", "alt", "title", "width", "height"]
            .into_iter()
            .collect(),
    );
    tag_attrs.insert("div", ["class"].into_iter().collect());
    tag_attrs.insert("td", ["colspan", "rowspan"].into_iter().collect());
    tag_attrs.insert("th", ["colspan", "rowspan"].into_iter().collect());

    let mut builder = AmmoniaBuilder::new();
    builder
        .tags(allowed_tags)
        .tag_attributes(tag_attrs)
        .url_schemes(allowed_schemes)
        .link_rel(Some("noopener noreferrer"))
        .attribute_filter(|element, attr, value| {
            if element == "div" && attr == "class" {
                let kept: Vec<&str> = value
                    .split_whitespace()
                    .filter(|c| {
                        matches!(*c, "tabset" | "tab-panel" | "tab-title" | "tab-content")
                    })
                    .collect();
                if kept.is_empty() {
                    return None;
                }
                return Some(kept.join(" ").into());
            }
            Some(value.into())
        });

    let cleaned = builder.clean(raw).to_string();

    // Inject lazy image loading, referrer suppression, and external link target after ammonia.
    let with_img = cleaned.replace(
        "<img ",
        "<img loading=\"lazy\" referrerpolicy=\"no-referrer\" ",
    );
    let with_links = with_img.replace("<a ", "<a target=\"_blank\" ");
    let images = extract_img_srcs(&cleaned);
    (with_links, images)
}

fn extract_img_srcs(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find("<img ") {
        rest = &rest[pos + 5..];
        let Some(end) = rest.find('>') else {
            break;
        };
        let tag = &rest[..end];
        if let Some(src_pos) = tag.find("src=\"") {
            let after = &tag[src_pos + 5..];
            if let Some(q_end) = after.find('"') {
                let url = &after[..q_end];
                if is_safe_http_url(url) && !out.iter().any(|u: &String| u == url) {
                    out.push(url.to_string());
                }
            }
        }
        rest = &rest[end + 1..];
    }
    out
}

pub fn is_safe_http_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

fn build_match_queries(file_name: &str, file_paths: &[String]) -> Vec<String> {
    let mut queries = Vec::new();
    let from_name = guess_search_query(file_name);
    if !from_name.is_empty() {
        queries.push(from_name);
    }
    for path in file_paths {
        let norm = path.replace('\\', "/");
        let lower = norm.to_ascii_lowercase();
        let candidate = if let Some(rest) = lower.strip_prefix("spt_runtime/user/mods/") {
            rest.split('/').next().map(|seg| seg.replace("-server", ""))
        } else if lower.starts_with("bepinex/plugins/") && lower.ends_with(".dll") {
            norm.rsplit('/')
                .next()
                .map(|f| f.trim_end_matches(".dll").trim_end_matches(".DLL").to_string())
        } else {
            None
        };
        if let Some(cand) = candidate {
            let q = guess_search_query(&cand);
            if !q.is_empty() && !queries.iter().any(|x| x.eq_ignore_ascii_case(&q)) {
                queries.push(q);
                if queries.len() >= 3 {
                    break;
                }
            }
        }
    }
    queries
}

fn guess_search_query(file_name: &str) -> String {
    let stem = file_name
        .strip_suffix(".zip")
        .or_else(|| file_name.strip_suffix(".ZIP"))
        .or_else(|| file_name.strip_suffix(".7z"))
        .or_else(|| file_name.strip_suffix(".7Z"))
        .unwrap_or(file_name);

    let tokens: Vec<&str> = stem
        .split(['-', '_', '.', ' '])
        .filter(|t| {
            let tl = t.to_ascii_lowercase();
            !t.is_empty()
                && !tl.chars().all(|c| c.is_ascii_digit())
                && !(tl.starts_with('v') && tl[1..].chars().all(|c| c.is_ascii_digit()))
                && tl != "spt"
                && tl != "mod"
                && tl != "release"
                && tl != "zip"
        })
        .collect();

    tokens.into_iter().take(4).collect::<Vec<_>>().join(" ")
}

fn build_url(base: &str, params: &[(&str, String)]) -> String {
    let encoded: Vec<String> = params
        .iter()
        .map(|(k, v)| format!("{}={}", percent_encode(k), percent_encode(v)))
        .collect();
    format!("{base}?{}", encoded.join("&"))
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push_str(&format!("{b:02X}"));
        }
    }
    out
}

fn parse_category(v: &Value) -> Option<ForgeCategory> {
    Some(ForgeCategory {
        id: v.get("id")?.as_i64()?,
        title: v.get("title")?.as_str()?.to_string(),
        slug: v
            .get("slug")
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_string(),
    })
}

fn parse_versions(val: Option<&Value>) -> Vec<ForgeModVersion> {
    let Some(arr) = val.and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|v| {
            let id = v.get("id")?.as_i64()?;
            let version = v.get("version")?.as_str()?.to_string();
            let builds = v
                .get("builds")
                .and_then(|b| b.as_array())
                .map(|bs| {
                    bs.iter()
                        .filter_map(|b| {
                            Some(ForgeModBuild {
                                id: b.get("id")?.as_i64()?,
                                link: b
                                    .get("link")
                                    .and_then(|x| x.as_str())
                                    .filter(|u| is_safe_http_url(u))
                                    .map(ToOwned::to_owned),
                                content_length: b.get("content_length").and_then(|x| x.as_u64()),
                                spt_version_constraint: b
                                    .get("spt_version_constraint")
                                    .and_then(|x| x.as_str())
                                    .map(ToOwned::to_owned),
                                verification_status: b
                                    .get("verification_status")
                                    .and_then(|x| x.as_str())
                                    .map(ToOwned::to_owned),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();

            let link = v
                .get("link")
                .and_then(|x| x.as_str())
                .filter(|u| is_safe_http_url(u))
                .map(ToOwned::to_owned);

            Some(ForgeModVersion {
                id,
                version,
                description: v
                    .get("description")
                    .and_then(|x| x.as_str())
                    .map(ToOwned::to_owned),
                link,
                content_length: v.get("content_length").and_then(|x| x.as_u64()),
                spt_version_constraint: v
                    .get("spt_version_constraint")
                    .and_then(|x| x.as_str())
                    .map(ToOwned::to_owned),
                downloads: v.get("downloads").and_then(|x| x.as_i64()).unwrap_or(0),
                fika_compatibility: v
                    .get("fika_compatibility")
                    .and_then(|x| x.as_str())
                    .map(ToOwned::to_owned),
                published_at: v
                    .get("published_at")
                    .and_then(|x| x.as_str())
                    .map(ToOwned::to_owned),
                builds,
                spt_compat: "unknown".to_string(),
            })
        })
        .collect()
}

fn parse_mod_summary(v: &Value) -> Option<ForgeModSummary> {
    parse_mod_summary_for_filter(v, None)
}

fn parse_mod_summary_for_filter(v: &Value, spt_filter: Option<&str>) -> Option<ForgeModSummary> {
    let id = v.get("id")?.as_i64()?;
    let name = v.get("name")?.as_str()?.to_string();
    let slug = v
        .get("slug")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let versions = parse_versions(v.get("versions"));
    let latest_version = match spt_filter {
        Some(filter) => versions
            .iter()
            .find(|ver| crate::spt::matches_spt_filter(ver, filter))
            .cloned()
            .or_else(|| versions.into_iter().next()),
        None => versions.into_iter().next(),
    };

    let owner = v.get("owner");
    let owner_name = owner
        .and_then(|o| o.get("name"))
        .and_then(|x| x.as_str())
        .unwrap_or("Unknown")
        .to_string();
    let owner_avatar = owner
        .and_then(|o| o.get("profile_photo_url"))
        .and_then(|x| x.as_str())
        .filter(|u| is_safe_http_url(u))
        .map(ToOwned::to_owned);

    Some(ForgeModSummary {
        id,
        guid: v
            .get("guid")
            .and_then(|x| x.as_str())
            .map(ToOwned::to_owned),
        name,
        slug,
        teaser: v
            .get("teaser")
            .and_then(|x| x.as_str())
            .map(ToOwned::to_owned),
        thumbnail: v
            .get("thumbnail")
            .and_then(|x| x.as_str())
            .filter(|u| is_safe_http_url(u))
            .map(ToOwned::to_owned),
        downloads: v.get("downloads").and_then(|x| x.as_i64()).unwrap_or(0),
        endorsements_count: v
            .get("endorsements_count")
            .and_then(|x| x.as_i64())
            .unwrap_or(0),
        favourites_count: v
            .get("favourites_count")
            .and_then(|x| x.as_i64())
            .unwrap_or(0),
        detail_url: v
            .get("detail_url")
            .and_then(|x| x.as_str())
            .filter(|u| is_safe_http_url(u))
            .map(ToOwned::to_owned),
        fika_compatibility: v
            .get("fika_compatibility")
            .and_then(|x| x.as_bool())
            .unwrap_or(false),
        featured: v
            .get("featured")
            .and_then(|x| x.as_bool())
            .unwrap_or(false),
        owner_name,
        owner_avatar,
        category: v.get("category").and_then(parse_category),
        published_at: v
            .get("published_at")
            .and_then(|x| x.as_str())
            .map(ToOwned::to_owned),
        updated_at: v
            .get("updated_at")
            .and_then(|x| x.as_str())
            .map(ToOwned::to_owned),
        latest_version,
    })
}

fn parse_addon_versions(val: Option<&Value>) -> Vec<ForgeAddonVersion> {
    let Some(arr) = val.and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|v| {
            Some(ForgeAddonVersion {
                id: v.get("id")?.as_i64()?,
                version: v.get("version")?.as_str()?.to_string(),
                description: v.get("description").and_then(|x| x.as_str()).map(ToOwned::to_owned),
                link: v.get("link").and_then(|x| x.as_str()).filter(|u| is_safe_http_url(u)).map(ToOwned::to_owned),
                content_length: v.get("content_length").and_then(|x| x.as_u64()),
                mod_version_constraint: v.get("mod_version_constraint").and_then(|x| x.as_str()).map(ToOwned::to_owned),
                downloads: v.get("downloads").and_then(|x| x.as_i64()).unwrap_or(0),
                published_at: v.get("published_at").and_then(|x| x.as_str()).map(ToOwned::to_owned),
            })
        })
        .collect()
}

fn parse_addon_summary(v: &Value) -> Option<ForgeAddonSummary> {
    let id = v.get("id")?.as_i64()?;
    let name = v.get("name")?.as_str()?.to_string();
    let owner_name = v
        .get("owner")
        .and_then(|o| o.get("name"))
        .and_then(|x| x.as_str())
        .unwrap_or("Unknown")
        .to_string();
    let parent_mod_name = v
        .get("mod")
        .and_then(|m| m.get("name"))
        .and_then(|x| x.as_str())
        .map(ToOwned::to_owned);
    let latest_version = parse_addon_versions(v.get("versions")).into_iter().next();

    Some(ForgeAddonSummary {
        id,
        name,
        slug: v.get("slug").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        teaser: v.get("teaser").and_then(|x| x.as_str()).map(ToOwned::to_owned),
        thumbnail: v.get("thumbnail").and_then(|x| x.as_str()).filter(|u| is_safe_http_url(u)).map(ToOwned::to_owned),
        downloads: v.get("downloads").and_then(|x| x.as_i64()).unwrap_or(0),
        detail_url: v.get("detail_url").and_then(|x| x.as_str()).filter(|u| is_safe_http_url(u)).map(ToOwned::to_owned),
        mod_id: v.get("mod_id").and_then(|x| x.as_i64()),
        parent_mod_name,
        owner_name,
        is_detached: v.get("is_detached").and_then(|x| x.as_bool()).unwrap_or(false),
        latest_version,
    })
}

fn parse_dep_item(
    v: &Value,
    installed_ids: &HashSet<i64>,
    installed_guids: &HashSet<String>,
) -> Option<ForgeDependencyItem> {
    let id = v.get("id")?.as_i64()?;
    let guid = v
        .get("guid")
        .and_then(|x| x.as_str())
        .map(ToOwned::to_owned);
    let already_installed = installed_ids.contains(&id)
        || guid
            .as_deref()
            .map(|g| installed_guids.contains(&g.to_ascii_lowercase()))
            .unwrap_or(false);

    let latest_compatible_version = v.get("latest_compatible_version").and_then(|lv| {
        Some(ForgeDependencyVersion {
            id: lv.get("id")?.as_i64()?,
            version: lv.get("version")?.as_str()?.to_string(),
            link: lv
                .get("link")
                .and_then(|x| x.as_str())
                .filter(|u| is_safe_http_url(u))
                .map(ToOwned::to_owned),
            content_length: lv.get("content_length").and_then(|x| x.as_u64()),
            fika_compatibility: lv
                .get("fika_compatibility")
                .and_then(|x| x.as_str())
                .map(ToOwned::to_owned),
        })
    });

    let dependencies = v
        .get("dependencies")
        .and_then(|d| d.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|child| parse_dep_item(child, installed_ids, installed_guids))
                .collect()
        })
        .unwrap_or_default();

    Some(ForgeDependencyItem {
        id,
        guid,
        name: v
            .get("name")
            .and_then(|x| x.as_str())
            .unwrap_or("Unknown")
            .to_string(),
        slug: v
            .get("slug")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        conflict: v.get("conflict").and_then(|x| x.as_bool()).unwrap_or(false),
        latest_compatible_version,
        dependencies,
        already_installed,
    })
}

fn parse_update_bucket(
    val: Option<&Value>,
    by_forge_id: &HashMap<i64, (String, String, Option<String>)>,
    has_target: bool,
) -> Vec<UpdateCheckEntry> {
    let Some(arr) = val.and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            // Forge update buckets can wrap current & latest objects or expose flat fields.
            let current = item.get("current_version").unwrap_or(item);
            let latest = item
                .get("recommended_version")
                .or_else(|| item.get("latest_compatible_version"))
                .or_else(|| item.get("latest_version"))
                .or_else(|| item.get("update"))
                .or_else(|| item.get("target_version"));

            let forge_id = current
                .get("mod_id")
                .or_else(|| item.get("mod_id"))
                .or_else(|| item.get("id"))
                .and_then(|x| x.as_i64())?;

            let (installed_mod_id, fallback_name, thumbnail_url) =
                by_forge_id.get(&forge_id)?.clone();

            let name = current
                .get("name")
                .or_else(|| item.get("name"))
                .and_then(|x| x.as_str())
                .unwrap_or(&fallback_name)
                .to_string();

            let current_version = current
                .get("version")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();

            let (target_version, target_version_id, download_url, content_length, changelog, spt_constraint) =
                if has_target {
                    if let Some(lv) = latest {
                        (
                            lv.get("version").and_then(|x| x.as_str()).map(ToOwned::to_owned),
                            lv.get("id").and_then(|x| x.as_i64()),
                            lv.get("link")
                                .and_then(|x| x.as_str())
                                .filter(|u| is_safe_http_url(u))
                                .map(ToOwned::to_owned),
                            lv.get("content_length").and_then(|x| x.as_u64()),
                            lv.get("description")
                                .and_then(|x| x.as_str())
                                .map(ToOwned::to_owned),
                            lv.get("spt_version_constraint")
                                .and_then(|x| x.as_str())
                                .map(ToOwned::to_owned),
                        )
                    } else {
                        (None, None, None, None, None, None)
                    }
                } else {
                    (None, None, None, None, None, None)
                };

            let reason = item
                .get("update_reason")
                .or_else(|| item.get("reason"))
                .or_else(|| item.get("block_reason"))
                .or_else(|| item.get("message"))
                .and_then(|x| x.as_str())
                .map(ToOwned::to_owned);

            Some(UpdateCheckEntry {
                installed_mod_id,
                forge_id,
                name,
                current_version,
                target_version,
                target_version_id,
                download_url,
                content_length,
                changelog,
                spt_constraint,
                reason,
                thumbnail_url,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_forge_recommended_version_update_bucket() {
        let json: Value = serde_json::json!([
            {
                "current_version": {
                    "id": 14369,
                    "mod_id": 592,
                    "guid": "com.amanda.graphics",
                    "name": "Amands's Graphics",
                    "slug": "amandss-graphics",
                    "version": "1.8.0"
                },
                "recommended_version": {
                    "id": 18168,
                    "version": "2.0.0",
                    "link": "https://sp-mod.com/mod/download/592/amandss-graphics/2.0.0/33418",
                    "content_length": 38540,
                    "fika_compatibility": "compatible",
                    "spt_versions": ["4.1.7", "4.1.0"]
                },
                "update_reason": "newer_version_available"
            }
        ]);
        let mut by_forge_id = HashMap::new();
        by_forge_id.insert(592, ("mod-592".to_string(), "Amands's Graphics".to_string(), None));
        let parsed = parse_update_bucket(Some(&json), &by_forge_id, true);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].target_version.as_deref(), Some("2.0.0"));
        assert_eq!(parsed[0].target_version_id, Some(18168));
        assert_eq!(parsed[0].content_length, Some(38540));
        assert_eq!(parsed[0].reason.as_deref(), Some("newer_version_available"));
    }

    #[test]
    fn sanitizes_html_and_preserves_tabset_and_safe_images() {
        let dirty = r#"
            <h1>Title</h1>
            <script>alert(1)</script>
            <iframe src="https://evil.test"></iframe>
            <div class="tabset evil-class" onclick="steal()">
              <div class="tab-panel">
                <div class="tab-title">Intro</div>
                <div class="tab-content">
                  <p>Safe <a href="javascript:alert(2)">bad</a> <a href="https://example.com">ok</a></p>
                  <img src="https://imgur.com/abc.jpeg" onerror="x()">
                  <img src="javascript:evil()">
                </div>
              </div>
            </div>
        "#;
        let (clean, imgs) = sanitize_mod_html(dirty);
        assert!(!clean.contains("<script"));
        assert!(!clean.contains("<iframe"));
        assert!(!clean.contains("onclick"));
        assert!(!clean.contains("onerror"));
        assert!(!clean.contains("javascript:"));
        assert!(!clean.contains("evil-class"));
        assert!(clean.contains("class=\"tabset\""));
        assert!(clean.contains("class=\"tab-panel\""));
        assert!(clean.contains("class=\"tab-title\""));
        assert!(clean.contains("class=\"tab-content\""));
        assert!(clean.contains("loading=\"lazy\""));
        assert!(clean.contains("referrerpolicy=\"no-referrer\""));
        assert!(clean.contains("target=\"_blank\""));
        assert_eq!(imgs, vec!["https://imgur.com/abc.jpeg".to_string()]);
    }

    #[test]
    fn guesses_query_from_archive_filename() {
        assert_eq!(
            guess_search_query("fontaine-spt-plates-overhaul-v0.1.0.zip"),
            "fontaine plates overhaul"
        );
    }

    #[tokio::test]
    async fn image_proxy_rejects_non_forge_hosts() {
        let dir = tempfile::tempdir().unwrap();
        let client = ForgeClient::new().unwrap();
        for bad in [
            "http://127.0.0.1/secret.png",
            "http://files.sp-mod.com/mods/1.png",
            "https://files.sp-mod.com@evil.com/mods/1.png",
            "https://evil.com/files.sp-mod.com/1.png",
            "file:///etc/passwd",
        ] {
            let err = client.fetch_forge_image(dir.path(), bad).await.unwrap_err();
            assert_eq!(err.code(), "UNSAFE_URL", "should reject {bad}");
        }
    }

    #[test]
    fn picks_matching_latest_version_for_active_spt_filter() {
        let json: Value = serde_json::json!({
            "id": 902,
            "name": "BigBrain",
            "slug": "bigbrain",
            "owner": { "name": "DrakiaXYZ" },
            "versions": [
                {
                    "id": 17978,
                    "version": "2.0.0",
                    "spt_version_constraint": "~5.0.0",
                    "downloads": 5599
                },
                {
                    "id": 14411,
                    "version": "1.5.0",
                    "spt_version_constraint": "~4.1.0",
                    "downloads": 140788
                }
            ]
        });

        let for_5 = parse_mod_summary_for_filter(&json, Some("5.0.x")).unwrap();
        assert_eq!(for_5.latest_version.as_ref().unwrap().version, "2.0.0");

        let for_4 = parse_mod_summary_for_filter(&json, Some("4.1.x")).unwrap();
        assert_eq!(for_4.latest_version.as_ref().unwrap().version, "1.5.0");

        let for_all = parse_mod_summary_for_filter(&json, None).unwrap();
        assert_eq!(for_all.latest_version.as_ref().unwrap().version, "2.0.0");
    }

    #[test]
    fn builds_fallback_match_queries_from_paths() {
        let qs = build_match_queries(
            "custom-archive.zip",
            &[
                "BepInEx/plugins/Realism/spt-plates-overhaul.dll".to_string(),
                "SPT_Runtime/user/mods/spt-plates-overhaul-server/spt-plates-overhaul-server.dll".to_string(),
            ],
        );
        assert!(qs.contains(&"custom archive".to_string()));
        assert!(qs.contains(&"plates overhaul".to_string()));
    }
}
