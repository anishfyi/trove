//! Unified SQLite WAL storage layer implementing both the deep Memory Graph engine
//! and the backward-compatible Trove Library API.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::dream::{
    detect_pairwise_links, is_expired, is_valid_at, parse_ts, retention_score,
    synthesize_inferences, synthesize_profile, DeterministicExtractor, DreamExtractor,
};
use crate::embed::{
    cosine_similarity, decode_embedding, quantize_i8, tokenize_hybrid, Embedder,
    LocalHybridEmbedder,
};
use crate::error::{MemoryError, MemoryResult};
use crate::ingest::{chunk_document, ChunkOptions, IngestResult, SourceType};
use crate::model::*;

const SEED_JSON: &str = include_str!("../seed/library.json");

const SCHEMA: &str = "
PRAGMA foreign_keys = ON;

-- ---------------------------------------------------------------------------
-- Backward-compatible Trove Library tables
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS books (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    subtitle TEXT NOT NULL DEFAULT '',
    color TEXT NOT NULL DEFAULT 'blue',
    position INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS chapters (
    id TEXT PRIMARY KEY,
    book_id TEXT NOT NULL REFERENCES books(id),
    title TEXT NOT NULL,
    position INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS entries (
    id TEXT PRIMARY KEY,
    chapter_id TEXT NOT NULL REFERENCES chapters(id),
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    statement TEXT NOT NULL DEFAULT '',
    body TEXT NOT NULL DEFAULT '',
    reason TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL,
    source_title TEXT NOT NULL DEFAULT '',
    source_url TEXT NOT NULL DEFAULT '',
    tags TEXT NOT NULL DEFAULT '[]',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1,
    superseded_by TEXT
);

CREATE TABLE IF NOT EXISTS revisions (
    entry_id TEXT NOT NULL REFERENCES entries(id),
    version INTEGER NOT NULL,
    snapshot_json TEXT NOT NULL,
    recorded_at TEXT NOT NULL,
    PRIMARY KEY (entry_id, version)
);

CREATE TABLE IF NOT EXISTS links (
    from_id TEXT NOT NULL REFERENCES entries(id),
    to_id TEXT NOT NULL REFERENCES entries(id),
    kind TEXT NOT NULL,
    created_at TEXT NOT NULL,
    PRIMARY KEY (from_id, to_id, kind)
);

CREATE VIRTUAL TABLE IF NOT EXISTS entries_fts USING fts5(
    title,
    statement,
    body,
    reason,
    tags,
    book_title,
    chapter_title,
    entry_id UNINDEXED
);

-- ---------------------------------------------------------------------------
-- Deep Memory Graph, Documents, Embeddings, Profile & Sync tables
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS namespaces (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    org_context TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS memories (
    id TEXT PRIMARY KEY,
    namespace TEXT NOT NULL REFERENCES namespaces(id),
    class TEXT NOT NULL,
    title TEXT NOT NULL,
    content TEXT NOT NULL DEFAULT '',
    statement TEXT NOT NULL DEFAULT '',
    reason TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'active',
    is_latest INTEGER NOT NULL DEFAULT 1,
    is_inferred INTEGER NOT NULL DEFAULT 0,
    is_forgotten INTEGER NOT NULL DEFAULT 0,
    confidence REAL NOT NULL DEFAULT 0.9,
    importance REAL NOT NULL DEFAULT 0.5,
    valid_from TEXT,
    valid_until TEXT,
    forget_after TEXT,
    decay_half_life_days REAL NOT NULL DEFAULT 180.0,
    access_count INTEGER NOT NULL DEFAULT 0,
    last_accessed_at TEXT,
    tags_json TEXT NOT NULL DEFAULT '[]',
    metadata_json TEXT NOT NULL DEFAULT '{}',
    source_title TEXT NOT NULL DEFAULT '',
    source_url TEXT NOT NULL DEFAULT '',
    version INTEGER NOT NULL DEFAULT 1,
    superseded_by TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_memories_ns_latest
    ON memories(namespace, is_latest, is_forgotten);
CREATE INDEX IF NOT EXISTS idx_memories_class
    ON memories(namespace, class);

CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts5(
    title,
    statement,
    content,
    reason,
    tags,
    class,
    memory_id UNINDEXED,
    namespace UNINDEXED
);

CREATE TABLE IF NOT EXISTS memory_embeddings (
    memory_id TEXT PRIMARY KEY REFERENCES memories(id) ON DELETE CASCADE,
    namespace TEXT NOT NULL,
    model TEXT NOT NULL,
    dim INTEGER NOT NULL,
    vector_blob BLOB NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_memory_embeddings_ns
    ON memory_embeddings(namespace);

CREATE TABLE IF NOT EXISTS memory_edges (
    id TEXT PRIMARY KEY,
    namespace TEXT NOT NULL,
    from_id TEXT NOT NULL REFERENCES memories(id) ON DELETE CASCADE,
    to_id TEXT NOT NULL REFERENCES memories(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    weight REAL NOT NULL DEFAULT 1.0,
    rationale TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    UNIQUE(from_id, to_id, kind)
);

CREATE INDEX IF NOT EXISTS idx_memory_edges_ns ON memory_edges(namespace);
CREATE INDEX IF NOT EXISTS idx_memory_edges_from ON memory_edges(from_id);
CREATE INDEX IF NOT EXISTS idx_memory_edges_to ON memory_edges(to_id);

CREATE TABLE IF NOT EXISTS documents (
    id TEXT PRIMARY KEY,
    namespace TEXT NOT NULL REFERENCES namespaces(id),
    title TEXT NOT NULL,
    source_type TEXT NOT NULL,
    source_url TEXT NOT NULL DEFAULT '',
    content TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    metadata_json TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_documents_ns_hash ON documents(namespace, content_hash);

CREATE TABLE IF NOT EXISTS chunks (
    id TEXT PRIMARY KEY,
    document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    namespace TEXT NOT NULL,
    chunk_index INTEGER NOT NULL,
    heading_path TEXT NOT NULL DEFAULT '',
    content TEXT NOT NULL,
    char_start INTEGER NOT NULL DEFAULT 0,
    char_end INTEGER NOT NULL DEFAULT 0,
    token_estimate INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_chunks_doc ON chunks(document_id);
CREATE INDEX IF NOT EXISTS idx_chunks_ns ON chunks(namespace);

CREATE VIRTUAL TABLE IF NOT EXISTS chunks_fts USING fts5(
    heading_path,
    content,
    chunk_id UNINDEXED,
    document_id UNINDEXED,
    namespace UNINDEXED
);

CREATE TABLE IF NOT EXISTS chunk_embeddings (
    chunk_id TEXT PRIMARY KEY REFERENCES chunks(id) ON DELETE CASCADE,
    namespace TEXT NOT NULL,
    model TEXT NOT NULL,
    dim INTEGER NOT NULL,
    vector_blob BLOB NOT NULL
);

CREATE TABLE IF NOT EXISTS user_profiles (
    namespace TEXT PRIMARY KEY REFERENCES namespaces(id),
    static_facts_json TEXT NOT NULL DEFAULT '[]',
    dynamic_context_json TEXT NOT NULL DEFAULT '[]',
    buckets_json TEXT NOT NULL DEFAULT '{}',
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sync_changelog (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    op TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    namespace TEXT NOT NULL DEFAULT 'default',
    payload_json TEXT NOT NULL,
    node_id TEXT NOT NULL,
    hlc_ts TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sync_changelog_ns ON sync_changelog(namespace, seq);

CREATE TABLE IF NOT EXISTS sync_applied (
    node_id TEXT NOT NULL,
    remote_seq INTEGER NOT NULL,
    applied_at TEXT NOT NULL,
    PRIMARY KEY (node_id, remote_seq)
);
";

const CARD_COLS: &str = "
    e.id, c.book_id, b.title, e.chapter_id, c.title, e.kind, e.title,
    e.statement, e.reason, e.status, e.tags, e.source_title, e.source_url,
    e.updated_at, e.version, e.superseded_by";

const CARD_JOINS: &str = "
    FROM entries e
    JOIN chapters c ON c.id = e.chapter_id
    JOIN books b ON b.id = c.book_id";

#[derive(Deserialize)]
struct SeedFile {
    description: String,
    books: Vec<SeedBook>,
}

#[derive(Deserialize)]
struct SeedBook {
    id: String,
    title: String,
    #[serde(default)]
    subtitle: String,
    #[serde(default = "seed_color")]
    color: String,
    chapters: Vec<SeedChapter>,
}

fn seed_color() -> String {
    "blue".to_string()
}

#[derive(Deserialize)]
struct SeedChapter {
    id: String,
    title: String,
    entries: Vec<SeedEntry>,
}

#[derive(Deserialize)]
struct SeedEntry {
    id: String,
    kind: String,
    status: String,
    title: String,
    #[serde(default)]
    statement: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    reason: String,
    #[serde(default)]
    source_title: String,
    #[serde(default)]
    source_url: String,
    #[serde(default)]
    tags: Vec<String>,
}

/// Primary unified storage engine backed by SQLite WAL.
pub struct MemoryStore {
    conn: Connection,
    node_id: String,
    embedder: Arc<dyn Embedder>,
}

fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn slug(text: &str) -> String {
    let mut out = String::new();
    let mut last_dash = true;
    for ch in text.chars().flat_map(char::to_lowercase) {
        if ch.is_alphanumeric() {
            out.push(ch);
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
        if out.len() >= 48 {
            break;
        }
    }
    out.trim_end_matches('-').to_string()
}

fn unique_id(conn: &Connection, table: &str, base: &str) -> MemoryResult<String> {
    for _ in 0..16 {
        let candidate = format!("{base}-{}", &Uuid::new_v4().simple().to_string()[..8]);
        let sql = format!("SELECT 1 FROM {table} WHERE id = ?1");
        let exists: Option<i64> = conn
            .query_row(&sql, [&candidate], |r| r.get(0))
            .optional()?;
        if exists.is_none() {
            return Ok(candidate);
        }
    }
    Err(MemoryError::storage("failed to generate unique id"))
}

fn parse_tags(raw: &str) -> Vec<String> {
    serde_json::from_str(raw).unwrap_or_default()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut s = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

pub fn build_fts_query(query: &str) -> String {
    let mut terms: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_string())
        .collect();
    if terms.is_empty() {
        return String::new();
    }
    let mut seen = HashSet::new();
    let mut quoted = Vec::new();
    for t in terms.drain(..) {
        let key = t.to_ascii_lowercase();
        if seen.insert(key) {
            let escaped = t.replace('"', "\"\"");
            quoted.push(format!("\"{escaped}\""));
        }
    }
    quoted.join(" OR ")
}

fn build_memory_fts_query(query: &str) -> String {
    let mut seen = HashSet::new();
    let mut parts = Vec::new();
    for tok in tokenize_hybrid(query) {
        if seen.insert(tok.clone()) {
            let escaped = tok.replace('"', "\"\"");
            parts.push(format!("\"{escaped}\""));
        }
    }
    if parts.is_empty() {
        return build_fts_query(query);
    }
    parts.join(" OR ")
}

pub fn serialize_recall_record(
    title: &str,
    statement: &str,
    reason: &str,
    source_url: &str,
    status: &str,
) -> String {
    format!("{title}\n{statement}\nReason: {reason}\nSource: {source_url}\nStatus: {status}\n\n")
}

impl MemoryStore {
    /// Open or create a persistent SQLite WAL database at `path`.
    pub fn open(path: &Path) -> MemoryResult<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        Self::init(conn, None)
    }

    /// Open an ephemeral in-memory SQLite database.
    pub fn open_memory() -> MemoryResult<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init(conn, None)
    }

    /// Override the Lamport sync node identifier.
    pub fn with_node_id(mut self, node_id: impl Into<String>) -> MemoryResult<Self> {
        let id = node_id.into();
        validate_id("node_id", &id)?;
        self.conn.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES ('node_id', ?1)",
            [&id],
        )?;
        self.node_id = id;
        Ok(self)
    }

    /// Plug in a custom `Embedder` (e.g. Ollama, OpenAI, or custom local model).
    pub fn with_embedder(mut self, embedder: Arc<dyn Embedder>) -> Self {
        self.embedder = embedder;
        self
    }

    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    fn init(conn: Connection, custom_node_id: Option<String>) -> MemoryResult<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        conn.execute_batch(SCHEMA)?;

        let node_id = match custom_node_id {
            Some(id) => {
                conn.execute(
                    "INSERT OR REPLACE INTO meta (key, value) VALUES ('node_id', ?1)",
                    [&id],
                )?;
                id
            }
            None => {
                let existing: Option<String> = conn
                    .query_row("SELECT value FROM meta WHERE key = 'node_id'", [], |r| {
                        r.get(0)
                    })
                    .optional()?;
                match existing {
                    Some(id) => id,
                    None => {
                        let id = format!("node-{}", &Uuid::new_v4().simple().to_string()[..12]);
                        conn.execute(
                            "INSERT OR IGNORE INTO meta (key, value) VALUES ('node_id', ?1)",
                            [&id],
                        )?;
                        id
                    }
                }
            }
        };

        let ts = now_iso();
        conn.execute(
            "INSERT OR IGNORE INTO namespaces (id, name, description, org_context, created_at)
             VALUES (?1, 'Default', 'Default knowledge namespace', '', ?2)",
            params![DEFAULT_NAMESPACE, ts],
        )?;

        Ok(Self {
            conn,
            node_id,
            embedder: Arc::new(LocalHybridEmbedder::new()),
        })
    }

    // -----------------------------------------------------------------------
    // Multi-tenant Namespace operations
    // -----------------------------------------------------------------------

    pub fn create_namespace(&mut self, input: &NamespaceInput) -> MemoryResult<Namespace> {
        if input.name.trim().is_empty() {
            return Err(MemoryError::validation("namespace name is required"));
        }
        let id = match &input.id {
            Some(explicit) => {
                validate_id("namespace.id", explicit)?;
                explicit.clone()
            }
            None => {
                let base = slug(&input.name);
                let base = if base.is_empty() {
                    "ns".to_string()
                } else {
                    base
                };
                unique_id(&self.conn, "namespaces", &base)?
            }
        };
        let exists: Option<i64> = self
            .conn
            .query_row("SELECT 1 FROM namespaces WHERE id = ?1", [&id], |r| {
                r.get(0)
            })
            .optional()?;
        if exists.is_some() {
            return Err(MemoryError::conflict(
                "duplicate_namespace",
                format!("namespace '{id}' already exists"),
            ));
        }
        let ts = now_iso();
        let ns = Namespace {
            id: id.clone(),
            name: input.name.trim().to_string(),
            description: input.description.clone(),
            org_context: input.org_context.clone(),
            created_at: ts,
        };
        self.conn.execute(
            "INSERT INTO namespaces (id, name, description, org_context, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                ns.id,
                ns.name,
                ns.description,
                ns.org_context,
                ns.created_at
            ],
        )?;
        Self::log_sync_tx(
            &self.conn,
            &self.node_id,
            "upsert",
            "namespace",
            &ns.id,
            &ns.id,
            &serde_json::to_value(&ns)?,
        )?;
        Ok(ns)
    }

    pub fn ensure_namespace(&mut self, namespace: &str) -> MemoryResult<Namespace> {
        validate_id("namespace", namespace)?;
        if let Some(existing) = self.get_namespace_opt(namespace)? {
            return Ok(existing);
        }
        let ts = now_iso();
        let ns = Namespace {
            id: namespace.to_string(),
            name: namespace.to_string(),
            description: String::new(),
            org_context: String::new(),
            created_at: ts,
        };
        self.conn.execute(
            "INSERT OR IGNORE INTO namespaces (id, name, description, org_context, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                ns.id,
                ns.name,
                ns.description,
                ns.org_context,
                ns.created_at
            ],
        )?;
        Self::log_sync_tx(
            &self.conn,
            &self.node_id,
            "upsert",
            "namespace",
            &ns.id,
            &ns.id,
            &serde_json::to_value(&ns)?,
        )?;
        Ok(ns)
    }

    fn get_namespace_opt(&self, id: &str) -> MemoryResult<Option<Namespace>> {
        self.conn
            .query_row(
                "SELECT id, name, description, org_context, created_at FROM namespaces WHERE id = ?1",
                [id],
                |r| {
                    Ok(Namespace {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        description: r.get(2)?,
                        org_context: r.get(3)?,
                        created_at: r.get(4)?,
                    })
                },
            )
            .optional()
            .map_err(MemoryError::from)
    }

    pub fn get_namespace(&self, id: &str) -> MemoryResult<Namespace> {
        self.get_namespace_opt(id)?
            .ok_or_else(|| MemoryError::not_found(format!("namespace '{id}' not found")))
    }

    pub fn list_namespaces(&self) -> MemoryResult<Vec<Namespace>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, description, org_context, created_at FROM namespaces ORDER BY created_at, id",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Namespace {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    description: r.get(2)?,
                    org_context: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    // -----------------------------------------------------------------------
    // Deep Memory Graph CRUD & Lifecycle
    // -----------------------------------------------------------------------

    fn memory_from_row(row: &rusqlite::Row) -> rusqlite::Result<MemoryNode> {
        let class_raw: String = row.get("class")?;
        let class = MemoryClass::from_str(&class_raw).unwrap_or(MemoryClass::Fact);
        let tags_raw: String = row.get("tags_json")?;
        let meta_raw: String = row.get("metadata_json")?;
        Ok(MemoryNode {
            id: row.get("id")?,
            namespace: row.get("namespace")?,
            class,
            title: row.get("title")?,
            content: row.get("content")?,
            statement: row.get("statement")?,
            reason: row.get("reason")?,
            status: row.get("status")?,
            is_latest: row.get::<_, i64>("is_latest")? != 0,
            is_inferred: row.get::<_, i64>("is_inferred")? != 0,
            is_forgotten: row.get::<_, i64>("is_forgotten")? != 0,
            confidence: row.get("confidence")?,
            importance: row.get("importance")?,
            valid_from: row.get("valid_from")?,
            valid_until: row.get("valid_until")?,
            forget_after: row.get("forget_after")?,
            decay_half_life_days: row.get("decay_half_life_days")?,
            access_count: row.get("access_count")?,
            last_accessed_at: row.get("last_accessed_at")?,
            tags: parse_tags(&tags_raw),
            metadata_json: serde_json::from_str(&meta_raw)
                .unwrap_or_else(|_| serde_json::json!({})),
            source_title: row.get("source_title")?,
            source_url: row.get("source_url")?,
            version: row.get("version")?,
            superseded_by: row.get("superseded_by")?,
            created_at: row.get("created_at")?,
            updated_at: row.get("updated_at")?,
        })
    }

    fn memory_by_id_tx(conn: &Connection, id: &str) -> MemoryResult<Option<MemoryNode>> {
        conn.query_row(
            "SELECT * FROM memories WHERE id = ?1",
            [id],
            Self::memory_from_row,
        )
        .optional()
        .map_err(MemoryError::from)
    }

    fn index_memory_tx(
        conn: &Connection,
        embedder: &dyn Embedder,
        mem: &MemoryNode,
    ) -> MemoryResult<()> {
        conn.execute("DELETE FROM memories_fts WHERE memory_id = ?1", [&mem.id])?;
        conn.execute(
            "INSERT INTO memories_fts
             (title, statement, content, reason, tags, class, memory_id, namespace)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                mem.title,
                mem.statement,
                mem.content,
                mem.reason,
                mem.tags.join(" "),
                mem.class.as_str(),
                mem.id,
                mem.namespace,
            ],
        )?;

        let embed_text = format!(
            "{} {} {} {} {}",
            mem.title,
            mem.statement,
            mem.content,
            mem.reason,
            mem.tags.join(" ")
        );
        let vec = embedder.embed(&embed_text);
        let blob = quantize_i8(&vec);
        conn.execute(
            "INSERT OR REPLACE INTO memory_embeddings
             (memory_id, namespace, model, dim, vector_blob, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                mem.id,
                mem.namespace,
                embedder.model_id(),
                embedder.dim() as i64,
                blob,
                now_iso(),
            ],
        )?;
        Ok(())
    }

    fn log_sync_tx(
        conn: &Connection,
        node_id: &str,
        op: &str,
        entity_type: &str,
        entity_id: &str,
        namespace: &str,
        payload: &serde_json::Value,
    ) -> MemoryResult<i64> {
        conn.execute(
            "INSERT INTO sync_changelog
             (op, entity_type, entity_id, namespace, payload_json, node_id, hlc_ts)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                op,
                entity_type,
                entity_id,
                namespace,
                serde_json::to_string(payload)?,
                node_id,
                now_iso(),
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Store a new memory node, index it for FTS5 + dense vector search, log sync, and refresh profile.
    pub fn remember(&mut self, input: &MemoryInput) -> MemoryResult<MemoryNode> {
        validate_memory_input(input)?;
        self.ensure_namespace(&input.namespace)?;

        let id = match &input.id {
            Some(explicit) => {
                validate_id("memory.id", explicit)?;
                explicit.clone()
            }
            None => {
                let base = format!("{}:{}", input.namespace, slug(&input.title));
                let base = if base.ends_with(':') {
                    format!("{base}mem")
                } else {
                    base
                };
                unique_id(&self.conn, "memories", &base)?
            }
        };

        let ts = now_iso();
        let half_life = input
            .decay_half_life_days
            .unwrap_or_else(|| input.class.default_half_life_days());
        let statement = if input.statement.trim().is_empty() {
            input
                .content
                .lines()
                .next()
                .unwrap_or(&input.title)
                .trim()
                .to_string()
        } else {
            input.statement.trim().to_string()
        };
        let valid_from = input.valid_from.clone().or_else(|| Some(ts.clone()));

        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO memories
             (id, namespace, class, title, content, statement, reason, status,
              is_latest, is_inferred, is_forgotten, confidence, importance,
              valid_from, valid_until, forget_after, decay_half_life_days,
              access_count, last_accessed_at, tags_json, metadata_json,
              source_title, source_url, version, superseded_by, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                     1, ?9, 0, ?10, ?11,
                     ?12, ?13, ?14, ?15,
                     0, NULL, ?16, ?17,
                     ?18, ?19, 1, NULL, ?20, ?20)",
            params![
                id,
                input.namespace,
                input.class.as_str(),
                input.title.trim(),
                input.content,
                statement,
                input.reason,
                input.status,
                input.is_inferred as i64,
                input.confidence,
                input.importance,
                valid_from,
                input.valid_until,
                input.forget_after,
                half_life,
                serde_json::to_string(&input.tags)?,
                serde_json::to_string(&input.metadata_json)?,
                input.source_title,
                input.source_url,
                ts,
            ],
        )?;
        let node = Self::memory_by_id_tx(&tx, &id)?
            .ok_or_else(|| MemoryError::storage("inserted memory not found"))?;
        Self::index_memory_tx(&tx, self.embedder.as_ref(), &node)?;
        Self::log_sync_tx(
            &tx,
            &self.node_id,
            "upsert",
            "memory",
            &node.id,
            &node.namespace,
            &serde_json::to_value(&node)?,
        )?;
        tx.commit()?;

        self.rebuild_profile(&node.namespace)?;
        Ok(node)
    }

    pub fn get_memory(&self, id: &str) -> MemoryResult<MemoryNode> {
        Self::memory_by_id_tx(&self.conn, id)?
            .ok_or_else(|| MemoryError::not_found(format!("memory '{id}' not found")))
    }

    pub fn list_memories(
        &self,
        namespace: Option<&str>,
        include_superseded: bool,
        include_forgotten: bool,
    ) -> MemoryResult<Vec<MemoryNode>> {
        let mut stmt = self.conn.prepare(
            "SELECT * FROM memories
             WHERE (?1 IS NULL OR namespace = ?1)
               AND (?2 = 1 OR is_latest = 1)
               AND (?3 = 1 OR is_forgotten = 0)
             ORDER BY updated_at DESC, id ASC",
        )?;
        let rows = stmt
            .query_map(
                params![
                    namespace,
                    include_superseded as i64,
                    include_forgotten as i64
                ],
                Self::memory_from_row,
            )?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Update an existing memory with optimistic version locking (`expected_version`).
    pub fn update_memory(&mut self, id: &str, update: &MemoryUpdate) -> MemoryResult<MemoryNode> {
        let tx = self.conn.transaction()?;
        let cur = Self::memory_by_id_tx(&tx, id)?
            .ok_or_else(|| MemoryError::not_found(format!("memory '{id}' not found")))?;
        if cur.status == "superseded" || !cur.is_latest {
            return Err(MemoryError::invalid_transition(
                "superseded or non-latest memories cannot be updated in place",
            ));
        }
        if update.expected_version != cur.version {
            return Err(MemoryError::version_conflict(
                update.expected_version,
                cur.version,
            ));
        }

        let class = update.class.unwrap_or(cur.class);
        let title = update.title.clone().unwrap_or(cur.title);
        let content = update.content.clone().unwrap_or(cur.content);
        let statement = update.statement.clone().unwrap_or(cur.statement);
        let reason = update.reason.clone().unwrap_or(cur.reason);
        let status = update.status.clone().unwrap_or(cur.status);
        let confidence = update.confidence.unwrap_or(cur.confidence);
        let importance = update.importance.unwrap_or(cur.importance);
        let valid_until = match &update.valid_until {
            Some(v) => v.clone(),
            None => cur.valid_until,
        };
        let forget_after = match &update.forget_after {
            Some(v) => v.clone(),
            None => cur.forget_after,
        };
        let decay_half_life_days = update
            .decay_half_life_days
            .unwrap_or(cur.decay_half_life_days);
        let tags = update.tags.clone().unwrap_or(cur.tags);
        let metadata_json = update.metadata_json.clone().unwrap_or(cur.metadata_json);
        let source_title = update.source_title.clone().unwrap_or(cur.source_title);
        let source_url = update.source_url.clone().unwrap_or(cur.source_url);

        validate_memory_input(&MemoryInput {
            id: Some(id.to_string()),
            namespace: cur.namespace.clone(),
            class,
            title: title.clone(),
            content: content.clone(),
            statement: statement.clone(),
            reason: reason.clone(),
            status: status.clone(),
            is_inferred: cur.is_inferred,
            confidence,
            importance,
            valid_from: cur.valid_from.clone(),
            valid_until: valid_until.clone(),
            forget_after: forget_after.clone(),
            decay_half_life_days: Some(decay_half_life_days),
            tags: tags.clone(),
            metadata_json: metadata_json.clone(),
            source_title: source_title.clone(),
            source_url: source_url.clone(),
        })?;

        let ts = now_iso();
        tx.execute(
            "UPDATE memories SET
                class = ?1, title = ?2, content = ?3, statement = ?4, reason = ?5,
                status = ?6, confidence = ?7, importance = ?8, valid_until = ?9,
                forget_after = ?10, decay_half_life_days = ?11, tags_json = ?12,
                metadata_json = ?13, source_title = ?14, source_url = ?15,
                updated_at = ?16, version = version + 1
             WHERE id = ?17",
            params![
                class.as_str(),
                title.trim(),
                content,
                statement,
                reason,
                status,
                confidence,
                importance,
                valid_until,
                forget_after,
                decay_half_life_days,
                serde_json::to_string(&tags)?,
                serde_json::to_string(&metadata_json)?,
                source_title,
                source_url,
                ts,
                id,
            ],
        )?;
        let updated = Self::memory_by_id_tx(&tx, id)?
            .ok_or_else(|| MemoryError::storage("updated memory missing"))?;
        Self::index_memory_tx(&tx, self.embedder.as_ref(), &updated)?;
        Self::log_sync_tx(
            &tx,
            &self.node_id,
            "upsert",
            "memory",
            &updated.id,
            &updated.namespace,
            &serde_json::to_value(&updated)?,
        )?;
        tx.commit()?;

        self.rebuild_profile(&updated.namespace)?;
        Ok(updated)
    }

    /// Atomically supersede a memory node with a replacement node and emit an `Updates` edge.
    pub fn supersede_memory(
        &mut self,
        id: &str,
        replacement_input: &MemoryInput,
        expected_version: i64,
    ) -> MemoryResult<(MemoryNode, MemoryNode)> {
        validate_memory_input(replacement_input)?;
        let tx = self.conn.transaction()?;
        let prev = Self::memory_by_id_tx(&tx, id)?
            .ok_or_else(|| MemoryError::not_found(format!("memory '{id}' not found")))?;
        if prev.status == "superseded" || !prev.is_latest {
            return Err(MemoryError::invalid_transition(
                "memory has already been superseded",
            ));
        }
        if prev.version != expected_version {
            return Err(MemoryError::version_conflict(
                expected_version,
                prev.version,
            ));
        }
        if replacement_input.namespace != prev.namespace {
            return Err(MemoryError::validation(
                "replacement memory must belong to the same namespace",
            ));
        }

        let new_id = match &replacement_input.id {
            Some(explicit) => {
                validate_id("memory.id", explicit)?;
                explicit.clone()
            }
            None => {
                let base = format!("{}:{}", prev.namespace, slug(&replacement_input.title));
                unique_id(&tx, "memories", &base)?
            }
        };
        let ts = now_iso();
        let half_life = replacement_input
            .decay_half_life_days
            .unwrap_or_else(|| replacement_input.class.default_half_life_days());
        let statement = if replacement_input.statement.trim().is_empty() {
            replacement_input
                .content
                .lines()
                .next()
                .unwrap_or(&replacement_input.title)
                .trim()
                .to_string()
        } else {
            replacement_input.statement.trim().to_string()
        };

        tx.execute(
            "INSERT INTO memories
             (id, namespace, class, title, content, statement, reason, status,
              is_latest, is_inferred, is_forgotten, confidence, importance,
              valid_from, valid_until, forget_after, decay_half_life_days,
              access_count, last_accessed_at, tags_json, metadata_json,
              source_title, source_url, version, superseded_by, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                     1, ?9, 0, ?10, ?11,
                     ?12, ?13, ?14, ?15,
                     0, NULL, ?16, ?17,
                     ?18, ?19, 1, NULL, ?20, ?20)",
            params![
                new_id,
                prev.namespace,
                replacement_input.class.as_str(),
                replacement_input.title.trim(),
                replacement_input.content,
                statement,
                replacement_input.reason,
                replacement_input.status,
                replacement_input.is_inferred as i64,
                replacement_input.confidence,
                replacement_input.importance,
                replacement_input
                    .valid_from
                    .clone()
                    .or_else(|| Some(ts.clone())),
                replacement_input.valid_until,
                replacement_input.forget_after,
                half_life,
                serde_json::to_string(&replacement_input.tags)?,
                serde_json::to_string(&replacement_input.metadata_json)?,
                replacement_input.source_title,
                replacement_input.source_url,
                ts,
            ],
        )?;

        tx.execute(
            "UPDATE memories
             SET status = 'superseded', is_latest = 0, superseded_by = ?1,
                 valid_until = COALESCE(valid_until, ?2), updated_at = ?2, version = version + 1
             WHERE id = ?3",
            params![new_id, ts, id],
        )?;

        let edge_id = unique_id(&tx, "memory_edges", "edge")?;
        tx.execute(
            "INSERT OR IGNORE INTO memory_edges
             (id, namespace, from_id, to_id, kind, weight, rationale, created_at)
             VALUES (?1, ?2, ?3, ?4, 'updates', 1.0, 'explicit supersession', ?5)",
            params![edge_id, prev.namespace, new_id, id, ts],
        )?;

        let previous = Self::memory_by_id_tx(&tx, id)?
            .ok_or_else(|| MemoryError::storage("previous memory missing"))?;
        let replacement = Self::memory_by_id_tx(&tx, &new_id)?
            .ok_or_else(|| MemoryError::storage("replacement memory missing"))?;
        Self::index_memory_tx(&tx, self.embedder.as_ref(), &previous)?;
        Self::index_memory_tx(&tx, self.embedder.as_ref(), &replacement)?;
        Self::log_sync_tx(
            &tx,
            &self.node_id,
            "upsert",
            "memory",
            &previous.id,
            &previous.namespace,
            &serde_json::to_value(&previous)?,
        )?;
        Self::log_sync_tx(
            &tx,
            &self.node_id,
            "upsert",
            "memory",
            &replacement.id,
            &replacement.namespace,
            &serde_json::to_value(&replacement)?,
        )?;
        tx.commit()?;

        self.rebuild_profile(&replacement.namespace)?;
        Ok((previous, replacement))
    }

    pub fn forget_memory(&mut self, id: &str) -> MemoryResult<MemoryNode> {
        let tx = self.conn.transaction()?;
        let cur = Self::memory_by_id_tx(&tx, id)?
            .ok_or_else(|| MemoryError::not_found(format!("memory '{id}' not found")))?;
        let ts = now_iso();
        tx.execute(
            "UPDATE memories SET is_forgotten = 1, is_latest = 0, updated_at = ?1, version = version + 1
             WHERE id = ?2",
            params![ts, id],
        )?;
        let updated = Self::memory_by_id_tx(&tx, id)?
            .ok_or_else(|| MemoryError::storage("forgotten memory missing"))?;
        Self::log_sync_tx(
            &tx,
            &self.node_id,
            "upsert",
            "memory",
            &updated.id,
            &updated.namespace,
            &serde_json::to_value(&updated)?,
        )?;
        tx.commit()?;
        self.rebuild_profile(&cur.namespace)?;
        Ok(updated)
    }

    /// Approve a dream-inferred memory so it enters authoritative profile & recall.
    pub fn approve_inferred(&mut self, id: &str) -> MemoryResult<MemoryNode> {
        let tx = self.conn.transaction()?;
        let cur = Self::memory_by_id_tx(&tx, id)?
            .ok_or_else(|| MemoryError::not_found(format!("memory '{id}' not found")))?;
        if !cur.is_inferred {
            return Err(MemoryError::invalid_transition(
                "only inferred memories can be approved via approve_inferred",
            ));
        }
        let ts = now_iso();
        let boosted_conf = cur.confidence.max(0.9);
        tx.execute(
            "UPDATE memories
             SET status = 'accepted', is_forgotten = 0, is_latest = 1,
                 confidence = ?1, updated_at = ?2, version = version + 1
             WHERE id = ?3",
            params![boosted_conf, ts, id],
        )?;
        let updated = Self::memory_by_id_tx(&tx, id)?
            .ok_or_else(|| MemoryError::storage("approved memory missing"))?;
        Self::index_memory_tx(&tx, self.embedder.as_ref(), &updated)?;
        Self::log_sync_tx(
            &tx,
            &self.node_id,
            "upsert",
            "memory",
            &updated.id,
            &updated.namespace,
            &serde_json::to_value(&updated)?,
        )?;
        tx.commit()?;
        self.rebuild_profile(&updated.namespace)?;
        Ok(updated)
    }

    /// Decline a dream-inferred memory so it is excluded from active recall and profiles.
    pub fn decline_inferred(&mut self, id: &str) -> MemoryResult<MemoryNode> {
        let tx = self.conn.transaction()?;
        let cur = Self::memory_by_id_tx(&tx, id)?
            .ok_or_else(|| MemoryError::not_found(format!("memory '{id}' not found")))?;
        if !cur.is_inferred {
            return Err(MemoryError::invalid_transition(
                "only inferred memories can be declined via decline_inferred",
            ));
        }
        let ts = now_iso();
        tx.execute(
            "UPDATE memories
             SET status = 'declined', is_latest = 0, is_forgotten = 1,
                 updated_at = ?1, version = version + 1
             WHERE id = ?2",
            params![ts, id],
        )?;
        let updated = Self::memory_by_id_tx(&tx, id)?
            .ok_or_else(|| MemoryError::storage("declined memory missing"))?;
        Self::log_sync_tx(
            &tx,
            &self.node_id,
            "upsert",
            "memory",
            &updated.id,
            &updated.namespace,
            &serde_json::to_value(&updated)?,
        )?;
        tx.commit()?;
        self.rebuild_profile(&updated.namespace)?;
        Ok(updated)
    }

    /// Increment access reinforcement counter and touch `last_accessed_at`.
    pub fn touch_memory(&self, id: &str) -> MemoryResult<()> {
        self.conn.execute(
            "UPDATE memories SET access_count = access_count + 1, last_accessed_at = ?1 WHERE id = ?2",
            params![now_iso(), id],
        )?;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Memory Graph Edges, Lineage & GraphView
    // -----------------------------------------------------------------------

    pub fn add_edge(&mut self, input: &MemoryEdgeInput) -> MemoryResult<MemoryEdge> {
        if input.from_id == input.to_id {
            return Err(MemoryError::validation(
                "from_id and to_id must be different memories",
            ));
        }
        let from_mem = self.get_memory(&input.from_id)?;
        let to_mem = self.get_memory(&input.to_id)?;
        let namespace = if input.namespace.is_empty() {
            from_mem.namespace.clone()
        } else {
            input.namespace.clone()
        };
        if from_mem.namespace != to_mem.namespace {
            return Err(MemoryError::validation(
                "edges cannot span different namespaces",
            ));
        }
        let existing: Option<MemoryEdge> = self
            .conn
            .query_row(
                "SELECT id, namespace, from_id, to_id, kind, weight, rationale, created_at
                 FROM memory_edges WHERE from_id = ?1 AND to_id = ?2 AND kind = ?3",
                params![input.from_id, input.to_id, input.kind.as_str()],
                Self::edge_from_row,
            )
            .optional()?;
        if let Some(edge) = existing {
            return Ok(edge);
        }

        let id = unique_id(&self.conn, "memory_edges", "edge")?;
        let ts = now_iso();
        let weight = input.weight.unwrap_or(1.0).clamp(0.0, 1.0);
        let edge = MemoryEdge {
            id,
            namespace: namespace.clone(),
            from_id: input.from_id.clone(),
            to_id: input.to_id.clone(),
            kind: input.kind,
            weight,
            rationale: input.rationale.clone(),
            created_at: ts,
        };
        self.conn.execute(
            "INSERT INTO memory_edges
             (id, namespace, from_id, to_id, kind, weight, rationale, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                edge.id,
                edge.namespace,
                edge.from_id,
                edge.to_id,
                edge.kind.as_str(),
                edge.weight,
                edge.rationale,
                edge.created_at,
            ],
        )?;
        Self::log_sync_tx(
            &self.conn,
            &self.node_id,
            "upsert",
            "edge",
            &edge.id,
            &edge.namespace,
            &serde_json::to_value(&edge)?,
        )?;
        Ok(edge)
    }

    fn edge_from_row(row: &rusqlite::Row) -> rusqlite::Result<MemoryEdge> {
        let kind_raw: String = row.get(4)?;
        Ok(MemoryEdge {
            id: row.get(0)?,
            namespace: row.get(1)?,
            from_id: row.get(2)?,
            to_id: row.get(3)?,
            kind: EdgeKind::from_str(&kind_raw).unwrap_or(EdgeKind::References),
            weight: row.get(5)?,
            rationale: row.get(6)?,
            created_at: row.get(7)?,
        })
    }

    pub fn get_edges(&self, memory_id: &str) -> MemoryResult<Vec<MemoryEdge>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, namespace, from_id, to_id, kind, weight, rationale, created_at
             FROM memory_edges WHERE from_id = ?1 OR to_id = ?1 ORDER BY created_at, id",
        )?;
        let rows = stmt
            .query_map([memory_id], Self::edge_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Breadth-first graph lineage traversal from `memory_id` up to `max_depth` hops.
    pub fn get_lineage(&self, memory_id: &str, max_depth: usize) -> MemoryResult<Vec<LineageStep>> {
        let mut steps = Vec::new();
        let mut visited = HashSet::new();
        visited.insert(memory_id.to_string());
        let mut queue: VecDeque<(String, usize)> = VecDeque::new();
        queue.push_back((memory_id.to_string(), 0));

        while let Some((cur_id, depth)) = queue.pop_front() {
            if depth >= max_depth {
                continue;
            }
            let edges = self.get_edges(&cur_id)?;
            for edge in edges {
                let (neighbor_id, direction) = if edge.from_id == cur_id {
                    (edge.to_id.clone(), "outgoing".to_string())
                } else {
                    (edge.from_id.clone(), "incoming".to_string())
                };
                if !visited.insert(neighbor_id.clone()) {
                    continue;
                }
                if let Some(mem) = Self::memory_by_id_tx(&self.conn, &neighbor_id)? {
                    steps.push(LineageStep {
                        memory_id: mem.id.clone(),
                        title: mem.title.clone(),
                        edge_kind: edge.kind,
                        direction,
                        is_latest: mem.is_latest,
                    });
                    queue.push_back((neighbor_id, depth + 1));
                }
            }
        }
        Ok(steps)
    }

    pub fn get_graph(&self, namespace: &str) -> MemoryResult<GraphView> {
        let _ = self.get_namespace(namespace)?;
        let nodes = self.list_memories(Some(namespace), true, true)?;
        let mut stmt = self.conn.prepare(
            "SELECT id, namespace, from_id, to_id, kind, weight, rationale, created_at
             FROM memory_edges WHERE namespace = ?1 ORDER BY created_at, id",
        )?;
        let edges = stmt
            .query_map([namespace], Self::edge_from_row)?
            .collect::<Result<Vec<_>, _>>()?;

        let mut stats = GraphStats {
            node_count: nodes.len(),
            edge_count: edges.len(),
            ..GraphStats::default()
        };
        for n in &nodes {
            if n.is_latest {
                stats.latest_count += 1;
            }
            if n.is_inferred {
                stats.inferred_count += 1;
            }
            if n.is_forgotten {
                stats.forgotten_count += 1;
            }
            *stats
                .by_class
                .entry(n.class.as_str().to_string())
                .or_default() += 1;
        }
        for e in &edges {
            *stats
                .by_edge_kind
                .entry(e.kind.as_str().to_string())
                .or_default() += 1;
        }
        Ok(GraphView {
            namespace: namespace.to_string(),
            nodes,
            edges,
            stats,
        })
    }

    // -----------------------------------------------------------------------
    // Document Ingestion & Chunk Search
    // -----------------------------------------------------------------------

    pub fn ingest_document(&mut self, input: &DocumentInput) -> MemoryResult<IngestResult> {
        validate_id("namespace", &input.namespace)?;
        if input.title.trim().is_empty() {
            return Err(MemoryError::validation("document title is required"));
        }
        validate_source_url(&input.source_url)?;
        self.ensure_namespace(&input.namespace)?;

        let detected = SourceType::detect(&input.source_type, &input.title, &input.content);
        let content_hash = sha256_hex(input.content.as_bytes());
        let doc_id = match &input.id {
            Some(explicit) => {
                validate_id("document.id", explicit)?;
                explicit.clone()
            }
            None => {
                let base = format!("doc:{}", slug(&input.title));
                unique_id(&self.conn, "documents", &base)?
            }
        };
        let ts = now_iso();
        let doc = Document {
            id: doc_id.clone(),
            namespace: input.namespace.clone(),
            title: input.title.trim().to_string(),
            source_type: detected.as_str().to_string(),
            source_url: input.source_url.clone(),
            content: input.content.clone(),
            content_hash,
            metadata_json: input.metadata_json.clone(),
            created_at: ts.clone(),
            updated_at: ts.clone(),
        };

        let raw_chunks =
            chunk_document(detected, &doc.title, &doc.content, &ChunkOptions::default());
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM chunks_fts WHERE document_id = ?1", [&doc.id])?;
        tx.execute("DELETE FROM chunks WHERE document_id = ?1", [&doc.id])?;
        tx.execute(
            "INSERT OR REPLACE INTO documents
             (id, namespace, title, source_type, source_url, content, content_hash,
              metadata_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                doc.id,
                doc.namespace,
                doc.title,
                doc.source_type,
                doc.source_url,
                doc.content,
                doc.content_hash,
                serde_json::to_string(&doc.metadata_json)?,
                doc.created_at,
                doc.updated_at,
            ],
        )?;

        let mut chunks = Vec::with_capacity(raw_chunks.len());
        for rc in raw_chunks {
            let chunk_id = format!("{}:c{}", doc.id, rc.index);
            let chunk = Chunk {
                id: chunk_id,
                document_id: doc.id.clone(),
                namespace: doc.namespace.clone(),
                chunk_index: rc.index as i64,
                heading_path: rc.heading_path,
                content: rc.content,
                char_start: rc.char_start as i64,
                char_end: rc.char_end as i64,
                token_estimate: rc.token_estimate as i64,
                created_at: ts.clone(),
            };
            tx.execute(
                "INSERT INTO chunks
                 (id, document_id, namespace, chunk_index, heading_path, content,
                  char_start, char_end, token_estimate, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    chunk.id,
                    chunk.document_id,
                    chunk.namespace,
                    chunk.chunk_index,
                    chunk.heading_path,
                    chunk.content,
                    chunk.char_start,
                    chunk.char_end,
                    chunk.token_estimate,
                    chunk.created_at,
                ],
            )?;
            tx.execute(
                "INSERT INTO chunks_fts (heading_path, content, chunk_id, document_id, namespace)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    chunk.heading_path,
                    chunk.content,
                    chunk.id,
                    chunk.document_id,
                    chunk.namespace,
                ],
            )?;
            let vec = self
                .embedder
                .embed(&format!("{} {}", chunk.heading_path, chunk.content));
            let blob = quantize_i8(&vec);
            tx.execute(
                "INSERT OR REPLACE INTO chunk_embeddings
                 (chunk_id, namespace, model, dim, vector_blob)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    chunk.id,
                    chunk.namespace,
                    self.embedder.model_id(),
                    self.embedder.dim() as i64,
                    blob,
                ],
            )?;
            chunks.push(chunk);
        }

        Self::log_sync_tx(
            &tx,
            &self.node_id,
            "upsert",
            "document",
            &doc.id,
            &doc.namespace,
            &serde_json::to_value(&doc)?,
        )?;
        tx.commit()?;

        let dream = if input.run_dream {
            Some(self.dream_text(&doc.namespace, &doc.content, &doc.title)?)
        } else {
            None
        };

        Ok(IngestResult {
            document: doc,
            chunks,
            dream,
        })
    }

    pub fn search_chunks(
        &self,
        namespace: Option<&str>,
        query: &str,
        limit: usize,
    ) -> MemoryResult<Vec<ChunkHit>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let fts_q = build_memory_fts_query(query);
        let q_vec = self.embedder.embed(query);

        let mut bm25_ranks: HashMap<String, usize> = HashMap::new();
        if !fts_q.is_empty() {
            let mut stmt = self.conn.prepare(
                "SELECT chunk_id FROM chunks_fts
                 WHERE chunks_fts MATCH ?1 AND (?2 IS NULL OR namespace = ?2)
                 ORDER BY bm25(chunks_fts) ASC LIMIT 60",
            )?;
            let ids = stmt
                .query_map(params![fts_q, namespace], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            for (rank, id) in ids.into_iter().enumerate() {
                bm25_ranks.insert(id, rank + 1);
            }
        }

        let mut vec_scores: Vec<(String, f64)> = Vec::new();
        {
            let mut stmt = self.conn.prepare(
                "SELECT chunk_id, vector_blob FROM chunk_embeddings
                 WHERE (?1 IS NULL OR namespace = ?1)",
            )?;
            let rows = stmt.query_map(params![namespace], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
            })?;
            for row in rows {
                let (cid, blob) = row?;
                let v = decode_embedding(&blob);
                let sim = cosine_similarity(&q_vec, &v) as f64;
                if sim > 0.05 {
                    vec_scores.push((cid, sim));
                }
            }
        }
        vec_scores.sort_by(|a, b| b.1.total_cmp(&a.1));
        let vec_ranks: HashMap<String, usize> = vec_scores
            .iter()
            .enumerate()
            .map(|(i, (id, _))| (id.clone(), i + 1))
            .collect();

        let mut candidate_ids: HashSet<String> = bm25_ranks.keys().cloned().collect();
        for (id, _) in vec_scores.iter().take(60) {
            candidate_ids.insert(id.clone());
        }

        let mut scored: Vec<(String, f64)> = candidate_ids
            .into_iter()
            .map(|id| {
                let b = bm25_ranks
                    .get(&id)
                    .map(|&r| 1.0 / (60.0 + r as f64))
                    .unwrap_or(0.0);
                let v = vec_ranks
                    .get(&id)
                    .map(|&r| 1.0 / (60.0 + r as f64))
                    .unwrap_or(0.0);
                (id, b + v)
            })
            .collect();
        scored.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        let mut hits = Vec::new();
        for (cid, score) in scored.into_iter().take(limit) {
            let row = self
                .conn
                .query_row(
                    "SELECT c.id, c.document_id, c.namespace, c.chunk_index, c.heading_path,
                            c.content, c.char_start, c.char_end, c.token_estimate, c.created_at,
                            d.title
                     FROM chunks c JOIN documents d ON d.id = c.document_id
                     WHERE c.id = ?1",
                    [&cid],
                    |r| {
                        Ok(ChunkHit {
                            chunk: Chunk {
                                id: r.get(0)?,
                                document_id: r.get(1)?,
                                namespace: r.get(2)?,
                                chunk_index: r.get(3)?,
                                heading_path: r.get(4)?,
                                content: r.get(5)?,
                                char_start: r.get(6)?,
                                char_end: r.get(7)?,
                                token_estimate: r.get(8)?,
                                created_at: r.get(9)?,
                            },
                            document_title: r.get(10)?,
                            score,
                        })
                    },
                )
                .optional()?;
            if let Some(hit) = row {
                hits.push(hit);
            }
        }
        Ok(hits)
    }

    // -----------------------------------------------------------------------
    // Dreaming & Consolidation + Profile Synthesis
    // -----------------------------------------------------------------------

    /// Extract atomic memories from text and run full dreaming consolidation in `namespace`.
    pub fn dream_text(
        &mut self,
        namespace: &str,
        text: &str,
        source_title: &str,
    ) -> MemoryResult<DreamReport> {
        let extractor = DeterministicExtractor::new();
        self.dream_text_with_extractor(namespace, text, source_title, &extractor)
    }

    pub fn dream_text_with_extractor(
        &mut self,
        namespace: &str,
        text: &str,
        source_title: &str,
        extractor: &dyn DreamExtractor,
    ) -> MemoryResult<DreamReport> {
        self.ensure_namespace(namespace)?;
        let now = Utc::now();
        let candidates = extractor.extract(text, now);
        let existing = self.list_memories(Some(namespace), false, false)?;
        let existing_stmts: HashSet<String> = existing
            .iter()
            .map(|m| m.statement.trim().to_ascii_lowercase())
            .collect();

        let mut extracted_memories = Vec::new();
        for c in candidates {
            if existing_stmts.contains(&c.statement.trim().to_ascii_lowercase()) {
                continue;
            }
            let input = MemoryInput {
                id: None,
                namespace: namespace.to_string(),
                class: c.class,
                title: c.title,
                content: c.content,
                statement: c.statement,
                reason: c.reason,
                status: "active".to_string(),
                is_inferred: false,
                confidence: c.confidence,
                importance: c.importance,
                valid_from: None,
                valid_until: None,
                forget_after: c.forget_after,
                decay_half_life_days: Some(c.decay_half_life_days),
                tags: c.tags,
                metadata_json: serde_json::json!({ "dream_extracted": true }),
                source_title: source_title.to_string(),
                source_url: String::new(),
            };
            let node = self.remember(&input)?;
            extracted_memories.push(node);
        }

        let mut report = self.dream(namespace)?;
        report.extracted_memories = extracted_memories;
        Ok(report)
    }

    /// Run dreaming consolidation over `namespace`:
    /// 1. Expire memories past `forget_after` / `valid_until`.
    /// 2. Detect `Updates` (contradictions/replacements -> marks older `is_latest = false`)
    ///    and `Extends` (enrichments) across memories ordered by time.
    /// 3. Synthesize reviewable `Derives` inferred memories (`is_inferred = true`, `status = "proposed"`).
    /// 4. Reinforce frequently accessed memories.
    /// 5. Rebuild always-on `UserProfile`.
    pub fn dream(&mut self, namespace: &str) -> MemoryResult<DreamReport> {
        self.dream_at(namespace, Utc::now())
    }

    pub fn dream_at(&mut self, namespace: &str, now: DateTime<Utc>) -> MemoryResult<DreamReport> {
        self.ensure_namespace(namespace)?;
        let now_str = now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true);

        let all = self.list_memories(Some(namespace), true, true)?;
        let mut forgotten_ids = Vec::new();
        let mut reinforced_ids = Vec::new();

        // 1. Expire memories whose `forget_after` or `valid_until` has passed.
        for mem in &all {
            if !mem.is_forgotten && is_expired(mem, now) {
                self.conn.execute(
                    "UPDATE memories
                     SET is_forgotten = 1, is_latest = 0, updated_at = ?1, version = version + 1
                     WHERE id = ?2",
                    params![now_str, mem.id],
                )?;
                forgotten_ids.push(mem.id.clone());
            } else if !mem.is_forgotten
                && mem.is_latest
                && mem.access_count >= 3
                && mem.importance < 0.95
            {
                let boosted = (mem.importance + 0.05).min(0.95);
                self.conn.execute(
                    "UPDATE memories SET importance = ?1 WHERE id = ?2",
                    params![boosted, mem.id],
                )?;
                reinforced_ids.push(mem.id.clone());
            }
        }

        // 2. Pairwise consolidation across chronological active memories.
        let mut active = self.list_memories(Some(namespace), false, false)?;
        active.sort_by(|a, b| {
            a.created_at
                .cmp(&b.created_at)
                .then_with(|| a.id.cmp(&b.id))
        });

        let mut vecs: HashMap<String, Vec<f32>> = HashMap::new();
        for mem in &active {
            let v = self.load_or_compute_embedding(mem)?;
            vecs.insert(mem.id.clone(), v);
        }

        let mut updates_edges = Vec::new();
        let mut extends_edges = Vec::new();
        let mut superseded_set: HashSet<String> = HashSet::new();

        for idx in 1..active.len() {
            let newer = &active[idx];
            if newer.is_inferred {
                continue;
            }
            let newer_vec = &vecs[&newer.id];
            let older_slice: Vec<(MemoryNode, Vec<f32>)> = active[..idx]
                .iter()
                .filter(|m| !m.is_inferred && !superseded_set.contains(&m.id))
                .map(|m| (m.clone(), vecs[&m.id].clone()))
                .collect();

            let links = detect_pairwise_links(newer, newer_vec, &older_slice);
            for link in links {
                let already_exists: Option<i64> = self
                    .conn
                    .query_row(
                        "SELECT 1 FROM memory_edges WHERE from_id = ?1 AND to_id = ?2 AND kind = ?3",
                        params![link.from_id, link.to_id, link.kind.as_str()],
                        |r| r.get(0),
                    )
                    .optional()?;
                if already_exists.is_some() {
                    continue;
                }
                let edge = self.add_edge(&MemoryEdgeInput {
                    namespace: namespace.to_string(),
                    from_id: link.from_id.clone(),
                    to_id: link.to_id.clone(),
                    kind: link.kind,
                    weight: Some(link.weight),
                    rationale: link.rationale,
                })?;
                if link.supersede_target {
                    self.conn.execute(
                        "UPDATE memories
                         SET is_latest = 0, status = 'superseded', superseded_by = ?1,
                             valid_until = COALESCE(valid_until, ?2), updated_at = ?2, version = version + 1
                         WHERE id = ?3",
                        params![link.from_id, now_str, link.to_id],
                    )?;
                    superseded_set.insert(link.to_id.clone());
                    updates_edges.push(edge);
                } else {
                    extends_edges.push(edge);
                }
            }
        }

        // 3. Cross-memory inferences (`Derives`, `is_inferred = true`, reviewable).
        let post_active = self.list_memories(Some(namespace), false, false)?;
        let existing_all = self.list_memories(Some(namespace), true, true)?;
        let existing_inferred_titles: HashSet<String> = existing_all
            .iter()
            .filter(|m| m.is_inferred)
            .map(|m| m.title.to_ascii_lowercase())
            .collect();

        let inferences = synthesize_inferences(&post_active, self.embedder.as_ref());
        let mut derives_edges = Vec::new();
        for inf in inferences {
            if existing_inferred_titles.contains(&inf.title.to_ascii_lowercase()) {
                continue;
            }
            let derived_node = self.remember(&MemoryInput {
                id: None,
                namespace: namespace.to_string(),
                class: inf.class,
                title: inf.title,
                content: inf.content,
                statement: inf.statement,
                reason: inf.reason,
                status: "proposed".to_string(),
                is_inferred: true,
                confidence: 0.72,
                importance: 0.65,
                valid_from: None,
                valid_until: None,
                forget_after: None,
                decay_half_life_days: Some(90.0),
                tags: inf.tags,
                metadata_json: serde_json::json!({ "derived_from": inf.source_ids }),
                source_title: "dream-consolidation".to_string(),
                source_url: String::new(),
            })?;
            for src_id in &inf.source_ids {
                let edge = self.add_edge(&MemoryEdgeInput {
                    namespace: namespace.to_string(),
                    from_id: derived_node.id.clone(),
                    to_id: src_id.clone(),
                    kind: EdgeKind::Derives,
                    weight: Some(0.8),
                    rationale: "derived during dreaming consolidation".to_string(),
                })?;
                derives_edges.push(edge);
            }
        }

        let profile = self.rebuild_profile_at(namespace, now)?;
        Ok(DreamReport {
            namespace: namespace.to_string(),
            extracted_memories: Vec::new(),
            updates_edges,
            extends_edges,
            derives_edges,
            forgotten_ids,
            reinforced_ids,
            profile,
        })
    }

    pub fn rebuild_profile(&mut self, namespace: &str) -> MemoryResult<UserProfile> {
        self.rebuild_profile_at(namespace, Utc::now())
    }

    pub fn rebuild_profile_at(
        &mut self,
        namespace: &str,
        now: DateTime<Utc>,
    ) -> MemoryResult<UserProfile> {
        self.ensure_namespace(namespace)?;
        let memories = self.list_memories(Some(namespace), false, false)?;
        let profile = synthesize_profile(namespace, &memories, now);
        self.conn.execute(
            "INSERT OR REPLACE INTO user_profiles
             (namespace, static_facts_json, dynamic_context_json, buckets_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                profile.namespace,
                serde_json::to_string(&profile.static_facts)?,
                serde_json::to_string(&profile.dynamic_context)?,
                serde_json::to_string(&profile.buckets)?,
                profile.updated_at,
            ],
        )?;
        Ok(profile)
    }

    pub fn get_profile(&self, namespace: &str) -> MemoryResult<UserProfile> {
        let _ = self.get_namespace(namespace)?;
        let existing: Option<UserProfile> = self
            .conn
            .query_row(
                "SELECT namespace, static_facts_json, dynamic_context_json, buckets_json, updated_at
                 FROM user_profiles WHERE namespace = ?1",
                [namespace],
                |r| {
                    let sf: String = r.get(1)?;
                    let dc: String = r.get(2)?;
                    let bk: String = r.get(3)?;
                    Ok(UserProfile {
                        namespace: r.get(0)?,
                        static_facts: serde_json::from_str(&sf).unwrap_or_default(),
                        dynamic_context: serde_json::from_str(&dc).unwrap_or_default(),
                        buckets: serde_json::from_str(&bk).unwrap_or_default(),
                        updated_at: r.get(4)?,
                    })
                },
            )
            .optional()?;
        match existing {
            Some(p) => Ok(p),
            None => {
                let memories = self.list_memories(Some(namespace), false, false)?;
                Ok(synthesize_profile(namespace, &memories, Utc::now()))
            }
        }
    }

    fn load_or_compute_embedding(&self, mem: &MemoryNode) -> MemoryResult<Vec<f32>> {
        let blob: Option<Vec<u8>> = self
            .conn
            .query_row(
                "SELECT vector_blob FROM memory_embeddings WHERE memory_id = ?1",
                [&mem.id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(b) = blob {
            let decoded = decode_embedding(&b);
            if !decoded.is_empty() {
                return Ok(decoded);
            }
        }
        let text = format!(
            "{} {} {} {} {}",
            mem.title,
            mem.statement,
            mem.content,
            mem.reason,
            mem.tags.join(" ")
        );
        Ok(self.embedder.embed(&text))
    }

    // -----------------------------------------------------------------------
    // Hybrid RRF Search (BM25 + Dense Vector + Graph + Temporal Recency)
    // -----------------------------------------------------------------------

    pub fn hybrid_search(&self, query: &HybridSearchQuery) -> MemoryResult<Vec<HybridSearchHit>> {
        self.hybrid_search_at(query, Utc::now())
    }

    pub fn hybrid_search_at(
        &self,
        query: &HybridSearchQuery,
        now: DateTime<Utc>,
    ) -> MemoryResult<Vec<HybridSearchHit>> {
        let limit = if query.limit == 0 { 10 } else { query.limit };
        let as_of_dt = match &query.as_of {
            Some(ts) => parse_ts(ts).ok_or_else(|| {
                MemoryError::validation("as_of must be a valid RFC3339 timestamp")
            })?,
            None => now,
        };
        let point_in_time = query.as_of.is_some();

        // Load candidate pool matching hard filters.
        let candidates = self.list_memories(
            query.namespace.as_deref(),
            query.include_superseded || point_in_time,
            query.include_forgotten,
        )?;

        let mut filtered: HashMap<String, MemoryNode> = HashMap::new();
        for mem in candidates {
            if !query.include_inferred && mem.is_inferred {
                continue;
            }
            if mem.status == "declined" && !query.include_forgotten {
                continue;
            }
            if !query.classes.is_empty() && !query.classes.contains(&mem.class) {
                continue;
            }
            if !query.tags.is_empty() {
                let has_any = query
                    .tags
                    .iter()
                    .any(|qt| mem.tags.iter().any(|mt| mt.eq_ignore_ascii_case(qt)));
                if !has_any {
                    continue;
                }
            }
            if point_in_time {
                if !is_valid_at(&mem, as_of_dt) {
                    continue;
                }
            } else if !query.include_forgotten && is_expired(&mem, now) {
                continue;
            }
            filtered.insert(mem.id.clone(), mem);
        }

        if filtered.is_empty() {
            return Ok(Vec::new());
        }

        // 1. FTS5 BM25 ranking
        let mut bm25_scores: HashMap<String, f64> = HashMap::new();
        let mut bm25_order: Vec<(String, f64)> = Vec::new();
        let fts_q = build_memory_fts_query(&query.query);
        if !fts_q.is_empty() {
            let mut stmt = self.conn.prepare(
                "SELECT memory_id, bm25(memories_fts) FROM memories_fts
                 WHERE memories_fts MATCH ?1 AND (?2 IS NULL OR namespace = ?2)
                 ORDER BY bm25(memories_fts) ASC LIMIT 120",
            )?;
            let rows = stmt.query_map(params![fts_q, query.namespace.as_deref()], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?))
            })?;
            for row in rows {
                let (id, raw_bm25) = row?;
                if filtered.contains_key(&id) {
                    // SQLite FTS5 bm25() returns smaller (more negative) for better matches.
                    let pos_score = (-raw_bm25).max(0.0) + 1.0;
                    bm25_scores.insert(id.clone(), pos_score);
                    bm25_order.push((id, pos_score));
                }
            }
        }
        bm25_order.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let bm25_ranks: HashMap<String, usize> = bm25_order
            .iter()
            .enumerate()
            .map(|(i, (id, _))| (id.clone(), i + 1))
            .collect();

        // 2. Dense Vector Cosine Similarity ranking
        let q_vec = self.embedder.embed(&query.query);
        let mut vec_scores: HashMap<String, f64> = HashMap::new();
        let mut vec_order: Vec<(String, f64)> = Vec::new();
        if !query.query.trim().is_empty() {
            for (id, mem) in &filtered {
                let v = self.load_or_compute_embedding(mem)?;
                let sim = cosine_similarity(&q_vec, &v).max(0.0) as f64;
                vec_scores.insert(id.clone(), sim);
                if sim > 0.01 {
                    vec_order.push((id.clone(), sim));
                }
            }
        }
        vec_order.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let vec_ranks: HashMap<String, usize> = vec_order
            .iter()
            .enumerate()
            .map(|(i, (id, _))| (id.clone(), i + 1))
            .collect();

        // 3. Graph centrality + 1-hop neighbor boost from top lexical/vector seeds
        let mut seeds: HashSet<String> = HashSet::new();
        for (id, _) in bm25_order.iter().take(5) {
            seeds.insert(id.clone());
        }
        for (id, _) in vec_order.iter().take(5) {
            seeds.insert(id.clone());
        }

        let mut graph_scores: HashMap<String, f64> = HashMap::new();
        for id in filtered.keys() {
            let edges = self.get_edges(id)?;
            let mut g = 0.0_f64;
            for e in &edges {
                let other = if e.from_id == *id {
                    &e.to_id
                } else {
                    &e.from_id
                };
                // Neighbor of a top lexical/vector seed gets graph boost.
                if seeds.contains(other) {
                    let kind_w = match e.kind {
                        EdgeKind::Updates | EdgeKind::Extends => 1.0,
                        EdgeKind::References | EdgeKind::DependsOn => 0.85,
                        EdgeKind::Derives => 0.75,
                        EdgeKind::Contains => 0.65,
                        EdgeKind::Contradicts => 0.5,
                    };
                    g += e.weight * kind_w;
                } else {
                    g += 0.1 * e.weight;
                }
            }
            if g > 0.0 {
                graph_scores.insert(id.clone(), g);
            }
        }
        let mut graph_order: Vec<(String, f64)> =
            graph_scores.iter().map(|(k, &v)| (k.clone(), v)).collect();
        graph_order.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let graph_ranks: HashMap<String, usize> = graph_order
            .iter()
            .enumerate()
            .map(|(i, (id, _))| (id.clone(), i + 1))
            .collect();

        // 4. Recency / Ebbinghaus retention ranking
        let mut recency_scores: HashMap<String, f64> = HashMap::new();
        let mut recency_order: Vec<(String, f64)> = Vec::new();
        for (id, mem) in &filtered {
            let r = retention_score(mem, as_of_dt);
            recency_scores.insert(id.clone(), r);
            recency_order.push((id.clone(), r));
        }
        recency_order.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let recency_ranks: HashMap<String, usize> = recency_order
            .iter()
            .enumerate()
            .map(|(i, (id, _))| (id.clone(), i + 1))
            .collect();

        // Reciprocal Rank Fusion (k = 60.0)
        const RRF_K: f64 = 60.0;
        let has_query = !query.query.trim().is_empty();
        let mut hits = Vec::new();
        for (id, mem) in filtered {
            let bm25_s = *bm25_scores.get(&id).unwrap_or(&0.0);
            let vec_s = *vec_scores.get(&id).unwrap_or(&0.0);
            let graph_s = *graph_scores.get(&id).unwrap_or(&0.0);
            let rec_s = *recency_scores.get(&id).unwrap_or(&0.0);

            if has_query && bm25_s <= 0.0 && vec_s < 0.05 && graph_s < 0.5 {
                continue;
            }

            let rrf_bm25 = bm25_ranks
                .get(&id)
                .map(|&r| 1.4 / (RRF_K + r as f64))
                .unwrap_or(0.0);
            let rrf_vec = vec_ranks
                .get(&id)
                .map(|&r| 1.2 / (RRF_K + r as f64))
                .unwrap_or(0.0);
            let rrf_graph = graph_ranks
                .get(&id)
                .map(|&r| 0.5 / (RRF_K + r as f64))
                .unwrap_or(0.0);
            let rrf_rec = recency_ranks
                .get(&id)
                .map(|&r| 0.35 / (RRF_K + r as f64))
                .unwrap_or(0.0);

            let quality_mult = (0.7 + 0.3 * mem.importance.clamp(0.0, 1.0))
                * (0.7 + 0.3 * mem.confidence.clamp(0.0, 1.0));
            let rrf = (rrf_bm25 + rrf_vec + rrf_graph + rrf_rec) * quality_mult
                + vec_s * 0.015
                + rec_s * 0.005;

            hits.push(HybridSearchHit {
                memory: mem,
                bm25_score: bm25_s,
                vector_score: vec_s,
                graph_score: graph_s,
                recency_score: rec_s,
                rrf_score: rrf,
                lineage: Vec::new(),
            });
        }

        hits.sort_by(|a, b| {
            b.rrf_score
                .total_cmp(&a.rrf_score)
                .then_with(|| a.memory.id.cmp(&b.memory.id))
        });
        hits.truncate(limit);

        for hit in &mut hits {
            hit.lineage = self.get_lineage(&hit.memory.id, 2)?;
            if query.touch_access {
                self.touch_memory(&hit.memory.id)?;
                hit.memory.access_count += 1;
            }
        }

        Ok(hits)
    }

    /// Budgeted prompt-ready recall combining UserProfile + HybridSearchHits + ChunkHits.
    pub fn recall_pack(
        &self,
        namespace: &str,
        query: &str,
        max_chars: usize,
    ) -> MemoryResult<RecallPack> {
        if !(128..=64_000).contains(&max_chars) {
            return Err(MemoryError::validation(
                "max_chars must be between 128 and 64000",
            ));
        }
        let profile = self.get_profile(namespace)?;
        let search_q = HybridSearchQuery {
            query: query.to_string(),
            namespace: Some(namespace.to_string()),
            classes: Vec::new(),
            tags: Vec::new(),
            include_superseded: false,
            include_forgotten: false,
            include_inferred: true,
            limit: 16,
            as_of: None,
            touch_access: true,
        };
        let all_hits = self.hybrid_search(&search_q)?;
        let all_chunks = self.search_chunks(Some(namespace), query, 8)?;

        let mut context = String::new();
        let mut used = 0usize;
        let mut truncated = false;

        let try_push = |section: &str, ctx: &mut String, used: &mut usize| -> bool {
            let sz = section.chars().count();
            if *used + sz <= max_chars {
                ctx.push_str(section);
                *used += sz;
                true
            } else {
                false
            }
        };

        // 1. Always-on profile summary
        if !profile.static_facts.is_empty() || !profile.dynamic_context.is_empty() {
            let mut p_sec = String::from("## Profile\n");
            for f in profile.static_facts.iter().take(6) {
                p_sec.push_str(&format!("- {f}\n"));
            }
            for d in profile.dynamic_context.iter().take(4) {
                p_sec.push_str(&format!("- [recent] {d}\n"));
            }
            p_sec.push('\n');
            if !try_push(&p_sec, &mut context, &mut used) {
                truncated = true;
            }
        }

        // 2. Top hybrid memory hits
        let mut kept_hits = Vec::new();
        for hit in all_hits {
            let block = format!(
                "[{}] {} ({})\n{}\n\n",
                hit.memory.class.as_str(),
                hit.memory.title,
                hit.memory.id,
                if hit.memory.statement.is_empty() {
                    &hit.memory.content
                } else {
                    &hit.memory.statement
                }
            );
            if try_push(&block, &mut context, &mut used) {
                kept_hits.push(hit);
            } else {
                truncated = true;
            }
        }

        // 3. Supporting document chunks
        let mut kept_chunks = Vec::new();
        for ch in all_chunks {
            let block = format!(
                "[doc: {} | {}]\n{}\n\n",
                ch.document_title, ch.chunk.heading_path, ch.chunk.content
            );
            if try_push(&block, &mut context, &mut used) {
                kept_chunks.push(ch);
            } else {
                truncated = true;
            }
        }

        Ok(RecallPack {
            namespace: namespace.to_string(),
            query: query.to_string(),
            profile,
            hits: kept_hits,
            chunks: kept_chunks,
            context,
            used_chars: used,
            max_chars,
            truncated,
        })
    }

    // -----------------------------------------------------------------------
    // Sync Changelog (Lamport Clock Push/Pull with Idempotency)
    // -----------------------------------------------------------------------

    pub fn export_sync_since(
        &self,
        since_seq: i64,
        namespace: Option<&str>,
    ) -> MemoryResult<SyncDelta> {
        let mut stmt = self.conn.prepare(
            "SELECT seq, op, entity_type, entity_id, namespace, payload_json, node_id, hlc_ts
             FROM sync_changelog
             WHERE seq > ?1 AND (?2 IS NULL OR namespace = ?2)
             ORDER BY seq ASC",
        )?;
        let entries = stmt
            .query_map(params![since_seq, namespace], |r| {
                let raw: String = r.get(5)?;
                Ok(SyncEntry {
                    seq: r.get(0)?,
                    op: r.get(1)?,
                    entity_type: r.get(2)?,
                    entity_id: r.get(3)?,
                    namespace: r.get(4)?,
                    payload_json: serde_json::from_str(&raw).unwrap_or(serde_json::Value::Null),
                    node_id: r.get(6)?,
                    hlc_ts: r.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let latest_seq = entries.last().map(|e| e.seq).unwrap_or(since_seq);
        Ok(SyncDelta {
            node_id: self.node_id.clone(),
            since_seq,
            latest_seq,
            entries,
        })
    }

    pub fn apply_sync_delta(&mut self, delta: &SyncDelta) -> MemoryResult<SyncApplyResult> {
        let mut applied = 0usize;
        let mut skipped = 0usize;
        let mut touched_namespaces: HashSet<String> = HashSet::new();

        let tx = self.conn.transaction()?;
        for entry in &delta.entries {
            if entry.node_id == self.node_id {
                skipped += 1;
                continue;
            }
            let seen: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM sync_applied WHERE node_id = ?1 AND remote_seq = ?2",
                    params![entry.node_id, entry.seq],
                    |r| r.get(0),
                )
                .optional()?;
            if seen.is_some() {
                skipped += 1;
                continue;
            }

            match entry.entity_type.as_str() {
                "namespace" => {
                    let ns: Namespace = serde_json::from_value(entry.payload_json.clone())?;
                    tx.execute(
                        "INSERT OR IGNORE INTO namespaces (id, name, description, org_context, created_at)
                         VALUES (?1, ?2, ?3, ?4, ?5)",
                        params![ns.id, ns.name, ns.description, ns.org_context, ns.created_at],
                    )?;
                    touched_namespaces.insert(ns.id);
                }
                "memory" => {
                    let mem: MemoryNode = serde_json::from_value(entry.payload_json.clone())?;
                    tx.execute(
                        "INSERT OR IGNORE INTO namespaces (id, name, description, org_context, created_at)
                         VALUES (?1, ?1, '', '', ?2)",
                        params![mem.namespace, mem.created_at],
                    )?;
                    let existing_ver: Option<(i64, String)> = tx
                        .query_row(
                            "SELECT version, updated_at FROM memories WHERE id = ?1",
                            [&mem.id],
                            |r| Ok((r.get(0)?, r.get(1)?)),
                        )
                        .optional()?;
                    let should_write = match existing_ver {
                        None => true,
                        Some((ver, upd)) => {
                            mem.version > ver || (mem.version == ver && mem.updated_at > upd)
                        }
                    };
                    if should_write {
                        tx.execute(
                            "INSERT OR REPLACE INTO memories
                             (id, namespace, class, title, content, statement, reason, status,
                              is_latest, is_inferred, is_forgotten, confidence, importance,
                              valid_from, valid_until, forget_after, decay_half_life_days,
                              access_count, last_accessed_at, tags_json, metadata_json,
                              source_title, source_url, version, superseded_by, created_at, updated_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                                     ?9, ?10, ?11, ?12, ?13,
                                     ?14, ?15, ?16, ?17,
                                     ?18, ?19, ?20, ?21,
                                     ?22, ?23, ?24, ?25, ?26, ?27)",
                            params![
                                mem.id,
                                mem.namespace,
                                mem.class.as_str(),
                                mem.title,
                                mem.content,
                                mem.statement,
                                mem.reason,
                                mem.status,
                                mem.is_latest as i64,
                                mem.is_inferred as i64,
                                mem.is_forgotten as i64,
                                mem.confidence,
                                mem.importance,
                                mem.valid_from,
                                mem.valid_until,
                                mem.forget_after,
                                mem.decay_half_life_days,
                                mem.access_count,
                                mem.last_accessed_at,
                                serde_json::to_string(&mem.tags)?,
                                serde_json::to_string(&mem.metadata_json)?,
                                mem.source_title,
                                mem.source_url,
                                mem.version,
                                mem.superseded_by,
                                mem.created_at,
                                mem.updated_at,
                            ],
                        )?;
                        Self::index_memory_tx(&tx, self.embedder.as_ref(), &mem)?;
                        touched_namespaces.insert(mem.namespace.clone());
                    }
                }
                "edge" => {
                    let edge: MemoryEdge = serde_json::from_value(entry.payload_json.clone())?;
                    let both_exist: i64 = tx.query_row(
                        "SELECT COUNT(*) FROM memories WHERE id IN (?1, ?2)",
                        params![edge.from_id, edge.to_id],
                        |r| r.get(0),
                    )?;
                    if both_exist == 2 {
                        tx.execute(
                            "INSERT OR IGNORE INTO memory_edges
                             (id, namespace, from_id, to_id, kind, weight, rationale, created_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                            params![
                                edge.id,
                                edge.namespace,
                                edge.from_id,
                                edge.to_id,
                                edge.kind.as_str(),
                                edge.weight,
                                edge.rationale,
                                edge.created_at,
                            ],
                        )?;
                    }
                }
                "document" => {
                    let doc: Document = serde_json::from_value(entry.payload_json.clone())?;
                    tx.execute(
                        "INSERT OR IGNORE INTO namespaces (id, name, description, org_context, created_at)
                         VALUES (?1, ?1, '', '', ?2)",
                        params![doc.namespace, doc.created_at],
                    )?;
                    tx.execute(
                        "INSERT OR REPLACE INTO documents
                         (id, namespace, title, source_type, source_url, content, content_hash,
                          metadata_json, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                        params![
                            doc.id,
                            doc.namespace,
                            doc.title,
                            doc.source_type,
                            doc.source_url,
                            doc.content,
                            doc.content_hash,
                            serde_json::to_string(&doc.metadata_json)?,
                            doc.created_at,
                            doc.updated_at,
                        ],
                    )?;
                }
                _ => {
                    skipped += 1;
                    continue;
                }
            }

            tx.execute(
                "INSERT INTO sync_applied (node_id, remote_seq, applied_at) VALUES (?1, ?2, ?3)",
                params![entry.node_id, entry.seq, now_iso()],
            )?;
            applied += 1;
        }
        tx.commit()?;

        for ns in touched_namespaces {
            self.rebuild_profile(&ns)?;
        }

        let latest_seq: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(seq), 0) FROM sync_changelog",
            [],
            |r| r.get(0),
        )?;
        Ok(SyncApplyResult {
            applied,
            skipped,
            latest_seq,
        })
    }

    // -----------------------------------------------------------------------
    // Backward-compatible Trove Library API (100% compatible with trove-pro)
    // -----------------------------------------------------------------------

    pub fn health(&self) -> MemoryResult<HealthStatus> {
        let ready: i64 = self.conn.query_row("SELECT 1", [], |r| r.get(0))?;
        if ready != 1 {
            return Err(MemoryError::storage("database health check failed"));
        }
        let counts = self.conn.query_row(
            "SELECT
                (SELECT COUNT(*) FROM books),
                (SELECT COUNT(*) FROM chapters),
                (SELECT COUNT(*) FROM entries),
                (SELECT COUNT(*) FROM revisions),
                (SELECT COUNT(*) FROM links),
                (SELECT COUNT(*) FROM namespaces),
                (SELECT COUNT(*) FROM memories),
                (SELECT COUNT(*) FROM memory_edges),
                (SELECT COUNT(*) FROM documents),
                (SELECT COUNT(*) FROM chunks)",
            [],
            |r| {
                Ok(HealthCounts {
                    books: r.get(0)?,
                    chapters: r.get(1)?,
                    entries: r.get(2)?,
                    revisions: r.get(3)?,
                    links: r.get(4)?,
                    namespaces: r.get(5)?,
                    memories: r.get(6)?,
                    edges: r.get(7)?,
                    documents: r.get(8)?,
                    chunks: r.get(9)?,
                })
            },
        )?;
        Ok(HealthStatus {
            status: "ok",
            database: "ok",
            counts,
        })
    }

    pub fn import_seed(&mut self) -> MemoryResult<()> {
        let seed: SeedFile = serde_json::from_str(SEED_JSON)?;
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO meta (key, value) VALUES ('description', ?1)",
            [&seed.description],
        )?;
        for (bpos, book) in seed.books.iter().enumerate() {
            validate_book_input(&BookInput {
                title: book.title.clone(),
                subtitle: book.subtitle.clone(),
                color: book.color.clone(),
            })?;
            tx.execute(
                "INSERT OR IGNORE INTO books (id, title, subtitle, color, position)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![book.id, book.title, book.subtitle, book.color, bpos as i64],
            )?;
            for (cpos, chapter) in book.chapters.iter().enumerate() {
                validate_chapter_input(&ChapterInput {
                    title: chapter.title.clone(),
                })?;
                let chapter_id = format!("{}:{}", book.id, chapter.id);
                tx.execute(
                    "INSERT OR IGNORE INTO chapters (id, book_id, title, position)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![chapter_id, book.id, chapter.title, cpos as i64],
                )?;
                for entry in &chapter.entries {
                    validate_entry_input(&EntryInput {
                        chapter_id: chapter_id.clone(),
                        kind: entry.kind.clone(),
                        title: entry.title.clone(),
                        statement: entry.statement.clone(),
                        body: entry.body.clone(),
                        reason: entry.reason.clone(),
                        status: entry.status.clone(),
                        source_title: entry.source_title.clone(),
                        source_url: entry.source_url.clone(),
                        tags: entry.tags.clone(),
                    })?;
                    let entry_id = format!("{}:{}", book.id, entry.id);
                    let inserted = tx.execute(
                        "INSERT OR IGNORE INTO entries
                         (id, chapter_id, kind, title, statement, body, reason, status,
                          source_title, source_url, tags, created_at, updated_at, version)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12, 1)",
                        params![
                            entry_id,
                            chapter_id,
                            entry.kind,
                            entry.title,
                            entry.statement,
                            entry.body,
                            entry.reason,
                            entry.status,
                            entry.source_title,
                            entry.source_url,
                            serde_json::to_string(&entry.tags)?,
                            now_iso(),
                        ],
                    )?;
                    if inserted > 0 {
                        let row = Self::entry_by_id_tx(&tx, &entry_id)?
                            .ok_or_else(|| MemoryError::storage("seeded entry missing"))?;
                        Self::insert_revision_tx(&tx, &row)?;
                        Self::fts_upsert_tx(&tx, &row, &book.title, &chapter.title)?;
                    }
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn import_export(&mut self, payload: &ImportPayload) -> MemoryResult<ImportResult> {
        validate_import_payload(payload)?;
        let tx = self.conn.transaction()?;
        let mut counts = ImportCounts::default();

        if !payload.description.is_empty() {
            tx.execute(
                "INSERT OR IGNORE INTO meta (key, value) VALUES ('description', ?1)",
                [&payload.description],
            )?;
        }

        for book in &payload.books {
            let inserted = tx.execute(
                "INSERT OR IGNORE INTO books (id, title, subtitle, color, position)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    book.id,
                    book.title.trim(),
                    book.subtitle,
                    book.color,
                    book.position,
                ],
            )?;
            if inserted > 0 {
                counts.books += 1;
            }
        }

        for chapter in &payload.chapters {
            let book_exists: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM books WHERE id = ?1",
                    [&chapter.book_id],
                    |r| r.get(0),
                )
                .optional()?;
            if book_exists.is_none() {
                return Err(MemoryError::validation(format!(
                    "chapter {} references unknown book {}",
                    chapter.id, chapter.book_id
                )));
            }
            let inserted = tx.execute(
                "INSERT OR IGNORE INTO chapters (id, book_id, title, position)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    chapter.id,
                    chapter.book_id,
                    chapter.title.trim(),
                    chapter.position,
                ],
            )?;
            if inserted > 0 {
                counts.chapters += 1;
            }
        }

        for entry in &payload.entries {
            let (_book_id, book_title, chapter_title) =
                match Self::titles_for_entry_tx(&tx, &entry.chapter_id) {
                    Ok(titles) => titles,
                    Err(MemoryError::NotFound(_)) => {
                        return Err(MemoryError::validation(format!(
                            "entry {} references unknown chapter {}",
                            entry.id, entry.chapter_id
                        )));
                    }
                    Err(err) => return Err(err),
                };
            let fallback_ts = now_iso();
            let created_at = if entry.created_at.is_empty() {
                fallback_ts.as_str()
            } else {
                entry.created_at.as_str()
            };
            let updated_at = if entry.updated_at.is_empty() {
                created_at
            } else {
                entry.updated_at.as_str()
            };
            let inserted = tx.execute(
                "INSERT OR IGNORE INTO entries
                 (id, chapter_id, kind, title, statement, body, reason, status,
                  source_title, source_url, tags, created_at, updated_at, version, superseded_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![
                    entry.id,
                    entry.chapter_id,
                    entry.kind,
                    entry.title.trim(),
                    entry.statement,
                    entry.body,
                    entry.reason,
                    entry.status,
                    entry.source_title,
                    entry.source_url,
                    serde_json::to_string(&entry.tags)?,
                    created_at,
                    updated_at,
                    entry.version,
                    entry.superseded_by,
                ],
            )?;
            if inserted > 0 {
                counts.entries += 1;
                let row = Self::entry_by_id_tx(&tx, &entry.id)?
                    .ok_or_else(|| MemoryError::storage("imported entry missing"))?;
                Self::fts_upsert_tx(&tx, &row, &book_title, &chapter_title)?;
            }
        }

        for rev in &payload.revisions {
            let entry_exists: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM entries WHERE id = ?1",
                    [&rev.entry_id],
                    |r| r.get(0),
                )
                .optional()?;
            if entry_exists.is_none() {
                return Err(MemoryError::validation(format!(
                    "revision references unknown entry {}",
                    rev.entry_id
                )));
            }
            let fallback_ts = now_iso();
            let recorded_at = if rev.recorded_at.is_empty() {
                fallback_ts.as_str()
            } else {
                rev.recorded_at.as_str()
            };
            let inserted = tx.execute(
                "INSERT OR IGNORE INTO revisions (entry_id, version, snapshot_json, recorded_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    rev.entry_id,
                    rev.version,
                    serde_json::to_string(&rev.snapshot)?,
                    recorded_at,
                ],
            )?;
            if inserted > 0 {
                counts.revisions += 1;
            }
        }

        for link in &payload.links {
            for id in [&link.from_id, &link.to_id] {
                let entry_exists: Option<i64> = tx
                    .query_row("SELECT 1 FROM entries WHERE id = ?1", [id], |r| r.get(0))
                    .optional()?;
                if entry_exists.is_none() {
                    return Err(MemoryError::validation(format!(
                        "link references unknown entry {id}"
                    )));
                }
            }
            let fallback_ts = now_iso();
            let created_at = if link.created_at.is_empty() {
                fallback_ts.as_str()
            } else {
                link.created_at.as_str()
            };
            let inserted = tx.execute(
                "INSERT OR IGNORE INTO links (from_id, to_id, kind, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![link.from_id, link.to_id, link.kind, created_at],
            )?;
            if inserted > 0 {
                counts.links += 1;
            }
        }

        tx.commit()?;
        Ok(ImportResult { imported: counts })
    }

    fn entry_from_row(row: &rusqlite::Row) -> rusqlite::Result<Entry> {
        let tags: String = row.get("tags")?;
        Ok(Entry {
            id: row.get("id")?,
            chapter_id: row.get("chapter_id")?,
            kind: row.get("kind")?,
            title: row.get("title")?,
            statement: row.get("statement")?,
            body: row.get("body")?,
            reason: row.get("reason")?,
            status: row.get("status")?,
            source_title: row.get("source_title")?,
            source_url: row.get("source_url")?,
            tags: parse_tags(&tags),
            created_at: row.get("created_at")?,
            updated_at: row.get("updated_at")?,
            version: row.get("version")?,
            superseded_by: row.get("superseded_by")?,
        })
    }

    fn card_from_row(row: &rusqlite::Row) -> rusqlite::Result<IndexCard> {
        let tags: String = row.get(10)?;
        Ok(IndexCard {
            id: row.get(0)?,
            book_id: row.get(1)?,
            book_title: row.get(2)?,
            chapter_id: row.get(3)?,
            chapter_title: row.get(4)?,
            kind: row.get(5)?,
            title: row.get(6)?,
            statement: row.get(7)?,
            reason: row.get(8)?,
            status: row.get(9)?,
            tags: parse_tags(&tags),
            source_title: row.get(11)?,
            source_url: row.get(12)?,
            updated_at: row.get(13)?,
            version: row.get(14)?,
            superseded_by: row.get(15)?,
        })
    }

    fn entry_by_id_tx(conn: &Connection, id: &str) -> MemoryResult<Option<Entry>> {
        conn.query_row(
            "SELECT * FROM entries WHERE id = ?1",
            [id],
            Self::entry_from_row,
        )
        .optional()
        .map_err(MemoryError::from)
    }

    pub fn get_entry_row(&self, id: &str) -> MemoryResult<Option<Entry>> {
        Self::entry_by_id_tx(&self.conn, id)
    }

    fn insert_revision_tx(conn: &Connection, entry: &Entry) -> MemoryResult<()> {
        conn.execute(
            "INSERT INTO revisions (entry_id, version, snapshot_json, recorded_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                entry.id,
                entry.version,
                serde_json::to_string(entry)?,
                now_iso(),
            ],
        )?;
        Ok(())
    }

    fn fts_upsert_tx(
        conn: &Connection,
        entry: &Entry,
        book_title: &str,
        chapter_title: &str,
    ) -> MemoryResult<()> {
        conn.execute("DELETE FROM entries_fts WHERE entry_id = ?1", [&entry.id])?;
        conn.execute(
            "INSERT INTO entries_fts
             (entry_id, title, statement, body, reason, tags, book_title, chapter_title)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                entry.id,
                entry.title,
                entry.statement,
                entry.body,
                entry.reason,
                entry.tags.join(" "),
                book_title,
                chapter_title,
            ],
        )?;
        Ok(())
    }

    fn titles_for_entry_tx(
        conn: &Connection,
        chapter_id: &str,
    ) -> MemoryResult<(String, String, String)> {
        conn.query_row(
            "SELECT b.id, b.title, c.title FROM chapters c
             JOIN books b ON b.id = c.book_id WHERE c.id = ?1",
            [chapter_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| MemoryError::not_found("chapter not found"))
    }

    fn insert_entry_tx(
        conn: &Connection,
        book_id: &str,
        input: &EntryInput,
    ) -> MemoryResult<Entry> {
        let base = format!("{book_id}:{}", slug(&input.title));
        let base = if base.ends_with(':') {
            format!("{base}entry")
        } else {
            base
        };
        let id = unique_id(conn, "entries", &base)?;
        let ts = now_iso();
        conn.execute(
            "INSERT INTO entries
             (id, chapter_id, kind, title, statement, body, reason, status,
              source_title, source_url, tags, created_at, updated_at, version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12, 1)",
            params![
                id,
                input.chapter_id,
                input.kind,
                input.title.trim(),
                input.statement,
                input.body,
                input.reason,
                input.status,
                input.source_title,
                input.source_url,
                serde_json::to_string(&input.tags)?,
                ts,
            ],
        )?;
        let entry = Self::entry_by_id_tx(conn, &id)?
            .ok_or_else(|| MemoryError::storage("inserted entry missing"))?;
        Self::insert_revision_tx(conn, &entry)?;
        Ok(entry)
    }

    pub fn get_library(&self) -> MemoryResult<LibraryOverview> {
        self.library_overview()
    }

    pub fn library_overview(&self) -> MemoryResult<LibraryOverview> {
        let description: String = self
            .conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'description'",
                [],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or_default();
        let mut stmt = self.conn.prepare(
            "SELECT b.id, b.title, b.subtitle, b.color, b.position,
                    (SELECT COUNT(*) FROM chapters ch WHERE ch.book_id = b.id),
                    (SELECT COUNT(*) FROM entries en
                     JOIN chapters ch ON ch.id = en.chapter_id
                     WHERE ch.book_id = b.id)
             FROM books b ORDER BY b.position, b.id",
        )?;
        let books = stmt
            .query_map([], |r| {
                Ok(Book {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    subtitle: r.get(2)?,
                    color: r.get(3)?,
                    position: r.get(4)?,
                    chapter_count: r.get(5)?,
                    entry_count: r.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(LibraryOverview { description, books })
    }

    fn book_by_id(&self, id: &str) -> MemoryResult<Option<Book>> {
        self.conn
            .query_row(
                "SELECT b.id, b.title, b.subtitle, b.color, b.position,
                        (SELECT COUNT(*) FROM chapters ch WHERE ch.book_id = b.id),
                        (SELECT COUNT(*) FROM entries en
                         JOIN chapters ch ON ch.id = en.chapter_id
                         WHERE ch.book_id = b.id)
                 FROM books b WHERE b.id = ?1",
                [id],
                |r| {
                    Ok(Book {
                        id: r.get(0)?,
                        title: r.get(1)?,
                        subtitle: r.get(2)?,
                        color: r.get(3)?,
                        position: r.get(4)?,
                        chapter_count: r.get(5)?,
                        entry_count: r.get(6)?,
                    })
                },
            )
            .optional()
            .map_err(MemoryError::from)
    }

    pub fn get_book(&self, book_id: &str) -> MemoryResult<BookDetail> {
        self.book_detail(book_id)
    }

    pub fn book_detail(&self, book_id: &str) -> MemoryResult<BookDetail> {
        let book = self
            .book_by_id(book_id)?
            .ok_or_else(|| MemoryError::not_found("book not found"))?;
        let mut stmt = self.conn.prepare(
            "SELECT id, book_id, title, position FROM chapters
             WHERE book_id = ?1 ORDER BY position, id",
        )?;
        let chapters = stmt
            .query_map([book_id], |r| {
                Ok(Chapter {
                    id: r.get(0)?,
                    book_id: r.get(1)?,
                    title: r.get(2)?,
                    position: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut details = Vec::with_capacity(chapters.len());
        let mut card_stmt = self.conn.prepare(&format!(
            "SELECT {CARD_COLS} {CARD_JOINS} WHERE e.chapter_id = ?1 ORDER BY e.rowid"
        ))?;
        for chapter in chapters {
            let entries = card_stmt
                .query_map([&chapter.id], Self::card_from_row)?
                .collect::<Result<Vec<_>, _>>()?;
            details.push(ChapterDetail {
                id: chapter.id,
                book_id: chapter.book_id,
                title: chapter.title,
                position: chapter.position,
                entries,
            });
        }
        Ok(BookDetail {
            book,
            chapters: details,
        })
    }

    pub fn get_entry(&self, id: &str) -> MemoryResult<EntryDetail> {
        self.entry_detail(id)
    }

    pub fn entry_detail(&self, id: &str) -> MemoryResult<EntryDetail> {
        let entry = self
            .get_entry_row(id)?
            .ok_or_else(|| MemoryError::not_found("entry not found"))?;
        let (book_id, book_title, chapter_title) =
            Self::titles_for_entry_tx(&self.conn, &entry.chapter_id)?;
        let mut rev_stmt = self.conn.prepare(
            "SELECT entry_id, version, snapshot_json, recorded_at FROM revisions
             WHERE entry_id = ?1 ORDER BY version",
        )?;
        let revisions = rev_stmt
            .query_map([id], |r| {
                let raw: String = r.get(2)?;
                Ok(Revision {
                    entry_id: r.get(0)?,
                    version: r.get(1)?,
                    snapshot: serde_json::from_str(&raw).unwrap_or(serde_json::Value::Null),
                    recorded_at: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut link_stmt = self.conn.prepare(
            "SELECT l.from_id, l.to_id, l.kind, l.created_at, ef.title, et.title
             FROM links l
             JOIN entries ef ON ef.id = l.from_id
             JOIN entries et ON et.id = l.to_id
             WHERE l.from_id = ?1 OR l.to_id = ?1
             ORDER BY l.rowid",
        )?;
        let links = link_stmt
            .query_map([id], |r| {
                Ok(Link {
                    from_id: r.get(0)?,
                    to_id: r.get(1)?,
                    kind: r.get(2)?,
                    created_at: r.get(3)?,
                    from_title: r.get(4)?,
                    to_title: r.get(5)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(EntryDetail {
            entry,
            book_id,
            book_title,
            chapter_title,
            revisions,
            links,
        })
    }

    pub fn create_book(&mut self, input: &BookInput) -> MemoryResult<Book> {
        validate_book_input(input)?;
        let base = slug(&input.title);
        let base = if base.is_empty() {
            "book".to_string()
        } else {
            base
        };
        let id = unique_id(&self.conn, "books", &base)?;
        let position: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(position) + 1, 0) FROM books",
            [],
            |r| r.get(0),
        )?;
        self.conn.execute(
            "INSERT INTO books (id, title, subtitle, color, position) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                id,
                input.title.trim(),
                input.subtitle,
                input.color,
                position
            ],
        )?;
        self.book_by_id(&id)?
            .ok_or_else(|| MemoryError::storage("created book missing"))
    }

    pub fn create_chapter(&mut self, book_id: &str, input: &ChapterInput) -> MemoryResult<Chapter> {
        validate_chapter_input(input)?;
        if self.book_by_id(book_id)?.is_none() {
            return Err(MemoryError::not_found("book not found"));
        }
        let base = format!("{book_id}:{}", slug(&input.title));
        let base = if base.ends_with(':') {
            format!("{base}chapter")
        } else {
            base
        };
        let id = unique_id(&self.conn, "chapters", &base)?;
        let position: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(position) + 1, 0) FROM chapters WHERE book_id = ?1",
            [book_id],
            |r| r.get(0),
        )?;
        self.conn.execute(
            "INSERT INTO chapters (id, book_id, title, position) VALUES (?1, ?2, ?3, ?4)",
            params![id, book_id, input.title.trim(), position],
        )?;
        Ok(Chapter {
            id,
            book_id: book_id.to_string(),
            title: input.title.trim().to_string(),
            position,
        })
    }

    pub fn create_entry(&mut self, input: &EntryInput) -> MemoryResult<Entry> {
        validate_entry_input(input)?;
        let tx = self.conn.transaction()?;
        let (book_id, book_title, chapter_title) =
            Self::titles_for_entry_tx(&tx, &input.chapter_id)?;
        let entry = Self::insert_entry_tx(&tx, &book_id, input)?;
        Self::fts_upsert_tx(&tx, &entry, &book_title, &chapter_title)?;
        tx.commit()?;
        Ok(entry)
    }

    pub fn update_entry(&mut self, id: &str, input: &EntryUpdate) -> MemoryResult<Entry> {
        let entry_input = EntryInput::from(input);
        validate_entry_input(&entry_input)?;
        let tx = self.conn.transaction()?;
        let entry = Self::entry_by_id_tx(&tx, id)?
            .ok_or_else(|| MemoryError::not_found("entry not found"))?;
        if entry.status == "superseded" {
            return Err(MemoryError::conflict(
                "superseded",
                "superseded entries cannot be edited",
            ));
        }
        if input.expected_version != entry.version {
            return Err(MemoryError::version_conflict(
                input.expected_version,
                entry.version,
            ));
        }
        let (_book_id, book_title, chapter_title) =
            Self::titles_for_entry_tx(&tx, &entry_input.chapter_id)?;
        let ts = now_iso();
        tx.execute(
            "UPDATE entries SET chapter_id = ?1, kind = ?2, title = ?3, statement = ?4,
             body = ?5, reason = ?6, status = ?7, source_title = ?8, source_url = ?9,
             tags = ?10, updated_at = ?11, version = version + 1
             WHERE id = ?12",
            params![
                entry_input.chapter_id,
                entry_input.kind,
                entry_input.title.trim(),
                entry_input.statement,
                entry_input.body,
                entry_input.reason,
                entry_input.status,
                entry_input.source_title,
                entry_input.source_url,
                serde_json::to_string(&entry_input.tags)?,
                ts,
                id,
            ],
        )?;
        let updated = Self::entry_by_id_tx(&tx, id)?
            .ok_or_else(|| MemoryError::storage("updated entry missing"))?;
        Self::insert_revision_tx(&tx, &updated)?;
        Self::fts_upsert_tx(&tx, &updated, &book_title, &chapter_title)?;
        tx.commit()?;
        Ok(updated)
    }

    pub fn supersede_entry(
        &mut self,
        id: &str,
        input: &SupersedeInput,
    ) -> MemoryResult<SupersedeResult> {
        validate_entry_input(&input.replacement)?;
        let tx = self.conn.transaction()?;
        let entry = Self::entry_by_id_tx(&tx, id)?
            .ok_or_else(|| MemoryError::not_found("entry not found"))?;
        if entry.status == "superseded" {
            return Err(MemoryError::conflict(
                "already_superseded",
                "entry has already been superseded",
            ));
        }
        if input.expected_version != entry.version {
            return Err(MemoryError::version_conflict(
                input.expected_version,
                entry.version,
            ));
        }
        let (old_book_id, old_book_title, old_chapter_title) =
            Self::titles_for_entry_tx(&tx, &entry.chapter_id)?;
        let (new_book_id, book_title, chapter_title) =
            Self::titles_for_entry_tx(&tx, &input.replacement.chapter_id)?;
        if new_book_id != old_book_id {
            return Err(MemoryError::validation(
                "replacement must live in the same book as the superseded entry",
            ));
        }
        let replacement = Self::insert_entry_tx(&tx, &new_book_id, &input.replacement)?;
        let ts = now_iso();
        tx.execute(
            "UPDATE entries SET status = 'superseded', superseded_by = ?1,
             updated_at = ?2, version = version + 1 WHERE id = ?3",
            params![replacement.id, ts, id],
        )?;
        tx.execute(
            "INSERT INTO links (from_id, to_id, kind, created_at)
             VALUES (?1, ?2, 'supersedes', ?3)",
            params![replacement.id, id, ts],
        )?;
        let previous = Self::entry_by_id_tx(&tx, id)?
            .ok_or_else(|| MemoryError::storage("previous entry missing"))?;
        Self::insert_revision_tx(&tx, &previous)?;
        Self::fts_upsert_tx(&tx, &previous, &old_book_title, &old_chapter_title)?;
        Self::fts_upsert_tx(&tx, &replacement, &book_title, &chapter_title)?;
        tx.commit()?;
        Ok(SupersedeResult {
            previous,
            replacement,
        })
    }

    pub fn create_link(&mut self, input: &LinkInput) -> MemoryResult<Link> {
        validate_link_input(input)?;
        for id in [&input.from_id, &input.to_id] {
            if self.get_entry_row(id)?.is_none() {
                return Err(MemoryError::not_found(format!("entry {id} not found")));
            }
        }
        let existing: Option<i64> = self
            .conn
            .query_row(
                "SELECT 1 FROM links WHERE from_id = ?1 AND to_id = ?2 AND kind = ?3",
                params![input.from_id, input.to_id, input.kind],
                |r| r.get(0),
            )
            .optional()?;
        if existing.is_some() {
            return Err(MemoryError::conflict(
                "duplicate_link",
                "this link already exists",
            ));
        }
        let ts = now_iso();
        self.conn.execute(
            "INSERT INTO links (from_id, to_id, kind, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![input.from_id, input.to_id, input.kind, ts],
        )?;
        let (from_title, to_title) = self.conn.query_row(
            "SELECT (SELECT title FROM entries WHERE id = ?1),
                    (SELECT title FROM entries WHERE id = ?2)",
            params![input.from_id, input.to_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(Link {
            from_id: input.from_id.clone(),
            to_id: input.to_id.clone(),
            kind: input.kind.clone(),
            created_at: ts,
            from_title,
            to_title,
        })
    }

    pub fn search_cards(
        &self,
        q: &str,
        book_id: Option<&str>,
        include_history: bool,
        limit: i64,
    ) -> MemoryResult<Vec<IndexCard>> {
        let fts_q = build_fts_query(q);
        if fts_q.is_empty() {
            let sql = format!(
                "SELECT {CARD_COLS} {CARD_JOINS}
                 WHERE (?1 = 1 OR e.status IN ('accepted', 'recorded'))
                   AND (?2 IS NULL OR c.book_id = ?2)
                 ORDER BY e.updated_at DESC, e.id LIMIT ?3"
            );
            let mut stmt = self.conn.prepare(&sql)?;
            let cards = stmt
                .query_map(
                    params![include_history as i64, book_id, limit],
                    Self::card_from_row,
                )?
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(cards);
        }
        let sql = format!(
            "SELECT {CARD_COLS}, bm25(entries_fts)
             FROM entries_fts
             JOIN entries e ON e.id = entries_fts.entry_id
             JOIN chapters c ON c.id = e.chapter_id
             JOIN books b ON b.id = c.book_id
             WHERE entries_fts MATCH ?1
               AND (?2 = 1 OR e.status IN ('accepted', 'recorded'))
               AND (?3 IS NULL OR c.book_id = ?3)
             ORDER BY bm25(entries_fts) ASC, e.id ASC
             LIMIT ?4"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let cards = stmt
            .query_map(
                params![fts_q, include_history as i64, book_id, limit],
                Self::card_from_row,
            )?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(cards)
    }

    pub fn search(
        &self,
        q: &str,
        book_id: Option<&str>,
        include_history: bool,
    ) -> MemoryResult<SearchResults> {
        if let Some(book) = book_id {
            if self.book_by_id(book)?.is_none() {
                return Err(MemoryError::not_found("book not found"));
            }
        }
        let results = self.search_cards(q, book_id, include_history, 200)?;
        Ok(SearchResults {
            results,
            mode: "full-text",
        })
    }

    pub fn recall(
        &self,
        q: &str,
        book_id: Option<&str>,
        max_chars: usize,
    ) -> MemoryResult<RecallResult> {
        if !(128..=32_000).contains(&max_chars) {
            return Err(MemoryError::validation(
                "max_chars must be between 128 and 32000",
            ));
        }
        if let Some(book) = book_id {
            if self.book_by_id(book)?.is_none() {
                return Err(MemoryError::not_found("book not found"));
            }
        }
        let candidates = self.search_cards(q, book_id, false, 1000)?;
        let mut context = String::new();
        let mut used = 0usize;
        let mut entries = Vec::new();
        let mut truncated = false;
        for card in &candidates {
            let record = serialize_recall_record(
                &card.title,
                &card.statement,
                &card.reason,
                &card.source_url,
                &card.status,
            );
            let size = record.chars().count();
            if used + size <= max_chars {
                context.push_str(&record);
                used += size;
                entries.push(RecallEntry {
                    id: card.id.clone(),
                    title: card.title.clone(),
                    statement: card.statement.clone(),
                    reason: card.reason.clone(),
                    source_url: card.source_url.clone(),
                    status: card.status.clone(),
                    book_id: card.book_id.clone(),
                    chapter_id: card.chapter_id.clone(),
                });
            } else {
                truncated = true;
            }
        }
        Ok(RecallResult {
            entries,
            context,
            used_chars: used,
            max_chars,
            truncated,
            mode: "full-text",
        })
    }

    pub fn export_json(&self) -> MemoryResult<Export> {
        let description: String = self
            .conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'description'",
                [],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or_default();
        let books = self.rows_to_json(
            "SELECT id, title, subtitle, color, position FROM books ORDER BY position, id",
        )?;
        let chapters = self.rows_to_json(
            "SELECT id, book_id, title, position FROM chapters ORDER BY book_id, position, id",
        )?;
        let mut entry_stmt = self.conn.prepare("SELECT * FROM entries ORDER BY rowid")?;
        let entries = entry_stmt
            .query_map([], Self::entry_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        let mut rev_stmt = self.conn.prepare(
            "SELECT entry_id, version, snapshot_json, recorded_at FROM revisions
             ORDER BY entry_id, version",
        )?;
        let revisions = rev_stmt
            .query_map([], |r| {
                let raw: String = r.get(2)?;
                Ok(Revision {
                    entry_id: r.get(0)?,
                    version: r.get(1)?,
                    snapshot: serde_json::from_str(&raw).unwrap_or(serde_json::Value::Null),
                    recorded_at: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let links =
            self.rows_to_json("SELECT from_id, to_id, kind, created_at FROM links ORDER BY rowid")?;
        Ok(Export {
            description,
            exported_at: now_iso(),
            books,
            chapters,
            entries,
            revisions,
            links,
        })
    }

    fn rows_to_json(&self, sql: &str) -> MemoryResult<Vec<serde_json::Value>> {
        let mut stmt = self.conn.prepare(sql)?;
        let count = stmt.column_count();
        let names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
        let rows = stmt
            .query_map([], |r| {
                let mut obj = serde_json::Map::new();
                for (i, name) in names.iter().enumerate().take(count) {
                    let value: rusqlite::types::Value = r.get(i)?;
                    let json = match value {
                        rusqlite::types::Value::Null => serde_json::Value::Null,
                        rusqlite::types::Value::Integer(n) => serde_json::Value::Number(n.into()),
                        rusqlite::types::Value::Real(f) => serde_json::Number::from_f64(f)
                            .map(serde_json::Value::Number)
                            .unwrap_or(serde_json::Value::Null),
                        rusqlite::types::Value::Text(t) => serde_json::Value::String(t),
                        rusqlite::types::Value::Blob(b) => {
                            serde_json::Value::String(format!("{b:?}"))
                        }
                    };
                    obj.insert(name.clone(), json);
                }
                Ok(serde_json::Value::Object(obj))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn export_markdown(&self) -> MemoryResult<String> {
        let overview = self.library_overview()?;
        let mut out = String::new();
        out.push_str("# Trove Library\n\n");
        if !overview.description.is_empty() {
            out.push_str(&format!("> {}\n\n", overview.description));
        }
        for book in &overview.books {
            let detail = self.book_detail(&book.id)?;
            out.push_str(&format!("## {}\n\n", detail.book.title));
            if !detail.book.subtitle.is_empty() {
                out.push_str(&format!("_{}_\n\n", detail.book.subtitle));
            }
            for (i, chapter) in detail.chapters.iter().enumerate() {
                out.push_str(&format!("### {}. {}\n\n", i + 1, chapter.title));
                for card in &chapter.entries {
                    let entry = self
                        .get_entry_row(&card.id)?
                        .ok_or_else(|| MemoryError::storage("entry missing during export"))?;
                    out.push_str(&format!("#### {}\n\n", entry.title));
                    out.push_str(&format!(
                        "- Kind: `{}`  Status: `{}`  Version: {}\n",
                        entry.kind, entry.status, entry.version
                    ));
                    if let Some(next) = &entry.superseded_by {
                        out.push_str(&format!("- Superseded by: `{next}`\n"));
                    }
                    if !entry.statement.is_empty() {
                        out.push_str(&format!("- {}\n", entry.statement));
                    }
                    out.push('\n');
                    if !entry.body.is_empty() {
                        out.push_str(&entry.body);
                        out.push_str("\n\n");
                    }
                    if !entry.reason.is_empty() {
                        out.push_str(&format!("**Why:** {}\n\n", entry.reason));
                    }
                    if !entry.source_url.is_empty() || !entry.source_title.is_empty() {
                        let label = if entry.source_title.is_empty() {
                            "Source"
                        } else {
                            entry.source_title.as_str()
                        };
                        if entry.source_url.is_empty() {
                            out.push_str(&format!("**Source:** {label}\n\n"));
                        } else {
                            out.push_str(&format!(
                                "**Source:** [{label}]({})\n\n",
                                entry.source_url
                            ));
                        }
                    }
                    if !entry.tags.is_empty() {
                        out.push_str(&format!("**Tags:** {}\n\n", entry.tags.join(", ")));
                    }
                }
            }
        }
        Ok(out)
    }

    /// Inspect graph statistics across all namespaces.
    pub fn namespace_stats(&self) -> MemoryResult<BTreeMap<String, usize>> {
        let mut stmt = self.conn.prepare(
            "SELECT namespace, COUNT(*) FROM memories GROUP BY namespace ORDER BY namespace",
        )?;
        let mut map = BTreeMap::new();
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        for row in rows {
            let (ns, cnt) = row?;
            map.insert(ns, cnt as usize);
        }
        Ok(map)
    }
}
