use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};

use crate::error::AppResult;
use crate::models::{
    AppSettings, CacheStats, ConflictEntry, InstalledMod, ModDependencyRecord, ModFileRecord,
    ModProfile,
};

pub struct Database {
    conn: Mutex<Connection>,
    path: PathBuf,
}

impl Database {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        let db = Self {
            conn: Mutex::new(conn),
            path: path.to_path_buf(),
        };
        db.init_schema()?;
        {
            let conn = db.conn.lock().expect("db mutex poisoned");
            let _ = conn.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
        }
        Ok(db)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self {
            conn: Mutex::new(conn),
            path: PathBuf::from(":memory:"),
        };
        db.init_schema()?;
        Ok(db)
    }

    pub fn db_path(&self) -> &Path {
        &self.path
    }

    fn init_schema(&self) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS mods (
                id TEXT PRIMARY KEY,
                item_kind TEXT NOT NULL DEFAULT 'mod',
                forge_id INTEGER,
                guid TEXT,
                name TEXT NOT NULL,
                slug TEXT,
                author TEXT,
                version TEXT NOT NULL,
                version_id INTEGER,
                summary TEXT,
                thumbnail_url TEXT,
                detail_url TEXT,
                spt_constraint TEXT,
                fika_compat TEXT,
                layers_json TEXT NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1,
                source TEXT NOT NULL,
                installed_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                UNIQUE(item_kind, forge_id)
            );

            CREATE TABLE IF NOT EXISTS mod_files (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                mod_id TEXT NOT NULL REFERENCES mods(id) ON DELETE CASCADE,
                rel_path TEXT NOT NULL,
                sha256 TEXT NOT NULL,
                size INTEGER NOT NULL,
                layer TEXT NOT NULL,
                is_config INTEGER NOT NULL DEFAULT 0,
                UNIQUE(mod_id, rel_path)
            );

            CREATE INDEX IF NOT EXISTS idx_mod_files_rel_path ON mod_files(rel_path);
            CREATE INDEX IF NOT EXISTS idx_mod_files_mod_id ON mod_files(mod_id);

            CREATE TABLE IF NOT EXISTS mod_dependencies (
                mod_id TEXT NOT NULL REFERENCES mods(id) ON DELETE CASCADE,
                dep_forge_id INTEGER,
                dep_guid TEXT,
                dep_name TEXT NOT NULL,
                PRIMARY KEY (mod_id, dep_name)
            );

            CREATE TABLE IF NOT EXISTS profiles (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT UNIQUE NOT NULL,
                description TEXT,
                enabled_mod_ids_json TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS api_cache (
                cache_key TEXT PRIMARY KEY,
                payload TEXT NOT NULL,
                fetched_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS translation_cache (
                cache_key TEXT PRIMARY KEY,
                target_lang TEXT NOT NULL,
                translated TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS forge_request_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                ts INTEGER NOT NULL,
                cache_hit INTEGER NOT NULL DEFAULT 0
            );

            CREATE INDEX IF NOT EXISTS idx_forge_request_log_ts ON forge_request_log(ts);
            ",
        )?;

        // Migrate v0.1.0 `mods` table (missing `item_kind`) while preserving all rows and files.
        let has_item_kind: bool = {
            let mut stmt = conn.prepare("PRAGMA table_info(mods)")?;
            let cols = stmt
                .query_map([], |r| r.get::<_, String>(1))?
                .filter_map(Result::ok)
                .collect::<Vec<_>>();
            cols.iter().any(|c| c == "item_kind")
        };

        if !has_item_kind {
            conn.execute_batch(
                "
                PRAGMA foreign_keys = OFF;
                BEGIN TRANSACTION;
                CREATE TABLE mods_v2 (
                    id TEXT PRIMARY KEY,
                    item_kind TEXT NOT NULL DEFAULT 'mod',
                    forge_id INTEGER,
                    guid TEXT,
                    name TEXT NOT NULL,
                    slug TEXT,
                    author TEXT,
                    version TEXT NOT NULL,
                    version_id INTEGER,
                    summary TEXT,
                    thumbnail_url TEXT,
                    detail_url TEXT,
                    spt_constraint TEXT,
                    fika_compat TEXT,
                    layers_json TEXT NOT NULL,
                    enabled INTEGER NOT NULL DEFAULT 1,
                    source TEXT NOT NULL,
                    installed_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    UNIQUE(item_kind, forge_id)
                );
                INSERT INTO mods_v2 (
                    id, item_kind, forge_id, guid, name, slug, author, version, version_id,
                    summary, thumbnail_url, detail_url, spt_constraint, fika_compat,
                    layers_json, enabled, source, installed_at, updated_at
                )
                SELECT
                    id, 'mod', forge_id, guid, name, slug, author, version, version_id,
                    summary, thumbnail_url, detail_url, spt_constraint, fika_compat,
                    layers_json, enabled, source, installed_at, updated_at
                FROM mods;
                DROP TABLE mods;
                ALTER TABLE mods_v2 RENAME TO mods;
                COMMIT;
                PRAGMA foreign_keys = ON;
                ",
            )?;
        }
        Ok(())
    }

    fn get_setting(&self, key: &str) -> AppResult<Option<String>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let val = conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |r| r.get::<_, String>(0),
            )
            .optional()?;
        Ok(val)
    }

    fn set_setting(&self, key: &str, value: &str) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn load_settings(&self) -> AppResult<AppSettings> {
        let mut s = AppSettings::default();
        if let Some(v) = self.get_setting("language")? {
            s.language = v;
        }
        s.spt_root = self.get_setting("spt_root")?.filter(|v| !v.is_empty());
        s.spt_version_override = self
            .get_setting("spt_version_override")?
            .filter(|v| !v.is_empty());
        if let Some(v) = self.get_setting("fika_only")? {
            s.fika_only = v == "true";
        }
        if let Some(v) = self.get_setting("keep_archive_backups")? {
            s.keep_archive_backups = v == "true";
        }
        if let Some(v) = self.get_setting("onboarding_done")? {
            s.onboarding_done = v == "true";
        }
        if let Some(v) = self.get_setting("auto_translate")? {
            s.auto_translate = v == "true";
        }
        s.active_profile_id = self
            .get_setting("active_profile_id")?
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|&id| id > 0);
        Ok(s)
    }

    pub fn save_settings(&self, s: &AppSettings) -> AppResult<()> {
        self.set_setting("language", if s.language == "ru" { "ru" } else { "en" })?;
        self.set_setting("spt_root", s.spt_root.as_deref().unwrap_or(""))?;
        self.set_setting(
            "spt_version_override",
            s.spt_version_override.as_deref().unwrap_or(""),
        )?;
        self.set_setting("fika_only", if s.fika_only { "true" } else { "false" })?;
        self.set_setting(
            "keep_archive_backups",
            if s.keep_archive_backups {
                "true"
            } else {
                "false"
            },
        )?;
        self.set_setting(
            "onboarding_done",
            if s.onboarding_done { "true" } else { "false" },
        )?;
        self.set_setting(
            "auto_translate",
            if s.auto_translate { "true" } else { "false" },
        )?;
        self.set_setting(
            "active_profile_id",
            &s.active_profile_id
                .filter(|&id| id > 0)
                .map(|id| id.to_string())
                .unwrap_or_default(),
        )?;
        Ok(())
    }

    pub fn set_active_profile_id(&self, profile_id: Option<i64>) -> AppResult<()> {
        self.set_setting(
            "active_profile_id",
            &profile_id
                .filter(|&id| id > 0)
                .map(|id| id.to_string())
                .unwrap_or_default(),
        )
    }

    pub fn get_cache(&self, key: &str, max_age_secs: u64) -> AppResult<Option<(String, bool)>> {
        Ok(self
            .get_cache_with_age(key, max_age_secs)?
            .map(|(payload, fresh, _)| (payload, fresh)))
    }

    pub fn get_cache_with_age(
        &self,
        key: &str,
        max_age_secs: u64,
    ) -> AppResult<Option<(String, bool, u64)>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let row = conn
            .query_row(
                "SELECT payload, fetched_at FROM api_cache WHERE cache_key = ?1",
                params![key],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
            )
            .optional()?;
        if let Some((payload, fetched_at)) = row {
            let now = now_unix();
            let age = now.saturating_sub(fetched_at.max(0) as u64);
            let fresh = age <= max_age_secs;
            return Ok(Some((payload, fresh, age)));
        }
        Ok(None)
    }

    pub fn record_forge_request(&self, cache_hit: bool) -> AppResult<()> {
        let now = now_unix() as i64;
        let cutoff = now.saturating_sub(86_400);
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "INSERT INTO forge_request_log (ts, cache_hit) VALUES (?1, ?2)",
            params![now, if cache_hit { 1 } else { 0 }],
        )?;
        let _ = conn.execute(
            "DELETE FROM forge_request_log WHERE ts < ?1",
            params![cutoff],
        );
        Ok(())
    }

    pub fn forge_usage_counts(&self) -> AppResult<(usize, usize)> {
        let now = now_unix() as i64;
        let min_cutoff = now.saturating_sub(60);
        let day_cutoff = now.saturating_sub(86_400);
        let conn = self.conn.lock().expect("db mutex poisoned");
        let per_min: i64 = conn.query_row(
            "SELECT COUNT(*) FROM forge_request_log WHERE ts >= ?1",
            params![min_cutoff],
            |r| r.get(0),
        )?;
        let uncached_day: i64 = conn.query_row(
            "SELECT COUNT(*) FROM forge_request_log WHERE ts >= ?1 AND cache_hit = 0",
            params![day_cutoff],
            |r| r.get(0),
        )?;
        Ok((per_min.max(0) as usize, uncached_day.max(0) as usize))
    }

    pub fn get_forge_cooldown(&self) -> AppResult<Option<(u64, String)>> {
        let Some(until_str) = self.get_setting("forge_blocked_until")? else {
            return Ok(None);
        };
        let Ok(until) = until_str.parse::<u64>() else {
            return Ok(None);
        };
        if until <= now_unix() {
            let _ = self.clear_forge_cooldown();
            return Ok(None);
        }
        let kind = self
            .get_setting("forge_block_kind")?
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "429".to_string());
        Ok(Some((until, kind)))
    }

    pub fn set_forge_cooldown(&self, until_unix: u64, kind: &str) -> AppResult<()> {
        self.set_setting("forge_blocked_until", &until_unix.to_string())?;
        self.set_setting("forge_block_kind", kind)?;
        Ok(())
    }

    pub fn clear_forge_cooldown(&self) -> AppResult<()> {
        self.set_setting("forge_blocked_until", "")?;
        self.set_setting("forge_block_kind", "")?;
        Ok(())
    }

    pub fn set_cache(&self, key: &str, payload: &str) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "INSERT INTO api_cache (cache_key, payload, fetched_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(cache_key) DO UPDATE SET payload = excluded.payload, fetched_at = excluded.fetched_at",
            params![key, payload, now_unix() as i64],
        )?;
        Ok(())
    }

    pub fn clear_api_cache(&self) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute("DELETE FROM api_cache", [])?;
        conn.execute("DELETE FROM translation_cache", [])?;
        Ok(())
    }

    pub fn get_translation(&self, cache_key: &str) -> AppResult<Option<String>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let val = conn
            .query_row(
                "SELECT translated FROM translation_cache WHERE cache_key = ?1",
                params![cache_key],
                |r| r.get::<_, String>(0),
            )
            .optional()?;
        Ok(val)
    }

    pub fn set_translation(
        &self,
        cache_key: &str,
        target_lang: &str,
        translated: &str,
    ) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "INSERT INTO translation_cache (cache_key, target_lang, translated, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(cache_key) DO UPDATE SET
                 translated = excluded.translated,
                 updated_at = excluded.updated_at",
            params![cache_key, target_lang, translated, now_unix() as i64],
        )?;
        Ok(())
    }

    pub fn cache_stats(&self, backups_bytes: u64) -> AppResult<CacheStats> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let api_entries: i64 =
            conn.query_row("SELECT COUNT(*) FROM api_cache", [], |r| r.get(0))?;
        let db_bytes = std::fs::metadata(&self.path)
            .map(|m| m.len())
            .unwrap_or(0);
        Ok(CacheStats {
            api_entries: api_entries.max(0) as usize,
            backups_bytes,
            db_bytes,
        })
    }

    pub fn upsert_mod_with_files(
        &self,
        m: &InstalledMod,
        files: &[ModFileRecord],
        deps: &[ModDependencyRecord],
    ) -> AppResult<()> {
        let mut conn = self.conn.lock().expect("db mutex poisoned");
        let tx = conn.transaction()?;
        let layers_json = serde_json::to_string(&m.layers)?;

        tx.execute(
            "INSERT INTO mods (
                id, item_kind, forge_id, guid, name, slug, author, version, version_id,
                summary, thumbnail_url, detail_url, spt_constraint, fika_compat,
                layers_json, enabled, source, installed_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)
            ON CONFLICT(id) DO UPDATE SET
                item_kind = excluded.item_kind,
                forge_id = excluded.forge_id,
                guid = excluded.guid,
                name = excluded.name,
                slug = excluded.slug,
                author = excluded.author,
                version = excluded.version,
                version_id = excluded.version_id,
                summary = excluded.summary,
                thumbnail_url = excluded.thumbnail_url,
                detail_url = excluded.detail_url,
                spt_constraint = excluded.spt_constraint,
                fika_compat = excluded.fika_compat,
                layers_json = excluded.layers_json,
                enabled = excluded.enabled,
                source = excluded.source,
                updated_at = excluded.updated_at",
            params![
                m.id,
                m.item_kind,
                m.forge_id,
                m.guid,
                m.name,
                m.slug,
                m.author,
                m.version,
                m.version_id,
                m.summary,
                m.thumbnail_url,
                m.detail_url,
                m.spt_constraint,
                m.fika_compat,
                layers_json,
                if m.enabled { 1 } else { 0 },
                m.source,
                m.installed_at,
                m.updated_at,
            ],
        )?;

        tx.execute("DELETE FROM mod_files WHERE mod_id = ?1", params![m.id])?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO mod_files (mod_id, rel_path, sha256, size, layer, is_config)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for f in files {
                stmt.execute(params![
                    m.id,
                    f.rel_path,
                    f.sha256,
                    f.size as i64,
                    f.layer,
                    if f.is_config { 1 } else { 0 },
                ])?;
            }
        }

        tx.execute(
            "DELETE FROM mod_dependencies WHERE mod_id = ?1",
            params![m.id],
        )?;
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO mod_dependencies (mod_id, dep_forge_id, dep_guid, dep_name)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for d in deps {
                stmt.execute(params![m.id, d.forge_id, d.guid, d.name])?;
            }
        }

        tx.commit()?;
        Ok(())
    }

    pub fn set_mod_enabled(&self, mod_id: &str, enabled: bool) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "UPDATE mods SET enabled = ?1, updated_at = ?2 WHERE id = ?3",
            params![if enabled { 1 } else { 0 }, now_iso_utc(), mod_id],
        )?;
        Ok(())
    }

    pub fn set_mod_version(&self, mod_id: &str, version: &str) -> AppResult<()> {
        let clean = version.trim();
        if clean.is_empty() {
            return Err(crate::error::AppError::coded(
                "INVALID_INPUT",
                "Version cannot be empty.",
            ));
        }
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "UPDATE mods SET version = ?1, updated_at = ?2 WHERE id = ?3",
            params![clean, now_iso_utc(), mod_id],
        )?;
        Ok(())
    }

    pub fn delete_mod(&self, mod_id: &str) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute("DELETE FROM mods WHERE id = ?1", params![mod_id])?;
        Ok(())
    }

    pub fn find_mod_by_forge_id(&self, forge_id: i64) -> AppResult<Option<String>> {
        self.find_item_by_forge_id("mod", forge_id)
    }

    pub fn find_item_by_forge_id(&self, item_kind: &str, forge_id: i64) -> AppResult<Option<String>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.query_row(
            "SELECT id FROM mods WHERE item_kind = ?1 AND forge_id = ?2",
            params![item_kind, forge_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    /// Moves every file of `from_id` into `into_id` and removes the `from_id` entry.
    pub fn merge_mods(&self, into_id: &str, from_id: &str) -> AppResult<()> {
        let mut conn = self.conn.lock().expect("db mutex poisoned");
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE OR IGNORE mod_files SET mod_id = ?1 WHERE mod_id = ?2",
            params![into_id, from_id],
        )?;
        let mut layers = std::collections::BTreeSet::new();
        for id in [into_id, from_id] {
            let json: String = tx.query_row(
                "SELECT layers_json FROM mods WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )?;
            layers.extend(serde_json::from_str::<Vec<String>>(&json)?);
        }
        tx.execute(
            "UPDATE mods SET layers_json = ?1, updated_at = ?2 WHERE id = ?3",
            params![serde_json::to_string(&layers)?, now_iso_utc(), into_id],
        )?;
        tx.execute("DELETE FROM mods WHERE id = ?1", params![from_id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn relink_mod_metadata(
        &self,
        mod_id: &str,
        forge_id: i64,
        guid: Option<&str>,
        name: &str,
        slug: &str,
        author: &str,
        version: &str,
        version_id: i64,
        summary: Option<&str>,
        thumbnail_url: Option<&str>,
        detail_url: Option<&str>,
        spt_constraint: Option<&str>,
        fika_compat: Option<&str>,
        deps: &[ModDependencyRecord],
    ) -> AppResult<()> {
        let mut conn = self.conn.lock().expect("db mutex poisoned");
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE mods SET
                item_kind = 'mod',
                forge_id = ?1,
                guid = ?2,
                name = ?3,
                slug = ?4,
                author = ?5,
                version = ?6,
                version_id = ?7,
                summary = ?8,
                thumbnail_url = ?9,
                detail_url = ?10,
                spt_constraint = ?11,
                fika_compat = ?12,
                source = 'forge',
                updated_at = ?13
             WHERE id = ?14",
            params![
                forge_id,
                guid,
                name,
                slug,
                author,
                version,
                version_id,
                summary,
                thumbnail_url,
                detail_url,
                spt_constraint,
                fika_compat,
                now_iso_utc(),
                mod_id,
            ],
        )?;
        tx.execute(
            "DELETE FROM mod_dependencies WHERE mod_id = ?1",
            params![mod_id],
        )?;
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO mod_dependencies (mod_id, dep_forge_id, dep_guid, dep_name)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for d in deps {
                stmt.execute(params![mod_id, d.forge_id, d.guid, d.name])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn find_mod_by_guid(&self, guid: &str) -> AppResult<Option<String>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.query_row(
            "SELECT id FROM mods WHERE lower(guid) = lower(?1)",
            params![guid],
            |r| r.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn get_mod(&self, mod_id: &str) -> AppResult<Option<InstalledMod>> {
        Ok(self.list_mods()?.into_iter().find(|m| m.id == mod_id))
    }

    pub fn get_mod_files(&self, mod_id: &str) -> AppResult<Vec<ModFileRecord>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT rel_path, sha256, size, layer, is_config
             FROM mod_files WHERE mod_id = ?1 ORDER BY rel_path ASC",
        )?;
        let rows = stmt.query_map(params![mod_id], |r| {
            Ok(ModFileRecord {
                rel_path: r.get(0)?,
                sha256: r.get(1)?,
                size: r.get::<_, i64>(2)?.max(0) as u64,
                layer: r.get(3)?,
                is_config: r.get::<_, i64>(4)? != 0,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn file_owners_map(&self, exclude_mod_id: Option<&str>) -> AppResult<HashMap<String, (String, String, bool)>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT lower(f.rel_path), m.id, m.name, m.enabled
             FROM mod_files f
             JOIN mods m ON m.id = f.mod_id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)? != 0,
            ))
        })?;
        let mut map = HashMap::new();
        for row in rows {
            let (rel_lower, id, name, enabled) = row?;
            if exclude_mod_id == Some(id.as_str()) {
                continue;
            }
            // Prefer enabled owners when multiple mods share a path.
            let should_insert = match map.get(&rel_lower) {
                None => true,
                Some((_, _, prev_enabled)) => !prev_enabled && enabled,
            };
            if should_insert {
                map.insert(rel_lower, (id, name, enabled));
            }
        }
        Ok(map)
    }

    pub fn list_conflicts(&self) -> AppResult<Vec<ConflictEntry>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT f.rel_path, m.id, m.name, m.enabled
             FROM mod_files f
             JOIN mods m ON m.id = f.mod_id
             ORDER BY lower(f.rel_path), m.name",
        )?;
        let mut groups: HashMap<String, (String, Vec<String>, Vec<String>, usize)> =
            HashMap::new();
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)? != 0,
            ))
        })?;
        for row in rows {
            let (rel_path, mod_id, mod_name, enabled) = row?;
            let key = rel_path.to_ascii_lowercase();
            let entry = groups
                .entry(key)
                .or_insert_with(|| (rel_path, Vec::new(), Vec::new(), 0));
            if !entry.1.contains(&mod_id) {
                entry.1.push(mod_id);
                entry.2.push(mod_name);
                if enabled {
                    entry.3 += 1;
                }
            }
        }
        let mut out: Vec<ConflictEntry> = groups
            .into_values()
            .filter(|(_, ids, _, _)| ids.len() >= 2)
            .map(|(rel_path, mod_ids, mod_names, enabled_count)| ConflictEntry {
                rel_path,
                mod_ids,
                mod_names,
                active: enabled_count >= 2,
            })
            .collect();
        out.sort_by(|a, b| b.active.cmp(&a.active).then_with(|| a.rel_path.cmp(&b.rel_path)));
        Ok(out)
    }

    pub fn list_mods(&self) -> AppResult<Vec<InstalledMod>> {
        let conflicts = self.list_conflicts()?;
        let mut conflict_paths_by_mod: HashMap<String, Vec<String>> = HashMap::new();
        for c in &conflicts {
            if c.active {
                for id in &c.mod_ids {
                    conflict_paths_by_mod
                        .entry(id.clone())
                        .or_default()
                        .push(c.rel_path.clone());
                }
            }
        }

        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut deps_by_mod: HashMap<String, Vec<ModDependencyRecord>> = HashMap::new();
        {
            let mut stmt = conn.prepare(
                "SELECT mod_id, dep_forge_id, dep_guid, dep_name FROM mod_dependencies ORDER BY dep_name",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    ModDependencyRecord {
                        forge_id: r.get(1)?,
                        guid: r.get(2)?,
                        name: r.get(3)?,
                    },
                ))
            })?;
            for row in rows {
                let (mid, dep) = row?;
                deps_by_mod.entry(mid).or_default().push(dep);
            }
        }

        let mut file_counts: HashMap<String, usize> = HashMap::new();
        {
            let mut stmt =
                conn.prepare("SELECT mod_id, COUNT(*) FROM mod_files GROUP BY mod_id")?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
            for row in rows {
                let (mid, cnt) = row?;
                file_counts.insert(mid, cnt.max(0) as usize);
            }
        }

        let mut stmt = conn.prepare(
            "SELECT id, item_kind, forge_id, guid, name, slug, author, version, version_id,
                    summary, thumbnail_url, detail_url, spt_constraint, fika_compat,
                    layers_json, enabled, source, installed_at, updated_at
             FROM mods
             ORDER BY lower(name) ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            let id: String = r.get(0)?;
            let layers_json: String = r.get(14)?;
            let layers: Vec<String> = serde_json::from_str(&layers_json).unwrap_or_default();
            Ok(InstalledMod {
                file_count: *file_counts.get(&id).unwrap_or(&0),
                dependencies: deps_by_mod.remove(&id).unwrap_or_default(),
                conflicts: conflict_paths_by_mod.remove(&id).unwrap_or_default(),
                spt_compat: "unknown".to_string(),
                id,
                item_kind: r.get(1)?,
                forge_id: r.get(2)?,
                guid: r.get(3)?,
                name: r.get(4)?,
                slug: r.get(5)?,
                author: r.get(6)?,
                version: r.get(7)?,
                version_id: r.get(8)?,
                summary: r.get(9)?,
                thumbnail_url: r.get(10)?,
                detail_url: r.get(11)?,
                spt_constraint: r.get(12)?,
                fika_compat: r.get(13)?,
                layers,
                enabled: r.get::<_, i64>(15)? != 0,
                source: r.get(16)?,
                installed_at: r.get(17)?,
                updated_at: r.get(18)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn installed_forge_ids_and_guids(&self) -> AppResult<(HashSet<i64>, HashSet<String>)> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare("SELECT forge_id, guid FROM mods WHERE item_kind = 'mod'")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<String>>(1)?)))?;
        let mut ids = HashSet::new();
        let mut guids = HashSet::new();
        for row in rows {
            let (fid, guid) = row?;
            if let Some(id) = fid {
                ids.insert(id);
            }
            if let Some(g) = guid {
                guids.insert(g.to_ascii_lowercase());
            }
        }
        Ok((ids, guids))
    }

    pub fn list_profiles(&self) -> AppResult<Vec<ModProfile>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, name, description, enabled_mod_ids_json, created_at, updated_at
             FROM profiles ORDER BY lower(name) ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            let ids_json: String = r.get(3)?;
            let enabled_mod_ids: Vec<String> = serde_json::from_str(&ids_json).unwrap_or_default();
            Ok(ModProfile {
                id: r.get(0)?,
                name: r.get(1)?,
                description: r.get(2)?,
                enabled_mod_ids,
                created_at: r.get(4)?,
                updated_at: r.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn save_profile(
        &self,
        name: &str,
        description: Option<&str>,
        enabled_mod_ids: &[String],
    ) -> AppResult<ModProfile> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(crate::error::AppError::coded(
                "INVALID_INPUT",
                "Profile name cannot be empty.",
            ));
        }
        let json = serde_json::to_string(enabled_mod_ids)?;
        let now = now_iso_utc();
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "INSERT INTO profiles (name, description, enabled_mod_ids_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?4)
             ON CONFLICT(name) DO UPDATE SET
                description = excluded.description,
                enabled_mod_ids_json = excluded.enabled_mod_ids_json,
                updated_at = excluded.updated_at",
            params![trimmed, description, json, now],
        )?;
        let profile = conn.query_row(
            "SELECT id, name, description, enabled_mod_ids_json, created_at, updated_at
             FROM profiles WHERE name = ?1",
            params![trimmed],
            |r| {
                let ids_json: String = r.get(3)?;
                let ids: Vec<String> = serde_json::from_str(&ids_json).unwrap_or_default();
                Ok(ModProfile {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    description: r.get(2)?,
                    enabled_mod_ids: ids,
                    created_at: r.get(4)?,
                    updated_at: r.get(5)?,
                })
            },
        )?;
        Ok(profile)
    }

    pub fn delete_profile(&self, profile_id: i64) -> AppResult<()> {
        let active = self
            .get_setting("active_profile_id")?
            .and_then(|v| v.parse::<i64>().ok());
        {
            let conn = self.conn.lock().expect("db mutex poisoned");
            conn.execute("DELETE FROM profiles WHERE id = ?1", params![profile_id])?;
        }
        if active == Some(profile_id) {
            self.set_active_profile_id(None)?;
        }
        Ok(())
    }

    pub fn update_profile(
        &self,
        profile_id: i64,
        name: &str,
        description: Option<&str>,
        enabled_mod_ids: &[String],
    ) -> AppResult<ModProfile> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(crate::error::AppError::coded(
                "INVALID_INPUT",
                "Build name cannot be empty.",
            ));
        }
        let json = serde_json::to_string(enabled_mod_ids)?;
        let now = now_iso_utc();
        let conn = self.conn.lock().expect("db mutex poisoned");
        let name_taken: Option<i64> = conn
            .query_row(
                "SELECT id FROM profiles WHERE name = ?1 AND id != ?2",
                params![trimmed, profile_id],
                |r| r.get(0),
            )
            .optional()?;
        if name_taken.is_some() {
            return Err(crate::error::AppError::coded(
                "INVALID_INPUT",
                format!("A build named \"{trimmed}\" already exists."),
            ));
        }
        let updated = conn.execute(
            "UPDATE profiles
             SET name = ?1, description = ?2, enabled_mod_ids_json = ?3, updated_at = ?4
             WHERE id = ?5",
            params![trimmed, description, json, now, profile_id],
        )?;
        if updated == 0 {
            return Err(crate::error::AppError::coded("NOT_FOUND", "Build not found."));
        }
        let profile = conn.query_row(
            "SELECT id, name, description, enabled_mod_ids_json, created_at, updated_at
             FROM profiles WHERE id = ?1",
            params![profile_id],
            |r| {
                let ids_json: String = r.get(3)?;
                let ids: Vec<String> = serde_json::from_str(&ids_json).unwrap_or_default();
                Ok(ModProfile {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    description: r.get(2)?,
                    enabled_mod_ids: ids,
                    created_at: r.get(4)?,
                    updated_at: r.get(5)?,
                })
            },
        )?;
        Ok(profile)
    }

    pub fn enabled_dependents(&self, target_mod_id: &str) -> AppResult<Vec<String>> {
        let mods = self.list_mods()?;
        let Some(target) = mods.iter().find(|m| m.id == target_mod_id) else {
            return Ok(Vec::new());
        };
        let target_guid = target.guid.as_deref().map(|g| g.to_ascii_lowercase());
        let mut dependents = Vec::new();
        for m in &mods {
            if !m.enabled || m.id == target_mod_id {
                continue;
            }
            let depends = m.dependencies.iter().any(|d| {
                (target.forge_id.is_some() && d.forge_id == target.forge_id)
                    || (target_guid.is_some()
                        && d.guid
                            .as_deref()
                            .map(|g| g.to_ascii_lowercase())
                            == target_guid)
            });
            if depends {
                dependents.push(m.name.clone());
            }
        }
        Ok(dependents)
    }
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn now_iso_utc() -> String {
    // Simple RFC3339-like UTC timestamp without pulling chrono.
    let secs = now_unix();
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}Z")
}

// Howard Hinnant's civil_from_days algorithm (Unix epoch 1970-01-01 = day 0).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_v1_schema_and_stores_profiles_and_addon_ids() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("legacy.sqlite");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "
                CREATE TABLE mods (
                    id TEXT PRIMARY KEY,
                    forge_id INTEGER UNIQUE,
                    guid TEXT,
                    name TEXT NOT NULL,
                    slug TEXT,
                    author TEXT,
                    version TEXT NOT NULL,
                    version_id INTEGER,
                    summary TEXT,
                    thumbnail_url TEXT,
                    detail_url TEXT,
                    spt_constraint TEXT,
                    fika_compat TEXT,
                    layers_json TEXT NOT NULL,
                    enabled INTEGER NOT NULL DEFAULT 1,
                    source TEXT NOT NULL,
                    installed_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );
                INSERT INTO mods VALUES (
                    'forge-1', 1, 'com.old.one', 'Old Mod', 'old-mod', 'Auth', '1.0.0', 10,
                    NULL, NULL, NULL, '4.1.x', NULL, '[\"plugin\"]', 1, 'forge',
                    '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'
                );
                ",
            )
            .unwrap();
        }

        let db = Database::open(&path).unwrap();
        let list = db.list_mods().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].item_kind, "mod");

        // Addon with forge_id = 1 must coexist with mod forge_id = 1.
        let addon = InstalledMod {
            id: "addon-1".to_string(),
            item_kind: "addon".to_string(),
            forge_id: Some(1),
            guid: None,
            name: "Addon One".to_string(),
            slug: Some("addon-one".to_string()),
            author: Some("Auth".to_string()),
            version: "0.2.0".to_string(),
            version_id: Some(20),
            summary: None,
            thumbnail_url: None,
            detail_url: None,
            spt_constraint: None,
            fika_compat: None,
            layers: vec!["server".to_string()],
            file_count: 0,
            enabled: true,
            source: "forge".to_string(),
            installed_at: now_iso_utc(),
            updated_at: now_iso_utc(),
            dependencies: Vec::new(),
            conflicts: Vec::new(),
            spt_compat: "unknown".to_string(),
        };
        db.upsert_mod_with_files(&addon, &[], &[]).unwrap();
        assert_eq!(db.list_mods().unwrap().len(), 2);

        let prof = db
            .save_profile("Solo", Some("Default"), &["forge-1".to_string()])
            .unwrap();
        assert_eq!(prof.enabled_mod_ids, vec!["forge-1".to_string()]);
        assert_eq!(db.list_profiles().unwrap().len(), 1);
        db.set_active_profile_id(Some(prof.id)).unwrap();
        assert_eq!(db.load_settings().unwrap().active_profile_id, Some(prof.id));
        let updated = db
            .update_profile(prof.id, "Solo v2", Some("Updated"), &["forge-1".to_string(), "addon-1".to_string()])
            .unwrap();
        assert_eq!(updated.name, "Solo v2");
        assert_eq!(updated.enabled_mod_ids.len(), 2);
        db.delete_profile(prof.id).unwrap();
        assert!(db.list_profiles().unwrap().is_empty());
        assert_eq!(db.load_settings().unwrap().active_profile_id, None);

        // Verify Forge request telemetry & cooldown persistence.
        db.record_forge_request(false).unwrap();
        db.record_forge_request(true).unwrap();
        let (per_min, uncached_day) = db.forge_usage_counts().unwrap();
        assert_eq!(per_min, 2);
        assert_eq!(uncached_day, 1);

        let future = now_unix() + 600;
        db.set_forge_cooldown(future, "429").unwrap();
        assert_eq!(db.get_forge_cooldown().unwrap(), Some((future, "429".to_string())));

        // Clearing API cache must not wipe rate-limit telemetry or active cooldown.
        db.clear_api_cache().unwrap();
        let (per_min_after, uncached_after) = db.forge_usage_counts().unwrap();
        assert_eq!(per_min_after, 2);
        assert_eq!(uncached_after, 1);
        assert_eq!(db.get_forge_cooldown().unwrap(), Some((future, "429".to_string())));

        db.clear_forge_cooldown().unwrap();
        assert_eq!(db.get_forge_cooldown().unwrap(), None);
    }
}
